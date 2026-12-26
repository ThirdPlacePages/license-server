# 02: File store, the Service, its errors and publications

After: 01

## Goal

Add `lcp_store::files` (protected publications on disk, written under a temporary name, synced and renamed into place), and in `lcp-service` the `Service` type with its start-up checks, the typed errors both apps map, the publication use cases (protect on upload, get, list, withdraw, the file a reader downloads) and readiness, plus `config::open_service` and the test helpers later sections use.

## Acceptance criteria

- AC1: "Every admin operation works over HTTP and from the CLI through the same service method, on both databases." Here: the publication methods, tested on both engines.
- AC4: "Oversized bodies, queries and publications, hostile publications and excess request rates are refused with the documented codes." Here: a publication over `max_input_bytes` is `AdminError::PublicationTooLarge`, a hostile or unreadable one `PublicationRejected`, the kinds the API maps to 413 and 422 (08).
- AC7: "The server refuses the basic profile without `allow_test_profile`…" Here: `Service::open` refuses it, and a default profile that is not registered or not legacy.
- Proposal, Behaviour: "Publications are protected on upload, stored as files, and served at the URL the licence states."

## Specification

- Record 0013: limits are operator settings; over the input size `413`, over another limit or hostile `422`; the number processed at once is bounded by a setting; PDF title from the operator, else the PDF, else the file name; the cover is the operator's image when supplied (`PdfOptions`).
- Record 0011, Delivery (LCP-3.5-12, AMB-LCP-13): the publication is stored without a licence inside, and the link's `length` and `hash` describe exactly the stored bytes, which never change.
- Record 0015: publications are served by our server at `/publications/{publication_id}`; a base URL of the operator's storage, when set, makes that route redirect there; the Content Key never leaves the server; Withdraw sets `withdrawn_at`, existing licences and the file stay served.
- Architecture proposal, Transaction boundaries: "Add a publication: the file is written and synced under a temporary key, then `publications` is inserted; a failure removes the file."
- Record 0014, Profiles (OD-71): with the basic profile and `allow_test_profile` off, the server refuses to start, saying which setting to change.

## Files

Owns:
- `crates/lcp-store/src/files.rs`: create
- `crates/lcp-store/src/lib.rs`: modify, add `pub mod files;` only
- `crates/lcp-store/tests/files.rs`: create
- `crates/lcp-service/src/error.rs`, `service.rs`, `publications.rs`: replace the `//!` stubs
- `crates/lcp-service/src/config.rs`: modify, append `open_service` only
- `crates/lcp-service/tests/common/mod.rs`, `tests/publications.rs`, `tests/start.rs`: create
- `docs/crates/lcp-service.md`: modify, the line under `## Publications`
- `docs/crates/lcp-store.md`: modify, add `## Publication files`
- `docs/testing.md`: modify, add `## Service, API and CLI tests`

Must not touch:
- `crates/lcp-service/src/{licences,lifecycle}.rs`: 04, 05.
- `Cargo.toml` files, `Cargo.lock`: 01 declared every dependency (plan E15). If one is missing, stop and report.

## Steps

1. Read `crates/lcp-store/src/{lib,store,publication,admin,error}.rs` and `tests/common/mod.rs` (the `TestDb` and `on_both_engines!` pattern), `crates/lcp-publication/src/{protected,limits,error}.rs`, `epub/protect.rs`, `pdf/protect.rs`, `crates/lcp-crypto/src/{secret,hash,random}.rs`, and the 01 code.
2. `crates/lcp-store/src/files.rs` (synchronous `std::fs`; the service calls it on blocking threads):
   ```rust
   pub struct FileStore { root: PathBuf }
   impl FileStore {
       pub fn open(root: impl Into<PathBuf>) -> Result<Self, FileStoreError>;   // root exists and is a directory; creates root/incoming (0o700 on Unix)
       pub fn create_incoming(&self) -> Result<IncomingFile, FileStoreError>;  // incoming/<new_file_key("part")>, create_new, 0o600
       pub fn path_of(&self, key: &str) -> Result<PathBuf, FileStoreError>;     // checks the key
       pub fn open_file(&self, key: &str) -> Result<std::fs::File, FileStoreError>;
       pub fn remove(&self, key: &str) -> Result<(), FileStoreError>;           // absent is Ok
       pub fn probe(&self) -> Result<(), FileStoreError>;                       // create, sync and remove an incoming file
       pub fn remove_stale_incoming(&self, older_than: std::time::Duration) -> Result<u64, FileStoreError>;  // incoming/*.part modified longer ago than older_than; returns the count
   }
   pub struct IncomingFile { path: PathBuf, file: Option<std::fs::File>, kept: bool }
   impl IncomingFile {
       pub fn path(&self) -> &Path;
       pub fn file(&mut self) -> Result<&mut std::fs::File, FileStoreError>;
       pub fn commit(self, store: &FileStore, key: &str) -> Result<(), FileStoreError>;  // sync_all, std::fs::hard_link to root/<key> (fails on an existing target, so nothing is clobbered), remove the incoming name, fsync root on Unix
   }
   impl Drop for IncomingFile { /* removes the file unless committed */ }
   pub fn new_file_key(extension: &str) -> Result<String, FileStoreError>;   // 32 lower-case hex digits from lcp_crypto::random::fill, '.', extension
   #[derive(Debug, thiserror::Error)] #[non_exhaustive]
   pub enum FileStoreError { NotADirectory, InvalidKey, Exists, Io { operation: &'static str, #[source] source: std::io::Error }, Random(#[from] CryptoError) }
   ```
   A key is 1 to 128 characters of `[a-z0-9.-]`, not starting with `.`; anything else (a `/`, `..`, a NUL) is `InvalidKey` before any file call. `Io` keeps the `io::Error` (its message names no path of ours; `std::io::Error` for `open` does not hold the path) and the operation name. Two instances may share the directory, so `remove_stale_incoming` deletes only `.part` files older than its argument (the service passes 24 hours at start-up: an upload or a protection that has run that long is dead). It removes what an aborted process left (a crash while protecting a PDF: plan Risks). `rename` is not used for the commit because it replaces an existing target; `hard_link` refuses one (`Exists`).
3. `crates/lcp-service/src/error.rs`:
   ```rust
   #[derive(Debug, thiserror::Error)] #[non_exhaustive]
   pub enum AdminError {
       Invalid { field: &'static str, reason: &'static str },   // 400, `errors` names the field
       NotFound { resource: Resource },                           // 404
       Conflict { reason: ConflictReason },                       // 409
       PublicationTooLarge { limit: u64 },                        // 413
       PublicationRejected { reason: String },                    // 422; the Display of the PublicationError, which holds no input
       Unavailable { what: &'static str },                        // 503: database, files, signing
       Internal { what: &'static str },                           // 500
   }
   #[derive(Debug, Clone, Copy, PartialEq, Eq)] #[non_exhaustive] pub enum Resource { Publication, License }
   #[derive(Debug, Clone, Copy, PartialEq, Eq)] #[non_exhaustive]
   pub enum ConflictReason { PublicationReferenceTaken, PublicationWithdrawn, ReferenceConflict, Status(lcp_protocol::problem::LsdProblem), StatusForbids }
   pub struct ReaderError { status: u16, problem: ProblemDetails }   // #[derive(Debug, Clone)]
   impl ReaderError { pub fn status(&self) -> u16; pub fn problem(&self) -> &ProblemDetails; pub fn not_found() -> Self; pub fn server() -> Self; pub fn unavailable() -> Self; pub fn from_refusal(refusal: Refusal) -> Self; pub fn from_query(refusal: QueryRefusal) -> Self; pub fn not_found_for(interaction: Interaction) -> Self }
   ```
   `not_found` is 404 `about:blank`; `server` is `ProblemDetails::lsd(LsdProblem::Server)` with 500; `unavailable` the same type with status 503 (`with_status(503)`, allowed for `server`); the others use `Refusal::{http_status, problem_details}`, `QueryRefusal::{http_status, problem_details}` and `Interaction::not_found()` (record 0014, OD-50). Two private mappers, `admin_from_store(StoreError) -> AdminError` and `reader_from_store(StoreError, Option<Interaction>) -> ReaderError`, are `pub(crate)` here so 04 and 05 use them: `PublicationNotFound`/`LicenseNotFound` → `NotFound` (reader: `not_found_for(interaction)` or `not_found()`); `PublicationReferenceTaken`, `PublicationWithdrawn`, `ReferenceConflict` → `Conflict`; `Refused(Refusal::Conflict)` → `Conflict { StatusForbids }`; `Refused(Refusal::Interaction(p))` → admin `Conflict { Status(p) }` except `RenewDate` → `Invalid { field: "end", reason: "not after the current end" }` (record 0027 sets the codes; reader: `from_refusal`); `InvalidText { field }`/`TooLong { field }`/`ValueOutOfRange { field }` → `Invalid { field, reason }`; `Issue(IssueError)` → `Invalid` with the field of `ForbiddenCharacter`/`TemplateNotExpanded` or a fixed field per rule (`EndBeforeStart` → `rights.end`, `LoanWithoutEnd` → `rights.end`, `MaxEndBeforeEnd` → `renewal.max_end`, `RenewPeriodNotPositive` → `renewal.period_days`, `PurchaseWithEnd` → `rights.end`), and the profile and crypto variants → `Internal`; `Database { kind: Connection | Timeout, .. }` → `Unavailable { what: "database" }`; everything else → `Internal`. Every message is fixed text.
4. `crates/lcp-service/src/service.rs`:
   ```rust
   pub struct ServiceParts { pub settings: ServiceSettings, pub database: StoreOptions, pub storage_directory: PathBuf,
                             pub sealing: SealingKeys, pub credentials: Credentials, pub profiles: Profiles }   // Credentials: 01, record 0025
   #[derive(Clone)] pub struct Service { inner: Arc<Inner> }    // Debug: the engine and counts only
   impl Service {
       pub async fn open(parts: ServiceParts) -> Result<Service, StartError>;
       pub fn settings(&self) -> &ServiceSettings;
       pub async fn readiness(&self, now: OffsetDateTime) -> Readiness;
       pub async fn close(&self);
   }
   #[derive(Debug, thiserror::Error)] #[non_exhaustive]
   pub enum StartError { UnknownDefaultProfile, DefaultProfileNotLegacy, TestProfileNotAllowed, NoCredential, Storage(#[from] FileStoreError), Store(#[from] StoreError) }
   pub struct Readiness { pub database: Check, pub files: Check, pub credentials: Vec<CredentialReadiness> }   // fn is_ready(&self) -> bool
   #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Check { Ok, Failed }
   pub struct CredentialReadiness { pub certificate_sha256: [u8; 32], pub not_after: OffsetDateTime, pub days_left: i64 }
   ```
   `open` checks, in order: `profiles.get(default_profile)` exists (`UnknownDefaultProfile`) and its spec is legacy and not experimental (`DefaultProfileNotLegacy`); if `profiles.get(BASIC_PROFILE_URI)` is registered and `allow_test_profile` is false, `TestProfileNotAllowed`, whose message reads "the basic profile is for test only; set service.allow_test_profile = true to issue it" (OD-71); `credentials.active` not empty (`NoCredential`); `FileStore::open`, then `remove_stale_incoming(24 h)`; `Store::open(&database, sealing)` (which refuses an unmigrated database). `Inner` holds the settings, `Store`, `FileStore`, credentials, `Profiles`, `IssueSettings` built once (provider, `status_url: Some(status_url_template(&StatusSettings { base_url: public_base_url }))`, default profile, `allow_test_profile`), `StatusSettings`, a `tokio::sync::Semaphore` of `max_concurrent_publications` permits (04 adds the rendered-licence cache). `readiness`: `Store::ping`, `FileStore::probe` on a blocking thread, and for each active credential `not_after` and the whole days left from `now` (negative when expired; retired credentials are not listed: they sign only old licences); ready when both checks are `Ok` and at least one active credential has `days_left >= 0`.
5. `config::open_service(config: &Config, profiles: Profiles, now: OffsetDateTime) -> Result<Service, OpenError>` appended to `config.rs`: `load_sealing_keys`, `load_credentials(.., now)`, then `Service::open`. `#[derive(Debug, thiserror::Error)] pub enum OpenError { Config(#[from] ConfigError), Start(#[from] StartError) }` in the same hunk.
6. `crates/lcp-service/src/publications.rs`:
   ```rust
   pub fn detect_format(first_bytes: &[u8]) -> Option<PublicationFormat>;   // b"%PDF-" -> Pdf, b"PK\x03\x04" -> Epub (plan E4)
   pub struct IncomingPublication { file: IncomingFile, permit: tokio::sync::OwnedSemaphorePermit }   // fn file(&mut self) -> Result<&mut std::fs::File, AdminError>
   pub enum PublicationSource { Path(PathBuf), Incoming(IncomingPublication) }
   pub struct CoverInput { pub media_type: CoverType, pub bytes: Vec<u8> }
   pub struct AddPublication { pub source: PublicationSource, pub reference: Option<String>, pub title: Option<String>, pub file_name: Option<String>, pub cover: Option<CoverInput> }
   pub struct PublicationAdded { pub record: PublicationRecord, pub protected: ProtectedPublication }
   pub enum PublicationDelivery { Redirect { location: String }, File { path: PathBuf, media_type: &'static str, size: u64 } }
   impl Service {
       pub async fn incoming(&self) -> Result<IncomingPublication, AdminError>;   // takes a processing permit first, then creates the file
       pub async fn add_publication(&self, request: AddPublication) -> Result<PublicationAdded, AdminError>;
       pub async fn publication(&self, id: &str) -> Result<PublicationRecord, AdminError>;
       pub async fn publication_by_reference(&self, reference: &str) -> Result<PublicationRecord, AdminError>;
       pub async fn list_publications(&self, after: Option<String>, limit: u32) -> Result<Vec<PublicationRecord>, AdminError>;
       pub async fn withdraw_publication(&self, id: &str) -> Result<PublicationRecord, AdminError>;
       pub async fn publication_delivery(&self, id: &str) -> Result<PublicationDelivery, ReaderError>;
   }
   ```
   `add_publication`: for a `Path`, take a permit of the semaphore (`Arc<Semaphore>::acquire_owned`, await); an `Incoming` already holds the permit it took in `incoming()`, before the API wrote a byte to disk, so the bound covers uploads being written as well as protections running (plan E3); on a blocking thread: open the source; its length over `publication_limits.max_input_bytes` → `PublicationTooLarge`; read the first five bytes and seek back; `detect_format` (`None` → `PublicationRejected { reason: "not an EPUB or a PDF" }`); a cover on an EPUB → `Invalid { field: "cover", reason: "only a PDF takes a cover" }`; `ContentKey::generate`; `create_incoming` for the output; `epub::protect` or `pdf::protect` with `PdfOptions { title, file_name: file_name or "publication", cover }`; `PublicationError::InputTooLarge` → `PublicationTooLarge`, `Crypto` and `Io` → `Internal`, every other variant → `PublicationRejected` with its `Display`; flush and `sync_all`; hash the output by reading it back through `lcp_crypto::hash::Sha256` with `io::copy`, size from its metadata; `commit` under `new_file_key(format.extension())`. Then, back on the async side, `Store::add_publication(NewPublication { reference, kind, title: protected.title or request title, media_type: format.media_type(), file_key, size, sha256 }, &content_key, now)`; if it fails, remove the committed file and map the error. Strings are refused by the store (status-lifecycle E15); the service adds no check of its own. A `PublicationSource::Incoming` is dropped (removed) at the end either way; a `Path` is never removed.
   - Kinds: `PublicationFormat::Epub` ↔ `PublicationKind::Epub`, `Pdf` ↔ `Pdf`.
   - `list_publications` builds `Page { after, limit }` (the store refuses a limit outside 1..=`MAX_PAGE`, mapped to `Invalid { field: "limit" }`).
   - `publication_delivery`: an id that is not a UUID in lower-case hex form (36 characters) is `ReaderError::not_found()` without a lookup (LSD analysis, Hostile input: no lookup for a wrong form); unknown → `not_found()`; `publication_redirect_base` set → `Redirect { location: "{base}/{file_key}" }`; else `File { path: files.path_of(file_key), media_type, size }`. Withdrawn publications are still delivered (record 0015).
   - `now` is `Timestamp::from_datetime(OffsetDateTime::now_utc())` (a `BuildError` there is `Internal`); put the helper `pub(crate) fn now() -> Result<Timestamp, AdminError>` in `service.rs` for 04 and 05.
7. `crates/lcp-service/tests/common/mod.rs` (header of `docs/testing.md`): `on_both_engines!` as in `lcp-store`'s tests; `TestService { pub service: Service, pub dir: TempDir, pub db: …, pub chain: TestChain }` with `async fn new(engine)` (SQLite file in the directory or `lcp_test_support::postgres::start()`, `lcp_store::schema::migrate`, a random KEK, `certs::chain()` loaded as the one active credential (`Credentials { active, retired: vec![] }`), `Profiles` with `BasicProfile`, settings: base `https://lcp.example.org`, provider `https://provider.example`, basic default, `allow_test_profile: true`, other values the defaults of 01), `async fn with_settings(engine, edit: impl FnOnce(&mut ServiceSettings))`, `fn sample_epub() -> Vec<u8>` (`EpubBuilder::epub3().build()`), `fn sample_pdf_bytes()`, `async fn add_epub(&self, reference) -> PublicationAdded` (writes the bytes to a file in the directory and adds it by `Path`), and `fn store(&self) -> Store` for tests that check rows. `TempDir` as in `lcp-store`'s helpers.
8. `docs/crates/lcp-service.md` (`## Publications`), `docs/crates/lcp-store.md` (`## Publication files`: keys, `incoming/`, sync and rename, what a failure leaves), `docs/testing.md` `## Service, API and CLI tests`: the `on_both_engines!` macros of `lcp-service`, `lcp-api` and `lcp-cli`, the `sqlite::` filter without Docker.

## Tests

New:
- `crates/lcp-store/tests/files.rs` (SQLite not needed): create, write, commit and read back; drop without commit removes the incoming file; commit onto an existing key → `Exists` and the existing file's bytes unchanged; `remove_stale_incoming` removes only old `.part` files (mtimes set with `File::set_modified`); keys `../x`, `a/b`, `.hidden`, `A.epub`, empty, 129 characters → `InvalidKey` and no file touched; `remove` of an absent key is `Ok`; `probe` on a read-only directory fails (`#[cfg(unix)]`, mode `0o500`); `open` of a file path → `NotADirectory`.
- `crates/lcp-service/tests/start.rs`, on both engines: `refuses_basic_profile_without_allow_test_profile` (AC7: the message names `service.allow_test_profile`); `refuses_unknown_default_profile`; `refuses_no_credential`; `refuses_unmigrated_database` (`StartError::Store(SchemaNotCurrent)`); `refuses_missing_storage_directory`; `readiness_reports_checks_and_days` (ready; a credential from `chain_with` expiring in 10 days reports 9 or 10 days; after `close` the database check fails).
- `crates/lcp-service/tests/publications.rs`, on both engines: `adds_an_epub` (record kind `epub`, media type `application/epub+zip`, `size` and `sha256` equal to the stored file's length and its SHA-256 computed in the test with `sha2`, the stored file decrypts with `lcp_publication::epub::decrypt` and the Content Key from `Store::publication_content_key`); `adds_a_pdf_with_cover_and_title` (`application/pdf+lcp`, title from the request); `cover_on_epub_is_invalid`; `refuses_hostile_publications` (AC4: three `raw_zip` archives — a `../` entry name, a duplicate entry name, a deflate bomb over `max_ratio` — and a password-protected PDF, each `PublicationRejected`, no file left in the storage directory or in `incoming/`, no row); `refuses_oversized_publication` (AC4: `max_input_bytes` set to 1024 → `PublicationTooLarge { limit: 1024 }`); `refuses_unknown_format` (a text file); `repeated_reference_is_a_conflict` (`PublicationReferenceTaken`, the second file removed); `withdraw_is_idempotent`; `lists_and_pages`; `delivery_serves_file_or_redirect` (file path and size; with `publication_redirect_base` a `Redirect` to `{base}/{file_key}`; withdrawn still delivered; a malformed id and an unknown one → 404 `about:blank`); `concurrent_uploads_are_bounded` (`max_concurrent_publications = 1`: a second `incoming()` waits until the first `IncomingPublication` is dropped or consumed, checked with `tokio::time::timeout`; four uploads at once all succeed); `start_sweeps_stale_incoming` (a `.part` file with an mtime 2 days old is removed by `Service::open`, a fresh one kept).

Run (affected only):
- `cargo fmt -p lcp-store -p lcp-service`
- `cargo clippy -p lcp-store -p lcp-service --all-targets -- -D warnings`
- `cargo test -p lcp-store --test files`
- `cargo test -p lcp-service`

## Docs

- `docs/crates/lcp-service.md`, `docs/crates/lcp-store.md`, `docs/testing.md`: as in step 8.

## Flags

Public crate API (`lcp_store::files`, `lcp_service::{service, error, publications}`). Product behaviour within records 0013 and 0015. PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- `IncomingFile` must not be removed while a blocking task still writes it: move it into the blocking closure and back.
- The Content Key is created and consumed inside the blocking closure and the store call; it is never logged, returned or put into an error.
- 04 adds the rendered-licence cache field to `Inner` in `service.rs` (one hunk); leave room for it, add nothing for it here.

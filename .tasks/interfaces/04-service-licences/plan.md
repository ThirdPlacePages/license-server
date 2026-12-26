# 04: Issuing and rendering licences in the service

After: 02

## Goal

Add to `lcp-service` the licence use cases: issue (with the operator's `reference` repeat rule), get by id or reference, list, and render the License Document with the cache of record 0010 and the certificate fingerprint written back. Settle in record 0025 how a licence is signed again once no configured certificate covers its last update (left to this phase by record 0020), with the store method that moves its `updated`.

## Acceptance criteria

- AC1: "Every admin operation works over HTTP and from the CLI through the same service method, on both databases." Here: `issue_license`, `license`, `license_by_reference`, `list_licenses`, `license_document`.
- AC2: "Over HTTP: issue, fetch status, register, renew, fetch the fresh licence, return; statuses, problem types and schemas are right and the licences verify." Here: the service half: the licences rendered validate against the Readium schema and pass `verify_license` against the test root; `fresh_license` gives the reader's 404 and 503.
- Record 0020's open point: how a never-updated licence is rendered after its provider certificate expires.

## Specification

- LCP §3.2 (LCP-3.2-4): the License Document's media type `application/vnd.readium.lcp.license.v1.0+json` (`LICENSE_MEDIA_TYPE`), served by 06 and 09.
- LCP §3.5 (LCP-3.5-8, LCP-3.5-9, LCP-3.5-12) and record 0011, Delivery: the `publication` link has the protected file's `length` and SHA-256 `hash`, for the stored bytes (plan E6).
- LCP §5.2.1 (LCP-5.2.1-5, LCP-5.2.1-6), §5.5.1 (LCP-5.5.1-4) and record 0010, Signing credential: the signer takes a credential valid at `issued` and `updated`, else one valid at `updated` (with a warning naming the record version and the certificate fingerprint, never the licence id), else refuses: `503` on the reader side, a typed error on the admin side. `render_license` and `choose_credential` implement the choice (licensing 03).
- Record 0010, Rendered-licence cache: keyed by licence id, profile and record `version`, bounded, least-recently-used; a transition raises `version`.
- Record 0015: a repeated `reference` returns the existing licence when its publication and `user.id` match (`200`), `409` otherwise; Issue refuses a withdrawn publication with `409`. `Store::issue_license` decides both (status-lifecycle 08).
- Record 0014 (OD-50): an unknown licence on retrieval is 404 `about:blank`; LSD analysis, Hostile input: a malformed licence id is answered as unknown without a lookup.
- LSD §3.2: a client downloads the licence again when `updated.license` is later than its copy; record 0014: `updated.license` is the licence's `updated`, else `issued`.

## Files

Owns:
- `crates/lcp-store/src/refresh.rs`: create
- `crates/lcp-store/src/lib.rs`: modify, add `pub mod refresh;` only
- `crates/lcp-store/tests/refresh.rs`: create
- `crates/lcp-service/src/licences.rs`: replace the `//!` stub
- `crates/lcp-service/src/service.rs`: modify, the cache field in `Inner` and its construction in `open` only
- `crates/lcp-service/tests/common/mod.rs`: modify, append the licensing helpers
- `crates/lcp-service/tests/licences.rs`, `tests/rotation.rs`: create
- `docs/decisions/0025-signing-again-after-rotation.md`: create
- `docs/crates/lcp-service.md`: modify, the line under `## Licences`
- `docs/crates/lcp-store.md`: modify, add `## Refreshing a licence`

Must not touch:
- `crates/lcp-service/src/{error,publications,lifecycle}.rs`, `crates/lcp-store/src/{transition,license,store}.rs`, any migration: other sections and tasks. If a private helper of `lcp-store` (row locking, the engine macro) is needed from `refresh.rs` and is not `pub(crate)`, use it through its `pub(crate)` path if it has one, else write the two engine statements in `refresh.rs`.

## Steps

1. Read `crates/lcp-store/src/{engine,license,transition,error}.rs`, `tests/common/{mod,licensing}.rs`, `crates/lcp-license/src/{record,issue,render,verify,lifecycle,status_document}.rs`, record 0010, record 0020 and the 02 code.
2. `crates/lcp-store/src/refresh.rs`: `impl Store { pub async fn refresh_updated(&self, id: &LicenseId, now: Timestamp) -> Result<LicenseRecord, StoreError> }`, one write transaction as the transitions of status-lifecycle 09 run them (PostgreSQL `READ COMMITTED` and `SELECT … FOR UPDATE`, SQLite `BEGIN IMMEDIATE`): lock the licence row (`LicenseNotFound` when absent); set `updated` to the later of `now` and `updated` (else `issued`), `status_updated` to the later of `now` and its stored value (status-lifecycle E18: never back), `version + 1`, with `UPDATE … WHERE id = $1 AND version = $2` and one row changed (else `ConcurrentUpdate`, E13); no event, no other column; commit; return the record read back with `Store::license`. Rustdoc: what it is for (record 0025) and that nothing else calls it.
3. `docs/decisions/0025-signing-again-after-rotation.md` (format of record 0010; Status Accepted; delegated product-owner role): Context: credentials are checked at load time (`from_pem_or_der` refuses a certificate outside its validity), so once the certificates valid at a licence's `updated`, else `issued`, are gone from the settings, `render_license` refuses it (`NoValidCredential`); a purchase is never updated, so without a rule it could never be served again (record 0020). Decision: when rendering fails with `NoValidCredential` and a configured credential is valid now, the service moves the licence's `updated` (and `status_updated`) to now with `version + 1` and renders again, which signs under record 0010 step 2 (a certificate valid at `updated`); the outcome is reported to the caller so the server logs the warning of record 0010 with the record version and fingerprint. With no credential valid now, the request fails (503 reader, `Unavailable { what: "signing" }` admin). Alternatives rejected: storing signed licences (record 0010: nothing signed is stored; the cache is per instance and lost on restart); keeping expired credentials loadable (record 0010: the signer uses only configured, valid certificates, and an expired provider key is often the one being retired); refusing (purchases unservable for ever). Consequences: the licence's `updated` moves, so reading apps that compare `updated.license` download it again (LSD §3.2), and the new licence differs only in `updated` and `signature`; it carries the LCP-5.2.1-5 conflict of record 0010 (certificate not valid at `issued`), and our verifier reports `certificate_at_issue` as failed (record 0019); each licence is refreshed at most once per rotation, by the first render after it, which can be an unauthenticated `GET /licenses/{id}`: one write per licence, bounded by the number of licences.
4. `crates/lcp-service/src/licences.rs`:
   ```rust
   pub enum KindRequest { Purchase, Loan { max_end: Timestamp, renew_period: time::Duration } }
   pub struct IssueLicense { pub publication_id: String, pub kind: KindRequest, pub user_key: UserKey, pub text_hint: String,
                             pub hint_url: String, pub user: UserRequest, pub rights: Rights, pub reference: Option<String> }
   pub struct RenderedDocument { pub bytes: Arc<[u8]>, pub version: u64, pub credential: CredentialChoice,
                                 pub certificate_sha256: [u8; 32], pub refreshed: bool, pub cached: bool }
   pub struct IssuedLicense { pub created: bool, pub record: LicenseRecord, pub document: RenderedDocument }
   pub struct LicenseView { pub state: LicenseState, pub status: Status, pub status_updated: Timestamp }
   pub struct LicenseSummary { pub record: LicenseRecord, pub status: Status }
   impl Service {
       pub async fn issue_license(&self, request: IssueLicense) -> Result<IssuedLicense, AdminError>;
       pub async fn license(&self, id: &str) -> Result<LicenseView, AdminError>;
       pub async fn license_by_reference(&self, reference: &str) -> Result<LicenseView, AdminError>;
       pub async fn list_licenses(&self, filter: LicenseFilter, after: Option<String>, limit: u32) -> Result<Vec<LicenseSummary>, AdminError>;
       pub async fn license_document(&self, id: &str) -> Result<RenderedDocument, AdminError>;
       pub async fn fresh_license(&self, id: &str) -> Result<RenderedDocument, ReaderError>;
   }
   ```
   No type here derives `Debug` that would print the record's bytes or the `UserKey` (`UserKey`'s own `Debug` redacts; `RenderedDocument`'s `Debug` prints version, choice and fingerprint only).
   - `issue_license`: `now()`; `Service::publication(publication_id)` for the link (NotFound when absent); `PublicationLink { href: "{public_base_url}/publications/{id}", media_type, title, length: size, sha256 }` (plan E6); `LicenseKind::Purchase` or `Loan(LoanTerms { max_end, renew_period })`; `IssueRequest { publication_id, publication, kind, rights, user, text_hint, hint_url, reference }`; `Store::issue_license(request, &user_key, &profiles, &issue_settings, now)`; `Issued::New` → `created: true`, `Existing` → `false`; then render the record (step 5). Errors through `admin_from_store` (02).
   - `license(id)`: `LicenseId::parse` (a malformed id is `NotFound { License }`, no lookup); `Store::license_state`; `status_at` and `status_updated_at` with now. `license_by_reference`: `Store::license_by_reference`, then the same. `list_licenses`: `Store::list_licenses(&filter, &Page { after, limit }, now)`, each with `status_at`.
   - `license_document(id)` and `fresh_license(id)`: parse the id (reader: `ReaderError::not_found()` without a lookup), `Store::license_state` (absent: admin `NotFound`, reader `not_found()`), render. Reader mapping: `NoValidCredential` with none valid now → `ReaderError::unavailable()`; a database `Connection` or `Timeout` → `unavailable()`; anything else → `server()`.
5. Rendering (private, in `licences.rs`): the profile is `record.default_profile()` (absent → `Internal`); look up `(id, profile, version)` in the cache (hit → `cached: true`); else `render_license(&record, profile, &credentials)`; on `RenderError::NoValidCredential`, if any credential `is_valid_at(now)`, `Store::refresh_updated(&id, now)` and render the returned record once more (`refreshed: true`), otherwise fail; on success, when `state.certificate_sha256 != Some(rendered.certificate_sha256)`, `Store::record_certificate(&id, rendered.certificate_sha256)`; insert under the rendered record's `version`; return. Two concurrent renders of one state may both sign; that costs a signature, not a wrong answer (rendering is deterministic, record 0010). The cache: `pub(crate) cache: Mutex<LruCache<(String, String, u64), RenderedDocument>>` in `Inner` (`RenderedDocument` is `Clone`; `bytes` is an `Arc`), sized by `rendered_cache_entries`; a poisoned mutex is recovered with `into_inner` (the cache holds no invariant a panic can break).
6. `tests/common/mod.rs`, appended: `PASSPHRASE`, `user_key()` (`UserKey::from_passphrase(PASSPHRASE)`), `loan_request(publication_id, reference: Option<&str>, user_id, now) -> IssueLicense` (start now − 1 day, end now + 14 days, max end now + 40 days, period 7 days, print 10, copy 5000, name and email encrypted, hint `https://provider.example/hint/{license_id}`), `purchase_request(..)`, `async fn issue_loan(&self, reference) -> IssuedLicense` (adds an EPUB first), `fn verify(&self, bytes) -> VerificationReport` (`verify_license` with `CertificateCheck::new(&[root], &[], &[])`, the user key, `Profiles` with `BasicProfile`, now), `fn license_schema()` and `schema_valid(bytes)` reading `crates/lcp-protocol/tests/fixtures/readium/schema/` by path (licensing E7).

## Tests

New:
- `crates/lcp-store/tests/refresh.rs`, on both engines with `lcp-store`'s helpers: `moves_updated_and_version` (a licence issued yesterday: `updated` and `status_updated` now, `version` + 1, rights, status and events unchanged); `never_moves_back` (a licence whose `updated` is in the future stays); `unknown_licence` → `LicenseNotFound`.
- `crates/lcp-service/tests/licences.rs`, on both engines:
  - `issues_a_loan_that_verifies` (AC2): `created`, the document validates against `license.schema.json`, `verify` is valid with the key check, the `publication` link's href is `https://lcp.example.org/publications/{id}` and its `length` and `hash` equal the stored file's size and its SHA-256 computed with `sha2`, the `status` link is `https://lcp.example.org/lsd/{license_id}`.
  - `issues_a_purchase` (no `rights.end`, email in clear when asked).
  - `repeated_reference` (same publication and user → `created: false`, same id and bytes; other user → `Conflict { ReferenceConflict }`).
  - `withdrawn_or_unknown_publication` (`Conflict { PublicationWithdrawn }`, `NotFound { Publication }`).
  - `invalid_requests` (a tab in `user.name` → `Invalid { field }` naming the user field; a loan with `max_end` before `end` → `Invalid { field: "renewal.max_end" }`; a purchase with an end → `Invalid`).
  - `renders_from_cache_and_records_fingerprint`: a second `license_document` is `cached: true` with identical bytes; `Store::license_state` holds the provider's fingerprint.
  - `get_by_id_reference_and_list` (filters by user, publication and status; a malformed id → `NotFound`).
  - `fresh_license_not_found` (malformed and unknown ids → 404 `about:blank`).
- `crates/lcp-service/tests/rotation.rs`, on both engines (licences issued through `Store::issue_license` with a `now` in the past, then served by a service whose credentials are built with `SigningCredential::from_pem_or_der(.., at)` for the chosen times):
  - `refreshes_a_licence_no_certificate_covers` (record 0025): issued 20 days ago under no current credential, served by one valid from 1 day ago: `refreshed: true`, `credential: UpdatedOnly`, the licence's `updated` is now, `version` + 1; `verify` reports the signature and path valid and `certificate_at_issue` failed; a second render is cached and not refreshed again.
  - `uses_step_two_without_refresh`: a licence updated 1 hour ago (renewed through the store) whose `issued` no credential covers: `UpdatedOnly`, `refreshed: false`.
  - `fails_when_nothing_is_valid_now`: the only credential loaded at a past time and expired now, licence issued before its validity: admin `Unavailable { what: "signing" }`, reader 503 with the `server` type; the record is unchanged.

Run (affected only):
- `cargo fmt -p lcp-store -p lcp-service`
- `cargo clippy -p lcp-store -p lcp-service --all-targets -- -D warnings`
- `cargo test -p lcp-store --test refresh`
- `cargo test -p lcp-service`

## Docs

- `docs/decisions/0025-signing-again-after-rotation.md`: created.
- `docs/crates/lcp-service.md` (`## Licences`), `docs/crates/lcp-store.md` (`## Refreshing a licence`).

## Flags

Public crate API (`lcp_store::refresh`, `lcp_service::licences`). Protocol behaviour (when `updated` moves) recorded in record 0025 under the delegated product-owner role. No migration. PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- `Store::issue_license` takes `Timestamp`; `issue` inside it takes `OffsetDateTime` (status-lifecycle 08). The service passes `Timestamp` only.
- `StoreError`, `IssueError` and `RenderError` are neither `Clone` nor `PartialEq`: tests match with `matches!`.

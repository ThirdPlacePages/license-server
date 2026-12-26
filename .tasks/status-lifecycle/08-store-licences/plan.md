# 08: lcp-store: licences, sealed material and Issue

After: 01, 07

## Goal

Fill `lcp_store::license`: write a `LicenseRecord` to `licenses` and `license_material` with each profile's material sealed (record 0022), read it back equal, and issue a licence in one transaction that locks the publication row, refuses a withdrawn publication, answers a repeated `reference` with the first licence or a conflict, and calls `lcp_license::issue::issue`. Fill the licensing test helpers of `tests/common/licensing.rs`.

## Acceptance criteria

- AC4 (part): "two concurrent issues with one `reference`, leave consistent rows and events on both engines."
- AC5: "After the store is reopened, a record renders the same licence bytes as before."
- AC6: "The database holds no Content Key, User Key or encrypted licence value outside its sealed form, and a sealed value moved to another row does not open." Here: the material and the User Key.
- AC9: `Issued` and the errors show no licence id, user data or key.
- Proposal, Behaviour: "Records hold no User Key; the Content Key and the licence's encrypted values are sealed at rest"; "A repeated operator `reference` returns the first licence; a withdrawn publication issues no licence (record 0015)."

## Specification

- Record 0015, Admin API contract: Issue locks the publication row and refuses a withdrawn publication (`409`); a repeated `reference` returns the existing licence when its publication and `user.id` match, `409` otherwise; the unique index settles two concurrent Issues with one `reference`.
- Architecture proposal, Transaction boundaries: Issue locks `publications`, checks `reference`, writes `licenses` and `license_material`; a repeated `reference` is caught by the unique index as well as by the check, and the loser reads the winner's licence and answers as for a repeat.
- Record 0012, Fresh licences and Keys at rest; record 0022, Associated data and Plaintexts.
- Licensing record 0020 and `lcp_license::render`: the same record renders the same bytes; storage keeps the certificate fingerprint `render_license` returns.
- Record 0021, Repeated reference: `lcp_license::lifecycle::repeated_issue`. Record 0022 (section 07): Issue and withdrawal (the repeat is answered first), Admin strings, Reads.

## Files

Owns:
- `crates/lcp-store/src/license.rs`: replace the one-line stub of 03
- `crates/lcp-store/tests/common/licensing.rs`: replace the one-line stub of 03
- `crates/lcp-store/tests/licenses.rs`: create
- `docs/crates/lcp-store.md`: modify, the line under `## Licences` only

Must not touch:
- `crates/lcp-store/src/{lib,store,engine,options,schema,keys,error}.rs`, `Cargo.toml`, migrations, `tests/common/mod.rs`: section 03.
- `src/publication.rs`, record 0022: section 07. If a `pub(crate)` item 08 needs is missing there, stop and report.
- `src/transition.rs`, `src/privacy.rs`, `src/admin.rs`: 09, 10, 11.

## Steps

1. Read on the tip: `crates/lcp-store/src/{publication,engine,keys,error,store}.rs`, `migrations/*/0001_schema.sql`, `tests/common/mod.rs`, `crates/lcp-license/src/{record,issue,render,lifecycle}.rs`, `crates/lcp-license/tests/common/mod.rs` (the helpers to mirror), record 0022.
2. `src/license.rs`, `//!` doc citing records 0012, 0015, 0022 and licensing record 0020. Private items first:
   - `#[derive(sqlx::FromRow)] pub(crate) struct LicenseRow` with every column of `licenses`, and `MaterialRow` with every column of `license_material`.
   - Material codec (record 0022): `fn encode_material(m: &ProfileMaterial) -> Result<Zeroizing<Vec<u8>>, StoreError>` (a length over `u32::MAX` → `ValueOutOfRange { field: "material" }`) and `fn decode_material(bytes: &[u8]) -> Result<(Vec<u8>, Vec<u8>, Option<Vec<u8>>, Option<Vec<u8>>), StoreError>` (any other shape, trailing bytes included → `CorruptValue { column: "license_material.sealed" }`), reading with `split_first`, `split_at_checked` and `u32::from_be_bytes`, never indexing; `fn material_ad(license_id: &LicenseId, profile: &str) -> Vec<u8>`.
   - `fn to_row_values` / `fn from_rows(row: LicenseRow, materials: Vec<MaterialRow>, keys: &SealingKeys) -> Result<StoredLicense, StoreError>`: every field of `LicenseRecord` to and from its column: `id` (`LicenseId::parse`), `kind` (`'purchase'`, or `'loan'` with `max_end` and `renew_period` as whole seconds; a `renew_period` with a fraction of a second → `ValueOutOfRange { field: "renew_period" }`), dates through `time_to_i64` / `time_from_i64`, `print`, `copy`, `length` through `to_i64` / `to_u64`, `sha256` 32 bytes, `user.email` and `user.name` as `(state, clear value)` (`FieldState::Clear(v)` ↔ `('clear', v)`, `Encrypted` ↔ `('encrypted', NULL)`, absent ↔ `(NULL, NULL)`), `status` as its lower-case name, `version` as `i64`; materials ordered by `position`, each opened with `material_ad(id, profile)`. Any value that does not decode → `CorruptValue { column: "<table>.<column>" }`.
   - `pub(crate) struct StoredLicense { pub(crate) record: LicenseRecord, pub(crate) certificate_sha256: Option<[u8; 32]> }`.
   - `pub(crate) async fn insert_license(tx: &mut Tx, keys: &SealingKeys, record: &LicenseRecord) -> Result<(), StoreError>`: one `INSERT INTO licenses`, then one `INSERT INTO license_material` per material with `position` its index and the material sealed by `keys.seal(&encode_material(..)?, &material_ad(..))`.
   - `pub(crate) async fn load_license(tx: &mut Tx, keys: &SealingKeys, id: &LicenseId, lock: bool) -> Result<Option<StoredLicense>, StoreError>`: the `licenses` row (with `FOR UPDATE` on PostgreSQL when `lock`), then its materials `ORDER BY position`. Reads outside a write run it inside `begin_read` (plan E17), so the row and its materials are one state.
   - `pub(crate) async fn update_license(tx: &mut Tx, record: &LicenseRecord, old_version: u64) -> Result<(), StoreError>`: `UPDATE licenses SET kind, max_end, renew_period, updated, rights_end, status, status_updated, ended_at, version, user_id, user_email_state, user_email, user_name_state, user_name = … WHERE id = $n AND version = $m`; zero rows → `ConcurrentUpdate` (plan E13). For 09 and 10.
   - `pub(crate) async fn replace_materials(tx: &mut Tx, keys: &SealingKeys, record: &LicenseRecord) -> Result<(), StoreError>`: delete the licence's material rows and insert them again from the record, sealed afresh. For 10.
3. Public items:
   - `#[derive(Clone, PartialEq, Eq)] pub enum Issued { New(LicenseRecord), Existing(LicenseRecord) }` with `pub fn record(&self) -> &LicenseRecord` and `pub fn into_record(self) -> LicenseRecord`; `Debug` shows the variant and the record's own `Debug`. Rustdoc: the admin API answers `New` with `201` and `Existing` with `200` (record 0015).
   - `impl Store`:
     - `pub async fn issue_license(&self, request: IssueRequest, user_key: &UserKey, profiles: &Profiles, settings: &IssueSettings, now: Timestamp) -> Result<Issued, StoreError>` (a `Timestamp` like every other store method; it passes `now.as_datetime()` to `issue`), in one write transaction:
       0. Before the transaction: `check_text` on `request.publication_id`, `request.reference` and `request.user.id` (`SHORT_TEXT`; record 0022, Admin strings).
       1. `publication::lock_publication(&mut tx, &request.publication_id)` → `PublicationNotFound` when absent.
       2. With `request.reference` set: the licence with that reference (`SELECT id FROM licenses WHERE reference = $1`, then `load_license`); found → `lcp_license::lifecycle::repeated_issue(&existing, &request)`: `Ok` → roll back, `Issued::Existing(existing)`; `Err(_)` → roll back, `ReferenceConflict`. This comes before the withdrawn check (record 0022, Issue and withdrawal).
       2b. `publication::is_withdrawn(&row)` → roll back, `PublicationWithdrawn`.
       3. `publication::open_content_key(&self.keys, &row)?`; `lcp_license::issue::issue(request.clone(), &content_key, user_key, profiles, settings, now)?` (`StoreError::Issue`).
       4. `insert_license`, commit.
       5. If the insert or the commit fails with a unique violation (`StoreError::is_unique_violation`, never another constraint failure) and the request has a reference (the PostgreSQL race between two publications, which do not share a lock): after the rollback, read the licence with that reference outside the transaction and answer as in 2; if none is found, return the error.
       Rustdoc: the store takes no decision (proposal D2): the rules are `issue` and `repeated_issue`; the caller builds `request.publication` from the `PublicationRecord` (`length`, `sha256`, `media_type`, its public URL).
     - `pub async fn license(&self, id: &LicenseId) -> Result<Option<LicenseRecord>, StoreError>` and `pub async fn license_by_reference(&self, reference: &str) -> Result<Option<LicenseRecord>, StoreError>` (`check_text` on the reference), each in one `begin_read` transaction.
     - `pub async fn record_certificate(&self, id: &LicenseId, sha256: [u8; 32]) -> Result<(), StoreError>`: `UPDATE licenses SET certificate_sha256 = $1 WHERE id = $2`; zero rows → `LicenseNotFound`. Rustdoc: kept so a rotation or revocation can find the licences it affects (architecture proposal, Private key, certificate and revocation); it does not change `version`.
4. `tests/common/licensing.rs` (`//!` line, the allowances of `docs/testing.md`), mirroring `crates/lcp-license/tests/common/mod.rs` of the tip, which a test of another crate cannot import:
   - `pub const PASSPHRASE: &str = "lcp-store throwaway passphrase";` `pub fn user_key() -> UserKey`; `pub const CONTENT_KEY: [u8; 32]` (throwaway) and `pub fn content_key() -> ContentKey`.
   - `pub fn basic_profiles() -> Profiles`; `pub fn settings() -> IssueSettings` (provider `https://provider.example`, status URL `https://lcp.example.org/lsd/{license_id}`, default profile `BASIC_PROFILE_URI`, `allow_test_profile: true`). (No `StatusSettings` helper: `status_document` may not have landed yet; 10 makes its own.)
   - `pub fn sample_publication(reference: Option<&str>) -> NewPublication` (`application/epub+zip`, size 4096, `sha256` of `b"sample"`, `file_key` `files/sample.epub`); `pub async fn add_publication(store: &Store, now: OffsetDateTime) -> PublicationRecord`.
   - `pub fn loan_request(publication: &PublicationRecord, reference: Option<&str>, user_id: &str, now: OffsetDateTime) -> IssueRequest`: the loan of the licensing helper (start now − 1 day, end now + 14 days, maximum now + 40 days, period 7 days, `print` 10, `copy` 5000, email and name encrypted, text hint, hint URL with `{license_id}`), publication link from the record. `pub fn purchase_request(..)`: the same without end or loan terms.
   - `pub async fn issue_loan(store: &Store, now: OffsetDateTime) -> LicenseRecord`, `pub async fn issue_purchase(..)`.
   - `pub fn credential() -> SigningCredential`: one chain per process (a `std::sync::LazyLock`) from `lcp_test_support::certs::chain_with(&ChainOptions { provider_not_before: now − 3650 days, provider_not_after: now + 3650 days })`, loaded with `SigningCredential::from_pem_or_der` (PEM certificate, PKCS#8 PEM key) at the real now. Not `shared_chain()`: its provider certificate is valid only from yesterday (`crates/lcp-test-support/src/certs.rs`, `ChainOptions::default`), so a licence issued in the past would render `NoValidCredential`.
   - `pub fn status_schema() -> jsonschema::Validator`, `pub fn license_schema() -> jsonschema::Validator` and `pub fn schema_valid(..)`, reading `concat!(env!("CARGO_MANIFEST_DIR"), "/../lcp-protocol/tests/fixtures/readium/schema/")` as `crates/lcp-protocol/tests/common/mod.rs` does.
5. `docs/crates/lcp-store.md`, `## Licences`: what each table row holds, the material and its seal, Issue step by step with its refusals and the reference race, reads, the certificate fingerprint.

## Tests

New, `crates/lcp-store/tests/licenses.rs`, each on both engines; unit tests in `src/license.rs` for the codec:
- codec (unit): `decode_material(encode_material(m))` gives `m`'s values with and without email and name; the empty input, a version byte other than `1`, a presence byte other than `0` or `1`, a length past the end, a missing `key_check`, an absent `content_key` and one trailing byte each → `CorruptValue`; proptest: no byte string makes `decode_material` panic.
- `issue_and_read`: `issue_license` → `New(record)`; `license(id)` and `license_by_reference` return a record equal to it; an unknown id → `None`; the `licenses` row, read through `raw()`, has `status = 'ready'` and `version = 1`.
- `reopen_renders_the_same_licence` (AC5): render the issued record with `lcp_license::render::render_license(&record, record.default_profile().unwrap(), &[credential()])`; close the store, `open` a new one with the same keys, read the record: equal, and rendering gives byte-identical output; also for a purchase and for a record with the name left in clear.
- `repeated_reference` (record 0015): the same reference, publication and `user.id` → `Existing` with the first id, one row in `licenses`; the same reference with another `user.id`, or for another publication → `ReferenceConflict`; no reference twice → two licences.
- `retry_after_withdrawal` (record 0022): issue with reference `order-9`, withdraw the publication, issue again with the same reference, publication and user → `Existing` with the first licence; with another `user.id` → `ReferenceConflict`; with a new reference → `PublicationWithdrawn`.
- `admin_strings_refused`: a request whose `reference` holds `\u{7}`, whose `user.id` is 256 characters, or whose `publication_id` is empty → `InvalidText` or `TooLong` naming the field, nothing written; `license_by_reference` with `\n` → `InvalidText`.
- `withdrawn_and_unknown`: after `withdraw_publication`, issue without reference → `PublicationWithdrawn` and no row added; an unknown publication id → `PublicationNotFound`; a request the pure function refuses (`settings` with `allow_test_profile: false`) → `StoreError::Issue(IssueError::TestProfileNotAllowed)`, no row added.
- `concurrent_issues_one_reference` (AC4): eight tasks over clones of the store issue the same reference, publication and user at once: exactly one `New`, seven `Existing`, all the same id; `licenses` holds one row with that reference and `license_material` one row per profile. Then two tasks issue one new reference for two different publications at once: one `New`, one `ReferenceConflict`, one row.
- `concurrent_issue_and_withdraw`: ten issues without reference and one withdrawal started together: every issue is `New` or `PublicationWithdrawn`, every `New` row is in the table, and an issue after the withdrawal is refused.
- `sealed_at_rest` (AC6): after issuing, `database_contents()` holds none of `forms(..)` of the User Key, the Content Key, and each material's `content_key`, `key_check`, `email` and `name` bytes; it holds the text hint (the dump sees the rows).
- `moved_material_does_not_open` (AC6): two licences; through `raw()`, copy the first's `kek_id`, `nonce` and `sealed` into the second's `license_material` row → `license(second)` → `SealedValueDoesNotOpen`; the first still reads.
- `values_out_of_range`: a request with `print: Some(u64::MAX)` → `ValueOutOfRange`, no row.
- `certificate`: `record_certificate` on the licence succeeds and leaves `version` at 1; on an unknown id → `LicenseNotFound`.
- `debug_redacts` (AC9): `Debug` of an `Issued` and of every `StoreError` produced above holds no licence id, `user-1`, email, name, reference or key hex.

Run (affected only):
- `docker ps` first
- `cargo test -p lcp-store`

## Docs

- `docs/crates/lcp-store.md`: `## Licences`.

## Flags

Public crate API change (`lcp_store::license`). Cryptographic design settled by records 0012 and 0022; nothing new. Runs Docker.

## Manual checks

None.

## Notes

- `IssueRequest` may not be `Clone` on the tip; if not, read `reference`, `publication_id` and `user.id` before moving it into `issue`, and keep what step 5 needs.
- A licence id is a capability (record 0015): never put it in an error or a `Debug`.
- On SQLite the whole Issue runs under `BEGIN IMMEDIATE`, so two Issues never interleave and the race of step 5 occurs on PostgreSQL only; the test runs on both.

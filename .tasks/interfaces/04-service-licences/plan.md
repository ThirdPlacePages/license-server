# 04: Issuing and rendering licences in the service

After: 02

## Goal

Add to `lcp-service` the licence use cases: issue (with the operator's `reference` repeat rule), get by id or reference, list, and render the License Document with the cache of record 0010, the certificate fingerprint written back, and the retired credentials of record 0025 (01) tried only when no active one covers a licence.

## Acceptance criteria

- AC1: "Every admin operation works over HTTP and from the CLI through the same service method, on both databases." Here: `issue_license`, `license`, `license_by_reference`, `list_licenses`, `license_document`.
- AC2: "Over HTTP: issue, fetch status, register, renew, fetch the fresh licence, return; statuses, problem types and schemas are right and the licences verify." Here: the service half: the licences rendered validate against the Readium schema and pass `verify_license` against the test root; `fresh_license` gives the reader's 404 and 503.
- Record 0025 (written by 01): a retired credential is never preferred over an active one and signs only licences its validity covers; with none covering, record 0010 step 3 (refuse, 503).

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
- `crates/lcp-service/src/licences.rs`: replace the `//!` stub
- `crates/lcp-service/src/service.rs`: modify, the cache field in `Inner` and its construction in `open` only
- `crates/lcp-service/tests/common/mod.rs`: modify, append the licensing helpers
- `crates/lcp-service/tests/licences.rs`, `tests/rotation.rs`: create
- `docs/crates/lcp-service.md`: modify, the line under `## Licences`

Must not touch:
- `crates/lcp-service/src/{error,publications,lifecycle}.rs`, `crates/lcp-store/**`, `docs/decisions/0025-*.md`: other sections and tasks.

## Steps

1. Read `crates/lcp-store/src/{license,transition,error}.rs`, `crates/lcp-license/src/{record,issue,render,verify,lifecycle,status_document}.rs` (`choose_credential` takes the first credential valid at the signing time, step 1 before step 2), records 0010, 0020 and 0025, and the 01 and 02 code (`Credentials`).
2. `crates/lcp-service/src/licences.rs`:
   ```rust
   pub enum KindRequest { Purchase, Loan { max_end: Timestamp, renew_period: time::Duration } }
   pub struct IssueLicense { pub publication_id: String, pub kind: KindRequest, pub user_key: UserKey, pub text_hint: String,
                             pub hint_url: String, pub user: UserRequest, pub rights: Rights, pub reference: Option<String> }
   pub struct RenderedDocument { pub bytes: Arc<[u8]>, pub version: u64, pub credential: CredentialChoice,
                                 pub certificate_sha256: [u8; 32], pub retired: bool, pub cached: bool }   // retired: signed by a retired credential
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
   - `issue_license`: `now()`; `Service::publication(publication_id)` for the link (NotFound when absent); `PublicationLink { href: "{public_base_url}/publications/{id}", media_type, title, length: size, sha256 }` (plan E6); `LicenseKind::Purchase` or `Loan(LoanTerms { max_end, renew_period })`; `IssueRequest { publication_id, publication, kind, rights, user, text_hint, hint_url, reference }`; `Store::issue_license(request, &user_key, &profiles, &issue_settings, now)`; `Issued::New` → `created: true`, `Existing` → `false`; then render the record (step 3). Errors through `admin_from_store` (02).
   - `license(id)`: `LicenseId::parse` (a malformed id is `NotFound { License }`, no lookup); `Store::license_state`; `status_at` and `status_updated_at` with now. `license_by_reference`: `Store::license_by_reference`, then the same. `list_licenses`: `Store::list_licenses(&filter, &Page { after, limit }, now)`, each with `status_at`.
   - `license_document(id)` and `fresh_license(id)`: parse the id (reader: `ReaderError::not_found()` without a lookup), `Store::license_state` (absent: admin `NotFound`, reader `not_found()`), render. Reader mapping: `NoValidCredential` → `ReaderError::unavailable()` (record 0010 step 3); a database `Connection` or `Timeout` → `unavailable()`; anything else → `server()`.
3. Rendering (private, in `licences.rs`): the profile is `record.default_profile()` (absent → `Internal`); look up `(id, profile, version)` in the cache (hit → `cached: true`); else `render_license(&record, profile, &credentials.active)`; on `RenderError::NoValidCredential`, `render_license(&record, profile, &credentials.retired)` (`retired: true`) when there are retired credentials, so a retired one is never preferred over an active one and signs only what its validity covers (record 0025); `NoValidCredential` again → admin `Unavailable { what: "signing" }`, reader 503; the record is never changed to make it signable; on success, when `state.certificate_sha256 != Some(rendered.certificate_sha256)`, `Store::record_certificate(&id, rendered.certificate_sha256)`; insert under the rendered record's `version`; return. Two concurrent renders of one state may both sign; that costs a signature, not a wrong answer (rendering is deterministic, record 0010). The cache: `pub(crate) cache: Mutex<LruCache<(String, String, u64), RenderedDocument>>` in `Inner` (`RenderedDocument` is `Clone`; `bytes` is an `Arc`), sized by `rendered_cache_entries`; a poisoned mutex is recovered with `into_inner` (the cache holds no invariant a panic can break).
4. `tests/common/mod.rs`, appended: `PASSPHRASE`, `user_key()` (`UserKey::from_passphrase(PASSPHRASE)`), `loan_request(publication_id, reference: Option<&str>, user_id, now) -> IssueLicense` (start now − 1 day, end now + 14 days, max end now + 40 days, period 7 days, print 10, copy 5000, name and email encrypted, hint `https://provider.example/hint/{license_id}`), `purchase_request(..)`, `async fn issue_loan(&self, reference) -> IssuedLicense` (adds an EPUB first), `fn verify(&self, bytes) -> VerificationReport` (`verify_license` with `CertificateCheck::new(&[root], &[], &[])`, the user key, `Profiles` with `BasicProfile`, now), `fn license_schema()` and `schema_valid(bytes)` reading `crates/lcp-protocol/tests/fixtures/readium/schema/` by path (licensing E7).

## Tests

New:
- `crates/lcp-service/tests/licences.rs`, on both engines:
  - `issues_a_loan_that_verifies` (AC2): `created`, the document validates against `license.schema.json`, `verify` is valid with the key check, the `publication` link's href is `https://lcp.example.org/publications/{id}` and its `length` and `hash` equal the stored file's size and its SHA-256 computed with `sha2`, the `status` link is `https://lcp.example.org/lsd/{license_id}`.
  - `issues_a_purchase` (no `rights.end`, email in clear when asked).
  - `repeated_reference` (same publication and user → `created: false`, same id and bytes; other user → `Conflict { ReferenceConflict }`).
  - `withdrawn_or_unknown_publication` (`Conflict { PublicationWithdrawn }`, `NotFound { Publication }`).
  - `invalid_requests` (a tab in `user.name` → `Invalid { field }` naming the user field; a loan with `max_end` before `end` → `Invalid { field: "renewal.max_end" }`; a purchase with an end → `Invalid`).
  - `renders_from_cache_and_records_fingerprint`: a second `license_document` is `cached: true` with identical bytes; `Store::license_state` holds the provider's fingerprint.
  - `get_by_id_reference_and_list` (filters by user, publication and status; a malformed id → `NotFound`).
  - `fresh_license_not_found` (malformed and unknown ids → 404 `about:blank`).
- `crates/lcp-service/tests/rotation.rs`, on both engines (licences issued through `Store::issue_license` with a `now` in the past, then served by a service built with `ServiceParts` whose `Credentials` the test builds: active with `from_pem_or_der(.., now)`, retired loaded at a time inside their validity as 01 does):
  - `retired_credential_signs_what_it_covers` (record 0025): a purchase issued 20 days ago under certificate A (valid from 30 days ago to 10 days ago), served with B active (valid from yesterday) and A retired: `retired: true`, `IssuedAndUpdated`, the licence's `updated`, `version` and bytes unchanged across two renders (the second cached); `verify` at the licence's `issued` reports signature, path and both dates valid.
  - `active_is_preferred`: a licence both A (retired, still valid) and B (active) cover is signed by B (`retired: false`, B's fingerprint), and a new licence is always signed by the active one.
  - `fails_when_nothing_covers`: a licence issued before A's validity, with A retired and B active: admin `Unavailable { what: "signing" }`, reader 503 with the `server` type; the record is unchanged.

Run (affected only):
- `cargo fmt -p lcp-service`
- `cargo clippy -p lcp-service --all-targets -- -D warnings`
- `cargo test -p lcp-service`

## Docs

- `docs/crates/lcp-service.md` (`## Licences`), including the credential order of record 0025.

## Flags

Public crate API (`lcp_service::licences`). Credential behaviour of record 0025 (01). No migration. PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- `Store::issue_license` takes `Timestamp`; `issue` inside it takes `OffsetDateTime` (status-lifecycle 08). The service passes `Timestamp` only.
- `StoreError`, `IssueError` and `RenderError` are neither `Clone` nor `PartialEq`: tests match with `matches!`.

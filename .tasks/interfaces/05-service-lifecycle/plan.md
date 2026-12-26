# 05: Status Document, interactions, admin transitions and maintenance in the service

After: 04

## Goal

Add to `lcp-service` the LSD side (the Status Document, register, renew and return from the raw query string, each answer a Status Document or the LSD problem of record 0014), the admin transitions (renew, return, revoke, cancel, the status with its devices), the erasure of a user's data, and the maintenance use cases the CLI runs (purge, key-encryption-key rotation, key usage).

## Acceptance criteria

- AC1: "Every admin operation works over HTTP and from the CLI through the same service method, on both databases." Here: `license_status`, `admin_renew`, `admin_return`, `revoke`, `cancel`, `erase_user`, `purge`, `rotate_keys`, `key_usage`.
- AC2: "Over HTTP: issue, fetch status, register, renew, fetch the fresh licence, return; statuses, problem types and schemas are right and the licences verify." Here: the whole flow through the service, every answer's status code and problem type, the Status Document against the Readium schema.
- AC4, in part: a query over 8 KiB is 414 (`QueryRefusal::TooLong`), hostile query values are 400 of the interaction's type.

## Specification

- LSD §2 (LSD-2.1-7, LSD-2.5-8, LSD-2.7-2) and record 0014, Status Document content: rendered by `lcp_license::status_document::render_status` with the `StatusSettings` of 02; served with `STATUS_MEDIA_TYPE` (06).
- LSD §3.3 to §3.5 and record 0014, Transitions and Requests: the store transitions (status-lifecycle 09) apply the pure functions of `lcp_license::transition`; `lcp_license::interaction::parse_query` reads the query (OD-69, OD-70, OD-54): `id` and `name` required on register, optional on renew and return, at most 255 characters, no control character, no parameter twice, 414 over 8 KiB, `end` RFC 3339 with `Z` or an offset.
- Record 0014, OD-50 and AMB-LSD-10: an unknown licence on retrieval is 404 `about:blank`, on an interaction 404 with that interaction's type; the refusals of the transitions table with their codes (`Refusal::http_status`). LSD analysis, Hostile input: a malformed licence id gets the same answer without a lookup.
- LSD §3.3 (LSD-3.3-8) and record 0015: the device cap is a setting (`max_devices`, record 0024), a registration over it is 400 `registration`.
- Architecture proposal, Personal data, and record 0023: deletion of a User's data is a service operation that removes devices and events and replaces `user_id` and user fields of ended licences (`Store::erase_user`, status-lifecycle 10).
- Record 0015 and record 0023: `lcp purge` deletes device data of licences ended more than the retention ago; record 0012, Rotation: values sealed under a retired key ID are sealed again under the current one; a key ID is removed only when nothing refers to it.
- Architecture proposal, Admin API: revoke gives `revoked` from `active`, `cancelled` from `ready`; cancel only from `ready`; admin renew may exceed the maximum when the operator asks; the status lookup returns what the reader sees, plus the stored devices.

## Files

Owns:
- `crates/lcp-service/src/lifecycle.rs`: replace the `//!` stub
- `crates/lcp-service/tests/lifecycle.rs`, `tests/maintenance.rs`: create
- `docs/crates/lcp-service.md`: modify, the line under `## Lifecycle and maintenance`

Must not touch:
- Every other file of `lcp-service`, `tests/common/mod.rs` included (a missing helper goes into this section's test files), and `lcp-store`.

## Steps

1. Read `crates/lcp-store/src/{transition,privacy,admin}.rs`, `crates/lcp-license/src/{lifecycle,transition,interaction,status_document}.rs`, `docs/decisions/0021-lifecycle-details.md`, `0023-purge-and-erasure.md`, and the 02 and 04 code (`error.rs` mappers, `now()`, `LicenseView`).
2. `crates/lcp-service/src/lifecycle.rs`:
   ```rust
   pub struct StatusView { pub bytes: Vec<u8>, pub status: Status }         // the Status Document's compact JSON
   pub struct AdminStatus { pub status: StatusView, pub devices: Vec<Device> }
   pub struct RotationReport { pub publications: u64, pub materials: u64, pub usage: Vec<KeyUsage> }
   impl Service {
       pub async fn status_document(&self, id: &str) -> Result<StatusView, ReaderError>;
       pub async fn register(&self, id: &str, query: Option<&str>) -> Result<StatusView, ReaderError>;
       pub async fn renew(&self, id: &str, query: Option<&str>) -> Result<StatusView, ReaderError>;
       pub async fn return_license(&self, id: &str, query: Option<&str>) -> Result<StatusView, ReaderError>;
       pub async fn license_status(&self, id: &str) -> Result<AdminStatus, AdminError>;
       pub async fn admin_renew(&self, id: &str, end: Option<Timestamp>, beyond_maximum: bool) -> Result<LicenseView, AdminError>;
       pub async fn admin_return(&self, id: &str) -> Result<LicenseView, AdminError>;
       pub async fn revoke(&self, id: &str) -> Result<LicenseView, AdminError>;
       pub async fn cancel(&self, id: &str) -> Result<LicenseView, AdminError>;
       pub async fn erase_user(&self, user_id: &str) -> Result<ErasureReport, AdminError>;
       pub async fn purge(&self) -> Result<PurgeReport, AdminError>;
       pub async fn rotate_keys(&self) -> Result<RotationReport, AdminError>;
       pub async fn key_usage(&self) -> Result<Vec<KeyUsage>, AdminError>;
   }
   ```
   - Reader order, for each interaction: `LicenseId::parse` (malformed → `ReaderError::not_found_for(interaction)`, no lookup); `parse_query(interaction, query)` (refusal → `ReaderError::from_query`, nothing looked up or written); `now()`; the store call: `Store::register(&id, id_value, name_value, Policy { max_devices }, now)` (the values are `Some` on register, `parse_query` guarantees it; treat `None` as `from_query(QueryRefusal::Invalid(Register))`), `Store::renew(&id, &RenewRequest { end, client, beyond_maximum: false }, now)`, `Store::return_license(&id, client, now)`; errors through `reader_from_store(.., Some(interaction))` (02: `LicenseNotFound` → 404 of the interaction's type, `Refused` → `from_refusal`, connection and timeout → 503 `server`, anything else → 500 `server`); success → the Status Document of the returned `LicenseState`.
   - `status_document`: malformed or unknown → `ReaderError::not_found()`; `render_status(&state.record, &state.events, &status_settings, now)?.to_json_bytes()`; `StatusError` → `server()`. The status is `lifecycle::status_at`.
   - Admin transitions: `LicenseId::parse` (malformed → `NotFound { License }`); `Store::renew` with `RenewRequest { end, client: Client::default(), beyond_maximum }`, `Store::return_license(&id, Client::default(), now)`, `Store::revoke`, `Store::cancel`; errors through `admin_from_store` (02: `Refused(Conflict)` → `Conflict { StatusForbids }`, `Refused(Interaction(p))` → `Conflict { Status(p) }`, `RenewDate` → `Invalid { field: "end" }`); success → `LicenseView` built as 04 builds it (reuse 04's private constructor if it is `pub(crate)`; otherwise build it here from `status_at` and `status_updated_at`).
   - `license_status`: the Status Document as the reader gets it plus `state.devices`.
   - `erase_user`: `Store::erase_user(user_id, now)` (the store refuses an empty or over-long id: `Invalid { field: "user_id" }`); the rendered-licence cache needs no purge, since erasure raises the `version` of each licence it changes.
   - `purge`: `Store::purge_device_data(settings.device_retention, now)`.
   - `rotate_keys`: call `Store::reseal(500)` until `remaining == 0`, summing `publications` and `materials`; at most `u32::MAX` rounds is not needed: stop also when a round reseals nothing while `remaining > 0` and return `Internal { what: "rotation made no progress" }`; then `Store::key_usage()`.
3. `docs/crates/lcp-service.md`, `## Lifecycle and maintenance`: the reader answers and their codes (a table built from record 0014's), the order of checks, the admin mapping of refusals to `409` and `400`, purge and rotation (when to remove a retired key ID: its usage is zero).

## Tests

New (on both engines, with `tests/common/mod.rs` of 02 and 04; `status.schema.json` read by path like 04's `license_schema`):
- `crates/lcp-service/tests/lifecycle.rs`:
  - `loan_flow` (AC2): issue a loan → `status_document` is `ready`, validates against the status schema, links `license`, `register`, `renew`, `return`; `register` with `id=dev-1&name=Phone` → `active`, one `register` event; the same device again → `active`, no new event; `renew` without `end` → the licence's end moves by 7 days; `fresh_license` → a new version, `verify` valid, `updated` later than `issued`; `renew` with `end` before the current end → 403 `renew/date`; with an `end` beyond the maximum → capped at the maximum, after which `renew` is no longer offered; `return` → `returned`, only the `license` link left; a second `return` → 403 `return/already`.
  - `purchase_refuses_renew_and_return` → 400 `renew`, 400 `return`.
  - `registration_rules`: missing `name` → 400 `registration`; `id` given twice → 400; a `%0A` in `name` → 400; 256 characters → 400; broken `%G1` → 400; a 9000-byte query → 414 `about:blank`; the device cap (`max_devices = 2`, a third device → 400 `registration`, a known device still accepted); each refusal leaves the licence's `version` and events unchanged.
  - `unknown_and_malformed_ids`: unknown UUID → `status_document` 404 `about:blank`, `register` 404 `registration`, `renew` 404 `renew`, `return` 404 `return`; `..%2F..`, an upper-case UUID and a 300-character id → the same answers, and no row is read (checked by a store with a row count before and after: nothing changes).
  - `return_of_ready_loan_cancels` (LSD-3.4-10).
  - `admin_transitions`: `revoke` of an active loan → `revoked`; again → `revoked`, no new event; `cancel` of it → `Conflict { StatusForbids }`; `revoke` of a ready loan → `cancelled`; `admin_renew` with `beyond_maximum` and an `end` past the maximum → that end; with an `end` in the past → `Invalid { field: "end" }`; `admin_return` of a returned loan → `Conflict { Status(ReturnAlready) }`; `license_status` lists the registered devices.
- `crates/lcp-service/tests/maintenance.rs`:
  - `erase_user_clears_ended_licences`: a user with a returned loan and an active one: `erase_user` → the report counts them; the returned licence's Status Document lists no event and its rendered licence holds no `user.id`, name or email; the active one keeps its user fields and loses its devices and events (record 0023); an unknown user id → a report of zeros.
  - `purge_removes_old_device_data`: a loan registered and returned 40 days ago through the store with a past `now`, another returned yesterday; `purge` with the default 30 days → the first loses its devices and events, the second keeps them.
  - `rotate_keys_reseals_everything`: data sealed under `kek-1`; a service reopened with `kek-2` current and `kek-1` retired; `rotate_keys` → `usage` shows nothing under `kek-1`; the licences still render and the publications still decrypt; a service with only `kek-2` opens and renders them.

Run (affected only):
- `cargo fmt -p lcp-service`
- `cargo clippy -p lcp-service --all-targets -- -D warnings`
- `cargo test -p lcp-service`

## Docs

- `docs/crates/lcp-service.md`: `## Lifecycle and maintenance`.

## Flags

Public crate API (`lcp_service::lifecycle`). Protocol behaviour within records 0014, 0021 and 0023. PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- The query string is passed raw (after `?`, undecoded); never decode or log it here.
- A refused request writes nothing: the order of step 2 makes the store call last.

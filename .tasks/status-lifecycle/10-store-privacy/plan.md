# 10: lcp-store: purge, erasure and the whole lifecycle

After: 06, 09

## Goal

Fill `lcp_store::privacy`: purge the device data of licences that ended at least the retention period ago, and erase a user's data, each in one transaction, as record 0015 says and record 0023 (written here) details. Prove the whole lifecycle through the store on both engines, Status Documents and licences checked against the Readium schemas, and reconcile the crate's documentation and the README.

## Acceptance criteria

- AC7: "Purge removes device data only of licences ended at least the period ago, and erasure removes a user's data."
- AC2 (through the store): the Status Document of each status reached by the store validates against the Readium schema.
- AC9: `PurgeReport`, `ErasureReport`, and a sweep of the store's public types and errors: no licence id, user data or key in `Debug` or messages.
- Proposal, Behaviour: "Device data is purged after the retention period and a user's data can be erased (record 0015)."

## Specification

- Record 0015, Device data (OD-59, OD-60): device data, the `devices` rows and the events that carry a device's `id` and `name`, is deleted once the period (30 days, an operator setting) has passed since the licence ended: since it became `returned`, `revoked` or `cancelled`, or since its `rights_end` when it expired; Consequences: a purchase never ends, so its device data stays until deleted on request; "after the purge, a revoked licence's Status Document lists no events".
- Architecture proposal, Personal data: "Deletion of a User's data is a service operation that removes devices and events and replaces `user_id` and user fields of ended licences."
- LSD analysis, Personal data: device `id` and `name` identify a device and are published in `events`.
- LSD 1.0 §2.4 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lsd/latest.md`, line 163): `updated.status` is when the Status Document was last updated (LSD-2.4-2); §3.2 (line 240): a client fetches the licence again when `updated.license` is later.
- Record 0014 and 0021 for the lifecycle the end-to-end test walks through; record 0022 for the re-sealed material.

## Files

Owns:
- `crates/lcp-store/src/privacy.rs`: replace the one-line stub of 03
- `crates/lcp-store/tests/privacy.rs`, `tests/lifecycle.rs`: create
- `docs/crates/lcp-store.md`: modify, the line under `## Purge and erasure`, then reconcile the whole page with the code
- `docs/decisions/0023-purge-and-erasure.md`: create
- `README.md`: modify, State and the crate list (add `lcp-store`)

Must not touch:
- Every other file of `crates/lcp-store/src` and `tests/common/**`: sections 03, 07, 08, 09; `src/admin.rs`: section 11, after this one. A defect found there is reported, not fixed here.
- `crates/lcp-license/**`: earlier sections.

## Steps

1. Read on the tip: `crates/lcp-store/src/{license,transition,engine,error}.rs` (`checkpoint`, `check_text`), `tests/common/{mod,licensing}.rs`, `crates/lcp-license/src/{lifecycle,status_document,render}.rs`, record 0015 (Device data), the architecture proposal's Personal data, records 0021 and 0022.
2. `docs/decisions/0023-purge-and-erasure.md`, in the form of record 0014 (Context naming the unsupervised run in which the product owner role was delegated and what record 0015 leaves open). Decision:
   - **Purge.** Deletes every `devices` row and every `events` row of each licence that ended at least the period ago (`end + period <= now`: record 0015 says once the period "ha[s] passed"): the end is `lifecycle::ended_at` (record 0021): the time it became `returned`, `revoked` or `cancelled`, or its `rights_end` when it is stored `ready` or `active` and that end has passed. All events go, not only those with a device: record 0015's consequence that a revoked licence lists no events after the purge requires it, and an event without a device names no one but still dates the reader's use. Licences, their material and the licence documents stay. On each licence whose events or devices it removed, `updated.status` (the stored `status_updated`) becomes the later of now and its stored value and `version` rises, since its Status Document changed (LSD-2.4-2); an expired licence still reports its `rights_end` as `updated.status` (record 0014, OD-52). The period is an argument; its default of 30 days is the service's setting.
   - **Erasure of a user.** For every licence whose `user.id` is the given id, in one transaction: delete its devices and events; and when the licence has ended at the time of the call (derived status not `ready` or `active`), clear `user.id`, `user.email` and `user.name`, clear values and encrypted ones, re-seal its material without the encrypted fields, set `updated` to the later of now and `updated` else `issued`, so the licence document's change is visible (LSD §3.2), and raise `version`. Every licence it changes, cleared or only stripped of devices and events, gets `updated.status` = the later of now and its stored value (LSD-2.4-2). A licence rendered afterwards carries no user. A licence that has not ended keeps its user fields, which its fresh licences still need (record 0012). The result counts licences, cleared licences, devices and events; it holds no id.
   - **Storage.** Erasure and purge delete rows. On SQLite, `secure_delete` is on, so freed pages are overwritten, and each operation ends with `PRAGMA wal_checkpoint(TRUNCATE)`, so the deleted data leaves the WAL file too (probed: an erased device id no longer appears in the database files). PostgreSQL keeps dead rows until vacuum, which the operator schedules.
   - **Lock order.** A transaction that locks several licence rows (purge, erasure, re-sealing in section 11) locks them in ascending id order, with `SELECT … ORDER BY id FOR UPDATE` on PostgreSQL, before it deletes or writes; a transition locks one licence row; Issue and Withdraw lock one publication row and no licence row is locked before it. So no two transactions wait on each other in a cycle. On SQLite `BEGIN IMMEDIATE` serialises every write.
   - Consequences: an operator who must erase a user with a running loan revokes or returns it first; the Status Document of a purged licence has no `events`; a purchase's device data stays until erased.
3. `src/privacy.rs`, `//!` doc citing records 0015 and 0023:
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub struct PurgeReport { pub licences: u64, pub devices: u64, pub events: u64 }` (licences matched, rows deleted).
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub struct ErasureReport { pub licences: u64, pub cleared: u64, pub devices: u64, pub events: u64 }`.
   - `impl Store`:
     - `pub async fn purge_device_data(&self, retention: time::Duration, now: Timestamp) -> Result<PurgeReport, StoreError>`: a negative `retention` or one with a fraction of a second → `ValueOutOfRange { field: "retention" }`; `cutoff = now − retention` in whole seconds (an overflow → `ValueOutOfRange`); in one write transaction, with `$1` the cutoff and the condition `(status IN ('returned', 'revoked', 'cancelled') AND ended_at <= $1) OR (status IN ('ready', 'active') AND rights_end IS NOT NULL AND rights_end <= $1)` (the SQL form of `lifecycle::ended_at`): `SELECT id FROM licenses WHERE … ORDER BY id` (with `FOR UPDATE` on PostgreSQL, record 0023, Lock order); for each id, `DELETE FROM devices WHERE license_id = $1` and `DELETE FROM events WHERE license_id = $1`, counting `rows_affected`; when either removed a row, `UPDATE licenses SET status_updated = CASE WHEN status_updated > $1 THEN status_updated ELSE $1 END, version = version + 1 WHERE id = $2` with now. Commit, then `pool.checkpoint()`. `PurgeReport::licences` counts the licences that lost a row.
     - `pub async fn erase_user(&self, user_id: &str, now: Timestamp) -> Result<ErasureReport, StoreError>`: `check_text(user_id, "user_id", SHORT_TEXT)` first (record 0022, Admin strings); one write transaction; `SELECT id FROM licenses WHERE user_id = $1 ORDER BY id` (with `FOR UPDATE` on PostgreSQL); for each: delete its devices and events (counting); `license::load_license(.., lock: false)` (already locked); when `lifecycle::status_at(&record, now)` is neither `Ready` nor `Active`: `record.user = UserRecord::default()`, every material's `email` and `name` set to `None`, `updated = Some(max(now, license_updated(&record)))`, then `license::replace_materials`; on every licence that lost a device or event or was cleared, `status_updated = max(now, status_updated)` and `version + 1`, written with `license::update_license`. Commit, then `pool.checkpoint()`.
4. `docs/crates/lcp-store.md`: `## Purge and erasure`: both operations, their conditions, what stays, records 0015 and 0023. Then read the whole page against the code of 03 to 10 and correct anything that differs. `README.md`: add `lcp-store` to the State paragraph and to the crate documentation list, as the licensing task did for `lcp-license`.

## Tests

New, every test on both engines (`on_both_engines!`), with helpers of `tests/common/licensing.rs`; a `StatusSettings { base_url: "https://lcp.example.org".into() }` built in each file. Every licence is issued and moved through the store's own operations at chosen times (`issue_license` takes its `now`, transitions take theirs), so ends lie where the test wants them:
- `tests/privacy.rs`:
  - `purge_boundaries` (AC7): `now` fixed, a period of 30 days, `D` = one day. Nine licences, each made through the store at the times given (`loan_request` at its issue time ends 14 D after it):
    | Licence | Made by | Devices, events before |
    |---|---|---|
    | R31 | issued at −40 D, registered at −39 D, returned at −31 D | 1, 2 |
    | R30 | the same, returned at exactly −30 D | 1, 2 |
    | R29 | the same, returned at −29 D | 1, 2 |
    | V31 | issued at −40 D, registered at −39 D, revoked at −31 D | 1, 2 |
    | C31 | issued at −40 D, cancelled at −31 D (from `ready`, so no device) | 0, 1 |
    | E31 | issued at −45 D (ends at −31 D), registered at −44 D | 1, 1 |
    | E29 | issued at −43 D (ends at −29 D), registered at −42 D | 1, 1 |
    | A | issued at −1 D, registered | 1, 1 |
    | P | a purchase issued at −100 D, registered | 1, 1 |
    After `purge_device_data(30 D, now)`: R31, R30, V31, C31 and E31 have no device and no event; R29, E29, A and P keep theirs; the report is exactly `{ licences: 5, devices: 4, events: 8 }`; each of the five has `status_updated = now` and `version` one higher, the four others are unchanged; every record's other fields and its material read as before; E31's Status Document still shows `updated.status` = its `rights_end`.
  - `purge_agrees_with_ended_at`: for each of the nine licences, `lifecycle::ended_at(&record, now).is_some_and(|end| end + 30 D <= now)` (read before the purge) is true exactly for those the purge emptied.
  - `purged_status_has_no_events`: the revoked licence's `render_status` after the purge has no `events` member and validates against `status_schema()`.
  - `purge_refuses_bad_periods`: a negative period, and one of 1.5 seconds → `ValueOutOfRange`.
  - `purged_data_leaves_the_files` (SQLite only, a plain `#[tokio::test]`): R31's device id is `device-erase-me-31`; before the purge `database_contents()` holds it, after it does not (raw bytes; `secure_delete` and the checkpoint).
  - `erase_user` (AC7): user `user-A` with an active loan (two devices) and a returned loan (one device), user `user-B` with an active loan (one device). `erase_user("user-A", now)` → both of A's licences have no device and no event; the returned one reads with `user == UserRecord::default()`, materials without `email` and `name`, `updated` and `status_updated` = now and `version` raised; A's active loan has `status_updated` = now and keeps `updated`; it still renders with `render_license` (schema-valid, no `user.email`, `user.name` or `user-A` in the bytes); A's active loan keeps its user and material; B's licence is untouched; the report is exactly `{ licences: 2, cleared: 1, devices: 3, events: 4 }` (two `register` events on the active loan; `register` and `return` on the returned one); through `raw()`, the returned licence's row has `user_id`, `user_email_state`, `user_name_state` `NULL`, and its `license_material` row was sealed again (another `nonce`).
  - `erase_unknown_user`: `erase_user("nobody", now)` → an empty report, nothing changed; `erase_user("", now)` → `InvalidText`, `erase_user` of 256 characters → `TooLong`.
  - `erased_device_leaves_the_files` (SQLite only): a device id `device-erase-me-A` of user A is in `database_contents()` before `erase_user` and absent after.
- `tests/lifecycle.rs`:
  - `whole_lifecycle` (AC2 through the store, AC5 after transitions): add a publication, issue a loan; at each step take `license_state`, render the Status Document (valid against `status_schema()`, `status` and links as record 0014 says: `ready` with all four links; after a registration `active` with one event; after a renewal `active`, `updated.license` moved; after a return `returned` with `license` only) and the licence with `render_license` (valid against `license_schema()`; the licence after the renewal differs from the first only in `updated`, `rights` and `signature`, compared as `serde_json` trees). After the return, close and reopen the store: the state is equal and both documents render byte for byte the same.
  - `purchase_lifecycle`: a purchase: `ready` with `license` and `register`; registered; revoked → `revoked`, its licence carries `rights.end`.
  - `debug_sweep` (AC9): `Debug` of the `Store`, of each `LicenseState` taken above, of a `PurgeReport` and an `ErasureReport`, and the `Display` and `Debug` of every `StoreError` the tests of this file and of `tests/privacy.rs` produce hold no licence id, user id, email, name, device value, reference or key hex.

Run (affected only):
- `docker ps` first
- `cargo test -p lcp-store`

## Docs

- `docs/crates/lcp-store.md`: `## Purge and erasure`; the page reconciled.
- `docs/decisions/0023-purge-and-erasure.md`: created.
- `README.md`: `lcp-store`.

## Flags

Public crate API change (`lcp_store::privacy`). Privacy behaviour: the details record 0015 leaves open are written into record 0023 here, under the delegated product-owner role. Runs Docker.

## Manual checks

None.

## Notes

- Purge and erasure delete; they touch `licenses` and `license_material` only as step 3 says.
- On SQLite the checkpoint after commit needs no other connection to hold a read transaction; in the tests none does. On PostgreSQL deleted rows stay on disk until vacuum (record 0023), so the file tests are SQLite only.

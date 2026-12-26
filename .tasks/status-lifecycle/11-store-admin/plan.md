# 11: lcp-store: lists, key rotation, key usage and readiness

After: 10

## Goal

Fill `lcp_store::admin` with the rest of what Phase 5 needs from storage, so that it builds only on `lcp-store`'s API: paged lists of licences (by user, publication and status, the derived `expired` included) and of publications, the re-sealing of values under a retired key-encryption key, the count of values each key ID seals, and a readiness ping.

## Acceptance criteria

- Plan, Approach: Phase 5 (service, HTTP API, CLI) builds only on the store's API: the admin list routes (architecture proposal, Resources and operations: `GET /admin/v1/licenses?user=&publication=&status=`, `GET /admin/v1/publications`), the rotation command and the removal rule of record 0012, and `GET /ready`.
- AC6 (rotation): a re-sealed value opens under the current key and its row's associated data, and no longer needs the retired key.
- AC9: the filter, page and report types show no user id or key in `Debug`; errors hold no input.

## Specification

- Record 0012, Keys at rest: "values sealed under a retired key ID are opened with it and sealed again under the current one by an operator command; a key ID is removed from the settings only when nothing refers to it."
- Record 0014, Statuses and time: `expired` is derived (a stored `ready` or `active` licence whose end has passed); record 0021, Time: from its end on.
- Record 0022: associated data and plaintexts; Admin strings; Reads. Record 0023, Lock order: several licence rows are locked in ascending id order.
- Architecture proposal, Resources and operations (list routes) and Health, readiness ("readiness checks the database").

## Files

Owns:
- `crates/lcp-store/src/admin.rs`: replace the one-line stub of 03
- `crates/lcp-store/tests/admin.rs`: create
- `docs/crates/lcp-store.md`: modify, the line under `## Lists, keys and readiness` only

Must not touch:
- Every other file of `crates/lcp-store`: sections 03, 07 to 10. A missing `pub(crate)` item (the row decoders of 07 and 08, `load_license`, `open_content_key`) stops the section.
- The migrations: the indexes these queries use were created by 03.

## Steps

1. Read on the tip: `crates/lcp-store/src/{publication,license,engine,keys,error,store}.rs`, `migrations/*/0001_schema.sql` (the indexes), `tests/common/{mod,licensing}.rs`, records 0012, 0022, 0023.
2. `src/admin.rs`, `//!` doc citing records 0012, 0014, 0022, 0023:
   - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct Page { pub after: Option<String>, pub limit: u32 }`: keyset paging by id, ascending; `limit` 1 to 500, else `ValueOutOfRange { field: "limit" }`; `after` through `check_text` (`SHORT_TEXT`). `pub const MAX_PAGE: u32 = 500;`
   - `#[derive(Clone, Default, PartialEq, Eq)] pub struct LicenseFilter { pub user_id: Option<String>, pub publication_id: Option<String>, pub status: Option<Status> }`; `Debug` shows which filters are set and the status. Each string through `check_text` (`SHORT_TEXT`).
   - `pub async fn list_licenses(&self, filter: &LicenseFilter, page: &Page, now: Timestamp) -> Result<Vec<LicenseRecord>, StoreError>`: in one `begin_read` transaction, one constant statement per engine (`by_engine`; PostgreSQL casts the optional parameters, `$1::text IS NULL`), selecting ids `WHERE ($1 IS NULL OR user_id = $1) AND ($2 IS NULL OR publication_id = $2) AND ($3 IS NULL OR id > $3) AND <status> ORDER BY id LIMIT $4`, where `<status>` with `$5` the status name or `NULL` and `$6` now: `$5 IS NULL OR ($5 = 'expired' AND status IN ('ready', 'active') AND rights_end IS NOT NULL AND rights_end <= $6) OR ($5 IN ('ready', 'active') AND status = $5 AND (rights_end IS NULL OR rights_end > $6)) OR ($5 IN ('returned', 'cancelled', 'revoked') AND status = $5)`, the SQL form of `lifecycle::status_at`; then `license::load_license` for each id in the same transaction.
   - `pub async fn list_publications(&self, page: &Page) -> Result<Vec<PublicationRecord>, StoreError>`: `WHERE ($1 IS NULL OR id > $1) ORDER BY id LIMIT $2`.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub struct ResealReport { pub publications: u64, pub materials: u64, pub remaining: u64 }`.
   - `pub async fn reseal(&self, batch: u32) -> Result<ResealReport, StoreError>`: `batch` 1 to 500 else `ValueOutOfRange`; one write transaction: up to `batch` publications whose `content_key_kek_id` is not the current key ID, `ORDER BY id` (`FOR UPDATE` on PostgreSQL), each opened with `publication::open_content_key` and sealed again under the current key with the same associated data, `UPDATE` of the three columns; then the ids of up to `batch` licences with a material row not under the current key, `ORDER BY id`, locked in that order (`FOR UPDATE`, record 0023), each material opened and sealed again (associated data of record 0022), `UPDATE` of `kek_id`, `nonce`, `sealed`; neither `version` nor any licence field changes (the licence renders the same bytes). `remaining` is the count of values still under another key after the commit. Rustdoc: the operator command calls it until `remaining` is 0; a key ID may then be removed from the settings (record 0012).
   - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct KeyUsage { pub key_id: String, pub publications: u64, pub materials: u64 }` and `pub async fn key_usage(&self) -> Result<Vec<KeyUsage>, StoreError>`: `GROUP BY` over both tables (read transaction), ordered by key ID; key IDs are not secret (`lcp_crypto::seal::KeyId`).
   - `pub async fn ping(&self) -> Result<(), StoreError>`: `SELECT 1` on the pool; for the readiness route.
3. `docs/crates/lcp-store.md`, `## Lists, keys and readiness`: each operation, the paging, the status filter and derived expiry, the rotation loop and the removal rule, `ping`.

## Tests

New, `crates/lcp-store/tests/admin.rs`, each on both engines (`on_both_engines!`):
- `lists_licences`: five licences for two users and two publications, one returned, one revoked, one stored `active` whose end has passed: each filter alone and combined gives exactly the expected ids in ascending order; `status: Some(Expired)` gives the passed loan only, `Some(Active)` excludes it; paging with `limit: 2` walks all five in three pages with `after` the last id; `limit: 0` and `501` → `ValueOutOfRange`; a `user_id` with `\n` → `InvalidText`.
- `lists_publications`: three publications paged by two, in id order.
- `reseal` (AC6): a store with key `k1` adds two publications and issues three licences; reopened with `SealingKeys::new(k2, vec![k1])`, `key_usage` reports `k1` with 2 and 3 (one material per licence); `reseal(2)` re-seals two publications and two licences' material, `remaining: 1`; `reseal(2)` again → `remaining: 0`; `key_usage` reports `k2` only; reopened with `SealingKeys::new(k2, vec![])`, every publication's Content Key and every licence read and render as before, byte for byte (`render_license`); each record's `version` is unchanged.
- `reseal_against_transitions`: `reseal(500)` and five registrations on the licences at once: all succeed, no `ConcurrentUpdate`, every licence reads afterwards.
- `ping`: succeeds on an open store; after `close`, fails with `Database { kind: Connection, .. }`.
- `debug_redacts` (AC9): `Debug` of a `LicenseFilter` with `user_id: Some("user-1")` and of each report holds no `user-1`.

Run (affected only):
- `docker ps` first
- `cargo test -p lcp-store`

## Docs

- `docs/crates/lcp-store.md`: `## Lists, keys and readiness`.

## Flags

Public crate API change (`lcp_store::admin`). Cryptographic behaviour (re-sealing) settled by records 0012 and 0022; nothing new. Runs Docker.

## Manual checks

None.

## Notes

- Never build SQL from the filter: every combination is one constant statement with `NULL`-able parameters.
- `reseal` changes no licence field, so it needs no `version` raise; it still locks the licence rows, so a transition and a re-seal of one licence never interleave.

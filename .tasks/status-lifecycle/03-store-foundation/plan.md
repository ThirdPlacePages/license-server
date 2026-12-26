# 03: lcp-store: crate, schema, migrations and test helpers

After: 01, 02

## Goal

Create `lcp-store`: connection options for PostgreSQL and SQLite, the `Store` type over both engines with its write transactions (READ COMMITTED with `FOR UPDATE` on PostgreSQL, `BEGIN IMMEDIATE` on SQLite in WAL with a busy timeout) and read transactions (REPEATABLE READ READ ONLY on PostgreSQL, a deferred `BEGIN` on SQLite), the whole schema as one migration per engine, `migrate`, the refusal of a database not at the current schema, the key ring for sealing, the checks of the admin strings the store takes, the full error type, and the test helpers every later store section uses: SQLite files, PostgreSQL from `lcp_test_support::postgres` (section 02), and a macro that runs one test on both engines. 01 comes first because `StoreError` wraps `lcp_license::lifecycle::Refusal`; 02 because the tests use its container and both change `Cargo.toml`.

## Acceptance criteria

- AC8: "Migrations run on an empty database of each engine, and a database not at the current schema is refused with a typed error."
- AC9: "No licence id, user data or key appears in `Debug` output or errors." Here: `StoreOptions` (its URL may hold a password), `SealingKeys`, `Store`, every `StoreError`, and the mapping from `sqlx::Error`, which drops the database's message and detail.
- Proposal, Constraints: "Tests run against a real PostgreSQL (Testcontainers) and SQLite files, never a mock." "Queries are parameterised; input never reaches SQL text."
- Proposal D3: SQLite and PostgreSQL run the same tests.
- Plan E15 and E16: admin strings refused with typed errors; no statement logging.

## Specification

- Record 0014, Concurrency: one transaction per transition that locks the licence row; PostgreSQL `SELECT … FOR UPDATE`; SQLite `BEGIN IMMEDIATE` through `begin_with`, WAL, busy timeout default 5 seconds, a setting.
- Record 0012, Keys at rest: several key-encryption keys, each with a key ID, one current for new writes; values sealed under a retired ID open with it.
- Architecture proposal, Storage, Tables and Transaction boundaries (`docs/architecture/architecture-proposal.md`): the five tables and their columns, adapted by plan E6.
- No LSD or LCP behaviour.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add to `[workspace.dependencies]` the `sqlx` row of the plan's Dependencies table (the `tokio` and testcontainers rows are 02's), `lcp-license = { path = "crates/lcp-license" }`, and `lcp-protocol = { path = "crates/lcp-protocol" }` if it is still missing
- `Cargo.lock`: modify
- `crates/lcp-store/Cargo.toml`, `build.rs`: create
- `crates/lcp-store/migrations/postgres/0001_schema.sql`, `migrations/sqlite/0001_schema.sql`: create
- `crates/lcp-store/src/lib.rs`, `src/store.rs`, `src/engine.rs`, `src/options.rs`, `src/schema.rs`, `src/keys.rs`, `src/error.rs`: create
- `crates/lcp-store/src/publication.rs`, `src/license.rs`, `src/transition.rs`, `src/privacy.rs`, `src/admin.rs`: create, each holding a `//!` line only
- `crates/lcp-store/tests/common/mod.rs`, `tests/common/licensing.rs` (a `//!` line only), `tests/schema.rs`, `tests/dependencies.rs`: create
- `docs/crates/lcp-store.md`: create
- `docs/testing.md`: modify, `## Storage and containers`

Must not touch:
- `crates/lcp-license/**`, `docs/crates/lcp-license.md`: sections 01, 04, 05, 06.
- Any migration after this section: plan E7.
- `crates/lcp-test-support/**`, `docs/crates/lcp-test-support.md`: section 02.

## Steps

1. Read on the tip: `Cargo.toml`, `crates/lcp-crypto/Cargo.toml` (manifest pattern), `crates/lcp-crypto/src/{seal,secret,error}.rs`, `crates/lcp-license/src/record.rs`, `crates/lcp-test-support/src/postgres.rs`, `crates/lcp-protocol/tests/dependencies.rs`, `docs/conventions.md`, `docs/testing.md`, the plan's Engineering decisions E5 to E18.
2. Workspace `Cargo.toml`, in alphabetical order:
   `sqlx = { version = "0.9.1", default-features = false, features = ["runtime-tokio", "postgres", "sqlite-bundled", "migrate", "macros"] }` and the path rows. Check that `Cargo.lock` resolves `libsqlite3-sys` 0.39 or later (RUSTSEC-2026-0459) and that `cargo tree -p lcp-store -e normal` holds no `rustls`.
3. `crates/lcp-store/Cargo.toml`: `description = "PostgreSQL and SQLite storage of LCP publications, licences, devices and events: one transaction per transition, sealed keys at rest."`, workspace package keys, `[lints] workspace = true`. `[dependencies]`: `hex`, `lcp-crypto`, `lcp-license`, `lcp-protocol`, `sqlx`, `thiserror`, `time`, `zeroize`, all `.workspace = true`. `[dev-dependencies]` (for 03 to 11; declare them all now): `base64`, `jsonschema`, `lcp-test-support = { workspace = true, features = ["postgres"] }`, `proptest`, `serde_json`, `tokio = { workspace = true, features = ["macros", "rt-multi-thread", "sync", "time"] }`. `build.rs`: `println!("cargo::rerun-if-changed=migrations");` with a `//!` line (so `sqlx::migrate!` sees edits).
4. Migrations. Every table of the PostgreSQL file, column for column, in SQLite with `INTEGER` for `BIGINT`, `BLOB` for `BYTEA`, `length(x)` for `octet_length(x)`, `INTEGER PRIMARY KEY AUTOINCREMENT` for the identity column, `NOT NULL` on every primary-key column, and `STRICT` on every table (plan E6). PostgreSQL:
   ```sql
   CREATE TABLE publications (
       id TEXT PRIMARY KEY,
       reference TEXT UNIQUE,
       kind TEXT NOT NULL CHECK (kind IN ('epub', 'pdf')),
       title TEXT,
       media_type TEXT NOT NULL,
       file_key TEXT NOT NULL,
       size BIGINT NOT NULL CHECK (size >= 0),
       sha256 BYTEA NOT NULL CHECK (octet_length(sha256) = 32),
       content_key_kek_id TEXT NOT NULL,
       content_key_nonce BYTEA NOT NULL CHECK (octet_length(content_key_nonce) = 12),
       content_key_sealed BYTEA NOT NULL,
       created_at BIGINT NOT NULL,
       withdrawn_at BIGINT
   );
   CREATE TABLE licenses (
       id TEXT PRIMARY KEY,
       publication_id TEXT NOT NULL REFERENCES publications (id),
       reference TEXT UNIQUE,
       provider TEXT NOT NULL,
       kind TEXT NOT NULL CHECK (kind IN ('purchase', 'loan')),
       max_end BIGINT,
       renew_period BIGINT CHECK (renew_period > 0),
       issued BIGINT NOT NULL,
       updated BIGINT,
       rights_print BIGINT CHECK (rights_print >= 0),
       rights_copy BIGINT CHECK (rights_copy >= 0),
       rights_start BIGINT,
       rights_end BIGINT,
       publication_href TEXT NOT NULL,
       publication_type TEXT NOT NULL,
       publication_title TEXT,
       publication_length BIGINT NOT NULL CHECK (publication_length >= 0),
       publication_sha256 BYTEA NOT NULL CHECK (octet_length(publication_sha256) = 32),
       hint_url TEXT NOT NULL,
       status_url TEXT,
       text_hint TEXT NOT NULL,
       user_id TEXT,
       user_email_state TEXT CHECK (user_email_state IN ('clear', 'encrypted')),
       user_email TEXT,
       user_name_state TEXT CHECK (user_name_state IN ('clear', 'encrypted')),
       user_name TEXT,
       status TEXT NOT NULL CHECK (status IN ('ready', 'active', 'returned', 'cancelled', 'revoked')),
       status_updated BIGINT NOT NULL,
       ended_at BIGINT,
       version BIGINT NOT NULL CHECK (version >= 1),
       certificate_sha256 BYTEA CHECK (octet_length(certificate_sha256) = 32),
       CHECK ((kind = 'loan') = (max_end IS NOT NULL AND renew_period IS NOT NULL)),
       CHECK ((user_email IS NOT NULL) = (user_email_state IS NOT DISTINCT FROM 'clear')),
       CHECK ((user_name IS NOT NULL) = (user_name_state IS NOT DISTINCT FROM 'clear'))
   );
   CREATE INDEX licenses_publication_id ON licenses (publication_id, id);
   CREATE INDEX licenses_user_id ON licenses (user_id, id);
   CREATE INDEX licenses_status ON licenses (status, id);
   CREATE INDEX licenses_ended ON licenses (status, ended_at);
   CREATE INDEX licenses_rights_end ON licenses (status, rights_end);
   CREATE INDEX publications_kek_id ON publications (content_key_kek_id);
   CREATE TABLE license_material (
       license_id TEXT NOT NULL REFERENCES licenses (id),
       profile TEXT NOT NULL,
       position BIGINT NOT NULL CHECK (position >= 0),
       content_key_algorithm TEXT NOT NULL,
       user_key_algorithm TEXT NOT NULL,
       kek_id TEXT NOT NULL,
       nonce BYTEA NOT NULL CHECK (octet_length(nonce) = 12),
       sealed BYTEA NOT NULL,
       PRIMARY KEY (license_id, profile),
       UNIQUE (license_id, position)
   );
   CREATE TABLE devices (
       license_id TEXT NOT NULL REFERENCES licenses (id),
       device_id TEXT NOT NULL,
       device_name TEXT NOT NULL,
       first_registered BIGINT NOT NULL,
       PRIMARY KEY (license_id, device_id)
   );
   CREATE TABLE events (
       id BIGINT GENERATED ALWAYS AS IDENTITY PRIMARY KEY,
       license_id TEXT NOT NULL REFERENCES licenses (id),
       event_type TEXT NOT NULL CHECK (event_type IN ('register', 'renew', 'return', 'revoke', 'cancel')),
       device_id TEXT,
       device_name TEXT,
       occurred_at BIGINT NOT NULL
   );
   CREATE INDEX events_license_id ON events (license_id, id);
   CREATE INDEX license_material_kek_id ON license_material (kek_id);
   ```
   The indexes serve the lists by user, publication and status and the paging by id (section 11), the purge by end (10), and the key usage counts and re-sealing by key ID (11); `licenses.reference` and `publications.reference` are indexed by their `UNIQUE`.
   The last two `CHECK`s must not pass on a `NULL` state, so the comparison is null-safe: `IS NOT DISTINCT FROM 'clear'` in PostgreSQL, `IS 'clear'` in SQLite (probed on both: a clear value without the `clear` state, and the `clear` state without a value, are refused).
5. `src/lib.rs`: `//!` doc (what the crate keeps; one type over PostgreSQL and SQLite; needs a Tokio runtime; no decision of its own, proposal D2; no logs; modules are the API; no key, licence id, user or device value in `Debug` or errors), `#![deny(clippy::print_stdout, clippy::print_stderr)]`, `#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]`, then `pub mod error; pub mod keys; pub mod license; pub mod options; pub mod privacy; pub mod publication; pub mod schema; pub mod store; pub mod transition; pub mod admin; mod engine;` (the modules in alphabetical order, `engine` last).
6. `src/options.rs`: `#[derive(Clone)] pub struct StoreOptions { pub url: String, pub max_connections: u32, pub sqlite_busy_timeout: std::time::Duration }`; `pub fn new(url: impl Into<String>) -> Self` (10 connections, 5 seconds); `pub fn engine(&self) -> Result<Engine, StoreError>`: `postgres://` or `postgresql://` → `Postgres`, `sqlite:` → `Sqlite`, else `UnsupportedUrl`. `Debug` shows the engine (or `unsupported`), `max_connections` and the timeout, never the URL. `pub(crate) fn sqlite_options(&self, create: bool) -> Result<SqliteConnectOptions, StoreError>`: `SqliteConnectOptions::from_str(&self.url)` (error → `InvalidOptions`), `.create_if_missing(create).journal_mode(SqliteJournalMode::Wal).busy_timeout(self.sqlite_busy_timeout).foreign_keys(true).pragma("secure_delete", "ON").disable_statement_logging()` (deleted device and user data is overwritten in the file, record 0023; plan E16); `pub(crate) fn postgres_options(&self) -> Result<PgConnectOptions, StoreError>`, also with `.disable_statement_logging()` (`sqlx::ConnectOptions`).
7. `src/engine.rs` (private, plan E5):
   - `pub(crate) enum Pool { Postgres(PgPool), Sqlite(SqlitePool) }` with `pub(crate) async fn connect(options: &StoreOptions, create: bool) -> Result<Self, StoreError>` (pool options `max_connections`), `pub(crate) fn engine(&self) -> Engine`, `pub(crate) async fn begin_write(&self) -> Result<Tx, StoreError>` (PostgreSQL `pool.begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")`, explicit so a server default does not change the locking reasoning; SQLite `pool.begin_with("BEGIN IMMEDIATE")`), `pub(crate) async fn begin_read(&self) -> Result<Tx, StoreError>` (PostgreSQL `pool.begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")`, one snapshot for every statement; SQLite `pool.begin()`, a deferred `BEGIN`, whose first read fixes the WAL snapshot), used by every read of more than one statement (plan E17), `pub(crate) async fn checkpoint(&self) -> Result<(), StoreError>` (SQLite `PRAGMA wal_checkpoint(TRUNCATE)` on a pooled connection, so deleted data leaves the WAL file; PostgreSQL nothing; for 10), `pub(crate) async fn close(&self)`.
   - `pub(crate) enum Tx { Postgres(Transaction<'static, Postgres>), Sqlite(Transaction<'static, Sqlite>) }` with `engine`, `commit` and `rollback`, both mapping errors through `StoreError::from`.
   - `macro_rules! on_tx` (`on_tx!(tx, |conn| body)`: a `match` whose two arms bind `let conn = &mut **t;` and evaluate the same body; the body reborrows `&mut *conn` for each query) and `macro_rules! on_pool` (`on_pool!(pool, |executor| body)` with `executor` a `&PgPool` or `&SqlitePool`), each followed by `pub(crate) use …;`.
   - `pub(crate) const fn by_engine(engine: Engine, postgres: &'static str, sqlite: &'static str) -> &'static str`, for the few statements whose text differs (`FOR UPDATE`).
   - `pub(crate) fn to_i64(value: u64, field: &'static str) -> Result<i64, StoreError>` (`ValueOutOfRange`), `pub(crate) fn to_u64(value: i64, column: &'static str) -> Result<u64, StoreError>` (`CorruptValue`), `pub(crate) fn time_to_i64(t: Timestamp) -> i64` (`as_datetime().unix_timestamp()`) and `pub(crate) fn time_from_i64(seconds: i64, column: &'static str) -> Result<Timestamp, StoreError>` (`OffsetDateTime::from_unix_timestamp`, then `Timestamp::from_datetime`; any failure `CorruptValue`).
   - `pub(crate) const SHORT_TEXT: usize = 255;` and `pub(crate) const LONG_TEXT: usize = 2048;` and `pub(crate) fn check_text(value: &str, field: &'static str, max_chars: usize) -> Result<(), StoreError>`: empty, or holding a `char::is_control` character, U+2028 or U+2029 → `InvalidText { field }`; more than `max_chars` characters → `TooLong { field }` (plan E15; the limits are written into record 0022 by 07). Every admin string the store takes goes through it before any SQL: 07, 08, 10 and 11 say which, with which limit.
   - SQL is `&'static str` constants only (`sqlx` 0.9 refuses other strings); every value is bound with `.bind(..)`.
8. `src/store.rs`: `#[derive(Debug, Clone, Copy, PartialEq, Eq)] #[non_exhaustive] pub enum Engine { Postgres, Sqlite }`. `#[derive(Clone)] pub struct Store { pub(crate) pool: Pool, pub(crate) keys: std::sync::Arc<SealingKeys> }`; `Debug` shows the engine and the key IDs. `pub async fn open(options: &StoreOptions, keys: SealingKeys) -> Result<Self, StoreError>`: connect without creating; `schema::check_current(&pool)` (`SchemaNotCurrent` when not, the pool closed first); `pub fn engine(&self) -> Engine`; `pub async fn close(&self)`. Rustdoc: one `Store` is shared by cloning; every method of later sections that changes data is one transaction.
9. `src/schema.rs`: `static POSTGRES: Migrator = sqlx::migrate!("migrations/postgres");` and `static SQLITE: Migrator = sqlx::migrate!("migrations/sqlite");`. `pub async fn migrate(options: &StoreOptions) -> Result<(), StoreError>`: connects, creating the SQLite file if missing, runs the engine's migrator, closes. `pub(crate) async fn check_current(pool: &Pool) -> Result<(), StoreError>`: whether `_sqlx_migrations` exists (PostgreSQL `SELECT to_regclass('_sqlx_migrations') IS NOT NULL`; SQLite `SELECT count(*) FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'`), then `SELECT version, checksum, success FROM _sqlx_migrations ORDER BY version`; current only when every row has `success` and the list of `(version, checksum)` equals the migrator's `iter()` list of `(m.version, m.checksum)`. Anything else, the table missing included, is `SchemaNotCurrent`. Rustdoc of `migrate`: the only call that changes the schema; `Store::open` never migrates and opens only a database at its current schema.
10. `src/keys.rs`: `pub struct SealingKeys { current: KeyEncryptionKey, retired: Vec<KeyEncryptionKey> }`; `pub fn new(current: KeyEncryptionKey, retired: Vec<KeyEncryptionKey>) -> Result<Self, StoreError>` (`DuplicateKeyId` when two share an ID); `pub fn current_id(&self) -> &KeyId`; `pub fn ids(&self) -> impl Iterator<Item = &KeyId>`; `pub(crate) fn seal(&self, plaintext: &[u8], associated_data: &[u8]) -> Result<SealedValue, StoreError>` (current key; `CryptoError` → `StoreError::Crypto`); `pub(crate) fn open(&self, sealed: &SealedValue, associated_data: &[u8]) -> Result<Zeroizing<Vec<u8>>, StoreError>`: the key with `sealed.key_id`, else `UnknownKeyId`; `CryptoError::Open` → `SealedValueDoesNotOpen`. `Debug`: the IDs only.
11. `src/error.rs`, the whole enum used by 03 to 11 (plan E11), `#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum StoreError`, each variant with rustdoc and a message naming the rule:
    `UnsupportedUrl`, `InvalidOptions`, `SchemaNotCurrent`, `Database { kind: DatabaseFailure, code: Option<String> }` ("the database failed: {kind}" and the code when there is one), `CorruptValue { column: &'static str }`, `ValueOutOfRange { field: &'static str }`, `InvalidText { field: &'static str }`, `TooLong { field: &'static str }`, `UnknownKeyId`, `DuplicateKeyId`, `SealedValueDoesNotOpen`, `Crypto(#[from] CryptoError)`, `PublicationNotFound`, `PublicationWithdrawn`, `PublicationReferenceTaken`, `LicenseNotFound`, `ReferenceConflict`, `Issue(#[from] IssueError)`, `Refused(#[from] Refusal)`, `ConcurrentUpdate`.
    `#[derive(Debug, Clone, Copy, PartialEq, Eq)] #[non_exhaustive] pub enum DatabaseFailure { Connection, Timeout, UniqueViolation, Constraint, Decode, Migration, Other }` with `Display`.
    `impl From<sqlx::Error> for StoreError`: `Database(e)` → `UniqueViolation` when `e.is_unique_violation()`, `Constraint` when `e.is_foreign_key_violation() || e.is_check_violation()` (or another constraint code: SQLSTATE class `23`, SQLite extended codes 275, 531, 787, 1043, 1299, 1555, 1811, 2067, 2579, 2835 belong to `SQLITE_CONSTRAINT`), else `Other`, with `code: e.code().map(|c| c.into_owned())`; `Io`, `Tls`, `Protocol`, `PoolClosed`, `WorkerCrashed` → `Connection`; `PoolTimedOut` → `Timeout`; `ColumnDecode`, `Decode`, `ColumnNotFound`, `ColumnIndexOutOfBounds`, `TypeNotFound`, `RowNotFound` → `Decode`; `Migrate` → `Migration`; anything else → `Other`. Never keep the source error (plan E10). Also `impl From<sqlx::migrate::MigrateError>` → `Migration`.
    `pub(crate) fn is_unique_violation(error: &sqlx::Error) -> bool` and `impl StoreError { pub fn is_unique_violation(&self) -> bool }`, for 07 and 08: only a unique violation answers "reference taken" or the reference race; any other constraint failure is a defect reported as `Database { kind: Constraint }`.
12. `tests/common/mod.rs` (`//!` line, `#![allow(dead_code)]` and the allowances of `docs/testing.md`; `pub mod licensing;`):
    - `pub struct TestDb { engine: Engine, url: String, kek: [u8; 32], _postgres: Option<TestPostgres>, _dir: Option<TempDir> }` where `TempDir` is a small struct of this file that removes its directory on drop; `pub async fn new(engine: Engine) -> TestDb`: SQLite → a fresh directory `std::env::temp_dir().join(format!("lcp-store-test-{pid}-{counter}-{nanos}"))`, URL `sqlite://{dir}/store.sqlite`; PostgreSQL → `lcp_test_support::postgres::start().await`; a random `kek` from `lcp_crypto::random::fill`; then `lcp_store::schema::migrate`. `pub async fn empty(engine: Engine) -> TestDb`: the same without migrating (SQLite: the file created by a raw `SqlitePool` connection with `create_if_missing(true)`). `pub fn options(&self) -> StoreOptions`; `pub fn keys(&self) -> SealingKeys` (key ID `test-1`, the same bytes every call, so a reopened store opens what it sealed); `pub async fn open(&self) -> Store`; `pub async fn raw(&self) -> RawDb`, an enum of a `PgPool` or `SqlitePool` for tests that read or tamper with rows directly.
    - `pub async fn database_contents(&self) -> Vec<u8>`, everything the database holds, for tests that search it for secrets (AC6): SQLite → the bytes of `store.sqlite` followed by those of `store.sqlite-wal` when it exists (a raw `BLOB` appears as its bytes); PostgreSQL → for each of the five tables, through `raw()`, every row of `SELECT row_to_json(t)::text FROM <table> t` (one constant per table), concatenated (a `BYTEA` appears as `\\x` and lower-case hex). `pub fn forms(secret: &[u8]) -> Vec<Vec<u8>>`: the raw bytes, lower- and upper-case hex, and standard Base64 with and without padding; `pub fn contains(haystack: &[u8], needle: &[u8]) -> bool`.
    - `pub fn now() -> OffsetDateTime` (truncated to the second) and `pub fn at(t: OffsetDateTime) -> Timestamp`.
    - `macro_rules! on_both_engines { ($($name:ident),+ $(,)?) => { mod sqlite { $( #[tokio::test(flavor = "multi_thread", worker_threads = 4)] async fn $name() { super::$name(lcp_store::store::Engine::Sqlite).await } )+ } mod postgres { /* the same with Engine::Postgres */ } } }` and `pub(crate) use on_both_engines;`. Test files write `async fn name(engine: Engine)` and invoke `common::on_both_engines!(name, …);`, so `cargo test -p lcp-store sqlite::` runs SQLite only.
    `tests/common/licensing.rs`: one `//!` line ("Licensing helpers: filled by the change that stores licences."); 08 fills it.
13. `docs/crates/lcp-store.md`: purpose and boundary (architecture proposal, Crates; proposal D2), engines and URLs, `StoreOptions`, the Tokio runtime, the schema table by table (columns and what each holds, what is sealed, what is in clear), migrations and the refusal of another schema, the transaction rules of record 0014 and plan E9 and E13, errors and what they never hold, then `## Publications`, `## Licences`, `## Transitions` and `## Purge and erasure`, `## Lists, keys and readiness`, each "Filled when built."; that no SQL statement is logged (plan E16). `docs/testing.md`, `## Storage and containers`: replace "None exists yet." with how store tests run on both engines (`on_both_engines!`, the `sqlite::` and `postgres::` filters), the per-test container of section 02 (plan E12), and what to do without Docker (`AGENTS.md`); and, since testcontainers' `watchdog` feature is off, the cleanup after an interrupted run: `docker ps -aq --filter name=tpp-lcp-test- | xargs docker rm -f` (run only when the list is not empty).

## Tests

New, `crates/lcp-store/tests/schema.rs`, every test on both engines through `on_both_engines!`:
- `migrates_an_empty_database` (AC8): `TestDb::new` migrates; `open` succeeds; each of the five tables has zero rows; running `migrate` a second time succeeds and `open` still does.
- `refuses_an_unmigrated_database` (AC8): `TestDb::empty`, `Store::open` → `SchemaNotCurrent`.
- `refuses_another_schema` (AC8): after migrating, through `raw()`: a row for version 2 inserted into `_sqlx_migrations` (with the columns `version, description, success, checksum, execution_time`) → `SchemaNotCurrent`; the checksum of version 1 changed → `SchemaNotCurrent`; `success` set false → `SchemaNotCurrent`.
- `constraints_hold`: through `raw()`, inserting a `licenses` row with `kind = 'loan'` and no `max_end`, an `events` row with `event_type = 'expire'`, and a `devices` row for an unknown licence each fail (foreign keys are on in SQLite).
- `unique_is_told_apart`: through `raw()`, a duplicate `publications.id` → `StoreError::from(err)` is `Database { kind: UniqueViolation, .. }` and `is_unique_violation()`; a `CHECK` failure (`size = -1`) and a foreign-key failure are `Database { kind: Constraint, .. }` and not unique violations.
- `read_transactions`: `begin_read` then two `SELECT count(*) FROM publications` with a row inserted between them by another connection give the same count on both engines (one snapshot), and a write inside the read transaction fails on PostgreSQL (`READ ONLY`).
- `check_text` (unit, `src/engine.rs`): 255 `é` accepted at `SHORT_TEXT`, 256 → `TooLong`; `""`, `"a\nb"`, `"\u{7f}"`, `"\u{2028}"` → `InvalidText`.
- `sqlite_settings` (SQLite only, a plain `#[tokio::test]`): on a connection from `raw()` of a store's file, `PRAGMA journal_mode` is `wal`; in `src/engine.rs` unit tests, a pool from `Pool::connect` gives `PRAGMA busy_timeout` 5000, `PRAGMA foreign_keys` 1 and `PRAGMA secure_delete` 1.
- `options_and_errors_redact` (AC9): `Debug` of `StoreOptions::new("postgres://user:secret@host/db")` holds neither `secret` nor `user`; `engine()` of `mysql://x` is `UnsupportedUrl`; a `StoreError` made `From` `sqlx::Error::Protocol("secret value".into())` holds no `secret` in `Display` or `Debug`; `Debug` of `SealingKeys` shows `test-1` and no key byte in hex; `SealingKeys::new` with two keys of one ID → `DuplicateKeyId`.
- `tests/dependencies.rs`: as `crates/lcp-protocol/tests/dependencies.rs`, allowed normal dependencies `["hex", "lcp-crypto", "lcp-license", "lcp-protocol", "sqlx", "thiserror", "time", "zeroize"]` (no HTTP framework).

Run (affected only):
- `docker ps` first (`AGENTS.md`)
- `cargo test -p lcp-store`

## Docs

- `docs/crates/lcp-store.md`: created as step 13.
- `docs/testing.md`: as step 13.

## Flags

New crate and public crate API (`lcp_store::{store, options, schema, keys, error}`). Database migration (the only one of the task). New dependency `sqlx`: give its row of the plan's Dependencies table in the commit message. Runs Docker.

## Manual checks

None.

## Notes

- `sqlx` 0.9 takes SQL as `&'static str` only (`SqlSafeStr`); never format SQL, never use `AssertSqlSafe`.
- A `#[derive(sqlx::FromRow)]` struct of plain types (`String`, `i64`, `Vec<u8>`, `Option<…>`) decodes from both a `PgRow` and a `SqliteRow`; PostgreSQL `INTEGER` would decode only as `i32`, hence `BIGINT` everywhere.
- `on_both_engines!` makes the modules `sqlite` and `postgres`, so a test file invokes it once, listing all its tests.
- Leave the five stub modules a `//!` line only; 07 to 11 own them. Do not add methods to `Store` beyond `open`, `engine` and `close`.
- Probed for this plan: `Pool::begin_with("BEGIN IMMEDIATE")` exists in `sqlx` 0.9.1; twenty concurrent `BEGIN IMMEDIATE` transactions on a WAL file with a 5 s busy timeout all committed; the container was removed on drop.

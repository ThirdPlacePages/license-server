# 07: Backup and restore on both databases

After: 02-pdf-isolation-apps

## Goal

Give SQLite an online backup command, `lcp db backup <FILE>`, through one store and one service method; document backup and restore for both engines (the database, then the publication directory, with the keys and configuration kept apart); and test that a backup taken exactly as documented restores to a server that serves the same licences and statuses, on SQLite and on PostgreSQL.

## Acceptance criteria

- AC5: "A restore from backup is tested on both databases."
- Proposal, Behaviour: "A backup taken as documented restores to a server that serves the same licences and statuses, on both databases."
- AC7, in part: `docs/operations/backup-restore.md` describes the procedure as built.
- Proposal D7.

## Specification

None (no wire behaviour). Record 0012 (keys at rest: Content Keys sealed under the KEK, so a database backup alone opens nothing), record 0022 (what the database holds), record 0015 (privacy: a backup holds personal data and device data), the architecture proposal's Transaction boundaries (a publication's file is written and synced before its row is inserted). SQLite's `VACUUM INTO` (sqlite.org/lang_vacuum.html, "VACUUM with an INTO clause"): the target must not exist or must be an empty file; the result is a consistent snapshot; read it there, not from memory. PostgreSQL 17's `pg_dump` and `pg_restore` (postgresql.org/docs/17/app-pgdump.html, app-pgrestore.html): `--format=custom`, `--no-owner`, `--exit-on-error`, `--dbname`.

## Files

Owns:
- `crates/lcp-store/src/backup.rs`: create (`impl Store { pub async fn backup_to(&self, path: &Path) -> Result<(), StoreError> }`)
- `crates/lcp-store/src/lib.rs`: modify, `pub mod backup;` only
- `crates/lcp-store/src/error.rs`: modify, `StoreError::BackupUnsupported` and `StoreError::BackupTarget { reason: &'static str }`
- `crates/lcp-store/tests/backup.rs`: create
- `crates/lcp-service/src/backup.rs`: create (`Service::backup_database`)
- `crates/lcp-service/src/lib.rs`: modify, `pub mod backup;` only
- `crates/lcp-service/src/error.rs`: modify, the mapping of the two new store errors only
- `crates/lcp-cli/src/cli.rs`: modify, `lcp db backup <FILE>`
- `crates/lcp-cli/src/admin.rs`: modify, its handler only
- `crates/lcp-cli/tests/arguments.rs`: modify, `db backup` in the command list
- `crates/lcp-cli/tests/backup_restore.rs`: create
- `crates/lcp-test-support/src/postgres.rs`: modify, `TestPostgres::exec`
- `docs/operations/backup-restore.md`: create
- `docs/crates/lcp-store.md`, `docs/crates/lcp-service.md`, `docs/crates/lcp-cli.md`, `docs/crates/lcp-test-support.md`: modify, one section or row each
- `docs/testing.md`: modify, the line under `## Backup and restore` only

Must not touch:
- Migrations: no schema change.
- `crates/lcp-service/src/{settings,config,service,publications}.rs`, `crates/lcp-cli/src/{lib,offline}.rs`: 02's.
- `crates/lcp-cli/tests/rotation.rs`: 08's.

## Steps

1. Read `crates/lcp-store/src/{lib,store,engine,error,options}.rs`, `tests/common/mod.rs`; `crates/lcp-service/src/{lib,service,error,lifecycle}.rs`; `crates/lcp-cli/src/{cli,admin}.rs`, `tests/common/mod.rs`, `tests/arguments.rs`, `tests/admin*.rs`; `crates/lcp-test-support/src/postgres.rs`; `testcontainers` 0.29's `ContainerAsync::exec` and `ExecCommand` (docs.rs, the version in `Cargo.lock`); records 0012, 0015, 0022; `docs/operations/configuration.md`.
2. `lcp-store`:
   - `StoreError::BackupUnsupported` ("PostgreSQL is backed up with pg_dump; see docs/operations/backup-restore.md") and `BackupTarget { reason }` ("the backup file exists and is not empty", "the backup file cannot be created"), fixed texts, no path. `StoreError` is `#[non_exhaustive]`: check every exhaustive match in the workspace (`cargo check --workspace --all-targets --all-features`).
   - `backup_to`: PostgreSQL → `BackupUnsupported`. SQLite: create the target with `OpenOptions::new().write(true).create_new(true)` and mode `0o600` on Unix (an existing file → `BackupTarget`), close it, then `VACUUM INTO ?1` with the path as a bound text parameter (`sqlx::query("VACUUM INTO ?").bind(path_str)`; a path that is not UTF-8 → `BackupTarget`) on a pooled connection outside any transaction; on failure remove the file it created. Probe first that a bound parameter is accepted by `VACUUM INTO` in the bundled SQLite (SQLite's page says the argument is any expression evaluating to a string). Only if it is not: build the statement from a path refused when it holds `'`, NUL or a control character, passed through `sqlx`'s wrapper for SQL that is not `&'static str` (status-lifecycle E5: `sqlx` 0.9 takes constant SQL; check the wrapper's name in the tip's `sqlx`), and say so in the report.
   - Rustdoc: online, consistent, taken in one read transaction; writers continue; the file is mode `0o600` because it holds personal data (record 0015) and sealed keys (record 0012).
3. `lcp-service/src/backup.rs`: `pub async fn backup_database(&self, path: &Path) -> Result<(), AdminError>`; `BackupUnsupported` → `AdminError::Invalid { field: "database", reason: "PostgreSQL is backed up with pg_dump" }`, `BackupTarget` → `Invalid { field: "path", reason }`, others through `admin_from_store`.
4. `lcp-cli`: `lcp db backup <FILE>` (`cli.rs`, beside `db migrate`), handler in `admin.rs`: opens the service from the configuration as the other database commands do, calls `backup_database`, prints `backup: <FILE>` and the file's size; errors print one line and exit 1. `tests/arguments.rs`: add it to the command list of `help_lists_every_command`.
5. `lcp-test-support/src/postgres.rs`: `pub async fn exec(&self, command: &[&str]) -> ExecOutput` where `pub struct ExecOutput { pub exit_code: Option<i64>, pub stdout: Vec<u8>, pub stderr: Vec<u8> }`, through `ContainerAsync::exec(ExecCommand::new(command))`, reading both streams to the end; panics as `start` does when Docker fails (test support). Rustdoc: runs inside the container as its default user.
6. `docs/operations/backup-restore.md` (every command here is the one the test runs, with the operator's paths instead of the test's):
   - What a backup is: the database, then the publication directory (`storage.directory`), in that order, because a publication's file is written before its row (Transaction boundaries), so every row of the database backup has its file in the later copy; the KEK files, signing keys and certificates and the configuration are backed up apart (a database backup without the KEK opens nothing: record 0012; with it, everything), and are as sensitive as the keys themselves.
   - SQLite: `lcp --config <file> db backup /backups/lcp-<date>.sqlite` while the server runs, then `tar -C <storage.directory> --exclude=./incoming -cf /backups/storage-<date>.tar .` (`incoming/` holds only uploads in progress, which no row refers to).
   - PostgreSQL: `pg_dump --format=custom --file=/backups/lcp-<date>.dump "<database url>"` (from the database URL file of record 0024, never on a command line others can read: use `PGPASSFILE` or `--dbname` read from the file), then the same `tar`, `incoming/` excluded.
   - Restore: stop the server (and every `lcp` command using the database); SQLite: remove `<database>-wal` and `<database>-shm` beside the database file if present (a stale WAL would be replayed over the restored file), then copy the backup file into place as `database.url` names it (mode `0o600`), PostgreSQL: `createdb`, `pg_restore --no-owner --exit-on-error --dbname=<new database> lcp-<date>.dump`; extract the storage archive into an empty `storage.directory`; put the keys and configuration back; `lcp db migrate` (a no-op on a current backup; a backup from an older version is migrated forward: 10 documents upgrades); start; check `/ready`.
   - What is lost: everything after the backup (licences issued, registrations, renewals, returns); a reading app that renewed after the backup sees an older `updated.license`; say what the operator tells their platform.
   - How often, retention, and that backups hold personal data (record 0015: erasures after the backup come back on restore; re-run `lcp user erase` for erasures recorded since).
7. Docs pages: `docs/crates/lcp-store.md` `## Backup`, `docs/crates/lcp-service.md` `## Backup`, `docs/crates/lcp-cli.md` (`db backup`), `docs/crates/lcp-test-support.md` (`exec`), `docs/testing.md` `## Backup and restore`: the restore tests run in `cargo test`; PostgreSQL ones need Docker.

## Tests

New:
- `crates/lcp-store/tests/backup.rs` (SQLite): `backup_is_consistent_while_writing` (a backup while 20 licences are issued in parallel opens with `Store::open`, passes `schema` checks, and holds a prefix of them: every licence in it is whole, with its material); `backup_refuses_existing_file` (a non-empty file → `BackupTarget`, unchanged; an empty file → accepted, as SQLite allows); `backup_file_mode_is_0600` (`#[cfg(unix)]`); `postgres_backup_unsupported` (PostgreSQL → `BackupUnsupported`, needs Docker).
- `crates/lcp-cli/tests/backup_restore.rs`, through `on_both_engines!` of the CLI's test helpers (AC5), each step as `backup-restore.md` says, the admin steps through the real `lcp`, the reader steps through `lcp_service::config::open_service` in the test on the same configuration (record 0009: the same service method the API calls):
  1. Set up: `db migrate`; `publication add` of an EPUB and of `sample_pdf(2, None)`; `license create` of a loan and a purchase; register two devices and renew the loan through the service.
  2. Record for each licence the `license document` output, the Status Document (`Service::status_document`), and for each publication the SHA-256 of its stored file.
  3. Back up: SQLite `lcp db backup <dir>/backup.sqlite`; PostgreSQL `TestPostgres::exec(["pg_dump", "--format=custom", "--file=/tmp/lcp.dump", "--username=postgres", "postgres"])` (exit code 0); then `tar -C <storage> --exclude=./incoming -cf <dir>/storage.tar .` with `std::process::Command` (check the archive holds no `incoming/` entry).
  4. After the backup, issue one more licence and return the loan (changes the backup must not hold).
  5. Restore: SQLite over the same, used database path, as an operator would: close the service and every pool (the server is stopped), check that `<db>-wal` and `<db>-shm` exist (the WAL of the writes of step 4), remove them as the page says, copy the backup over the database file; a second sub-case copies without removing them first and asserts what happens (the restored state must then be checked, and the page's warning stands either way); PostgreSQL `exec(["createdb", "--username=postgres", "restored"])` and `exec(["pg_restore", "--no-owner", "--exit-on-error", "--username=postgres", "--dbname=restored", "/tmp/lcp.dump"])`; extract the archive into an empty directory; for PostgreSQL a second configuration naming the restored database (URL with `/restored`); for both the restored storage directory; the same keys.
  6. `lcp db migrate` on it exits 0 and changes nothing; the service opens; for each licence of step 2 the licence document and the Status Document are byte-identical to step 2's; the licence of step 4 is unknown (404 through the service); the loan's status is the one before the return; each publication's file has the recorded SHA-256 and its delivery works; a new registration on the restored loan succeeds.
  - `restore_without_storage_fails_readiness` (SQLite): the restored database with an empty storage directory opens, `readiness` reports files `Ok` (the directory works) but the publication's delivery path does not exist: assert what the service answers (404 or 500 as the tip does) and document it as the symptom of a missing storage restore.

Run (affected only):
- `cargo fmt -p lcp-store -p lcp-service -p lcp-cli -p lcp-test-support`
- `cargo clippy -p lcp-store -p lcp-service -p lcp-cli -p lcp-test-support --all-targets -- -D warnings`
- `cargo test -p lcp-store --test backup`
- `cargo test -p lcp-cli --test backup_restore --test arguments`
- `cargo test -p lcp-test-support --features postgres`
- `cargo check --workspace --all-targets --all-features` (the new `StoreError` variants)

## Docs

- As in steps 6 and 7.

## Flags

CLI contract (`lcp db backup`, proposal D7). Public crate API (`Store::backup_to`, `StoreError::{BackupUnsupported, BackupTarget}`, `Service::backup_database`, `TestPostgres::exec`, `ExecOutput`). No migration. PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- Publications are added through the real `lcp`, never through the service opened in the test binary, which cannot be the PDF child (plan E8). The service opened in the test binary reads the same configuration with `[pdf_isolation] enabled = false` appended (a second file written by the test), because `Service::open` probes the child at start (02) and a test binary fails that probe.
- `VACUUM INTO` cannot run inside a transaction; use a plain pooled connection.
- The PostgreSQL dump inside the container is written to the container's `/tmp`; nothing is copied to the host.
- Compare licence documents as bytes: a legacy RSA signature is deterministic, so a restored server renders the same bytes. If the tip caches rendered licences, the restored service starts with an empty cache, which is what is tested.

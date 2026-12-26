# 07: lcp-cli: the commands with a database

After: 03, 05

## Goal

Implement the `lcp` commands that use the database, each by one call of the same `Service` method the admin API calls: `db migrate`, `kek rotate`, `publication add|show|list|withdraw`, `license create|show|list|document|status|renew|return|revoke|cancel`, `user erase`, and `purge`.

## Acceptance criteria

- AC1: "Every admin operation works over HTTP and from the CLI through the same service method, on both databases." Here: the CLI half, on both engines.
- AC6, in part: "no command takes a secret as an argument": the User Key comes from `--user-key-file`.
- Proposal D2: the commands of the architecture proposal (CLI).

## Specification

- Architecture proposal, CLI: `lcp db migrate` (migrations), `lcp kek rotate` (seal again under the current key what a retired key sealed), `lcp publication add|show|list|withdraw` and `lcp license create|show|document|status|renew|return|revoke|cancel` "as the admin API", `lcp purge` (device data of licences ended more than the retention period ago, record 0015, ARCH-10; scheduled by the operator, record 0009).
- Record 0012: the User Key is 32 bytes as hex or Base64; record 0012, Rotation: a key ID is removed from the settings only when nothing refers to it (the command prints the usage).
- Record 0014 and 0015, and record 0027 (08) for the admin codes; the CLI prints the same refusals as text.

## Files

Owns:
- `crates/lcp-cli/src/admin.rs`: replace the stub of 03
- `crates/lcp-cli/tests/common/mod.rs`: modify, append the database helpers
- `crates/lcp-cli/tests/admin.rs`: create
- `docs/crates/lcp-cli.md`: modify, the line under `## Commands with a database`

Must not touch:
- `crates/lcp-cli/src/{cli,lib,offline,keys,output}.rs`, `Cargo.toml`: 03's. If an argument is missing from the tree, stop and report.
- `crates/lcp-service/**`.

## Steps

1. Read the 03 code (`cli.rs` tree, `output.rs`, `lib.rs` dispatch) and the `lcp-service` public API (02, 04, 05).
2. `admin::run(config, command, profiles)`: `config_path(config, &env)` and `config::load`; `db migrate` calls `lcp_store::schema::migrate(&config.database)` and opens nothing else (no key file is read); every other command calls `config::open_service(&config, profiles, now)` (an unmigrated database is refused there, and the message says to run `lcp db migrate`), runs one service call, prints, and calls `Service::close`.
3. Commands and the service call each makes:
   - `kek rotate` → `rotate_keys`; print the counts and the usage per key ID, and which IDs may now be removed from the settings (usage zero and not current).
   - `publication add <FILE>` → `add_publication(AddPublication { source: PublicationSource::Path(file), reference, title, file_name: the file's name, cover })` (cover from `--cover` read with `std::fs::read`, type from `--cover-type`); print the publication (step 4) and the encryption counts.
   - `publication show` → `publication` or `publication_by_reference`; `list` → `list_publications(after, limit)`, one line per publication and the `after` value for the next page when the page is full; `withdraw` → `withdraw_publication`.
   - `license create` → `issue_license(IssueLicense { … })`: the User Key from `--user-key-file` through `config::read_secret_file`, trimmed, hex when 64 characters else Base64 (`UserKey::from_hex`, `from_base64`; anything else is refused naming the option); `--kind loan` requires `--end`, `--max-end` and `--renew-period-days` (a usage error otherwise), `purchase` refuses them; `--user-name` and `--user-email` become `UserField::encrypted` unless named in `--clear`; dates through `parse_rfc3339` then `Timestamp::from_datetime`; write the licence bytes to `--out` (created new) or standard output, and print to standard error `created` or `existing` with the licence id.
   - `license show` → `license` or `license_by_reference`; `list` → `list_licenses(LicenseFilter { user_id, publication_id, status }, after, limit)` (`--status` one of the six statuses); `document` → `license_document`, bytes to `--out` or standard output; `status` → `license_status`, the Status Document's bytes then the devices (id and name escaped by `output::text`, first registration); `renew` → `admin_renew(id, end, beyond_maximum)`; `return` → `admin_return`; `revoke` → `revoke`; `cancel` → `cancel`; each prints the licence (step 4).
   - `user erase <USER_ID>` → `erase_user`; print the counts of the `ErasureReport`.
   - `purge` → `purge`; print the counts.
4. Output (with `output.rs`): a publication as `id`, `reference`, `kind`, `title`, `media type`, `size`, `sha256`, `created`, `withdrawn`; a licence as `id`, `publication`, `reference`, `kind`, `status` (derived), `issued`, `updated`, `status updated`, rights, loan terms, `user id`, which user fields are encrypted, `devices` (count), `certificate sha256`, `version`. Values from the database go through `output::text`.
5. Errors: `AdminError`'s `Display` on one line (`lcp: …`), exit 1; for `Invalid` the field is named. `StartError` and `ConfigError` the same.
6. `tests/common/mod.rs`, appended: `on_both_engines!` (process tests run from an async test that starts PostgreSQL with `lcp_test_support::postgres::start()` and passes its URL in the configuration file); `TestConfig::new(engine)` writing 01's format with a SQLite path or that URL, a KEK at `0o600`, the chain's certificate and key, `allow_test_profile = true`; `fn run(&self, args) -> Output` setting `LCP_CONFIG` to the file.
7. `docs/crates/lcp-cli.md`, `## Commands with a database`: each command, the service method it calls, its output, that `db migrate` must run first, and scheduling `lcp purge` (cron or a systemd timer, record 0009).

## Tests

New, `crates/lcp-cli/tests/admin.rs`, on both engines (process tests):
- `migrate_then_full_flow` (AC1): `db migrate`; a second `db migrate` succeeds; `publication add` of a sample EPUB prints an id; `publication show`, by id and `--reference`; `publication list`; `license create --kind loan` with a `--user-key-file` of 64 hex digits writes a licence that `lcp verify --root` (03) accepts with the same key file; repeated with the same `--reference` prints `existing` and the same id; `license show`, `list --publication`, `document --out` (bytes equal the created licence once no transition happened), `status` (`ready`), `renew` (end + 7 days), `return` (`returned`), `revoke` of another loan (`revoked`), `cancel` of a fresh one (`cancelled`), `cancel` of the revoked one → exit 1 naming the conflict; `publication withdraw`, then `license create` for it → exit 1.
- `user_key_file_rules`: a key file at `0o644` → exit 1 naming `--user-key-file`; 31 bytes in hex → exit 1; the key in Base64 → accepted.
- `refuses_unmigrated_database`: any command but `db migrate` before migrating → exit 1 telling to run `lcp db migrate`.
- `user_erase`: after the full flow, `user erase` of its user prints the counts; `license show` of the returned loan shows no user id.
- `purge_and_rotate`: `purge` prints zero counts on fresh data; a configuration with `kek-2` current and `kek-1` retired: `kek rotate` reports `kek-1` removable; `license document` still works with only `kek-2` configured.
- `outputs_hold_no_secret`: across the runs above, no standard output or error holds the User Key in hex or Base64, the KEK digits, or the passphrase.

Run (affected only):
- `cargo fmt -p lcp-cli`
- `cargo clippy -p lcp-cli --all-targets -- -D warnings`
- `cargo test -p lcp-cli`

## Docs

- `docs/crates/lcp-cli.md`: `## Commands with a database`.

## Flags

CLI contract (proposal D2). PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- The licence a `license create` writes is the same bytes the API's `201` carries (04); only its framing differs.

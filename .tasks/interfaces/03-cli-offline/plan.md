# 03: lcp-cli: the command tree and the commands without a database

After: 01, 02

## Goal

Create `lcp-cli`, the `lcp` command: the whole clap command tree of the architecture proposal (CLI), and the commands that need no database: `encrypt`, `inspect`, `verify`, `key check` and `token new`. The commands that use the database answer "not built" until 07. No command takes a secret as an argument.

## Acceptance criteria

- AC6: "`encrypt`, `inspect` and `verify` work without a database; no command takes a secret as an argument."
- Proposal D2: the CLI commands of the architecture proposal are the contract.
- Proposal, Behaviour: "`lcp-api` and `lcp-cli` only parse input and format output." "Secrets are read from files, never from arguments."

## Specification

- Architecture proposal, CLI: the command table; "Secrets are read from files, never from arguments, which other users can see in the process list"; `lcp encrypt` writes the Content Key "to a new file with mode 0600, never to the terminal"; `lcp inspect` "never decrypts without a key".
- Record 0010, What our tools verify (OD-29, ARCH-11): signature, schema, certificate path to a root the operator supplies, dates at `updated`, else `issued`, and at `issued`, rights dates, revocation when a CRL is given, key check when a User Key file is given, at a time that defaults to now. `lcp_license::verify::verify_license` does all of it; the command only prints its report.
- Record 0012, Passphrases: the User Key is 32 bytes, hex or Base64; any other length is refused (AMB-CRY-8).
- Record 0015: `lcp token new` prints a new token once and its SHA-256 for the settings.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `clap = { version = "4.6.10", features = ["derive"] }`
- `Cargo.lock`: regenerated
- `crates/lcp-cli/Cargo.toml`: create (`[[bin]] name = "lcp", path = "src/main.rs"`; `[lib] path = "src/lib.rs"`)
- `crates/lcp-cli/src/lib.rs`, `main.rs`, `cli.rs`, `offline.rs`, `keys.rs`, `output.rs`: create
- `crates/lcp-cli/src/admin.rs`: create, a stub (step 8)
- `crates/lcp-cli/tests/common/mod.rs`, `tests/offline.rs`, `tests/arguments.rs`: create
- `docs/crates/lcp-cli.md`: create

Must not touch:
- `crates/lcp-service/**`: 01, 02, 04, 05. A missing service item is reported.

## Steps

1. Read the 01 and 02 code (`config`, `auth`, `publications::detect_format`), `crates/lcp-license/src/verify.rs` and `docs/crates/lcp-license-verification.md`, `crates/lcp-crypto/src/{pki,secret,profile}.rs`, `crates/lcp-publication/src/{inspect,protected,epub/inspect,pdf/package,pdf/protect,limits}.rs`, `crates/lcp-protocol/src/{license,status}/mod.rs`, `json/mod.rs`.
2. `crates/lcp-cli/Cargo.toml`: `[lints] workspace = true`; normal: `lcp-service`, `lcp-store`, `lcp-license`, `lcp-protocol`, `lcp-publication`, `lcp-crypto`, `clap`, `tokio = { workspace = true, features = ["rt", "macros"] }`, `time`, `hex`, `base64`, `zeroize`, `thiserror`; dev: `lcp-test-support = { workspace = true, features = ["postgres"] }`, `tokio` with `rt-multi-thread`, `sha2`. These are every dependency 07 uses.
3. `src/cli.rs`: `#[derive(clap::Parser)] pub(crate) struct Cli { #[arg(long, global = true)] config: Option<PathBuf>, #[command(subcommand)] command: Command }` and the tree below; every value that is a secret is a `*-file` path. `pub fn command() -> clap::Command` in `lib.rs` returns `Cli::command()` for tests.
   ```text
   lcp encrypt <INPUT> <OUTPUT> --key-out <FILE> [--title <T>] [--cover <FILE> --cover-type jpeg|png|webp|avif]
   lcp inspect <FILE>
   lcp verify <LICENCE> --root <FILE>... [--intermediate <FILE>]... [--crl <FILE>]... [--at <RFC3339>] [--user-key-file <FILE>]
   lcp key check
   lcp token new
   lcp db migrate
   lcp kek rotate
   lcp publication add <FILE> [--reference <R>] [--title <T>] [--cover <FILE> --cover-type ...]
   lcp publication show (<ID> | --reference <R>)
   lcp publication list [--after <ID>] [--limit <N>]
   lcp publication withdraw <ID>
   lcp license create --publication <ID> --kind purchase|loan --user-key-file <FILE> --text-hint <T> --hint-url <URL>
                      [--user-id <ID>] [--user-name <NAME>] [--user-email <EMAIL>] [--clear name|email]...
                      [--print <N>] [--copy <N>] [--start <RFC3339>] [--end <RFC3339>]
                      [--max-end <RFC3339>] [--renew-period-days <N>] [--reference <R>] [--out <FILE>]
   lcp license show (<ID> | --reference <R>)
   lcp license list [--user <ID>] [--publication <ID>] [--status <STATUS>] [--after <ID>] [--limit <N>]
   lcp license document <ID> [--out <FILE>]
   lcp license status <ID>
   lcp license renew <ID> [--end <RFC3339>] [--beyond-maximum]
   lcp license return <ID>
   lcp license revoke <ID>
   lcp license cancel <ID>
   lcp user erase <USER_ID>
   lcp purge
   ```
   `--limit` defaults to 100. Dates stay `String` in the tree; they are parsed with `lcp_protocol::timestamp::parse_rfc3339` by the handler, so the rule is the protocol's, not clap's.
4. `src/lib.rs`: crate rustdoc; `pub fn run(profiles: Profiles) -> ExitCode` (record 0009): parse with `Cli::try_parse()` (a clap error prints clap's own message and returns its exit code, 2 for usage), then dispatch: offline commands run synchronously; `key check` and `token new` in `keys.rs`; every other command builds a `tokio::runtime::Builder::new_current_thread().enable_all()` runtime and awaits `admin::run(cli.config, command, profiles)`. Exit codes: 0 success, 1 the operation failed or the verification did not pass, 2 usage. Errors print one line, `lcp: <message>`, to standard error; messages are the `Display` of typed errors, which hold no secret. `src/main.rs`: register `BasicProfile` in a `Profiles` and call `run` (production binaries build their own `main`, record 0009).
5. `src/output.rs`: `pub(crate) fn text(value: &str) -> String` that escapes every control character, U+2028, U+2029 and the bidi controls U+202A to U+202E and U+2066 to U+2069 with `char::escape_unicode`, so nothing from a file reaches the terminal raw; `pub(crate) fn line(label: &str, value: impl Display)`; timestamps printed with `Timestamp`'s `Display`; hashes and fingerprints in lower-case hex.
6. `src/offline.rs`:
   - `encrypt`: refuse an existing `<OUTPUT>` or `--key-out` (`create_new`); `lcp_service::publications::detect_format` on the first bytes; a cover on an EPUB is a usage error; `ContentKey::generate`; `epub::protect` or `pdf::protect` (`PdfOptions { title, file_name: the input's file name, cover }`) with `Limits::default()` into the output; on failure remove the output and print the error; on success write the Content Key as 64 lower-case hex digits and a newline to `--key-out`, created with mode `0o600` (`OpenOptionsExt`, `#[cfg(unix)]`), and print the format, the encrypted and clear resource counts, the output's size and SHA-256. The key never goes to standard output or an error.
   - `inspect`: read at most `Limits::default().max_input_bytes`; the first non-whitespace byte `{`: parse with `lcp_protocol::json::parse` (`json::Limits::default()`); an object with an `encryption` member is a licence (`parse_license`: id, provider, issued, updated, profile, rights, user id and which user fields are encrypted, links with rel, type, length and hash, the signature algorithm, the certificate's SHA-256 and validity through `lcp_crypto::pki::certificate_validity`, then every warning), one with a `status` member a Status Document (`parse_status`: status, message, both timestamps, links, `potential_rights.end`, the number of events and their types, then the warnings); otherwise the parse error. `%PDF-`: "a PDF file, not an LCP for PDF package". A ZIP: `lcp_publication::inspect::inspect` and print the inspection (EPUB: title, renditions, each entry's path, method, sizes and state; PDF package: title, pages, documents, cover, whether a licence is inside). Nothing is decrypted. Every string from the file goes through `output::text`. Exit 1 when the file cannot be read as any of these.
   - `verify`: read the licence (at most `json::Limits::default().max_bytes`); roots, intermediates and CRLs as bytes (`std::fs::read`); `CertificateCheck::new`; `--user-key-file` through `lcp_service::config::read_secret_file(path, "--user-key-file")`, trimmed, `UserKey::from_hex` when 64 characters else `UserKey::from_base64`; `--at` parsed, default now; `VerifyOptions { at, certificates: Some(&check), user_key, profiles: &profiles, limits: json::Limits::default() }`; print one line per check of the `VerificationReport` (document, signature with the canonical form that matched, path, date at signing, date at issue, revocation, rights, key check) and `valid` or `not valid`; exit 0 only when `is_valid()`.
7. `src/keys.rs`:
   - `key check`: `config_path(cli.config, &env)`, `config::load`, `load_sealing_keys`, `load_credentials(.., now)`; print the current KEK id and the retired ids, and per credential whether it is active or retired (record 0025), the SHA-256 fingerprint, `not_before`, `not_after`, days left and key bits; print each `ConfigWarning`; exit 0 when all load. No database is opened.
   - `token new`: `auth::new_token()`; print `token: <token>` and `sha256: <hash>` and a line saying to put only the hash in `server.admin_token_sha256` and that the token is not shown again.
8. `src/admin.rs` stub: `pub(crate) async fn run(config: Option<PathBuf>, command: Command, profiles: Profiles) -> ExitCode` printing `lcp: this command is not built yet` and returning 1, with the signature 07 keeps. Make `Command` and its sub-enums `pub(crate)` in `cli.rs` so 07 matches on them.
9. `crates/lcp-cli/tests/common/mod.rs`: `fn lcp() -> std::process::Command` from `env!("CARGO_BIN_EXE_lcp")` with `env_clear()` plus `PATH` and `HOME`, so no `LCP_` variable of the developer leaks in; a temporary directory type; `fn write_secret(dir, name, bytes)` with mode `0o600`.
10. `docs/crates/lcp-cli.md`: every command, its options, what it reads and writes, exit codes, that secrets are file paths and the Content Key and User Key files are `0o600`, that `--user-name` and `--user-email` are personal data visible in the process list (use the admin API from a platform for bulk issuing), then `## Commands with a database` reading "Filled when built.".

## Tests

New:
- `crates/lcp-cli/tests/offline.rs` (process tests; no configuration file, no `LCP_CONFIG`, no database: AC6):
  - `encrypt_epub_then_inspect`: `lcp encrypt` of `EpubBuilder::epub3().build()` writes the output and a `0o600` key file of 64 hex digits; standard output and standard error do not hold those digits; `lcp inspect` of the output lists encrypted entries; `lcp_publication::epub::decrypt` with the key gives back every resource of the input.
  - `encrypt_pdf_with_cover`: `sample_pdf(2, None)` and `png_1x1()`, inspection shows two pages and the cover.
  - `encrypt_refuses_existing_output_and_hostile_input`: existing output or key file → exit 1, untouched; a `raw_zip` with a `../` name → exit 1, no output left.
  - `inspect_licence_and_status`: a licence and a Status Document built in the test with `lcp-license` (`issue`, `render_license` with `certs::chain()`; `render_status`), each printed with its id; a licence whose `user.id` holds an escape sequence (`\u001b[31m`, built by editing the JSON text and not re-signed) prints it escaped; malformed JSON and a 2 MiB file → exit 1.
  - `verify_valid_tampered_and_revoked`: the licence above against the chain's root → exit 0, `valid`; with `--user-key-file` of the right key → key check valid, of a wrong key → exit 1; one byte of the signature changed → exit 1, signature invalid; a CRL from `certs::crl` revoking the provider → exit 1; `--at` before `issued` → reported; a user key file with mode `0o644` → exit 1 naming `--user-key-file`.
  - `token_new_prints_token_and_hash`: SHA-256 of the printed token (with `sha2` in the test) equals the printed hash.
  - `key_check_reads_configuration`: a configuration written in the test (01's format, SQLite URL to a path that does not exist, since no database is opened) → exit 0, the fingerprint printed; a private key at `0o644` → exit 1 naming the key.
- `crates/lcp-cli/tests/arguments.rs`: `no_argument_takes_a_secret` (AC6): walk `lcp_cli::command()` and every subcommand; every argument whose id or long name contains `key`, `passphrase`, `password`, `token`, `secret` or `kek` ends with `-file` or is `key-out` (a path the command writes); `token new` takes none. `help_lists_every_command`: each command of step 3 parses its `--help`.

Run (affected only):
- `cargo fmt -p lcp-cli`
- `cargo clippy -p lcp-cli --all-targets -- -D warnings`
- `cargo test -p lcp-cli`

## Docs

- `docs/crates/lcp-cli.md`: created.

## Flags

New crate and binary; new dependency `clap` (reason in the commit message from plan Dependencies); CLI contract (proposal D2).

## Manual checks

None.

## Notes

- `verify` and `inspect` read only files the operator names; they never open the network.
- The `lcp-test-support` items used here (`certs::crl`) come from licensing 01; `certs::chain()` gives a provider valid from yesterday.

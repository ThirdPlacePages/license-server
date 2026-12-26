# 01: lcp-service: settings, configuration loader and admin tokens

After: -

## Goal

Create `lcp-service` with its typed settings, the configuration loader that both apps call (one TOML file, `LCP_` variables, secrets read from files with a permission check, every start-up refusal with the setting it names), and the admin tokens (SHA-256 hashes, constant-time check, new tokens). Write record 0024, record 0025 (retired signing credentials, amending record 0010) and the configuration reference. Nothing here touches a database.

## Acceptance criteria

- AC7: "The server refuses the basic profile without `allow_test_profile`, a key file readable by others and a missing key-encryption key." Here: the key-file and key-encryption-key refusals; the profile refusal is `Service::open`'s (02), which takes the `Profiles`.
- AC6, in part: "no command takes a secret as an argument." Here: every secret the apps need is a path in the settings, read by `read_secret_file`.
- Proposal, Behaviour: "Settings come from a file and environment variables. The server refuses to start on unsafe settings and says which." "Admin requests need a bearer token; settings hold only token hashes."
- Proposal D3: one TOML file, each value overridable by an `LCP_` environment variable; secrets are file paths.
- Plan E1: the loader is in `lcp_service::config`; `Service::open` (02) reads no file.
- Record 0025 (written here): a signing credential marked `retired = true` loads even when its certificate has expired; at least one active credential must be valid at start-up.

## Specification

- Record 0009, Crate set: the apps own configuration; amended by record 0024 for where the loader lives (plan E1).
- Record 0010, Private key loading: unencrypted PKCS#8 or PKCS#1, PEM or DER, at a path in the settings; on Unix refused if readable or writable by group or others; at start the key matches the certificate, v3, RSA 2048 to 8192, now inside its validity (`SigningCredential::from_pem_or_der` checks all but the file mode).
- Record 0012, Keys at rest: a 32-byte key-encryption key read from a file at a path in the settings, refused if others can read it; several with key IDs, one current.
- Record 0014, Profiles: `allow_test_profile` off by default; record 0015: admin address defaults to `127.0.0.1`, reader address has no default; tokens stored as SHA-256, compared in constant time, several at once; retention 30 days by default, a setting; device cap a setting.
- LSD §2.1 (LSD-2.1-5): the Status Document should not be served over an insecure connection: an `http` base URL is a warning, not a refusal (interoperability runs use one).

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `toml = { version = "1.2.3", default-features = false, features = ["parse", "serde"] }`, `subtle = "2.6.1"`, `lru = "0.19.2"`, and the path rows `lcp-publication`, `lcp-store`, `lcp-service` (`lcp-license` only if missing)
- `Cargo.lock`: regenerated
- `crates/lcp-service/Cargo.toml`: create
- `crates/lcp-service/src/lib.rs`, `settings.rs`, `config.rs`, `auth.rs`: create
- `crates/lcp-service/src/error.rs`, `service.rs`, `publications.rs`, `licences.rs`, `lifecycle.rs`: create, each a single `//!` line naming what it will hold
- `crates/lcp-service/tests/config.rs`, `tests/auth.rs`: create
- `docs/decisions/0024-service-configuration.md`: create
- `docs/decisions/0025-retired-signing-credentials.md`: create
- `docs/decisions/0010-canonical-form-and-signing.md`: modify, one `- Amended: … by record 0025` line under its Status and Date only
- `docs/operations/configuration.md`: create
- `docs/crates/lcp-service.md`: create
- `docs/implementation/risk-register.md`: modify, one row

Must not touch:
- `crates/lcp-store/**`, `crates/lcp-license/**`: earlier tasks' code.
- `crates/lcp-service/tests/common/mod.rs`: created by 02.

## Steps

1. Read `Cargo.toml`, `docs/conventions.md`, `docs/testing.md`, `crates/lcp-store/src/{options,keys}.rs` (`StoreOptions::new`, its fields `url`, `max_connections`, `sqlite_busy_timeout`, `StoreOptions::engine`, `SealingKeys::new`), `crates/lcp-crypto/src/{seal,signing}.rs`, `crates/lcp-publication/src/limits.rs`, and records 0009, 0010, 0012, 0014, 0015.
2. `crates/lcp-service/Cargo.toml`: `[lints] workspace = true`; normal: `lcp-crypto`, `lcp-protocol`, `lcp-publication`, `lcp-license`, `lcp-store`, `thiserror`, `time`, `hex`, `base64`, `zeroize`, `serde = { workspace = true, features = ["derive"] }`, `toml`, `subtle`, `lru`, `tokio = { workspace = true, features = ["rt", "sync"] }`; dev: `lcp-test-support = { workspace = true, features = ["postgres"] }`, `tokio` with `macros`, `rt-multi-thread`, `serde_json`, `jsonschema`, `proptest`, `sha2 = { workspace = true }` (the independent hash of 02's and 04's tests). These are every dependency 02, 04 and 05 use.
3. `src/lib.rs`: crate rustdoc (what the service is, that it reads no file except through `config`, that it logs nothing: plan E2), `#![deny(clippy::print_stdout, clippy::print_stderr)]`, `#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]`, and `pub mod` for `auth`, `config`, `error`, `licences`, `lifecycle`, `publications`, `service`, `settings`.
4. `src/settings.rs`, plain typed values (no serde):
   ```rust
   pub struct ServiceSettings {
       pub public_base_url: String,          // no trailing '/'
       pub provider: String,
       pub default_profile: String,
       pub allow_test_profile: bool,
       pub max_devices: u32,                 // lcp_license::lifecycle::Policy
       pub device_retention: time::Duration, // lcp purge
       pub publication_limits: lcp_publication::limits::Limits,
       pub max_concurrent_publications: usize,
       pub rendered_cache_entries: std::num::NonZeroUsize,
       pub publication_redirect_base: Option<String>,
   }
   pub struct ApiSettings {
       pub reader_address: SocketAddr,
       pub admin_address: SocketAddr,
       pub admin_tokens: crate::auth::AdminTokens,
       pub trusted_proxies: Vec<IpAddr>,
       pub rate_limit: RateLimit,
       pub request_timeout: std::time::Duration,
   }
   pub struct RateLimit { pub per_minute: NonZeroU32, pub burst: NonZeroU32 }
   pub struct LogSettings { pub level: LogLevel, pub format: LogFormat }
   pub enum LogLevel { Error, Warn, Info, Debug }   // #[non_exhaustive]
   pub enum LogFormat { Text, Json }
   ```
   `Debug`, `Clone` (not `ApiSettings`: `AdminTokens` is not `Clone`; give it a `Debug` that prints the number of tokens). Constants: `DEFAULT_MAX_DEVICES = 10`, `DEFAULT_DEVICE_RETENTION_DAYS = 30`, `DEFAULT_MAX_CONCURRENT_PUBLICATIONS = 2`, `DEFAULT_RENDERED_CACHE_ENTRIES = 1000`, `DEFAULT_ADMIN_ADDRESS = "127.0.0.1:8081"`, `DEFAULT_RATE_PER_MINUTE = 120`, `DEFAULT_RATE_BURST = 60`, `DEFAULT_REQUEST_TIMEOUT_SECONDS = 30`. The defaults and their reasons go into record 0024.
5. `src/auth.rs`:
   - `pub struct AdminTokens { hashes: Vec<[u8; 32]> }`; `pub fn from_hex_hashes(hashes: &[String]) -> Result<Self, AuthError>` (each exactly 64 hex digits, either case; an empty list is `AuthError::NoToken`; a bad one `AuthError::InvalidHash { index }`); `pub fn len(&self) -> usize`; `pub fn verify(&self, presented: &str) -> bool`: `lcp_crypto::hash::sha256(presented.as_bytes())`, compared with every configured hash by `subtle::ConstantTimeEq` without stopping at a match, `true` when any matched; an empty `presented` is `false`.
   - `pub struct NewToken { pub token: zeroize::Zeroizing<String>, pub sha256_hex: String }`, `Debug` redacts `token`; `pub fn new_token() -> Result<NewToken, lcp_crypto::error::CryptoError>`: 32 bytes from `lcp_crypto::random::fill`, the token is their 64 lower-case hex digits, the hash is SHA-256 of the token's UTF-8 bytes in lower-case hex (record 0015: at least 32 random bytes).
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] #[non_exhaustive] pub enum AuthError { NoToken, InvalidHash { index: usize } }`.
6. `src/config.rs`. The file format (every key, its type, default and variable, goes into `docs/operations/configuration.md`):
   ```toml
   [service]
   public_base_url = "https://lcp.example.org"   # required
   provider = "https://provider.example.org"     # required
   default_profile = "http://readium.org/lcp/basic-profile"
   allow_test_profile = false
   max_devices = 10
   device_retention_days = 30
   max_concurrent_publications = 2
   rendered_cache_entries = 1000
   publication_redirect_base = "https://files.example.org/lcp"   # optional
   [publication_limits]          # optional; each key defaults to lcp_publication::limits::Limits::default()
   max_input_bytes = 1073741824  # and max_entries, max_entry_bytes, max_total_bytes, max_ratio,
                                 # max_document_bytes, max_xml_depth, max_xml_attributes, max_xml_nodes
   [database]
   url = "sqlite:///var/lib/lcp/lcp.sqlite"     # or url_file, exactly one of the two
   url_file = "/etc/lcp/database-url"
   max_connections = 10
   sqlite_busy_timeout_seconds = 5
   [storage]
   directory = "/var/lib/lcp/publications"     # required
   [keys]
   current_kek = "kek-1"                        # required
   [[keys.kek]]
   id = "kek-1"
   path = "/etc/lcp/kek-1.hex"
   [[keys.signing]]
   certificate = "/etc/lcp/provider.pem"
   private_key = "/etc/lcp/provider-key.pem"
   retired = false                              # true: kept only to sign licences its validity covers (record 0025)
   [server]                                     # read by lcp-api only
   reader_address = "0.0.0.0:8080"              # required by lcp-api
   admin_address = "127.0.0.1:8081"
   admin_token_sha256 = ["<64 hex digits>"]     # required by lcp-api, at least one
   trusted_proxies = []
   request_timeout_seconds = 30
   [server.rate_limit]
   per_minute = 120
   burst = 60
   [log]
   level = "info"     # error, warn, info, debug
   format = "text"    # text, json
   ```
   - Raw structs with `#[derive(serde::Deserialize)] #[serde(deny_unknown_fields)]`, private to the module; the public result is typed:
     ```rust
     pub struct Config { pub service: ServiceSettings, pub database: StoreOptions, pub storage_directory: PathBuf,
                         pub keys: KeyFiles, pub api: Option<ApiSettings>, pub log: LogSettings, pub warnings: Vec<ConfigWarning> }
     pub struct KeyFiles { pub current_kek: KeyId, pub keks: Vec<KekFile>, pub signing: Vec<CredentialFiles> }
     pub struct KekFile { pub id: KeyId, pub path: PathBuf }
     pub struct CredentialFiles { pub certificate: PathBuf, pub private_key: PathBuf, pub retired: bool }
     #[non_exhaustive] pub enum ConfigWarning { InsecureBaseUrl, AdminNotLoopback }
     ```
     `Config` has no `Debug` that could print the database URL: implement `Debug` by hand from the fields that are not the URL (`StoreOptions`'s own `Debug` never prints it, status-lifecycle 03; keep it so).
   - `pub fn config_path(argument: Option<PathBuf>, env: &[(String, String)]) -> Result<PathBuf, ConfigError>`: the argument, else `LCP_CONFIG`, else `ConfigError::NoConfigFile`.
   - `pub fn load(path: &Path, env: &[(String, String)]) -> Result<Config, ConfigError>`: read the file (refused over 1 MiB: `TooLarge { key: "config" }`), then `load_from_str`. The apps pass `std::env::vars().collect::<Vec<_>>()`; tests pass their own list, so no test sets a process variable.
   - `pub fn load_from_str(text: &str, base: &Path, env: &[(String, String)]) -> Result<Config, ConfigError>`: parse into a `toml::Table`; apply the variables; deserialize the table into the raw structs (`Table::try_into`); then check and build the typed values. Relative paths in the file are resolved against `base` (the file's directory).
   - Variables: a fixed table in the module maps each overridable key to its variable and type: `LCP_` + the table path and key in upper case joined by `_` (`[database] url` → `LCP_DATABASE_URL`, `[server.rate_limit] per_minute` → `LCP_SERVER_RATE_LIMIT_PER_MINUTE`). Every scalar key of `service`, `publication_limits`, `database`, `storage`, `server`, `server.rate_limit` and `log`, plus `keys.current_kek`, is overridable; `server.admin_token_sha256` and `server.trusted_proxies` take a comma-separated list. `[[keys.kek]]` and `[[keys.signing]]` are not (documented). The value is typed by the table (string, integer, boolean, list); a value that does not parse is `InvalidVariable { name }`. A variable starting with `LCP_` that the table does not name, other than `LCP_CONFIG`, is `UnknownVariable { name }`: a mistyped override must not be ignored.
   - Checks, each failure naming the key (`ConfigError::Invalid { key, reason }`, `Missing { key }`, `Unsafe { key, reason }`), `reason` a fixed `&'static str`:
     - `service.public_base_url`: absolute `http` or `https` URL without query or fragment (check the prefix and characters by hand: no `?`, `#`, control characters or spaces); trailing `/` removed; `http` adds `ConfigWarning::InsecureBaseUrl`. `service.provider`: an absolute URI (has a scheme). `publication_redirect_base` the same rule as the base URL, `https` only.
     - `max_devices`, `device_retention_days`, `max_concurrent_publications`, `rendered_cache_entries`, `max_connections`, `sqlite_busy_timeout_seconds`, `request_timeout_seconds`, `per_minute`, `burst` at least 1; `device_retention_days` at most 36 500; every `publication_limits` value at least 1 and `max_xml_depth` at most `lcp_publication::limits::MAX_XML_DEPTH_CEILING`.
     - Database: exactly one of `url` and `url_file` (`Invalid { key: "database", reason: "set exactly one of url and url_file" }`); `url` holding a password (`scheme://user:secret@…`: a `:` in the userinfo before `@`) is `Unsafe { key: "database.url", reason: "holds a password; put the URL in database.url_file" }`; `url_file` is read with `read_secret_file` and trimmed of ASCII whitespace; `StoreOptions::engine` must accept the URL (`Invalid { key: "database.url", reason: "not a postgres or sqlite URL" }`). The error never holds the URL.
     - `keys.current_kek` is a valid `KeyId` and the id of one `[[keys.kek]]`; ids are unique; `keys.kek` is not empty (`Missing { key: "keys.kek" }`: AC7) and `keys.signing` holds at least one entry without `retired = true` (`Missing { key: "keys.signing" }`); `retired` defaults to `false`.
     - `[server]` absent: `api = None` (the CLI needs none; `lcp-api` refuses it, 06). Present: `reader_address` required; `admin_address` default `DEFAULT_ADMIN_ADDRESS`, a non-loopback one adds `ConfigWarning::AdminNotLoopback`; the two addresses differ (`Invalid { key: "server.admin_address", reason: "equals server.reader_address" }`); `admin_token_sha256` through `AdminTokens::from_hex_hashes`; `trusted_proxies` parse as `IpAddr`.
   - `pub fn read_secret_file(path: &Path, key: &'static str) -> Result<zeroize::Zeroizing<Vec<u8>>, ConfigError>`: open, then on the open file (`File::metadata`, so the checked file is the one read): a regular file (`Unsafe { key, reason: "not a regular file" }`), at most 1 MiB, and on Unix (`#[cfg(unix)]`, `std::os::unix::fs::PermissionsExt`) `mode & 0o077 == 0` else `Unsafe { key, reason: "readable or writable by group or others" }` (record 0010). Read into a `Zeroizing<Vec<u8>>`. An I/O failure is `Read { key }`, never the path's contents.
   - `pub fn load_sealing_keys(keys: &KeyFiles) -> Result<SealingKeys, ConfigError>`: each KEK file through `read_secret_file(.., "keys.kek.path")`, trimmed of ASCII whitespace, exactly 64 hex digits (`Invalid { key: "keys.kek.path", reason: "not 64 hex digits" }`, record 0024), `KeyEncryptionKey::new`; the current one first, the others retired; `SealingKeys::new`. Errors name the index: use `ConfigError::Kek { index, reason }`.
   - `pub struct Credentials { pub active: Vec<SigningCredential>, pub retired: Vec<SigningCredential> }` (in `settings.rs`; `Debug` prints the fingerprints only) and `pub fn load_credentials(keys: &KeyFiles, now: OffsetDateTime) -> Result<Credentials, ConfigError>`, in the settings' order: the certificate read with `std::fs::read` (public), the private key with `read_secret_file(.., "keys.signing.private_key")`. An active credential loads with `SigningCredential::from_pem_or_der(&certificate, &key, now)`: an expired or not-yet-valid one refuses the start (record 0010). A retired one loads at a time inside its own validity, so its expiry does not refuse it, without changing `lcp-crypto`: `lcp_crypto::signing::certificate_der(&certificate)`, `lcp_crypto::pki::certificate_validity(&der)?.clamp(now)`, then `from_pem_or_der(&certificate, &key, that time)` (every other check of `from_pem_or_der` still applies). A failure is `Credential { index, source: CredentialError }` (or `Invalid { key: "keys.signing.certificate", reason: "unreadable certificate" }` from the validity read). No active credential is `Missing { key: "keys.signing" }` (record 0025: at least one active credential valid at start-up).
   - `#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum ConfigError { NoConfigFile, Read { key: &'static str }, TooLarge { key: &'static str }, Syntax { line: Option<usize> }, Shape { line: Option<usize> }, UnknownVariable { name: String }, InvalidVariable { name: String }, Missing { key: &'static str }, Invalid { key: &'static str, reason: &'static str }, Unsafe { key: &'static str, reason: &'static str }, Kek { index: usize, reason: &'static str }, Credential { index: usize, #[source] source: CredentialError } }`. `Syntax` keeps only the line of `toml::de::Error::span` (computed from the byte offset), never its message, which can quote the file. `Shape` is a key the raw structs refuse (unknown key, wrong type) and also keeps only the line: probed, `toml` 1.2.3 reports a wrong type as `invalid type: string "secret-value", expected u32`, quoting the value, so no message of `toml` or serde is kept. Variable names are not secret; values never appear.
7. `docs/decisions/0024-service-configuration.md` (Status Accepted, today's date, decided under the delegated product-owner role, the record format of 0010): the file and the variable rule (D3); secrets as file paths, `database.url_file`, the refusal of a password in `database.url`; the KEK file format (64 hex digits, whitespace trimmed); the permission rule for the private key, the KEK files and `url_file`; unknown keys and unknown `LCP_` variables refused; the start-up refusals (this section's checks, 02's profile and storage checks, 06's `[server]` requirement); the defaults with their reasons (device cap 10: above the phone, tablet and computer of one reader with reinstalls, and a registration over it only fails registration, which reading systems must not let block reading, LSD-3.3-2; retention 30 days, record 0015; 120 requests per minute with a burst of 60 per address; cache 1000 licences; two publications processed at once; 30 s reader request timeout); the warnings (http base URL, LSD-2.1-5; admin listener off loopback); `retired` signing credentials (record 0025); the loader in `lcp_service::config`, amending record 0009's "`lcp-service` receives `Settings` and parses no file or variable" (plan E1: `Service::open` still reads none); PostgreSQL connections are not encrypted in this version (no `sqlx` TLS feature): run the database on the same host or a private network; recorded in the risk register.
8. `docs/decisions/0025-retired-signing-credentials.md` (format of record 0010; Status Accepted; decided during the unsupervised run, the product-owner role delegated; "Amends record 0010, Private key loading and Signing credential"). Context: credentials are checked at load time (`from_pem_or_der` refuses a certificate outside its validity), so once the only certificate valid at a licence's signing time (`updated`, else `issued`) has expired, the licence can no longer be rendered (`NoValidCredential`); a purchase is never updated, so it could never be served again (record 0020 left this to Phase 5). Decision: a signing credential may be marked `retired = true`; a retired credential loads even when its certificate has expired (loaded at a time inside its validity), is never preferred over an active one (the service tries the active credentials first and the retired ones only when no active one covers the licence: 04), and signs only licences whose signing time its validity covers, as `choose_credential` requires; new licences are signed with an active one; at least one active credential valid at start-up; `updated` is never moved to make a licence signable. With no configured credential covering a licence, record 0010 step 3 stands: refuse, 503 on the reader side. Consequences: a retired private key must still be protected like an active one (same file rule) for as long as licences it covers are served; a revoked or compromised certificate is removed from the settings, never retired (LCP-5.2.1-6: our certificate must not be revoked when we sign); a licence re-signed with a retired credential is the same bytes as before (rendering is deterministic, record 0010), so reading apps see no change; reading systems check the certificate at the signing time (LCP-5.5.1-4), which the retired certificate's validity covers. Alternatives rejected: moving `updated` to now and signing under step 2 (changes every affected licence and carries the LCP-5.2.1-5 conflict); storing signed licences (record 0010: nothing signed is stored). In `docs/decisions/0010-canonical-form-and-signing.md` add only the line `- Amended: 2026-12-26 by [record 0025](0025-retired-signing-credentials.md) (retired credentials load after expiry)` under its Date.
9. `docs/operations/configuration.md`: every key in a table (key, type, default, variable, meaning), the file-permission rule, an example file for SQLite and one for PostgreSQL, the start-up refusals and warnings. `docs/crates/lcp-service.md`: purpose and boundary (proposal Behaviour; plan E1, E2, E3), `## Settings and configuration`, `## Admin tokens`, then `## Publications`, `## Licences`, `## Lifecycle and maintenance`, each "Filled when built.". `docs/implementation/risk-register.md`: one row, PostgreSQL connections are not encrypted (record 0024).

## Tests

New:
- `crates/lcp-service/tests/config.rs` (file header of `docs/testing.md`; a helper writes files into a fresh directory under `std::env::temp_dir()` removed on drop, keys made by `lcp_test_support::certs::chain()`, key files `0o600` through `std::os::unix::fs::OpenOptionsExt`):
  - `loads_a_minimal_file`: the minimal file (`public_base_url`, `provider`, `database.url`, `storage.directory`, `keys`) gives the documented defaults, `api: None`, no warnings.
  - `variables_override_each_kind`: a string, an integer, a boolean and a list override, and `LCP_CONFIG` is accepted and ignored by `load_from_str`.
  - `refuses_unknown_key` and `refuses_unknown_variable` (`LCP_DATABSE_URL`), `refuses_invalid_variable` (`LCP_SERVICE_MAX_DEVICES=ten`).
  - One test per check of step 6 (missing required key, both or neither of `url` and `url_file`, password in `url`, non-URL base, base with a query, zero values, retention over the ceiling, unknown `current_kek`, duplicate KEK id, no KEK, no signing credential, equal addresses, bad token hash, bad proxy address), each matching the variant and its `key`.
  - `warns_on_http_base_and_open_admin`.
  - `key_file_readable_by_others_is_refused` (AC7): KEK file and private key at `0o644` and `0o640` → `Unsafe`; at `0o600` → loaded. `#[cfg(unix)]`.
  - `kek_file_must_be_64_hex_digits`: 63 digits, 65, non-hex, raw 32 bytes → `Kek { reason }`; 64 digits with a trailing newline → loaded.
  - `missing_kek_is_refused` (AC7): no `[[keys.kek]]` → `Missing { key: "keys.kek" }`; a listed file that does not exist → `Read`.
  - `credentials_load_and_refuse`: a valid chain loads as active; `chain_with` a provider expired yesterday → `Credential { source: Expired }` when active; a key of another chain → `KeyMismatch`, retired or not.
  - `retired_credentials` (record 0025): the expired provider with `retired = true` loads into `retired`, `is_valid_at` its old validity and not now; a retired credential whose key does not match is still refused; only retired entries → `Missing { key: "keys.signing" }`.
  - `errors_hold_no_secret`: for each refusal above built from a file holding a known secret (a database URL with a password, KEK digits, a private key PEM), the `Display` and `Debug` of the error and of `Config` hold none of those bytes.
  - `config_parser_never_panics` (`proptest`, 256 cases): arbitrary strings and arbitrary `LCP_` variables give `Ok` or `Err`.
- `crates/lcp-service/tests/auth.rs`: `verify` true for each of two configured tokens, false for another, empty, a 1 MiB string, the hash itself; `from_hex_hashes` refusals; `new_token` gives 64 hex digits whose SHA-256 is `sha256_hex` and which `verify` accepts once configured; `Debug` of `NewToken` and `AdminTokens` holds no token or hash.

Run (affected only):
- `cargo fmt -p lcp-service`
- `cargo clippy -p lcp-service --all-targets -- -D warnings`
- `cargo test -p lcp-service`

## Docs

- `docs/decisions/0024-service-configuration.md`, `0025-retired-signing-credentials.md`: created; record 0010: the Amended line.
- `docs/operations/configuration.md`: created.
- `docs/crates/lcp-service.md`: created.
- `docs/implementation/risk-register.md`: one row.

## Flags

New crate; new dependencies (`toml`, `subtle`, `lru`: reasons in the commit message from plan Dependencies); public crate API; product behaviour and security settings recorded in record 0024, and the credential rule in record 0025 (amending record 0010), under the delegated product-owner role.

## Manual checks

None.

## Notes

- Probed with `toml` 1.2.3 (`parse`, `serde`): `toml::from_str::<toml::Table>`, `Table::insert` and `Table::try_into::<T>()` work, so the variables are applied to the table before the typed deserialisation; `toml::de::Error::span()` gives the byte range used for `line`.
- Never put a path or a value read from a file into an error; tests check it.

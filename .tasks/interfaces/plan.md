# Plan: Service, HTTP API and CLI (Phase 5)

Proposal: [proposal.md](proposal.md)

## Approach

This task builds on `task/crypto-publication` (Phase 2), `task/licensing` (Phase 3) and `task/status-lifecycle` (Phase 4), which must all be merged into `main` before Execute starts (`progress.md`). The plan was written against the real code of `lcp-protocol`, `lcp-crypto`, `lcp-publication` and `lcp-test-support` (crypto-publication was merged into `main` while this plan was written, `ce385d1`; the items below were checked there), and against the APIs that `.tasks/licensing/` and `.tasks/status-lifecycle/` fix for `lcp-license` and `lcp-store`. On `task/licensing/integration`, sections 01 to 03 have landed (`cd598a9`): `lcp_crypto::pki` (`certificate_validity`, `Validity::clamp`, `CertificateCheck`), `lcp_license::{record, issue}` and `render::{render_license, choose_credential, RenderedLicense, CredentialChoice, RenderError}` match what this plan uses; `verify` was still being written there, and its `VerifyOptions { at, certificates, user_key, profiles, limits }` and `verify_license` already match (both deleted from `.tasks/` when those tasks complete; their records 0019 to 0023 and `docs/crates/lcp-license.md`, `docs/crates/lcp-store.md` remain). Every section starts by reading, on the integration tip, `Cargo.toml`, `docs/conventions.md`, `docs/testing.md`, the docs page of each crate it uses and the real code of every item it calls. If an item named here does not exist on the tip or has another signature, the section adapts when the change is mechanical (a renamed function, an extra argument) and stops and reports otherwise.

Items this plan relies on, by crate (signatures in the section plans):

- `lcp-crypto`: `secret::{ContentKey, UserKey}` (`UserKey::from_hex`, `from_base64`), `seal::{KeyEncryptionKey, KeyId}`, `signing::{SigningCredential, CredentialError}` (`from_pem_or_der(cert, key, at)` refuses a certificate outside its validity at `at`), `profile::{Profiles, BasicProfile, BASIC_PROFILE_URI}`, `hash::{sha256, Sha256}`, `random::fill`, `license_values::decrypt_content_key`, `pki::CertificateCheck`.
- `lcp-protocol`: `license::{LICENSE_MEDIA_TYPE, parse_license}`, `status::{STATUS_MEDIA_TYPE, Status, parse_status}`, `problem::{ProblemDetails, LsdProblem, PROBLEM_MEDIA_TYPE}` (`about_blank` only for 400, 401, 403, 404, 405, 409, 413, 414, 422, 429, 503), `timestamp::{Timestamp, parse_rfc3339}` (made public by status-lifecycle 05), `json::Limits`.
- `lcp-publication`: `protected::{PublicationFormat, ProtectedPublication}`, `epub::{protect, inspect, decrypt}`, `pdf::{protect, inspect, decrypt, PdfOptions, Cover, CoverType}`, `inspect::{inspect, Inspection}`, `limits::Limits`, `error::PublicationError` (`InputTooLarge` is 413, the other refusals 422, `Crypto` and `Io` are not refusals: record 0013, `docs/crates/lcp-publication.md`).
- `lcp-license`: `record::{LicenseRecord, LicenseId, LicenseKind, LoanTerms, Rights, PublicationLink}`, `issue::{IssueRequest, UserRequest, UserField, IssueSettings, IssueError}`, `render::{render_license, RenderedLicense, CredentialChoice, RenderError}`, `verify::{verify_license, VerifyOptions, VerificationReport}`, `lifecycle::{status_at, Interaction, Refusal, Client, ClientValue, Policy, Device, LicenseEvent}`, `transition::RenewRequest`, `interaction::{parse_query, QueryRefusal, InteractionQuery}`, `status_document::{render_status, status_url_template, StatusSettings}`.
- `lcp-store`: `store::{Store, Engine}`, `options::StoreOptions`, `schema::migrate`, `keys::SealingKeys`, `error::StoreError`, `publication::{PublicationKind, NewPublication, PublicationRecord}`, `license::Issued`, `transition::LicenseState`, `privacy::PurgeReport`, `admin::{Page, LicenseFilter, ResealReport, KeyUsage, MAX_PAGE}`, the `Store` methods of those modules, and its test helpers `tests/common/mod.rs` (`TestDb`, `on_both_engines!`).
- `lcp-test-support`: `certs::{chain, chain_with, shared_chain, ChainOptions, TestChain}`, `epub::EpubBuilder`, `pdf::sample_pdf`, `png::png_1x1`, `raw_zip::{RawZip, RawEntry}`, `postgres::{start, TestPostgres}` (feature `postgres`).

Four pieces are added. `lcp-store` gains one module, `files` (02): the file store of protected publications (temporary files in `incoming/`, synced, hard-linked into place so nothing is clobbered, stale ones swept at start). `lcp-service` (01, 02, 04, 05) holds every use case: typed settings, the configuration loader that both apps call (record 0024), the admin tokens, and `Service`, whose methods join the store, the file store, `lcp-publication` and `lcp-license`, cache rendered licences (record 0010), sign with active credentials before retired ones (record 0025) and map every failure to a typed `AdminError` or a `ReaderError` that carries its LSD Problem Details. `lcp-api` (06, 08, 09) serves the reader router (06) and the admin router (08, 09) on two listeners with Axum, with our own rate-limit and logging middleware, and OpenAPI from `utoipa`. `lcp-cli` (03, 07) is the `lcp` command over clap. The apps parse input, call one service method, and format the result; neither holds a rule of its own. Section 10 drives our server with EDRLab's `lcpchecker` in containers, and 11 documents and checks the local setup.

Independent references: the Readium licence and status schemas (by path from `crates/lcp-protocol/tests/fixtures/readium/schema/`, as licensing E7), `lcp_license::verify::verify_license` against the test chain's root for licences served over HTTP, RustCrypto `sha2` in tests for the publication `hash`, and in section 10 `lcpchecker` 2.1.0 built with the run's throwaway root (licensing E10).

### Public API (the contract later sections build on)

Modules are the API; no crate root re-exports anything. Public enums that may grow are `#[non_exhaustive]`; errors are `thiserror` enums whose messages name the setting, field or rule and never hold a secret, a licence id, a user value, a device value or a path's contents.

| Crate::module | Section | Items |
|---|---|---|
| `lcp_service::settings` | 01 | `ServiceSettings`, `ApiSettings`, `Credentials`, `RateLimit`, `LogSettings`, `LogFormat`, `LogLevel`, defaults |
| `lcp_service::config` | 01 | `Config`, `KeyFiles`, `KekFile`, `CredentialFiles`, `ConfigError`, `config_path`, `load`, `load_from_str`, `read_secret_file`, `load_sealing_keys`, `load_credentials`, `open_service` (body filled by 02) |
| `lcp_service::auth` | 01 | `AdminTokens`, `NewToken`, `new_token`, `AuthError` |
| `lcp_store::files` | 02 | `FileStore`, `IncomingFile`, `FileStoreError`, `new_file_key` |
| `lcp_service::service` | 02 | `Service`, `ServiceParts`, `StartError`, `Readiness`, `Check`, `CredentialReadiness` |
| `lcp_service::error` | 02 | `AdminError`, `Resource`, `ConflictReason`, `ReaderError` |
| `lcp_service::publications` | 02 | `AddPublication`, `PublicationSource`, `IncomingPublication`, `CoverInput`, `PublicationAdded`, `PublicationDelivery`, `detect_format`, `Service::{incoming, add_publication, publication, publication_by_reference, list_publications, withdraw_publication, publication_delivery}` |
| `lcp_service::licences` | 04 | `IssueLicense`, `KindRequest`, `IssuedLicense`, `RenderedDocument`, `LicenseView`, `Service::{issue_license, license, license_by_reference, list_licenses, license_document, fresh_license}` |
| `lcp_service::lifecycle` | 05 | `StatusView`, `AdminStatus`, `RotationReport`, `Service::{status_document, register, renew, return_license, license_status, admin_renew, admin_return, revoke, cancel, erase_user, purge, rotate_keys, key_usage}` |
| `lcp_cli` | 03 | `run(Profiles) -> ExitCode` |
| `lcp_api::serve` | 06 | `run(Profiles) -> ExitCode`, `reader_router`, `admin_router` (filled by 08, 09), `Server`, `ServeError`, `init_logging`, `log_start` |
| `lcp_api::openapi` | 06, 08 | `json()` (06 a stub), `document()` (08) |

### Dependencies

Versions, licences and advisories read from crates.io and the RustSec advisory database (commit `bc59f0e1a3b483937cc168f612e1fee83e0216ec`, 2026-12-24) on 2026-12-26; the APIs marked probed were exercised with throwaway code on rustc 1.101.0 (two routers, `MatchedPath` in a middleware, `ConnectInfo` and `MockConnectInfo`, a keyed `governor` limiter with a trusted-proxy header, a 414 on a long query, a streamed upload refused at 413, 405 with `Allow` on a real listener, `utoipa-axum` `OpenApiRouter::nest` prefixing the paths of the document, a bearer security scheme added by a `Modify`, `toml` with `deny_unknown_fields`, clap nested subcommands, a JSON `tracing` subscriber writing into a buffer, `lru`).

| Crate | Version, features | Licence | Kind, added by | Why; advisories |
|---|---|---|---|---|
| `toml` | 1.2.3, `default-features = false`, `parse`, `serde` | MIT OR Apache-2.0 | normal, `lcp-service` (01) | The configuration file (record 0009, proposal D3). None. Probed. |
| `serde` (existing row) | `derive` enabled per crate | MIT OR Apache-2.0 | normal, `lcp-service` (01), `lcp-api` (06) | Typed TOML in the loader, JSON bodies of the admin API. Already in the workspace without `derive`; the feature is added in the crates' own `Cargo.toml`, not the workspace row. |
| `subtle` | 2.6.1 | BSD-3-Clause | normal, `lcp-service` (01) | Constant-time comparison of token hashes (record 0015). None. Stable; last release 2024-06, widely depended on. |
| `lru` | 0.19.2 | MIT | normal, `lcp-service` (01) | Bounded cache of rendered licences (record 0010). RUSTSEC-2021-0130, 2026-0002, 2026-0253 (unsound), all patched by 0.18.2. Probed. |
| `tokio` (existing row, status-lifecycle 02) | features per crate: `rt`, `sync` (service); `rt-multi-thread`, `net`, `signal`, `macros`, `fs`, `time` (api); `rt`, `macros` (cli) | MIT | normal, 01, 03, 06 | `spawn_blocking` for publication processing and the bounded number of uploads (record 0013); the runtime of the apps. Seven advisories, all patched by 1.55.0. |
| `clap` | 4.6.10, `derive` | MIT OR Apache-2.0 | normal, `lcp-cli` (03), `lcp-api` (06) | Commands and options (record 0009). None. Probed. |
| `axum` | 0.8.9, `default-features = false`, `http1`, `tokio`, `json`, `matched-path` | MIT | normal, `lcp-api` (06) | Routers (record 0009). `axum-core` RUSTSEC-2022-0055 closed. HTTP/1 only (E9). Probed. |
| `tower` | 0.5.3, `util` | MIT | normal and dev, `lcp-api` (06) | `ServiceExt::oneshot` in tests, layers. None. |
| `tower-http` | 0.7.1, `default-features = false`, `fs`, `catch-panic` | MIT | normal, `lcp-api` (06) | `ServeFile` for publications (Range and HEAD handled, `Content-Type` set by us), a panic answered as a `server` problem without its message. RUSTSEC-2021-0135, 2022-0043 closed. |
| `http-body-util` | 0.1.5 | MIT | normal, `lcp-api` (06) | `BodyExt::frame` to stream an upload. None; already in the tree through `axum`. |
| `governor` | 0.10.4, `default-features = false`, `std`, `dashmap`, `quanta` | MIT | normal, `lcp-api` (06) | Per-address rate limits (record 0015), under our own middleware so the trusted-proxy rule is ours (E7). None; `dashmap` 6.2.1 resolved, past RUSTSEC-2022-0002. Probed. `tower_governor` 0.8.0 (no release since 2025-08) trusts forwarding headers through its own extractors and is not used. |
| `tracing` | 0.1.45 | MIT | normal, `lcp-api` (06) | Logging in the server only (`docs/conventions.md`: libraries emit no logs). RUSTSEC-2023-0078 closed. |
| `tracing-subscriber` | 0.3.24, `default-features = false`, `fmt`, `std`, `json` | MIT | normal, `lcp-api` (06) | Text or JSON logs to standard error, ANSI off. RUSTSEC-2025-0055 (ANSI escapes from user input) closed from 0.3.20; ANSI is also off. Probed. |
| `utoipa` | 6.0.0, `macros` | MIT OR Apache-2.0 | normal, `lcp-api` (08) | OpenAPI from the code (proposal D4). None. Probed. |
| `utoipa-axum` | 0.3.0 | MIT OR Apache-2.0 | normal, `lcp-api` (08) | Routes and their OpenAPI paths from one declaration, `nest` prefixing paths. None. Probed. |
| `sha2` (existing row) | | MIT OR Apache-2.0 | dev, `lcp-api` (06) | Independent `hash` of a served publication. Already in the workspace. |

Reused: `lcp-crypto`, `lcp-protocol`, `lcp-publication` (01 adds its workspace path row; Phase 2 left it out), `lcp-license`, `lcp-store`, `lcp-test-support` (dev, feature `postgres` where PostgreSQL is used), `thiserror`, `time`, `hex`, `base64`, `zeroize`, `serde_json`; dev `jsonschema`, `proptest`. No section adds a database driver; only `lcp-api` takes an HTTP crate.

## Engineering decisions

| # | Decision | Reason |
|---|---|---|
| E1 | The configuration loader lives in `lcp_service::config`: it reads the TOML file, applies `LCP_` variables, reads the key files with their permission check and builds the typed values. `Service::open` takes typed `ServiceParts` and reads nothing, so an embedding application can skip the loader. Record 0024 amends record 0009 on this point. | Both apps need the same parsing, the same start-up checks (AC7) and the same key loading; `lcp-cli` may not depend on `lcp-api` (Axum stays out of the CLI) and a tenth crate would change the crate set for a module. |
| E2 | `lcp-service` emits no log. Every outcome an operator must see (a licence signed under record 0010 step 2 or by a retired credential, a certificate's days to expiry) is a field of the returned value, and `lcp-api` logs it. | `docs/conventions.md`, Logging: libraries emit no logs. |
| E3 | `lcp-service` is async (the store is) and runs publication protection and file hashing in `tokio::task::spawn_blocking` behind a semaphore of `max_concurrent_publications` permits; an upload takes its permit before its body is written to disk (`Service::incoming`). | Architecture proposal, Publication processing; record 0013. |
| E4 | The publication's format is decided by its first bytes (`%PDF-` is a PDF, `PK\x03\x04` an EPUB), not by `Content-Type` or the file name; anything else is a 422 `publication-rejected`. | `lcp_publication::inspect` reads only ZIPs; one rule for the API and the CLI. |
| E5 | Rendered licences are cached in `lcp_service` in an `lru::LruCache` behind a `std::sync::Mutex`, keyed by licence id, profile and record `version`, sized by `rendered_cache_entries`. A fingerprint that differs from the stored one is written with `Store::record_certificate` after the render. | Record 0010, Rendered-licence cache; status-lifecycle 08 leaves `record_certificate` to the caller. |
| E6 | `lcp-service` builds the licence's links from `public_base_url`: `publication` is `{base}/publications/{publication_id}` (media type from the publication kind, `length` and `hash` from its record), `status` is `status_url_template(&StatusSettings { base_url })`. The redirect base of record 0015 changes only what that route answers. | Record 0011, Delivery: the link describes exactly the stored bytes, which never change. |
| E7 | Rate limiting is our own Axum middleware over a keyed `governor::RateLimiter<IpAddr>`: the client address is the connection's, or, when the connection comes from a trusted proxy, the right-most address of `X-Forwarded-For` that is not itself a trusted proxy. The keyed state is pruned with `retain_recent` inside the middleware when it holds more than 100 000 keys; no background task. | Record 0015 (trusted proxy); record 0009 (no background tasks in `lcp-api`). |
| E8 | The licence id and the query string never reach a log: the request log has the method, the route template from `MatchedPath` (or `unmatched`), the status and the duration; handlers log only fixed text plus record version and certificate fingerprint. | Record 0015; architecture proposal, Zeroising and keeping secrets out of logs. |
| E9 | `lcp-api` serves HTTP/1.1 only (`axum` feature `http1`); TLS, HTTP/2 and connection-level timeouts are the reverse proxy's. A request timeout (our middleware over `tokio::time::timeout`, 30 s by default, answered 503) bounds reader requests; uploads have none. | Proposal, Out: TLS termination; `axum::serve` sets no header-read timeout (read in `axum` 0.8.9 `serve/mod.rs`), so a slow client is the proxy's to cut; recorded in the risk register. |
| E10 | Admin JSON bodies are `serde` structs with `deny_unknown_fields` (serde refuses a duplicate field on its own), at most 64 KiB; they live in `lcp-api` with `utoipa::ToSchema`. The CLI prints its own text. | The service returns typed values; the shapes are the API's contract (record 0027). |
| E11 | Service tests, API tests and CLI tests that touch storage run on SQLite files and on PostgreSQL through an `on_both_engines!` macro of each crate's `tests/common/mod.rs`, written like `lcp-store`'s, with the database made by `lcp_store::schema::migrate`. | `AGENTS.md`, Definition of done. |
| E12 | API tests drive the routers in process with `tower::ServiceExt::oneshot` and `MockConnectInfo`; one test per listener binds `127.0.0.1:0` to check what only a socket shows (two listeners, 405 with `Allow`). | Fast, no port clash; probed. |
| E13 | The OpenAPI snapshot is `crates/lcp-api/openapi.json`, written by `lcp-api openapi`; `.agents/scripts/regen-openapi.sh` rewrites it and `crates/lcp-api/tests/openapi.rs` fails when it differs from `lcp_api::openapi::document()`. It describes the routes under `/admin/v1`; `/health`, `/ready` and the reader routes are documented in `docs/crates/lcp-api.md` (the reader routes are the LSD and LCP specifications'). | `AGENTS.md`, Testing; proposal: the operator's platform integrates over the admin API. |
| E14 | Section 10 builds our Linux binaries and runs them in containers on a private Docker network with `lcpchecker`, never on a published host port. | Portable across Docker hosts; nothing binds outside `127.0.0.1`. |
| E15 | Only one section changes `Cargo.lock` at a time: 01, then 03, then 06, then 08; 02, 04, 05, 07, 09, 10 and 11 add no dependency. | Parallel sections own disjoint files. |

## Sections

| # | Section | Area | After | Covers | Est. lines |
|---|---|---|---|---|---|
| 01 | [service-config](01-service-config/plan.md) | `lcp-service`, workspace, records 0024 and 0025, docs | - | AC7, AC6 (secrets from files) | 850 |
| 02 | [service-publications](02-service-publications/plan.md) | `lcp-store` (`files`), `lcp-service` | 01 | AC1, AC4, AC7 | 800 |
| 03 | [cli-offline](03-cli-offline/plan.md) | `lcp-cli`, workspace | 01, 02 | AC6 | 750 |
| 04 | [service-licences](04-service-licences/plan.md) | `lcp-service` | 02 | AC1, AC2 | 650 |
| 05 | [service-lifecycle](05-service-lifecycle/plan.md) | `lcp-service` | 04 | AC1, AC2 | 750 |
| 06 | [api-reader](06-api-reader/plan.md) | `lcp-api`, workspace, record 0026, docs | 05 | AC2, AC3, AC4, AC8 | 850 |
| 07 | [cli-admin](07-cli-admin/plan.md) | `lcp-cli` | 03, 05 | AC1, AC6 | 700 |
| 08 | [api-admin-publications](08-api-admin-publications/plan.md) | `lcp-api`, workspace, record 0027, OpenAPI | 06 | AC1, AC3, AC4, AC5 | 800 |
| 09 | [api-admin-licences](09-api-admin-licences/plan.md) | `lcp-api`, OpenAPI | 08 | AC1, AC2, AC5, AC8 | 800 |
| 10 | [interop-server](10-interop-server/plan.md) | ops, `lcp-api` tests, docs | 07, 09 | AC10 | 600 |
| 11 | [local-setup](11-local-setup/plan.md) | ops, docs, README | 07, 09 | AC9 | 450 |

## Waves

- Wave 1: 01
- Wave 2: 02 (after 01)
- Wave 3: 03 (after 01, 02), 04 (after 02)
- Wave 4: 05 (after 04)
- Wave 5: 06 (after 05), 07 (after 03, 05)
- Wave 6: 08 (after 06)
- Wave 7: 09 (after 08)
- Wave 8: 10, 11 (after 07, 09)

## Shared files

| File | Sections, in order | Rule |
|---|---|---|
| `Cargo.toml` (workspace) | 01, 03, 06, 08 | 01 adds `toml`, `subtle`, `lru` and the path rows `lcp-publication`, `lcp-store`, `lcp-service` (and `lcp-license` if missing); 03 adds `clap`; 06 adds `axum`, `tower`, `tower-http`, `http-body-util`, `governor`, `tracing`, `tracing-subscriber`; 08 adds `utoipa`, `utoipa-axum`. Nobody else touches it. |
| `Cargo.lock` | 01, 03, 06, 08 | Regenerated by cargo; committed. Never `cargo update`. |
| `crates/lcp-service/Cargo.toml` | 01 | Declares every dependency and dev-dependency 02, 04 and 05 use. |
| `crates/lcp-service/src/lib.rs` | 01 | Declares `settings`, `config`, `auth`, `error`, `service`, `publications`, `licences`, `lifecycle`; `error.rs`, `service.rs`, `publications.rs`, `licences.rs`, `lifecycle.rs` start as a `//!` line. |
| `crates/lcp-service/src/config.rs` | 01, 02 | 01 writes it without `open_service`; 02 appends `open_service` at the end of the file (one hunk). |
| `crates/lcp-service/src/error.rs`, `publications.rs` | 01, 02 | 01 creates each with a `//!` line; 02 replaces them; 04 and 05 use `error.rs` unchanged. |
| `crates/lcp-service/src/service.rs` | 01, 02, 04 | 01 creates it with a `//!` line; 02 replaces it; 04 adds the cache field to `Inner` and its construction in `open` (one hunk each). |
| `crates/lcp-service/src/licences.rs` | 01, 04 | 01 creates it with a `//!` line; 04 replaces it. |
| `crates/lcp-service/src/lifecycle.rs` | 01, 05 | 01 creates it with a `//!` line; 05 replaces it. |
| `crates/lcp-service/tests/common/mod.rs` | 02, 04 | 02 creates it; 04 adds the licensing helpers at its end; 05 uses it unchanged. |
| `crates/lcp-store/src/lib.rs` | 02 | Adds `pub mod files;`; nothing else. |
| `docs/crates/lcp-store.md` | 02 | Adds `## Publication files`. |
| `docs/crates/lcp-service.md` | 01, 02, 04, 05, 11 | 01 creates it with `## Publications`, `## Licences`, `## Lifecycle and maintenance` reading "Filled when built."; 02, 04, 05 each replace the line under their heading; 11 reconciles. |
| `docs/operations/configuration.md` | 01, 06, 08, 11 | 01 creates it (every setting, variable, start-up check); 06 adds `## Behind a reverse proxy` and `## Logs`; 08 adds `## Admin tokens` and `## Supervision and PDF uploads`; 11 reconciles. |
| `crates/lcp-cli/src/cli.rs`, `src/lib.rs` | 03 | The whole command tree (`user erase` included) and dispatch; 07 implements the handlers in `src/admin.rs` only. |
| `crates/lcp-cli/src/admin.rs` | 03, 07 | 03 creates it with `pub(crate) async fn run(..)` answering every admin command with "not built"; 07 replaces it. |
| `crates/lcp-cli/tests/common/mod.rs` | 03, 07 | 03 creates it; 07 appends database helpers. |
| `docs/crates/lcp-cli.md` | 03, 07, 11 | 03 creates it with `## Commands with a database` reading "Filled when built."; 07 replaces that line; 11 reconciles. |
| `crates/lcp-api/src/lib.rs` | 06 | Declares `pub mod openapi`, `pub mod serve` and the private `admin`, `health`, `middleware`, `problem`, `reader`; nobody else touches it. |
| `crates/lcp-api/src/admin/mod.rs` | 06, 08 | 06 creates it with an `admin_router` that serves only the 404 fallback; 08 replaces it, declaring `auth`, `dto`, `publications`, `licences` and merging `publications::routes()` and `licences::routes()`. 09 does not touch it. |
| `crates/lcp-api/src/admin/licences.rs` | 08, 09 | 08 creates it with an empty `routes()`; 09 replaces it. |
| `crates/lcp-api/src/openapi.rs` | 06, 08 | 06 creates it with a `//!` line; 08 replaces it. |
| `crates/lcp-api/openapi.json` | 08, 09 | Regenerated by `.agents/scripts/regen-openapi.sh`, never edited by hand. |
| `crates/lcp-api/tests/common/mod.rs` | 06, 08 | 06 creates it; 08 appends admin helpers; 09 uses it unchanged; 10's `interop.rs` does not use it. |
| `crates/lcp-api/Cargo.toml` | 06, 08 | 06 creates it; 08 adds `utoipa`, `utoipa-axum`. |
| `docs/crates/lcp-api.md` | 06, 08, 09, 11 | 06 creates it with `## Admin API` reading "Filled when built."; 08 replaces that line with the page's admin part and a `### Licences` heading reading "Filled when built."; 09 replaces that line; 11 reconciles. |
| `docs/testing.md` | 02, 10 | 02 adds `## Service, API and CLI tests`; 10 adds the server script to `## Interoperability`. |
| `docs/implementation/interoperability.md`, `docs/implementation/compatibility-matrix.md` | 10 | `## Server`; one sentence under `### Test tools`. |
| `docs/implementation/risk-register.md` | 01, 06, 08 | 01: PostgreSQL connections are not encrypted; 06: slow clients and per-instance rate limits rely on the proxy; 08: a hostile PDF aborts the process. |
| `docs/decisions/0024-*.md`, `0025-*.md`, `0026-*.md`, `0027-*.md` | 01, 01, 06, 08 | One record each, written whole by its section. |
| `docs/decisions/0010-canonical-form-and-signing.md` | 01 | The `Amended` line for record 0025 only. |
| `.tasks/interfaces/proposal.md` | none | Decisions rows D5 to D8 were added with this plan. |
| `README.md`, `.gitignore` | 11 | |

## Risks

- `task/status-lifecycle` or `task/licensing` may land APIs that differ from their plans (`Store` method signatures, `StoreError` variants, `IssueRequest` fields): every section reads the tip first and stops on a change that is not mechanical.
- `axum` 0.8, `utoipa` 6 and `utoipa-axum` 0.3 behaved as probed; macro expansions may trip `missing_docs` or Clippy's deny list. Where one misfires, `#[allow]` at the narrowest scope with the reason in the commit message (`AGENTS.md`).
- PostgreSQL tests need Docker. Without it, a section runs the `sqlite::` tests and `--no-run` builds, and names the PostgreSQL tests not run (`AGENTS.md`).
- `lcpchecker` level 2 to 4 messages are not documented beyond `docs/checker.md` of the clone: section 10 records what it logs, passes and fails, and classifies only after seeing the output (AC10 accepts recorded failures).
- No reading app is tried: the compatibility matrix claims nothing new. A licence signed with a throwaway root opens in none.
- Rate-limit counters are per instance and the defaults of record 0024 are a guess at reading-app traffic; the operator tunes them.
- A crafted PDF can overflow the stack in `lopdf` and abort the process (record 0018). This task does not isolate the parser (the hardening proposal on `main`, `.tasks/hardening/proposal.md`, does): 02 sweeps stale incoming files at start, and 08 records the limit in record 0027 and documents supervision and adding untrusted PDFs with `lcp publication add`.

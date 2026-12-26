# 06: lcp-api: server, middleware and the reader-facing routes

After: 05

## Goal

Create `lcp-api`: the `lcp-api` binary and `run(Profiles)`, which loads the configuration, refuses unsafe settings, opens the service and serves two routers on two listeners with graceful shutdown; the middleware every route goes through (request log with the route template only, panic and timeout answers, size limits, per-address rate limits with the trusted-proxy rule); and the reader router: the LSD routes, the fresh licence, the publications and `/health` (`/ready` is on the admin listener only). The admin router serves only a 404 until 08. Write record 0026.

## Acceptance criteria

- AC2: "Over HTTP: issue, fetch status, register, renew, fetch the fresh licence, return; statuses, problem types and schemas are right and the licences verify." Here: the reader half over HTTP (the licence is issued through the service; 09 issues it over the admin API).
- AC3: "Admin routes refuse a missing or wrong token and do not exist on the reader listener." Here: the second half.
- AC4: "Oversized bodies, queries and publications, hostile publications and excess request rates are refused with the documented codes." Here: bodies (413), queries (414) and rates (429) on the reader listener.
- AC7: at the binary: the start-up refusals of 01 and 02 end the process with a message naming the setting.
- Proposal, Behaviour: "Reader routes are rate limited per client address, honouring a forwarding header only from a trusted proxy, and refuse oversized requests." "Logs never hold a secret, a licence id or personal data."

## Specification

- LSD §2.1 (LSD-2.1-4, LSD-2.1-7): the Status Document needs no authentication and is served as `application/vnd.readium.license.status.v1.0+json`; LSD analysis, What these apps need: served whatever the `Accept` header.
- LSD §3.3 to §3.5: `POST /lsd/{license_id}/register`, `PUT /lsd/{license_id}/renew`, `PUT /lsd/{license_id}/return` with the query of the templates `{?id,name}` and `{?end,id,name}` (the link URLs of status-lifecycle 06); success is 200 with the updated Status Document.
- LSD §3.1 (LSD-3.1-1, LSD-3.1-2) and RFC 9457: errors are `application/problem+json` (`PROBLEM_MEDIA_TYPE`); Thorium reads a problem body only with that type (LSD analysis).
- LSD analysis, Hostile input, and record 0014, Requests (OD-70): a body over 4 KiB is 413 and is never parsed; a query over 8 KiB is 414; a wrong method is 405 with `Allow` and changes nothing.
- LSD-2.5-8, LSD-2.5-10, record 0015 (ARCH-6): the fresh licence at `GET /licenses/{license_id}`, no authentication, `application/vnd.readium.lcp.license.v1.0+json` (LCP-3.2-4); record 0010: `503` when no credential can sign.
- LCP-3.5-12, record 0015 (ARCH-7): the publication at `GET /publications/{publication_id}`, or a redirect to the operator's storage when a base URL is set; content type `application/epub+zip` or `application/pdf+lcp` (LCP for PDF, Revision 2).
- Record 0015: the admin and reader listeners are separate, the admin address defaults to loopback; rate limits per client address, the forwarding header honoured only from a trusted proxy, counters in memory per instance; the licence id is never logged, LSD query strings are never logged. Architecture proposal, Zeroising and keeping secrets out of logs: request logs record the route template, not the path.
- Record 0009: no background task in `lcp-api`; record 0010: certificate days to expiry in the readiness endpoint and the start-up log.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `axum = { version = "0.8.9", default-features = false, features = ["http1", "tokio", "json", "matched-path"] }`, `tower = { version = "0.5.3", features = ["util"] }`, `tower-http = { version = "0.7.1", default-features = false, features = ["fs", "catch-panic"] }`, `http-body-util = "0.1.5"`, `governor = { version = "0.10.4", default-features = false, features = ["std", "dashmap", "quanta"] }`, `tracing = "0.1.45"`, `tracing-subscriber = { version = "0.3.24", default-features = false, features = ["fmt", "std", "json"] }`
- `Cargo.lock`: regenerated
- `crates/lcp-api/Cargo.toml`: create (`[[bin]] name = "lcp-api"`)
- `crates/lcp-api/src/lib.rs`, `main.rs`, `serve.rs`, `middleware.rs`, `problem.rs`, `reader.rs`, `health.rs`: create
- `crates/lcp-api/src/admin/mod.rs`: create (404 only, step 9)
- `crates/lcp-api/src/openapi.rs`: create (step 9)
- `crates/lcp-api/tests/common/mod.rs`, `tests/reader.rs`, `tests/limits.rs`, `tests/listeners.rs`, `tests/start.rs`: create
- `docs/decisions/0026-reader-facing-http.md`: create
- `docs/crates/lcp-api.md`: create
- `docs/operations/configuration.md`: modify, add `## Behind a reverse proxy` and `## Logs`
- `docs/conventions.md`: modify, `## Logging`: what `lcp-api` logs and never logs
- `docs/implementation/risk-register.md`: modify, two rows

Must not touch:
- `crates/lcp-service/**`: a missing service item is reported, not added.

## Steps

1. Read the `lcp-service` code (`config`, `settings`, `service`, `error`, `publications`, `licences`, `lifecycle`), `crates/lcp-protocol/src/problem.rs`, records 0014, 0015, 0024 and the probe facts in plan Dependencies.
2. `crates/lcp-api/Cargo.toml`: `[lints] workspace = true`; normal: `lcp-service`, `lcp-protocol`, `lcp-license`, `lcp-crypto`, `lcp-store`, `axum`, `tower`, `tower-http`, `http-body-util`, `governor`, `tracing`, `tracing-subscriber`, `tokio = { workspace = true, features = ["rt-multi-thread", "net", "signal", "macros", "fs", "time"] }`, `clap`, `serde = { workspace = true, features = ["derive"] }`, `serde_json`, `hex`, `time`, `thiserror`; dev: `lcp-test-support = { workspace = true, features = ["postgres"] }`, `sha2`, `jsonschema`, `proptest`.
3. `src/lib.rs`: crate rustdoc (a thin app: parse, call one service method, format), `#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]`, `pub mod openapi; pub mod serve;` and the private `mod admin; mod health; mod middleware; mod problem; mod reader;`. No re-exports: callers use `lcp_api::serve::run`.
4. `src/serve.rs`:
   - `pub fn run(profiles: Profiles) -> ExitCode`: `#[derive(clap::Parser)] struct Args { #[arg(long)] config: Option<PathBuf>, #[command(subcommand)] command: Option<Sub> }`, `enum Sub { Openapi }`; `openapi` prints `crate::openapi::json()` and exits 0; otherwise build a multi-thread runtime and `serve_until_signal`. Exit 1 with one `lcp-api: <message>` line on standard error for every start failure: `config_path`, `load`, `api: None` ("the configuration has no [server] table"), `open_service` (its `Display`, which names the setting: 01, 02), a bind failure (naming which listener).
   - `pub fn reader_router(service: Service, settings: &ApiSettings) -> Router` and `pub fn admin_router(service: Service, settings: &ApiSettings) -> Router` (the latter from `admin::router`).
   - `pub struct Server { reader: TcpListener, admin: TcpListener, … }` with `pub async fn bind(config: &Config, profiles: Profiles) -> Result<Server, ServeError>`, `pub fn reader_address(&self) -> SocketAddr`, `pub fn admin_address(&self) -> SocketAddr`, `pub async fn run(self, shutdown: impl Future<Output = ()> + Send + 'static) -> Result<(), ServeError>`: both routers through `axum::serve(listener, router.into_make_service_with_connect_info::<SocketAddr>()).with_graceful_shutdown(..)`, joined; a `tokio::sync::watch` channel fans the shutdown out to both; `Service::close` at the end. `serve_until_signal` uses `tokio::signal::ctrl_c` and, on Unix, `SIGTERM`.
   - `pub fn log_start(config: &Config, readiness: &Readiness)` emits the start-up lines below (public so 09's log test can call it).
   - Logging: `pub fn init_logging(settings: &LogSettings)`: `tracing_subscriber::fmt()` with `with_ansi(false)`, standard error, text or `json()`, a `tracing_subscriber::filter::Targets` of `lcp_api` at the configured level and every other target at `WARN`; set once as the global default. Start-up lines: both addresses, each `ConfigWarning`, the current KEK id and the retired ones, each credential's fingerprint and days left (from `Service::readiness`), never the database URL or a path's contents.
5. `src/problem.rs`: `pub(crate) fn problem(status: u16, details: &ProblemDetails) -> Response` (status, `Content-Type: application/problem+json`, `Cache-Control: no-store`, body `details.to_json_bytes()`); `pub(crate) fn about_blank(status: u16) -> Response` (falls back to the `server` type at 500 when `about_blank` has no entry for the code); `impl IntoResponse` for a local wrapper of `ReaderError`.
6. `src/middleware.rs`, each an `axum::middleware::from_fn` or `from_fn_with_state` function added with `Router::layer` so `MatchedPath` is set (probed):
   - `log_requests`: after the inner service, `tracing::info!(method, route, status, duration_ms)` where `route` is `MatchedPath::as_str()` or `"unmatched"`; nothing from the path, query, headers or body (plan E8).
   - `catch_panic`: `tower_http::catch_panic::CatchPanicLayer::custom` answering the `server` problem at 500 and dropping the panic payload (it is never logged).
   - `request_timeout(duration)`: `tokio::time::timeout` around the inner call; elapsed → the `server` problem at 503. Reader router only (plan E9).
   - `reader_limits`: a query longer than `lcp_license::interaction::MAX_QUERY_BYTES` → 414 `about:blank`; a `Content-Length` over 4096 → 413 `about:blank`.
   - `rate_limit`: state `Arc<RateLimiter<IpAddr, DefaultKeyedStateStore<IpAddr>, DefaultClock>>` built from `Quota::per_minute(per_minute).allow_burst(burst)`, the trusted proxies and an `AtomicU64` holding the last prune time; the key is `rate_key(client_address(peer, headers, trusted))`; when `limiter.len() > 100_000` and the last prune is at least 60 s old (compare-and-swap on the atomic, so one request prunes and the others go on), `retain_recent()` then `shrink_to_fit()` (plan E7: at most one prune a minute, so a flood of new keys cannot make every request walk the map); refused → 429 `about:blank` with `Retry-After` in whole seconds, at least 1, from the `NotUntil`. Applied to every reader route but `/health`.
   - `pub(crate) fn rate_key(address: IpAddr) -> IpAddr`: an IPv4 address as it is; an IPv4-mapped IPv6 address (`::ffff:a.b.c.d`) as its IPv4 address; any other IPv6 address with its last 64 bits zeroed (its /64), since one subscriber usually holds a whole /64 and would otherwise get a fresh bucket per address (record 0026).
   - `pub(crate) fn client_address(peer: SocketAddr, headers: &HeaderMap, trusted: &[IpAddr]) -> IpAddr`: the peer's address (an IPv4-mapped IPv6 address unmapped) unless it is trusted; then take every `X-Forwarded-For` header value in order, split on `,`, trim, and walk from the right, skipping addresses in `trusted`; the first that parses as an `IpAddr` and is not trusted (compared after unmapping IPv4-mapped addresses) is the client; a value that does not parse stops the walk and the peer's address is used; no usable value → the peer's address. Header values that are not visible ASCII are ignored.
7. `src/reader.rs` (each handler parses nothing itself beyond taking the path segment and the raw query, and calls one service method):
   - `GET /lsd/{license_id}` → `status_document`; `POST /lsd/{license_id}/register`, `PUT /lsd/{license_id}/renew`, `PUT /lsd/{license_id}/return` → the interaction with `uri.query()`. Interaction handlers first drain the body with `axum::body::to_bytes(body, 4096)`; an error → 413 `about:blank` (covers bodies sent without `Content-Length`); the bytes are dropped unread.
   - `GET /licenses/{license_id}` → `fresh_license`; a `RenderedDocument` with `credential: UpdatedOnly` logs `tracing::warn!(version, certificate_sha256 = hex, "licence signed with a certificate not valid at its issue time")`, and `retired: true` logs `tracing::info!(version, certificate_sha256 = hex, "licence signed with a retired credential")` (record 0010, record 0025; never the licence id).
   - `GET /publications/{publication_id}` → `publication_delivery`; `Redirect` → 302 with `Location`; `File` → `tower_http::services::ServeFile::new(path).try_call(request)` and then set `Content-Type` to the record's media type (handles `HEAD` and `Range`); a missing file → 500 `server`.
   - Successes of the LSD and licence routes carry their media type and `Cache-Control: no-store`; failures `problem(error.status(), error.problem())`.
   - The fallback is 404 `about:blank`. A wrong method: `Router::method_not_allowed_fallback` answers 405 `about:blank` as `application/problem+json`; probed in `axum` 0.8.9, the `Allow` header that axum computes is kept beside the custom body.
8. `src/health.rs`: `GET /health` → 200 `{"status":"ok"}` (both routers); `GET /ready` (admin router only: it names certificate fingerprints, expiry and dependency state, which the public listener need not tell) → `Service::readiness(now)`: 200 when ready, else 503, body `{"status":"ready"|"not ready","database":"ok"|"failed","files":"ok"|"failed","credentials":[{"certificate_sha256":hex,"not_after":RFC 3339,"days_left":n}]}`, `Cache-Control: no-store`.
9. `src/admin/mod.rs`: `pub(crate) fn router(service: Service, settings: &ApiSettings) -> Router` serving `/health`, `/ready`, the 405 problem fallback of step 7 and the 404 fallback with `log_requests` and `catch_panic` (08 replaces it). `src/openapi.rs`: `pub fn json() -> String` returning `"{}"` (08 replaces it with the generated document).
10. `docs/decisions/0026-reader-facing-http.md` (Status Accepted, delegated product-owner role): the routes and methods; media types and `Cache-Control: no-store` on the Status Document, the licence and problems; problem bodies; 413 and 414 limits and that bodies are drained, never parsed; 405 as a problem with `Allow`; the rate limit (the trusted-proxy rule of step 6, the key of `rate_key`: IPv4 as is, IPv4-mapped unmapped, IPv6 by /64, pruning at most once a minute, defaults of record 0024, routes covered, 429 with `Retry-After`, per instance); the publication route (302 redirect to `{base}/{file_key}`, `Content-Type` from the record, `Range` and `HEAD` served); `/health` on both listeners, `/ready` on the admin listener only, and the readiness body; HTTP/1.1 only, the 30 s reader timeout answered 503, slow clients and TLS left to the reverse proxy; what the request log holds. Each point cites its source above.
11. Docs: `docs/crates/lcp-api.md` (the binary, `run`, the listeners, every reader route with its answers, the middleware order, logging, then `## Admin API` reading "Filled when built."); `docs/operations/configuration.md`: `## Behind a reverse proxy` (TLS in front of both listeners, `server.trusted_proxies`, the `X-Forwarded-For` rule, keep paths and query strings of `/lsd/` and `/licenses/` routes out of the proxy's logs: record 0015, cut slow clients) and `## Logs` (format, levels, what a line holds); `docs/conventions.md` `## Logging`: libraries emit none, `lcp-api` logs the route template, status and duration, start-up facts and the warnings of records 0010 and 0025, never a licence id, query, body, key or personal data; `docs/implementation/risk-register.md`: slow clients and connection floods rely on the reverse proxy (plan E9); rate limits are per instance.

## Tests

New (`tests/common/mod.rs`: `on_both_engines!`; `TestApi::new(engine)` writes a configuration file in 01's format into a temporary directory (SQLite file or a `lcp_test_support::postgres` URL, a KEK file and the chain's key at `0o600`, `allow_test_profile = true`, `[server]` with `127.0.0.1:0` addresses, one token hash), migrates, `config::load` and `open_service`, and builds both routers with `MockConnectInfo` from a peer address the test chooses; `async fn call(&self, router, request) -> (StatusCode, HeaderMap, Bytes)`; `fn issue_loan()` through the service; schema helpers as in `lcp-service`'s tests; `fn capture_logs() -> (DefaultGuard, Buffer)` installing a JSON subscriber into a buffer with `tracing::subscriber::set_default`, which is thread-local, so every log-capturing test runs on `#[tokio::test(flavor = "current_thread")]` and its own macro arm of `on_both_engines!` for that flavour):
- `crates/lcp-api/tests/reader.rs`, on both engines:
  - `reader_flow` (AC2): `GET /lsd/{id}` 200 with the status media type and `no-store`, valid against the status schema; `POST …/register?id=dev-1&name=Phone` 200 `active`; `PUT …/renew` 200; `GET /licenses/{id}` 200 with the licence media type, valid against the licence schema, verifies against the chain's root, `updated` later than `issued`; `PUT …/return` 200 `returned`; again 403 with `application/problem+json` and type `…/return/already`.
  - `publication_download`: the licence's `publication` link path served with `application/epub+zip`, `Content-Length` and SHA-256 (with `sha2`) equal to the link's `length` and `hash`; `HEAD` gives the headers without a body; a `Range` request gives 206; with `publication_redirect_base` → 302 and `Location`.
  - `errors_are_problems`: `GET /lsd/{id}/register` and `DELETE /lsd/{id}` → 405 `application/problem+json` with `Allow` (`POST`; `GET,HEAD`), the licence unchanged; unknown licence `GET /lsd/{id}` 404 `about:blank`; `POST /lsd/{unknown}/register?id=a&name=b` 404 `…/registration`; unknown route 404; each `application/problem+json`.
  - `admin_routes_do_not_exist_here` (AC3): `GET /admin/v1/publications`, `POST /admin/v1/licenses` with a valid token, and `GET /ready` → 404 on the reader router; `/ready` answers on the admin router (200, then 503 after `Service::close`).
  - `logs_hold_no_identifier` (AC8, reader half; `current_thread`): during `reader_flow`, the captured logs hold the route templates and no licence id, device id or name, query string or user id.
- `crates/lcp-api/tests/limits.rs` (SQLite only: no storage behaviour is under test):
  - `query_over_8_kib_is_414`, `body_over_4_kib_is_413` (with `Content-Length`, and chunked without it), each changing nothing.
  - `rate_limit_per_address` (AC4): `per_minute = 3`, `burst = 3`: three requests 200 or 404, the fourth 429 with `Retry-After`; another IPv4 peer is not limited; `2001:db8::1` and `2001:db8::2` share one bucket while `2001:db8:0:1::1` has its own; `::ffff:192.0.2.1` shares the bucket of `192.0.2.1`; `/health` is never limited.
  - `forwarded_for_only_from_trusted_proxy`: from a trusted peer, two `X-Forwarded-For` clients are limited apart; from an untrusted peer the header is ignored.
  - `client_address_rules` (unit tests of `client_address` and `rate_key` through a `#[cfg(test)]` module in `middleware.rs`): right-most untrusted, chains through two proxies, garbage, IPv4-mapped peer and forwarded values, header absent, the /64 grouping; pruning runs at most once per interval (a limiter with more keys than the threshold pruned once across two calls within the interval: make the threshold and interval parameters of an inner function so the test uses small ones); a `proptest` that no header bytes panic it.
- `crates/lcp-api/tests/listeners.rs` (SQLite): `Server::bind` on `127.0.0.1:0` for both; over real TCP: `GET /health` on each; `GET /lsd/{id}/register` on the reader → 405, `Allow: POST`, a problem body; a reader route on the admin listener → 404; shutdown through the future ends `run`.
- `crates/lcp-api/tests/start.rs` (process tests with `env!("CARGO_BIN_EXE_lcp-api")` and a cleared environment; AC7): `allow_test_profile = false` → exit 1, standard error names `service.allow_test_profile`; a KEK file at `0o644` → names `keys.kek.path`; no `[[keys.kek]]` → names `keys.kek`; no `[server]` → the message of step 4; standard error never holds the database URL's password or the KEK digits.

Run (affected only):
- `cargo fmt -p lcp-api`
- `cargo clippy -p lcp-api --all-targets -- -D warnings`
- `cargo test -p lcp-api`

## Docs

- `docs/decisions/0026-reader-facing-http.md`, `docs/crates/lcp-api.md`: created.
- `docs/operations/configuration.md`, `docs/conventions.md`, `docs/implementation/risk-register.md`: as in step 11.

## Flags

New crate and binary; new dependencies (reasons in the commit message from plan Dependencies); HTTP contract of the reader routes (specification-defined, details in record 0026 under the delegated product-owner role). The admin router is a stub until 08, so no OpenAPI snapshot yet. PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- `governor`'s `Quota::per_minute` and `allow_burst` take `NonZeroU32`; `ApiSettings` already holds them so.
- `MockConnectInfo` must be the outermost layer in tests so `ConnectInfo` reaches the rate-limit middleware (probed).
- Do not add `tower_http::trace`: it records the full URI (architecture proposal).

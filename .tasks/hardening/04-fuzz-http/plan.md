# 04: Fuzz targets for the reader and admin HTTP routes

After: 02-pdf-isolation-apps, 03-fuzz-harness

## Goal

Add two fuzz targets that send arbitrary requests through `lcp_api::serve::reader_router` and `admin_router`, over a real `Service` on SQLite in a temporary directory, and check that no request makes the server panic or answer `500`. These reach every parser of outside input in the apps: paths and their ids, LSD query strings, `X-Forwarded-For`, the bearer header, admin queries and JSON bodies, and uploads.

## Acceptance criteria

- AC2: "Every parser of outside input has a fuzz target that ran without a finding left open, with the duration recorded." Here: the two HTTP rows of the plan's inventory, built and smoke-run for 60 seconds each.

## Specification

None. Record 0026 and record 0027 (what the reader and admin routes answer; `500` only for an internal failure, which a healthy SQLite store never has); interfaces' E7 (the trusted-proxy rule of `X-Forwarded-For`).

## Files

Owns:
- `fuzz/Cargo.toml`: modify, add `lcp-service`, `lcp-api`, `lcp-store` (path), `tokio` (`rt`, `macros`), `axum`, `tower` (`util`), `http-body-util` at the workspace's versions and features, and two `[[bin]]` rows
- `fuzz/Cargo.lock`: regenerated; shared versions checked against the root lock as in 03
- `fuzz/src/lib.rs`: modify, `pub mod http;` only
- `fuzz/src/http.rs`: create
- `fuzz/fuzz_targets/reader_request.rs`, `fuzz/fuzz_targets/admin_request.rs`: create
- `fuzz/src/bin/seeds.rs`: modify, seeds for the two targets
- `docs/implementation/fuzzing.md`: modify, two inventory rows and the smoke-run rows
- `.agents/scripts/fuzz.sh`: modify, add `reader_request` and `admin_request` to the fixed target list of `run all` only

Must not touch:
- `crates/**`, the root `Cargo.toml` and `Cargo.lock`. A route or type that is not public enough is reported.
- `.agents/scripts/fuzz.sh` beyond its fixed list of targets (03's). If it cannot run these targets otherwise, report what it lacks.

## Steps

1. Read `crates/lcp-api/src/{serve,reader,middleware}.rs`, `src/admin/{mod,auth,dto,publications,licences}.rs`, `tests/common/mod.rs` (how `TestApi` builds a configuration, a service and the routers with `MockConnectInfo`), `crates/lcp-service/src/config.rs`, `docs/crates/lcp-api.md` and records 0026, 0027.
2. `fuzz/src/http.rs`:
   - `pub struct Harness { pub runtime: tokio::runtime::Runtime, pub reader: axum::Router, pub admin: axum::Router, pub token: String, pub license_id: String, pub publication_id: String, _dir: TempDir }` built once in a `OnceLock` by `pub fn harness() -> &'static Harness`: a current-thread runtime; a temporary directory with a KEK file, the test chain's provider key and certificate at `0o600`, and a configuration as `TestApi` writes it (SQLite file, `allow_test_profile = true`, `[pdf_isolation] enabled = false` because a fuzz binary is not a child (plan E8), `trusted_proxies = ["127.0.0.2"]`, rate limits at their maximum so the fuzzer is not throttled, one admin token); `lcp db migrate` through `lcp_store::schema::migrate`; `config::load` and `open_service`; one EPUB publication and one loan issued through the service, so that ids exist; both routers with `MockConnectInfo` as the outermost layer.
   - `pub fn request_from(data: &[u8], admin: bool) -> Option<http::Request<axum::body::Body>>` with `libfuzzer_sys::arbitrary::Unstructured`: method from `GET, HEAD, POST, PUT, DELETE, PATCH, OPTIONS`; a path chosen among the real route templates with the known ids, an unknown id, a malformed id or fuzzed bytes, plus a fuzzed query; up to eight headers from a list (`Authorization`, `Content-Type`, `Content-Length`, `X-Forwarded-For`, `Accept`, `Transfer-Encoding`, `Host`, `Range`) with fuzzed values, the admin target adding a correct `Authorization: Bearer <token>` half of the time; a body of the remaining bytes (at most 64 KiB). Requests `http` refuses to build are `None`.
   - `pub fn check(harness: &Harness, router: &Router, request: Request<Body>)`: `runtime.block_on(router.clone().oneshot(request))`; the response body is read to the end with `http_body_util::BodyExt::collect` (at most 2 MiB); `assert_ne!(status, 500)`, since the catch-panic layer turns a panic into a `500` (interfaces 06); a problem response must carry `application/problem+json`.
3. `reader_request.rs` and `admin_request.rs`: `fuzz_target!(|data: &[u8]| if let Some(r) = http::request_from(data, ADMIN) { http::check(harness, router, r) })`.
   - A state change by one input (a registration, a withdrawal, a revocation) persists into the next: that is acceptable and explores more states; every assertion holds in any state. State is bounded so a long run cannot fill the disk or slow down as the database grows: `Harness` counts accepted uploads (`201`) and licence issues in an `AtomicU64`; past 200 of either, `request_from` returns `None` for that route (and the admin licence-creation route); upload bodies are capped at 64 KiB; the temporary directory lives on the work volume, not `/tmp` of a size-limited container. Say this in `docs/implementation/fuzzing.md` (the routes past the cap are explored only by the inputs before it; restarting the run resets it). Publication uploads are bounded by the body cap and run EPUB protection in process. With isolation off, an uploaded PDF would run `lopdf` inside the fuzz process and stop it on the known recursion, so `request_from` returns `None` for an upload body starting with `%PDF-`; say so in `docs/implementation/fuzzing.md` (the PDF parser has its own target, and 02 tests isolated uploads).
4. `seeds.rs`: for each target, ten requests in the format `request_from` reads, written by inverting its choices (a small `encode` function in `http.rs` used only by `seeds`): every reader route with a valid query, the admin list, show, withdraw, licence create (a valid JSON body), and one upload of `EpubBuilder::epub3().build()`.
5. Build and smoke-run both (`fuzz.sh build reader_request admin_request`, `fuzz.sh seeds`, `fuzz.sh run reader_request --seconds 60`, the same for `admin_request`). An artifact is reproduced and reported with its path and the response or stack, not fixed here (09).
6. `docs/implementation/fuzzing.md`: the two inventory rows, the PDF-upload exclusion, the smoke-run rows.

## Tests

New: the two targets, built and smoke-run (step 5).

Run (affected only):
- `.agents/scripts/fuzz.sh build reader_request admin_request`, `seeds`, `run reader_request --seconds 60`, `run admin_request --seconds 60`
- `cargo fmt --manifest-path fuzz/Cargo.toml` and `cargo clippy --manifest-path fuzz/Cargo.toml --bins -- -D warnings` (host or container, as 03 settled)

## Docs

- `docs/implementation/fuzzing.md`: as in step 6.

## Flags

New dependencies in `fuzz/` only (all already in the workspace). Runs Docker.

## Manual checks

None.

## Notes

- Building `sqlx` with `sqlite-bundled` under nightly compiles SQLite's C code once per target volume; the first build is slow.
- If the routers need a `ConnectInfo` the `MockConnectInfo` layer does not give in `oneshot` (interfaces 06 notes it must be outermost), copy `TestApi`'s layering exactly.

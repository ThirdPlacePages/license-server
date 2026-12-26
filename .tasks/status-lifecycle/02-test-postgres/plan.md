# 02: lcp-test-support: a throwaway PostgreSQL per test

After: -

## Goal

Add `lcp_test_support::postgres`, behind a `postgres` feature: start a PostgreSQL 17 container for one test, its port bound to `127.0.0.1`, named `tpp-lcp-test-*`, removed when the value drops, and give its URL. Add the `tokio`, `testcontainers` and `testcontainers-modules` rows to the workspace.

## Acceptance criteria

- Proposal, Constraints: "Tests run against a real PostgreSQL (Testcontainers) and SQLite files, never a mock." Here: the PostgreSQL side, used by sections 03 and 07 to 11.
- Plan E12: one container per test, bound to loopback, named `tpp-lcp-test-*`, removed on drop.

## Specification

None.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add the rows `tokio`, `testcontainers` and `testcontainers-modules` of the plan's Dependencies table only
- `Cargo.lock`: modify
- `crates/lcp-test-support/Cargo.toml`, `src/lib.rs`: modify (the feature, the optional dependencies, the module)
- `crates/lcp-test-support/src/postgres.rs`: create
- `crates/lcp-test-support/tests/postgres.rs`: create
- `docs/crates/lcp-test-support.md`: modify, the module table and `## PostgreSQL`

Must not touch:
- `crates/lcp-license/**`: section 01, in parallel.
- `crates/lcp-store/**`: section 03 and later.
- Any other module of `lcp-test-support`.

## Steps

1. Read on the tip: `Cargo.toml`, `crates/lcp-test-support/{Cargo.toml,src/lib.rs}`, `docs/crates/lcp-test-support.md`, the plan's Dependencies table and E12.
2. Workspace `Cargo.toml`, in alphabetical order: `testcontainers = { version = "0.29.2", default-features = false, features = ["aws-lc-rs"] }`, `testcontainers-modules = { version = "0.16.0", default-features = false, features = ["postgres"] }`, `tokio = { version = "1.55.0", default-features = false }`.
3. `crates/lcp-test-support/Cargo.toml`: `[features] postgres = ["dep:testcontainers", "dep:testcontainers-modules"]`; both as `optional = true`, `.workspace = true`; `[dev-dependencies] tokio = { workspace = true, features = ["macros", "rt-multi-thread"] }`. `src/lib.rs`: `#[cfg(feature = "postgres")] pub mod postgres;` and one sentence in the crate doc.
4. `src/postgres.rs` (`//!` doc: a throwaway PostgreSQL 17 per test, needs Docker, removed on drop; the default credentials are harmless because the port is bound to loopback only):
   - `pub struct TestPostgres { container: ContainerAsync<testcontainers_modules::postgres::Postgres>, name: String, url: String }` with `pub fn url(&self) -> &str` and `pub fn name(&self) -> &str`; `Debug` shows the name only.
   - `pub async fn start() -> TestPostgres`: `Postgres::default().with_tag("17-alpine").with_container_name(name)` where `name` is `tpp-lcp-test-{process id}-{counter from a static AtomicU64}-{nanoseconds of SystemTime::now since UNIX_EPOCH}`, `.with_host_config_modifier(|config| { config.publish_all_ports = Some(false); config.port_bindings = Some([("5432/tcp".to_owned(), Some(vec![PortBinding { host_ip: Some("127.0.0.1".into()), host_port: Some(String::new()) }]))].into_iter().collect()); })` (`testcontainers::bollard::models::PortBinding`; the modifier runs after testcontainers' own defaults), `.start().await.expect(..)`; the URL is `postgres://postgres:postgres@127.0.0.1:{get_host_port_ipv4(5432)}/postgres`. A fixture that cannot start panics (the crate allows `expect_used`).
5. `docs/crates/lcp-test-support.md`: the module in the table; `## PostgreSQL`: the feature, `start`, the name, image, port binding, removal on drop, Docker required.

## Tests

New, `crates/lcp-test-support/tests/postgres.rs` (header of `docs/testing.md`; `#![cfg(feature = "postgres")]`):
- `starts_on_loopback`: `start().await`: the URL starts with `postgres://postgres:postgres@127.0.0.1:`; `std::net::TcpStream::connect` to that address and port succeeds; the name starts with `tpp-lcp-test-`; two `start()`s give two names.
- `removed_on_drop`: after dropping a `TestPostgres` and a short wait (up to 10 s, polling), `TcpStream::connect` to its port fails.

Run (affected only):
- `docker ps` first (`AGENTS.md`)
- `cargo test -p lcp-test-support --features postgres`
- `cargo test -p lcp-test-support`

## Docs

- `docs/crates/lcp-test-support.md`: `## PostgreSQL`.

## Flags

Public API of the test helper (`lcp_test_support::postgres`). New dependencies `testcontainers`, `testcontainers-modules` (optional, test helper only) and `tokio` (dev): give the plan's Dependencies rows in the commit message. Runs Docker.

## Manual checks

None.

## Notes

- Probed for this plan: the port binding through `with_host_config_modifier` works with testcontainers 0.29.2, a container started in about a second, and it was removed when the value dropped.
- Without the feature, the crate must build as before: `cargo test -p lcp-test-support` runs without Docker.

# Testing

## Running the checks

`.agents/scripts/check.sh` runs the workspace checks: formatting, Clippy with warnings as errors, and the tests. While working on a crate, run the per-crate commands of `AGENTS.md`:

```bash
cargo fmt -p <crate>
cargo clippy -p <crate> --all-targets -- -D warnings
cargo test -p <crate>
```

## Layout

- Unit tests sit in `#[cfg(test)] mod tests` beside the code.
- Integration tests sit in `crates/<crate>/tests/`.
- Each integration test file starts with a `//!` line saying what it tests, followed by:

  ```rust
  #![allow(
      clippy::unwrap_used,
      clippy::expect_used,
      clippy::panic,
      clippy::indexing_slicing,
      clippy::string_slice,
      clippy::unreachable
  )]
  ```

  The test allowances of `clippy.toml` do not reach the helpers in those files, and `missing_docs` applies to them.
- `clippy.toml` has no test allowance for `string_slice` and `unreachable`, so each library crate root also has `#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]` for its unit tests.

## What every parser needs

- Tests with malformed and hostile input (`AGENTS.md`, Definition of done).
- Property tests that no input makes it panic.

## Independent references

Expected values come from the specifications, the Readium JSON schemas and vectors written by hand from them, never from running our own code. A round trip through our own code proves neither compatibility nor security (`AGENTS.md`).

## Fixtures

- Files copied from the Readium `lcp-specs` repository keep its BSD-3-Clause notice beside them.
- No file produced by a Go server is committed ([record 0016](decisions/0016-clean-room-and-test-material.md)).

## Test support

Tests take certificates and publications from [`lcp-test-support`](crates/lcp-test-support.md), a `dev-dependency` that generates them while the tests run.

- Never commit a key, a certificate with its key, or a publication made by a Go tool ([record 0016](decisions/0016-clean-room-and-test-material.md)).
- A test that only needs some valid chain takes `certs::shared_chain()`, so RSA key generation is paid once per process.

## Storage and containers

Tests that touch storage run on real database engines: SQLite files and PostgreSQL 17, never a mock (`AGENTS.md`, Definition of done).

- A store test is written once, as `async fn name(engine: Engine)`, and listed in the file's one `common::on_both_engines!(name, …)`, which makes `sqlite::name` and `postgres::name`. `cargo test -p lcp-store sqlite::` runs the SQLite tests only, `postgres::` the PostgreSQL ones.
- `TestDb::new(engine)` in `crates/lcp-store/tests/common/mod.rs` is a migrated database: a SQLite file in a fresh temporary directory, removed when it drops, or a PostgreSQL container of its own from [`lcp_test_support::postgres`](crates/lcp-test-support.md#postgresql), removed when it drops. `raw()` reaches the rows past the store.
- Each PostgreSQL test starts its own container, named `tpp-lcp-test-*`, its port bound to `127.0.0.1`.
- Every test that needs Docker has `postgres` in its name: the `postgres::` modules, and the PostgreSQL-only tests named `postgres_…` or `…_postgres`. Without Docker they fail. Run `cargo test -p lcp-store -- --skip postgres`, which runs every other test, unit tests and the SQLite-only file tests included, and `cargo test -p lcp-store --no-run`, and name the tests that did not run (`AGENTS.md`, Testing and merging). `cargo test -p lcp-store sqlite::` runs only the SQLite half of the shared tests.
- A test of concurrency forces the overlap rather than hoping for it: it holds the lock past the store (the row with `SELECT … FOR UPDATE` on PostgreSQL, the write lock with `BEGIN IMMEDIATE` on SQLite), spawns the tasks, and on PostgreSQL releases the lock only once `pg_stat_activity` shows every task waiting on a lock (`crates/lcp-store/tests/concurrency.rs`).
- Testcontainers' watchdog is off, so a run interrupted before its containers drop leaves them behind. Remove them with `docker ps -aq --filter name=tpp-lcp-test- | xargs docker rm -f`, only when that list is not empty.

## Service, API and CLI tests

The tests of `lcp-service`, `lcp-api` and `lcp-cli` that touch storage are written once, as `async fn name(engine: Engine)`, and listed in the file's `common::on_both_engines!(name, …)`, written like the store's: it makes `sqlite::name` and `postgres::name`.

- In `crates/lcp-service/tests/common/mod.rs`, `TestService::new(engine)` is a service on a migrated database (a SQLite file in a fresh temporary directory, or a PostgreSQL container of its own), with a storage directory `files/` in the same directory, a random key-encryption key, a fresh test chain whose provider certificate is the one active credential, the basic profile, and settings with base `https://lcp.example.org`, provider `https://provider.example`, `allow_test_profile` on and the defaults of the rest. `with_settings(engine, edit)` changes the settings first. `TestSetup` is the same before the service is opened, unmigrated, for the start-up tests.
- Without Docker, `cargo test -p lcp-service -- --skip postgres` runs every test but the PostgreSQL half, and `sqlite::` runs only the SQLite half of the shared tests.

## Interoperability

Three scripts check our code against implementations that are not ours, in containers; what they check and their results are in [interoperability](implementation/interoperability.md). None is part of `cargo test` or the workspace checks.

| Script | Checks | Run it after a change to |
|---|---|---|
| `.agents/scripts/interop-lcpencrypt.sh` | our publications and signatures against OpenSSL and EDRLab's `lcpencrypt` | encryption, signing, or the reading or writing of publications |
| `.agents/scripts/interop-licensing.sh` | our licences against OpenSSL and EDRLab's `lcpchecker`, and our verifier against licences EDRLab's `lcpserver` signs ([Licences](implementation/interoperability.md#licences)) | issuing, rendering or verifying licences, certificate checks or the canonical form |
| `.agents/scripts/interop-server.sh` | our running server, its licences, Status Documents and interactions, against EDRLab's `lcpchecker` at level 4 ([Server](implementation/interoperability.md#server)) | the reader routes, the admin licence and publication routes, the Status Document or the lifecycle |

They need:

- Docker, with access to the network for the first build of the runtime image and, on each run, to build the Go tools (Go modules stay in the volume `tpp-interop-gomod`); the server script also builds our binaries in a Rust container, with the toolchain, the crates and the target directory in the volumes `tpp-interop-srv-cargo` and `tpp-interop-srv-target`;
- `cargo`;
- for the server script, `python3` on the host;
- a clone of [edrlab/lcp-server](https://github.com/edrlab/lcp-server) at tag `v2.1.0`, outside the repository ([record 0016](decisions/0016-clean-room-and-test-material.md)), at `$LCP_SERVER_SRC` or `../tpp_drm_refs/lcp-server` beside the main checkout. Without it or without Docker a script says "not run" and its checks are reported as such.

Their containers, networks, volumes and image are named `tpp-interop-*`; they publish no port, and only one run of each at a time is possible. The server script's network is internal, with no route out.

The tests they drive are `#[ignore]`d, since they need the directory `LCP_INTEROP_DIR` names, which the script makes and removes: `cargo test` skips them, and `cargo test -- --ignored` without that directory fails them. For licences they are `write_licences` and `verify_observed_licences` in `crates/lcp-license/tests/interop.rs`; for the server, `write_server_material` in `crates/lcp-api/tests/interop.rs`, which writes the throwaway keys, admin token and configuration the server runs with. Nothing a script or a Go tool writes is committed, except the row `--record` adds.

## Known flaky tests

None.

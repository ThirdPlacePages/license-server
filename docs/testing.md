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

Tests that touch storage run on real database engines. None exists yet.

## Known flaky tests

None.

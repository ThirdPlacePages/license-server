# Conventions

What every crate of the workspace follows. `AGENTS.md` holds the rules for all work in the repository.

## Errors

- Each crate has its own typed error enums, built with `thiserror`. An enum that may grow is `#[non_exhaustive]`.
- A message names what failed (a member, a field, a rule) and never contains input values, keys, plaintext or ciphertext.
- Production paths do not panic. The workspace denies Clippy's `unwrap_used`, `expect_used`, `panic`, `indexing_slicing`, `string_slice`, `unreachable`, `todo` and `unimplemented`.
- Tests may unwrap, expect, panic, index, slice strings and use `unreachable!`: there a panic is how a test fails.

## Secrets

- No private key, passphrase, User Key or Content Key goes into the repository, logs, errors or reports.
- Tests use throwaway keys generated at test time ([record 0016](decisions/0016-clean-room-and-test-material.md)).
- Types that hold secrets, when they arrive, zeroise on drop and redact `Debug` ([architecture proposal, Zeroising](architecture/architecture-proposal.md#zeroising-and-keeping-secrets-out-of-logs)).

## Logging

- Libraries emit no logs. A parsing library has nothing to log that its error does not say.
- `lcp-protocol` enforces this by denying `clippy::print_stdout` and `clippy::print_stderr`.
- Logging belongs to the applications. `lcp-service` returns what an operator must see as part of a call's value, and `lcp-api` logs it.
- `lcp-api` logs each request's method, route template, status and duration; the facts of its start; and the warnings of records [0010](decisions/0010-canonical-form-and-signing.md) and [0025](decisions/0025-retired-signing-credentials.md), with a record version and a certificate fingerprint.
- No log holds a licence id, a path, a query string, a header, a body, a key, a token, the database URL or a reader's personal data ([record 0026](decisions/0026-reader-facing-http.md)).

## Dependencies

- A dependency is declared once, in `[workspace.dependencies]`, by the change that first uses it.
- Before adding one, check its maintenance, its licence (compatible with MIT) and the RustSec advisories, and give the reason in the commit message.
- Dependencies point inward (`AGENTS.md`, Code).

## Lints and formatting

| What | Configured in |
|---|---|
| Rust and Clippy lints | `Cargo.toml`, `[workspace.lints]`; each crate takes them with `[lints] workspace = true` |
| Allowances for tests | `clippy.toml`, and [`allow` attributes](testing.md#layout) for the lints it has no option for |
| Formatting | `rustfmt.toml` |
| Toolchain version | `rust-toolchain.toml` |

Where a lint misfires on correct code, `#[allow(...)]` goes at the narrowest scope, and the commit message gives the reason.

## Documentation

Public items of library crates carry rustdoc; the `missing_docs` lint is on.

# 05: Dependency audit

After: 01-pdf-isolation, 04-fuzz-http

## Goal

Put the dependency policy in `deny.toml` (advisories, licences, bans, sources), run it with `cargo-deny` in a container over the workspace and the fuzz workspace with `.agents/scripts/audit.sh`, and make it pass: clear what can be cleared by a precise update, and write down each remaining exception with its reason.

## Acceptance criteria

- AC3: "The dependency audit passes, or each exception is written down with its reason."
- Proposal D2: auditing runs in a container. Proposal D8: the licence policy.

## Specification

None. `docs/conventions.md`, Dependencies (licence compatible with MIT, RustSec advisories); `AGENTS.md`, Code (maintenance, licence, advisories before a dependency is added).

## Files

Owns:
- `deny.toml`: create
- `.agents/scripts/audit.sh` (mode 755): create
- `Cargo.lock`, `fuzz/Cargo.lock`: only `cargo update -p <crate> --precise <version>` to clear an advisory
- `docs/implementation/dependency-audit.md`: create
- `docs/implementation/risk-register.md`: modify, rows for the exceptions that stay
- `docs/testing.md`: modify, the line under `## Dependency audit` only

Must not touch:
- Any `Cargo.toml`: a dependency that must be replaced or dropped is reported, with the advisory, not changed here.
- `crates/**`, `fuzz/src/**`, `fuzz/fuzz_targets/**`.

## Steps

1. Read `Cargo.toml`, `fuzz/Cargo.toml`, `docs/conventions.md` (Dependencies), the risk register, and cargo-deny's documentation for 0.22.3 (embarkstudios.github.io/cargo-deny: the `[graph]`, `[advisories]`, `[licenses]`, `[bans]` and `[sources]` tables and their keys in that version); check each key against `cargo deny init` output in the container, not from memory.
2. `deny.toml`:
   - `[graph]`: `targets` = `aarch64-unknown-linux-gnu`, `x86_64-unknown-linux-gnu`, `aarch64-apple-darwin`, `x86_64-apple-darwin` (the systems of interest; Windows-only crates drop out); `all-features = true` (the experimental profile is audited too).
   - `[advisories]`: the RustSec database; `yanked = "deny"`; unmaintained crates reported for the whole graph; every `ignore` entry `{ id = "RUSTSEC-…", reason = "…" }` with the reason the advisory does not reach us (the function or feature affected and why we do not use it) or what replaces it and when.
   - `[licenses]` (proposal D8): `allow` = `MIT`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-2-Clause`, `BSD-3-Clause`, `ISC`, `Zlib`, `0BSD`, `MIT-0`, `CC0-1.0`, `Unlicense`, `BSL-1.0`, `Unicode-3.0`, `Unicode-DFS-2016`; `exceptions` = `webpki-root-certs` with `CDLA-Permissive-2.0` (a test-only path through `testcontainers`; check with `cargo tree -i webpki-root-certs -e normal` that no production crate pulls it, and widen the reason if one does), and, in the fuzz workspace only, `libfuzzer-sys` with `NCSA`; `confidence-threshold = 0.9`; private (path) crates of ours ignored as unpublished. Copyleft licences (GPL, LGPL, AGPL, MPL, EPL, CDDL, EUPL, OSL) are not in the list, so a crate that only offers one fails; one that offers it as an alternative (`r-efi`: `MIT OR Apache-2.0 OR LGPL-2.1-or-later`) passes on the permissive choice.
   - `[bans]`: `multiple-versions = "warn"`; `wildcards = "deny"` (path dependencies of ours are allowed by `allow-wildcard-paths = true`); no crate banned by name.
   - `[sources]`: `unknown-registry = "deny"`, `unknown-git = "deny"`, `allow-registry = ["https://github.com/rust-lang/crates.io-index"]`, no git source.
   The fuzz workspace reads the same file (`--config ../deny.toml` or the 0.22.3 equivalent); the `NCSA` exception lives in the one file and names `libfuzzer-sys`, which only `fuzz/` resolves.
3. `.agents/scripts/audit.sh [--record] [--clean]` (plan E6): image `rust:1-trixie@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f`; volumes `tpp-audit-rustup` at `/usr/local/rustup` and `tpp-audit-cargo` at `/usr/local/cargo` (the installed `cargo-deny` 0.22.3 and the advisory database clone), `chown`ed once to the caller as plan E6 says; `--memory=2g`; container `tpp-audit`; repository mounted read-only at `/src`; `cargo install cargo-deny --locked --version 0.22.3` once; `cargo deny --manifest-path /src/Cargo.toml check` and then for `/src/fuzz/Cargo.toml`, each with `RUSTUP_TOOLCHAIN=1.101.0` (installed by `rustup toolchain install 1.101.0 --profile minimal` into the volume) so `cargo metadata` matches the workspace; the advisory database is fetched (network) on each run, and its commit is printed. Exit 0 when both pass, 1 when one fails, 2 not run. `--record` writes the date, the advisory database commit and the result into `## Runs` of `docs/implementation/dependency-audit.md`.
4. Run it. For each failure:
   - an advisory with a patched version that the version requirement allows: `cargo update -p <crate> --precise <patched>` in the affected workspace, then run the affected crates' tests (`cargo test -p <crate>` of each workspace crate that depends on it, found with `cargo tree -i <crate>`);
   - an advisory with no compatible patch, or in a crate we would have to replace: an `ignore` entry with the reason, a risk-register row, and a line in the report for the orchestrator;
   - a licence outside the list: report it (licensing is the owner's; proposal D8 delegates only the list above);
   - a source other than crates.io: report it.
   Repeat until both workspaces pass.
5. `docs/implementation/dependency-audit.md`: the policy in prose (what each table of `deny.toml` checks and why), how to run `audit.sh`, `## Exceptions` (each advisory ignored and each licence exception, with its reason, the date, and when to look again), `## Runs` (date, advisory database commit, workspace result, fuzz workspace result), and how a new dependency is checked (`docs/conventions.md`). `docs/testing.md` `## Dependency audit`: one paragraph and a link; run it before every merge into `main` that changes a `Cargo.lock`.

## Tests

New: `audit.sh` and its policy (step 4 runs it until it passes).

Run (affected only):
- `.agents/scripts/audit.sh --record`
- For each precise update: `cargo test -p <crate>` of each workspace crate that depends on the updated crate; for an update in `fuzz/Cargo.lock`, `.agents/scripts/fuzz.sh build`

## Docs

- `docs/implementation/dependency-audit.md`: created. `docs/testing.md`, `docs/implementation/risk-register.md`: as in steps 4 and 5.

## Flags

Licensing policy (proposal D8). Possible `Cargo.lock` updates (precise only). Runs Docker with network.

## Manual checks

None.

## Notes

- `cargo-deny` resolves the graph with `cargo metadata`; with the repository read-only it must not write `Cargo.lock`. If it tries, the lock is stale: stop and report.
- The advisory database changes daily: the record states the commit it was checked against, and a later run may fail where this one passed.

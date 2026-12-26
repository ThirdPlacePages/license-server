# 03: Fuzz crate, script and library targets

After: 01-pdf-isolation

## Goal

Create the `fuzz/` crate with one libFuzzer target for every library parser of outside input (the plan's inventory, rows of section 03), a `seeds` binary that writes starting corpora from our own test support, and `.agents/scripts/fuzz.sh`, which builds, smoke-runs and runs the targets in a Linux container on a pinned nightly. Create `docs/implementation/fuzzing.md`. The long runs and triage are 09's.

## Acceptance criteria

- AC2: "Every parser of outside input has a fuzz target that ran without a finding left open, with the duration recorded." Here: the targets of the library parsers exist, build, and each ran for 60 seconds without a crash (the smoke run), except `pdf_metadata`, whose known crash class is recorded.
- Proposal D2: fuzzing runs in containers.

## Specification

None. `docs/testing.md`, What every parser needs; record 0016 (no material made by Go tools or EDRLab is committed; seeds come from our test support and the vendored Readium fixtures, which keep their BSD-3-Clause notice).

## Files

Owns:
- `fuzz/Cargo.toml`, `fuzz/Cargo.lock`: create
- `fuzz/.gitignore`: create (`/target/`, `/corpus/`, `/artifacts/`, `/coverage/`)
- `fuzz/src/lib.rs`, `fuzz/src/limits.rs`, `fuzz/src/seeds_support.rs`: create
- `fuzz/src/bin/seeds.rs`: create
- `fuzz/fuzz_targets/{json,license,status,problem,timestamp,interaction_query,verify_license,certificate,inspect,epub_protect,epub_decrypt,pdf_package,pdf_metadata}.rs`: create
- `.agents/scripts/fuzz.sh` (mode 755): create
- `docs/implementation/fuzzing.md`: create
- `docs/testing.md`: modify, the line under `## Fuzzing` only

Must not touch:
- The root `Cargo.toml`, `Cargo.lock` and every `crates/**` file: fuzzing uses public APIs only. A parser that is not reachable through a public item is reported.

## Steps

1. Read the plan's inventory, `crates/lcp-protocol/src/{json/parse.rs,license/parse.rs,status/parse.rs,problem.rs,timestamp.rs}`, `crates/lcp-license/src/{verify,interaction}.rs`, `crates/lcp-crypto/src/{pki,signing}.rs` and, behind `experimental-pq`, `hybrid.rs`, `crates/lcp-publication/src/{inspect,limits}.rs`, `src/epub/{protect,decrypt}.rs`, `src/pdf/{package,protect}.rs`, `crates/lcp-test-support/src/*.rs`, `crates/lcp-protocol/tests/fixtures/readium/` (and its notice), `.agents/scripts/interop-lcpencrypt.sh` and `linux-test.sh` (01) for the script style. Check the cargo-fuzz 0.13.2 layout and options against its book (rust-fuzz.github.io/book/cargo-fuzz.html) and `cargo fuzz run --help` inside the container, not from memory.
2. `fuzz/Cargo.toml`: package `lcp-fuzz`, `version = "0.0.0"`, `edition = "2024"`, `publish = false`, `license = "MIT"`; `[package.metadata] cargo-fuzz = true`; `[workspace] members = ["."]` (plan E5); dependencies `libfuzzer-sys = "0.4.13"`, path dependencies on `lcp-protocol`, `lcp-crypto` (`features = ["experimental-pq"]`), `lcp-license` (`features = ["experimental-pq"]`), `lcp-publication`, `lcp-test-support` (used by `seeds` and by targets that need a fixed chain); `serde_json`, `time` at the workspace's versions. One `[[bin]]` per target (`path = "fuzz_targets/<name>.rs"`, `test = false`, `doc = false`, `bench = false`) and `[[bin]] name = "seeds"`. `[profile.release] debug = 1`. Generate `fuzz/Cargo.lock` with `cargo generate-lockfile` inside the container (step 6), then check that every crate the root `Cargo.lock` also holds resolves to the same version (`diff` of the two `cargo tree` outputs for shared names, or by reading both locks); where one differs, pin it with `cargo update -p <crate> --precise <root version>` in `fuzz/`.
3. `fuzz/src/limits.rs`: small fixed limits so that legitimate allocations stay far below libFuzzer's `-rss_limit_mb=1536`: `pub fn publication() -> Limits` (`max_input_bytes` 1 MiB, `max_entry_bytes` 4 MiB, `max_total_bytes` 16 MiB, `max_entries` 256, other fields default); `pub fn json() -> lcp_protocol::json::Limits` (default, `max_bytes` 1 MiB, or the default if smaller). `fuzz/src/seeds_support.rs`: `pub fn shared_verify_setup() -> &'static (TestChain, CertificateCheck, Profiles)` in a `OnceLock` (one chain per process). `fuzz/src/lib.rs`: crate doc, `pub mod limits; pub mod seeds_support;` (04 adds `pub mod http;`).
4. Targets (each `#![no_main]`, `libfuzzer_sys::fuzz_target!(|data: &[u8]| { … })`, results ignored with `let _ =`, never `unwrap` on the parser's result; every target asserts only what holds for all input):
   - `json`: `json::parse(data, limits::json())`; on `Ok`, `canonical_bytes` in both forms must not panic.
   - `license`, `status`, `problem`: the three `parse_*` functions with `limits::json()`.
   - `timestamp`: `std::str::from_utf8(data)` then `timestamp::parse_rfc3339`; an `Ok` value printed with `Timestamp`'s or `OffsetDateTime`'s RFC 3339 form must parse back to the same instant.
   - `interaction_query`: the first byte chooses `Interaction::{Register, Renew, Return}` (or the enum's variants on the tip), the rest as UTF-8 (lossy) is the query; `parse_query` for that interaction.
   - `verify_license`: `verify_license(data, &VerifyOptions { at: fixed time, certificates: Some(&check), user_key: None, profiles, limits: limits::json() })` from `shared_verify_setup`; then `verify_hybrid_license` with no pinned key (its signature on the tip).
   - `certificate`: `certificate_validity(data)`, `signing::certificate_der(data)`, and `CertificateCheck::new(&[data], &[], &[])`, `CertificateCheck::new(&[root], &[data], &[])`, `CertificateCheck::new(&[root], &[], &[data])` with the shared chain's root.
   - `inspect`: `lcp_publication::inspect::inspect(Cursor::new(data), &limits::publication())` (or its signature on the tip).
   - `epub_protect`: `epub::protect(Cursor::new(data), Cursor::new(Vec::new()), &fixed_key, &limits::publication())` with a `ContentKey` built once from fixed bytes (a throwaway value in the code is fine: it protects nothing); on `Ok`, `epub::decrypt` of the output with the same key must succeed (protection refuses what decryption would refuse: record 0018 decision 1).
   - `epub_decrypt`: `epub::decrypt(Cursor::new(data), Cursor::new(Vec::new()), &fixed_key, &limits::publication())`.
   - `pdf_package`: `pdf::inspect` and `pdf::decrypt` with the fixed key.
   - `pdf_metadata`: `pdf::read_metadata(data)` in process, input truncated to 1 MiB. Its stack overflow is the defect record 0029 contains; 09 runs it in fork mode.
5. `fuzz/src/bin/seeds.rs`: `seeds <corpus directory>` writes, per target, a few files named by their SHA-256 (`lcp_crypto::hash::sha256`, hex): `json`, `license`, `status`, `problem`: the Readium fixtures under `crates/lcp-protocol/tests/fixtures/readium/` (read by path from `CARGO_MANIFEST_DIR/..`), a licence issued and rendered with `lcp-license` and the test chain, a Status Document rendered with `status_document::render_status`, and two Problem Details written by `ProblemDetails`; `timestamp`: five RFC 3339 strings; `interaction_query`: `id=a&name=b`, `end=2027-01-01T00:00:00Z&id=x`, an empty one; `verify_license`: the rendered licence; `certificate`: the chain's certificates and a CRL from `certs::crl`; `inspect`, `epub_protect`: `EpubBuilder::epub3().build()`, an EPUB 2 build and two `raw_zip` archives; `epub_decrypt`: an EPUB protected with the fixed key; `pdf_package`: a package protected with the fixed key from `sample_pdf(2, None)`; `pdf_metadata`: `sample_pdf(1, None)`, `sample_pdf(3, Some("T"))`, `password_protected_pdf()`. It writes nothing outside its argument.
6. `.agents/scripts/fuzz.sh <command> [options]` (plan E6; header comment listing commands; `set -euo pipefail`):
   - Image `rust:1-trixie@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f`; `FUZZ_TOOLCHAIN=nightly-2026-12-15`; volumes `tpp-fuzz-rustup` at `/usr/local/rustup`, `tpp-fuzz-cargo` at `/usr/local/cargo`, `tpp-fuzz-target` at `/target`, `chown`ed once to the caller as plan E6 says; each container `--memory=2g`; containers `tpp-fuzz-<command>-<n>`; the repository mounted read-write at `/src` (cargo-fuzz writes under `fuzz/target` unless `CARGO_TARGET_DIR` is set: set it to the target volume); the work directory (default `${TMPDIR:-/tmp}/tpp-fuzz`, or `--work <dir>`) mounted at `/work` for corpora (`/work/corpus/<target>`), artifacts (`/work/artifacts/<target>/`) and logs. As the caller's user, with `HOME=/tmp`.
   - `setup`: `rustup toolchain install "$FUZZ_TOOLCHAIN" --profile minimal`, `cargo +"$FUZZ_TOOLCHAIN" install cargo-fuzz --locked --version 0.13.2` into the cargo volume.
   - `build [target…]`: `cargo +"$FUZZ_TOOLCHAIN" fuzz build -O --fuzz-dir fuzz` (or the 0.13.2 equivalent of selecting the directory) for the named targets or all.
   - `seeds`: runs the `seeds` binary on the toolchain of `rust-toolchain.toml` (`RUSTUP_TOOLCHAIN=1.101.0`, installed in the same rustup volume) into `/work/corpus`.
   - `run <target|all> --seconds N [--parallel P] [--fork]`: `all` is a fixed list in the script of the fuzz targets (the `[[bin]]`s under `fuzz_targets/`, never `seeds`), which 04 extends; for each target `cargo fuzz run <target> /work/corpus/<target> -- -max_total_time=N -rss_limit_mb=1536 -timeout=10 -artifact_prefix=/work/artifacts/<target>/ -print_final_stats=1`, with `-fork=1 -ignore_crashes=1 -ignore_timeouts=1 -ignore_ooms=1` when `--fork`; at most `P` containers at once (default 2: the Docker VM has 7.7 GiB and is shared with other projects' containers, plan E6); log to `/work/logs/<target>.log`. After each, print a summary line: target, seconds, `stat::number_of_executed_units`, corpus files, artifacts.
   - `reproduce <target> <artifact>`: one run on that input.
   - `--clean`: remove the three volumes.
   Refuses to start a container whose name exists; `trap` removes the script's containers by exact name; exit 2 "not run: Docker unavailable"; never touches another container, volume or image.
7. Smoke run: `fuzz.sh setup`, `seeds`, `build`, then `run all --seconds 60` (with `--fork` for `pdf_metadata` only). Every target other than `pdf_metadata` must finish its 60 s with no artifact. An artifact is reproduced with `reproduce`; a defect in our code is reported with the artifact's path and the stack (09 fixes findings; this section only builds the harness): report it, do not fix it.
8. `docs/implementation/fuzzing.md`: what is fuzzed and why (the plan's inventory with section 03's rows; 04 adds two), what is not and why (plan, Parsers of outside input), how the targets are built (nightly, AddressSanitizer, the container, the pinned versions), the seeds and why none is committed, how to run (`fuzz.sh` commands), how a finding is triaged (reproduce, minimise with `cargo fuzz tmin`, a regression test in the owning crate with the minimised bytes inline, then fixed), `## Results` with the smoke run's table (target, date, seconds, executions, corpus, artifacts) and `## Findings` (empty, or the smoke run's) for 09 to fill. `docs/testing.md` `## Fuzzing`: one paragraph and a link; run `fuzz.sh build` after changing a parser's public signature, since the workspace checks do not build `fuzz/`.

## Tests

New: the thirteen targets and the `seeds` binary, built and smoke-run by `fuzz.sh` (step 7).

Run (affected only):
- `.agents/scripts/fuzz.sh setup`, `seeds`, `build`, `run all --seconds 60`
- `cargo fmt --manifest-path fuzz/Cargo.toml` and `cargo clippy --manifest-path fuzz/Cargo.toml --bins -- -D warnings` on the host's stable toolchain (it builds without the sanitizer; `libfuzzer-sys` builds its C++ with the host compiler); if `libfuzzer-sys` does not build on macOS, run the same two commands through the container's stable toolchain instead and say so

## Docs

- `docs/implementation/fuzzing.md`: created. `docs/testing.md`: `## Fuzzing`.

## Flags

New crate outside the workspace (`fuzz/`), new dependency `libfuzzer-sys` (fuzz only; licence includes NCSA, accepted by proposal D8 for `fuzz/` only), tools `cargo-fuzz` and nightly in a container volume. Runs Docker with network for the first setup.

## Manual checks

None.

## Notes

- `cargo fuzz` refuses to run outside a crate with `cargo-fuzz = true` metadata; with `--fuzz-dir fuzz` it can run from `/src`. Check the flag's name in 0.13.2.
- The workspace's `rust-toolchain.toml` would make `cargo` in `/src` use 1.101.0: every nightly command uses `cargo +"$FUZZ_TOOLCHAIN"`.
- The workspace's lints do not apply to `fuzz/` (another workspace); keep the code free of `unwrap` on parser results anyway, since a panic there would be reported as a finding of ours.
- `aws-lc-sys` and `libsqlite3-sys` (04) build C code without the sanitizer; that is expected.

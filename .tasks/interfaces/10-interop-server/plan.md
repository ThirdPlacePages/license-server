# 10: Interoperability: `lcpchecker` against our server

After: 07, 09

## Goal

Add `.agents/scripts/interop-server.sh`, which builds our `lcp-api` and `lcp` for Linux, runs them in a container on a private Docker network with throwaway keys, issues licences through our admin API, and has EDRLab's `lcpchecker` 2.1.0 check them at level 4 (licence, Status Document, fresh licence, register, renew, return) against our server. Run it, record what passes and what fails, and fix the script's own defects; report our server's.

## Acceptance criteria

- AC10: "`lcpchecker` runs against our server; its report is recorded with what passes and fails."
- Proposal, Protocol and compatibility: LSD §2 and §3 routes, methods, parameters, media types and problem responses verified with EDRLab's `lcpchecker` run against our server; LCP §3.5 and §7.2 links fetched over HTTP.
- `AGENTS.md`, Compatibility is proven: the claim names the profile (`http://readium.org/lcp/basic-profile`) and the tool (`lcpchecker` 2.1.0 built with a throwaway root); nothing about a reading app.

## Specification

- `lcp-server` clone, `docs/checker.md` (Markdown, not Go source): `lcpchecker [-passphrase] [-level] [-verbose] filepath`; level 1 checks the licence, 2 the Status Document, 3 the fresh licence, 4 that the licence can be registered, renewed and returned.
- Record 0016 and its amendment by licensing 05 (Go tools with a throwaway chain): Go tools are built and run in containers outside the repository from the clone mounted read-only; `lcpchecker` is built from a copy in which only `pkg/check/data/cacert-edrlab-test.pem` is replaced by the run's throwaway root; no `.go` file is opened; nothing they write is committed; automated checks use throwaway keys made at test time; without Docker the check is reported as not run.
- `docs/implementation/observed-lcp-server.md`, `lcpchecker` results: it exits 0 whatever it logs; offline, reachability checks log errors; it warns on an `http` status link (LSD-2.1-5).
- `docs/implementation/interoperability.md` and `.agents/scripts/interop-lcpencrypt.sh`: the pinned images (`golang:1.24-trixie@sha256:…`, `debian:trixie-slim@sha256:…` as `tpp-interop-runtime:<digest prefix>`), the `tpp-interop-gomod` volume, running as the caller's user, the result format and `--record`.

## Files

Owns:
- `.agents/scripts/interop-server.sh` (mode 755): create
- `.agents/scripts/interop/server_flow.py`, `.agents/scripts/interop/server_report.py`: create
- `crates/lcp-api/tests/interop.rs`: create
- `docs/implementation/interoperability.md`: modify, add `## Server` with the method, what it proves and its results table
- `docs/testing.md`: modify, `## Interoperability`: add this script
- `docs/implementation/compatibility-matrix.md`: modify, `### Test tools` only: what this run shows about `lcpchecker` against our server

Must not touch:
- `crates/**/src/**`, `Cargo.toml` files, `Cargo.lock`: a defect `lcpchecker` finds in our server is reported with its log line, not fixed here.
- `.agents/scripts/interop-lcpencrypt.sh`, `.agents/scripts/interop-licensing.sh` and their helpers.

## Steps

1. Read `.agents/scripts/interop-lcpencrypt.sh` and `interop-licensing.sh` (options, `trap`, names, pinned images, the runtime image's Dockerfile, how `lcpchecker` is built with the throwaway root), `docs/implementation/interoperability.md`, `docs/testing.md`, the clone's `docs/checker.md`, `docs/operations/configuration.md` and the `lcp-api` tests' helpers. Reuse those patterns; change neither script.
2. `crates/lcp-api/tests/interop.rs` (header of `docs/testing.md`): `#[test] #[ignore = "run by .agents/scripts/interop-server.sh"] fn write_server_material()` writing into `LCP_INTEROP_DIR` (keys at `0o600`): `chain/root.pem`, `chain/provider.pem`, `chain/provider-key.pem` from `certs::chain()`; `keys/kek-1.hex` (64 random hex digits); `token.txt` from `lcp_service::auth::new_token()`; `passphrase.txt` (a fixed throwaway passphrase) and `user-key.hex` (its SHA-256); `input/sample.epub` (`EpubBuilder::epub3().build()`); `lcp.toml` in 01's format with container paths under `/work`: `public_base_url = "http://tpp-interop-srv-server:8080"`, `provider = "https://provider.example"`, `allow_test_profile = true`, `database.url = "sqlite:///work/db/lcp.sqlite"`, `storage.directory = "/work/storage"`, the KEK and credential, `[server]` with `reader_address = "0.0.0.0:8080"`, `admin_address = "0.0.0.0:8081"` and the token's hash, `[log] format = "json"`; empty directories `db/`, `storage/`, `ours/`.
3. `.agents/scripts/interop/server_flow.py` (standard library; `python3 -I`; arguments: work directory, reader URL, admin URL): read the token and the user key (never print them); wait for `GET /health` on both (at most 30 s); upload `input/sample.epub` to `POST /admin/v1/publications?reference=interop-epub`; issue `ours/loan.lcpl` (loan: start yesterday, end in 14 days, `renewal.max_end` in 40 days, period 7 days, name and email encrypted, hint URL `http://tpp-interop-srv-server:8080/health` so the hint is reachable) and `ours/purchase.lcpl` (purchase); write each body as received and `ours/ids.json`; any status other than 201 is an error naming the step.
4. `.agents/scripts/interop/server_report.py` (argument: a directory of `lcpchecker` logs, one per licence): one result line per check that `lcpchecker` logs, grouped by level (licence, Status Document, fresh licence, register, renew, return); `PASS` for an info line of a check that passed, `FAIL` with the message for each `level=error` line, `WARN` for each `level=warning` line; writes `lcpchecker-server.txt`; exits 0. The first run of the script shows which messages `lcpchecker` prints at levels 2 to 4: write the classification from that output (step 8), never from Go source, and keep the raw logs in the work directory.
5. `.agents/scripts/interop-server.sh` (header comment in the style of `new-worktree.sh`; `set -euo pipefail`), options `--record` and `--keep`:
   1. Requires `docker info` (else "not run: Docker unavailable", exit 2), `cargo`, and the clone at `${LCP_SERVER_SRC:-<main checkout>/../tpp_drm_refs/lcp-server}` with `pkg/check/data/cacert-edrlab-test.pem`; records the clone's commit and tag, warning when not `v2.1.0`.
   2. Names: containers `tpp-interop-srv-build`, `tpp-interop-srv-gobuild`, `tpp-interop-srv-server`, `tpp-interop-srv-client`; network `tpp-interop-srv-net` (created `--internal`: no route out); volumes `tpp-interop-srv-cargo` and `tpp-interop-srv-target` (Cargo registry and target directory, kept between runs) and Phase 2's `tpp-interop-gomod`; the runtime image of Phase 2. Refuse to start if one of the containers or the network exists. `trap` removes those containers and the network by name only, and the work directory (`mktemp -d "${TMPDIR:-/tmp}/tpp-interop-srv.XXXXXX"`) unless `--keep`. Never another container, network, volume or image.
   3. `LCP_INTEROP_DIR="$WORK" cargo test -p lcp-api --test interop -- --ignored --exact write_server_material`.
   4. Build our Linux binaries in `rust:1.101.0-trixie` pinned by digest (look the digest up once and pin it as the Phase 2 script pins its images; it has the C compiler `aws-lc-sys` needs), as `tpp-interop-srv-build`, the repository mounted read-only at `/src`, `CARGO_TARGET_DIR=/target` on `tpp-interop-srv-target`, `CARGO_HOME` registry on `tpp-interop-srv-cargo`: `cargo build --release --locked -p lcp-api -p lcp-cli`, then copy `lcp-api` and `lcp` into `$WORK/bin`.
   5. Build `lcpchecker` with the throwaway root exactly as `interop-licensing.sh` does, as `tpp-interop-srv-gobuild`, into `$WORK/bin`.
   6. In the runtime image, as the caller's user, `--network tpp-interop-srv-net`, `$WORK` mounted at `/work`: `lcp db migrate` (`LCP_CONFIG=/work/lcp.toml`, client container); start `tpp-interop-srv-server` detached with `lcp-api --config /work/lcp.toml`; run `server_flow.py` as `tpp-interop-srv-client` with `http://tpp-interop-srv-server:8080` and `:8081`.
   7. For each of `ours/loan.lcpl` and `ours/purchase.lcpl`: `lcpchecker -verbose -level 4 -passphrase "$(cat passphrase.txt)" /work/ours/<file>` in the client container on the network, output to `$WORK/lcpchecker/<file>.log` (`|| true`: it exits 0 regardless). Then `server_report.py` on that folder. Copy the server's JSON log (`docker logs tpp-interop-srv-server`) to `$WORK/server.log` and check with `grep -F` that it holds neither licence id of `ids.json` nor the token (a `FAIL` line otherwise).
   8. Stop and remove the server and the network. Summary: one line per level and licence (pass, fail and warning counts, the failing messages), the log check, the `lcp-server` commit, the date; to `$WORK/result.md` and standard output; with `--record`, a row appended to the results table of `## Server`. Exit 0 when the script ran to the end (failures of `lcpchecker` are results to record, AC10), 1 when a step of the script itself failed, 2 when not run.
6. Run the script with `--record` (Docker is available; the first build needs the network). Read every `FAIL` and `WARN`: for each, find in LSD or LCP whether our server, `lcpchecker` or the script is wrong. Fix the script's mistakes in this section's files. For our server's, write in the report the line, the specification section and the file that would change; do not mark it passing. For `lcpchecker`'s (a check stricter or looser than the specification, such as the warning on an `http` status link that the private network forces, LSD-2.1-5), say so in `## Server` with the section.
7. `docs/implementation/interoperability.md`, `## Server`: what the script runs, what it proves (our server's licences, Status Documents and interactions as `lcpchecker` 2.1.0 checks them, for the basic profile, under a throwaway root, on SQLite; not a reading app, not PostgreSQL, not EDRLab's root), what it does not, how to run it, and the results table with the recorded row and each failure with its explanation. `docs/testing.md`, `## Interoperability`: the script, its requirements, its ignored test and `LCP_INTEROP_DIR`, nothing committed. `docs/implementation/compatibility-matrix.md`, `### Test tools`: one sentence linking `## Server` for what `lcpchecker` reported against our server.

## Tests

New:
- `crates/lcp-api/tests/interop.rs`: ignored, run by the script.

Run (affected only):
- `cargo test -p lcp-api --test interop` (compiles; the test is ignored)
- `cargo clippy -p lcp-api --all-targets -- -D warnings`
- `.agents/scripts/interop-server.sh --record`

## Docs

- `docs/implementation/interoperability.md`: `## Server` with the first recorded run.
- `docs/testing.md`, `docs/implementation/compatibility-matrix.md`: as in step 7.

## Flags

Runs Docker and needs the network for the first builds. Every container and the network are named `tpp-interop-srv-*`; nothing publishes a host port. Human step: none.

## Manual checks

- (human: PO) Optional: open a licence issued by a local server (11) in Thorium with EDRLab's published test certificate loaded from outside the repository (record 0016); expected: the publication downloads from `/publications/{id}` and opens with the passphrase, and return and renew work from the app. Not required to close this task; no compatibility with Thorium is claimed until it is done and recorded.

## Notes

- Other projects' containers run on this machine: never filter, prune or remove by pattern.
- The work directory holds the throwaway private key, the KEK, the token and the server's logs: never print, copy into the repository or report them.
- If `rust:1.101.0-trixie` does not exist, use the newest `rust:1-trixie` pinned by digest: `rust-toolchain.toml` makes `rustup` fetch 1.101.0 on the first build.

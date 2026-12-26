# Plan: Production hardening (Phase 7)

Proposal: [proposal.md](proposal.md)

## Approach

This task builds on `task/status-lifecycle` (Phase 4), `task/interfaces` (Phase 5) and `task/post-quantum` (Phase 6), which must all be merged into `main` before Execute starts (`progress.md`). The plan was written on 2026-12-26 against the real code on `main` (Phases 0 to 3), the real code of `lcp-store` and `lcp-test-support` on `task/status-lifecycle/integration` (sections 01 to 06 landed, `341ed7c`), and the APIs that `.tasks/interfaces/` and `.tasks/post-quantum/` fix for `lcp-service`, `lcp-api` and `lcp-cli`. Those plans are deleted when their tasks complete; what they built is described in `docs/crates/*.md`, `docs/operations/*.md` and records 0021 to 0028. Every section starts by reading, on the integration tip, `Cargo.toml`, `docs/conventions.md`, `docs/testing.md`, the docs page of each crate it changes and the real code of every item it calls. If an item named here does not exist on the tip or has another signature, the section adapts when the change is mechanical (a renamed function, an extra argument, a struct built by literal in more places) and stops and reports otherwise.

Items this plan relies on, by crate (as their plans fix them):

- `lcp-publication` (on `main`): `pdf::{protect, inspect, decrypt, PdfOptions, Cover, CoverType}`, the private `pdf::protect::read_metadata` (the only call into `lopdf`: `lopdf::Document::load_metadata_mem` under `catch_unwind`), `error::{PublicationError, LimitKind, Unreadable}`, `limits::Limits`, `inspect::inspect`, `epub::{protect, inspect, decrypt}`.
- `lcp-protocol` (on `main`): `json::parse`, `license::parse_license`, `status::parse_status`, `problem::parse_problem_details`, `timestamp::parse_rfc3339` (public since status-lifecycle 05).
- `lcp-crypto` (on `main`): `pki::{certificate_validity, CertificateCheck::new}`, `signing::certificate_der`; with `experimental-pq`, `hybrid::split_hybrid`.
- `lcp-license`: `verify::{verify_license, VerifyOptions}`, `interaction::parse_query`, `issue`, `render`; with `experimental-pq`, `verify::verify_hybrid_license`.
- `lcp-test-support`: `certs::{chain, chain_with, shared_chain}`, `epub::EpubBuilder`, `pdf::sample_pdf`, `raw_zip`, `postgres::{start, TestPostgres}` (real code on the status-lifecycle branch: `TestPostgres` holds a private `ContainerAsync<Postgres>`, `url()`, `name()`).
- `lcp-store`: `Store`, `StoreError`, `schema::migrate`, `reseal`, `key_usage`, its `tests/common` (`on_both_engines!`).
- `lcp-service`: `settings::ServiceSettings`, `config::{Config, load, load_from_str, open_service, ConfigError, ConfigWarning}`, `service::{Service, ServiceParts, StartError}`, `publications::{add_publication, AddPublication}` (protection on a blocking thread behind the publication semaphore), `lifecycle::{rotate_keys, key_usage}`, `licences::{license_document, fresh_license}`, record 0025 (active and retired signing credentials).
- `lcp-api`: `serve::{run, reader_router, admin_router, Server}`, its `tests/common` (`TestApi`, `on_both_engines!`, `MockConnectInfo`), the reader routes `GET /lsd/{id}`, `POST /lsd/{id}/register`, `PUT /lsd/{id}/renew`, `PUT /lsd/{id}/return`, `GET /licenses/{id}`, the admin routes under `/admin/v1`, `GET /health`, `GET /ready`.
- `lcp-cli`: `run(Profiles) -> ExitCode`, `src/{cli,offline,admin}.rs`, `encrypt`, `db migrate`, `kek rotate`, `publication add`, `license create|document|status`, its `tests/common`.

Five pieces of work, in this order:

1. **PDF isolation** (01, 02, record 0029). The only third-party parser of outside input is `lopdf`, called once, by PDF protection, to read the title and page count (`pdf::protect::read_metadata`). `lcp_publication::isolation` runs that call in a child process of the same binary: the parent writes the PDF bytes to the child's standard input and reads one JSON line back; the child applies its own limits first, then parses on a thread with a bounded stack. The child never sees a key: encryption stays in the parent. `pdf::protect_isolated` is `pdf::protect` with the metadata read through a `PdfIsolation`. `lcp-service`, `lcp-cli` (`encrypt`) and `lcp-api` use it, and both binaries enter the child at the top of `run` (02). EPUB processing, and inspection and decryption of PDF packages, run no third-party parser and stay in process (proposal D4).
2. **Fuzzing** (03, 04, 09). A `fuzz/` crate, its own Cargo workspace, with one libFuzzer target per parser entry point of outside input (inventory below), seeds generated at run time from `lcp-test-support`, built and run by `.agents/scripts/fuzz.sh` in a Linux container on a pinned nightly. 09 runs every target for a recorded duration, triages and fixes what it finds.
3. **Dependency audit** (05). `deny.toml` (advisories, licences, bans, sources) and `.agents/scripts/audit.sh`, which runs `cargo-deny` in a container over the workspace and the fuzz workspace.
4. **Concurrency, load, recovery and rotation** (06, 07, 08): HTTP-level concurrency tests on both engines, an `#[ignore]`d load run against the release binary, `lcp db backup` for SQLite and a tested restore on both engines, and end-to-end rotation of the signing certificate and the key-encryption key.
5. **Review and documentation** (10 to 13): operations pages, the security review by fresh agents with its fixes, interoperability and certification brought up to date, and the root project files.

Isolation contains crashes and resource exhaustion, not code execution: the child runs as the server's user and could read its key files and database if a parser defect let an attacker run code. Record 0029, the risk register (02) and `SECURITY.md` (13) say so. The child also sets `RLIMIT_CORE` to 0 first, and on Linux a parent-death signal (rustix's safe `set_parent_process_death_signal`, read in rustix 1.1.7's `src/process/prctl.rs`) and is spawned from `/proc/self/exe`; `Service::open` probes it once at start (02).

### What each limit does, by operating system

Probed on 2026-12-26 with throwaway code under the scratch directory, built with rustc 1.101.0 on macOS 27.2 (aarch64) and with rustc 1.100.1 in `rust:1-trixie` (Linux 6.x, aarch64, under Docker), the child setting its own limits through `rustix` 1.1.7 (`rustix::process::setrlimit`) and then allocating 2 GiB, spinning, or recursing:

| Limit | Linux | macOS | Used |
|---|---|---|---|
| `RLIMIT_AS` (address space) | Enforced: the allocation fails and Rust aborts ("memory allocation of … bytes failed", SIGABRT). | Refused: `setrlimit` returns `EINVAL` for any value below the process's current virtual size (about 466 GiB at start); accepted above it, where it bounds nothing. | Yes, on Linux; skipped on macOS. |
| `RLIMIT_DATA` | Enforced like `RLIMIT_AS` (Linux 4.7 and later count private anonymous mappings). | Same `EINVAL` as `RLIMIT_AS`. | No: `RLIMIT_AS` also covers the thread's stack and file mappings. |
| `RLIMIT_RSS` | Accepted, not enforced. | Same constant as `RLIMIT_AS` on Darwin. | No. |
| `RLIMIT_CPU` | Enforced: SIGXCPU at the soft limit (SIGKILL when soft equals hard). | Enforced: SIGXCPU. | Yes, as a backstop if the parent dies. |
| `RLIMIT_STACK` lowered at run time | Enforced for the main thread (SIGSEGV). | Not enforced: the main thread keeps the stack it was given at exec. | No. |
| Thread stack (`std::thread::Builder::stack_size`) | Enforced: "has overflowed its stack", SIGABRT. | Enforced: same message, SIGABRT. | Yes: the parser runs on such a thread. |
| Wall clock | The parent kills the child (`Child::kill`, SIGKILL) at the deadline and reaps it. | Same. | Yes. |

`lopdf` 0.48.0 overflows an 8 MiB thread stack on a PDF whose trailer `/Info` points at a chain of 20 000 stream objects, each `/Length` referring to the next (about 1.6 MB; 5 000 links pass), probed the same day. RUSTSEC-2026-0187 (nested arrays, patched in 0.42.0) is another recursion of the same parser.

The workspace's `unsafe_code = "forbid"` shapes the design: `std::os::unix::process::CommandExt::pre_exec` is an `unsafe fn` (probed: E0133 under the lint), so limits cannot be set between fork and exec and the child sets them itself before reading any input; a counting `#[global_allocator]` needs `unsafe impl GlobalAlloc` (probed: refused by the lint), so memory is bounded by the operating system only, and on macOS not at all. `rustix`'s `setrlimit` is a safe function; its `unsafe` stays inside that crate.

### Parsers of outside input and their fuzz targets

| Entry point | Outside input | Target | Section |
|---|---|---|---|
| `lcp_protocol::json::parse` | every JSON document we read | `json` | 03 |
| `lcp_protocol::license::parse_license` | licences (CLI, any server's) | `license` | 03 |
| `lcp_protocol::status::parse_status` | Status Documents | `status` | 03 |
| `lcp_protocol::problem::parse_problem_details` | problem bodies of other servers | `problem` | 03 |
| `lcp_protocol::timestamp::parse_rfc3339` | `end` of a renew, `--at` | `timestamp` | 03 |
| `lcp_license::interaction::parse_query` | the query of an LSD request | `interaction_query` | 03 |
| `lcp_license::verify::verify_license` and, with `experimental-pq`, `verify_hybrid_license` | licences, their signature and certificate | `verify_license` | 03 |
| `lcp_crypto::pki::certificate_validity`, `pki::CertificateCheck::new`, `signing::certificate_der` | certificates and CRLs | `certificate` | 03 |
| `lcp_publication::inspect::inspect` | EPUBs and PDF packages | `inspect` | 03 |
| `lcp_publication::epub::protect` | uploaded EPUBs | `epub_protect` | 03 |
| `lcp_publication::epub::decrypt` | protected EPUBs | `epub_decrypt` | 03 |
| `lcp_publication::pdf::{inspect, decrypt}` | PDF packages | `pdf_package` | 03 |
| `lcp_publication::pdf::read_metadata` (`lopdf`, created by 01) | uploaded PDFs | `pdf_metadata` | 03 |
| `lcp_api::serve::reader_router` (path, query, headers, `X-Forwarded-For`, body) | reading apps | `reader_request` | 04 |
| `lcp_api::serve::admin_router` (bearer header, queries, JSON bodies, uploads) | the operator's platform | `admin_request` | 04 |

Not fuzzed, with the reason recorded in `docs/implementation/fuzzing.md` (03): the configuration file, key files and User Key files (the operator's own files, read once at start or by a command the operator runs; `toml` and `pkcs8` are third-party parsers of trusted input); pinned ML-DSA public keys (given out of band by the verifier, record 0028).

### Dependencies

Versions, licences and advisories read from crates.io and the RustSec advisory database (commit `bc59f0e1a3b483937cc168f612e1fee83e0216ec`, 2026-12-24) on 2026-12-26.

| Crate or tool | Version, features | Licence | Kind, added by | Why; advisories |
|---|---|---|---|---|
| `rustix` | 1.1.7, `default-features = false`, `std`, `process`, under `[target.'cfg(unix)'.dependencies]` | Apache-2.0 WITH LLVM-exception OR Apache-2.0 OR MIT | normal, `lcp-publication` (01) | The child's `setrlimit` in safe Rust (probed on both systems). Bytecode Alliance, released 2026-12-22; already in `Cargo.lock` through Phase 4's dependencies (read on `task/status-lifecycle/integration`). RUSTSEC-2026-0486 (unsound `fs::*xattr`, patched in 1.1.6) does not apply to 1.1.7 or to `process`. `nix` 0.32 and `rlimit` would do the same; `rustix` is maintained and already resolved. |
| `libfuzzer-sys` | 0.4.13 | (MIT OR Apache-2.0) AND NCSA | normal, `fuzz/` only (03) | The libFuzzer driver of `cargo fuzz`, rust-fuzz, released 2026-06-04; re-exports `arbitrary` 1.x. No advisory. |
| `cargo-fuzz` | 0.13.2, installed in a container volume | MIT OR Apache-2.0 | tool (03) | Builds and runs the targets with the sanitizer on nightly. Released 2026-06-09. |
| Rust nightly | `nightly-2026-12-15` (rustc 1.102.0-nightly 995a63205), installed in a container volume | MIT OR Apache-2.0 | tool (03) | `-Zsanitizer=address`, which `cargo fuzz` needs. Checked present on static.rust-lang.org. |
| `cargo-deny` | 0.22.3, installed in a container volume | MIT OR Apache-2.0 | tool (05) | Advisories, licences, bans and sources from one policy file. Embark Studios, released 2026-12-03, MSRV 1.95. `cargo-audit` 0.23.0 checks advisories only. |
| `rust:1-trixie` | `@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f` (rustc 1.100.1) | image | tool (01, 03, 05) | Base image of the container scripts; the toolchains of `rust-toolchain.toml` (1.101.0) and the nightly are installed into it by `rustup`. No `rust:1.101.0-*` tag exists on Docker Hub (`docker manifest inspect`, 2026-12-26). |

The `fuzz/` crate's other dependencies are our crates by path and the versions the workspace already uses (`tokio`, `axum`, `tower`, `http-body-util`); its `Cargo.lock` is its own and committed.

## Engineering decisions

| # | Decision | Reason |
|---|---|---|
| E1 | The isolation is `lcp_publication::isolation`, a library module, so an embedding application isolates the same way. Its child is entered by `isolation::run_child_if_requested()` as the first statement of `lcp_cli::run` and `lcp_api::serve::run`, before clap, logging or a runtime; an embedding application calls it as the very first line of its own `main`. `Service::open` probes the child once at start and refuses to start, naming the hook, when the probe does not answer as a child does (02). On Linux the program is `/proc/self/exe`. | Proposal D1 and Who and where (embedding application); record 0009: production binaries build their own `main` and call `run`. |
| E2 | The child applies its own limits as its first act, through `rustix::process::setrlimit`; it never reads input before they hold. On Linux a limit it cannot apply ends it with the protocol-failure code (fail closed); on macOS `RLIMIT_AS` is not attempted. | `pre_exec` is `unsafe` and the workspace forbids `unsafe` (probed). Table above. |
| E3 | The stack bound is the parser thread's `stack_size`, on both systems; `RLIMIT_STACK` is not used. | Probed: the only stack bound that holds on macOS. |
| E4 | Child protocol: `<program> --lcp-pdf-metadata-child-v1 <max_input_bytes> <memory_bytes> <stack_bytes> <cpu_seconds>`; environment cleared; standard input the PDF; standard output one JSON object (`{"pages":N,"title":…}` or `{"refusal":"<kind>"}`), at most 1 MiB; standard error discarded. Exit 0 with a well-formed answer gives the metadata or the `Unreadable` refusal; death by a signal or the parent's deadline gives `PublicationError::LimitExceeded { kind: LimitKind::PdfParser }` (a refusal, 422); a spawn failure, any other exit or a malformed answer gives `PublicationError::Io` with a fixed message (500). | The child holds no key and learns nothing but the PDF; a version in the argument makes a child of another binary version refuse instead of answering wrongly; `LimitExceeded` already maps to a refusal in `lcp-service` (interfaces 02). |
| E5 | `fuzz/` is its own Cargo workspace (`[workspace] members = ["."]`), outside the workspace checks, with its own committed `Cargo.lock`; the root `Cargo.toml` does not change for it. Seeds are written at run time by the crate's `seeds` binary from `lcp-test-support` and the vendored Readium fixtures; corpora and crash artifacts live in a work directory outside the repository; nothing a fuzzer writes is committed except regression inputs turned into tests. | `cargo fuzz` needs nightly; record 0016: no committed material we did not make by hand or by our own test support. |
| E6 | Every container script follows `interop-lcpencrypt.sh`: `set -euo pipefail`, a header comment, image pinned by digest, toolchains installed by `rustup` into named volumes (`tpp-<script>-rustup` mounted at the image's `/usr/local/rustup`, `tpp-<script>-cargo` at `/usr/local/cargo`, `tpp-<script>-target` at `/target`), the three volumes `chown`ed once to the caller by a one-off root container, containers named `tpp-<script>-*`, no published port, `--user "$(id -u):$(id -g)"`, a `trap` that removes its containers by exact name, exit 2 with "not run" without Docker. Every container has a `--memory` cap (builds and tests 4 GiB, each fuzz container 2 GiB, the audit 2 GiB) and at most two fuzz containers run at once by default, because the Docker VM (12 CPUs, 7.7 GiB) is shared with other projects' running containers and must never reach its OOM killer. `rustup` runs with `RUSTUP_TOOLCHAIN` set, so `rust-toolchain.toml` is obeyed or overridden on purpose. | `AGENTS.md`: nothing installed on the machine, containers `tpp-*`, loopback only, removed after use; other projects' containers are never touched. |
| E7 | Process-level tests (AC1, the load run) start the real `lcp-api` binary from `CARGO_BIN_EXE_lcp-api` with a configuration on `127.0.0.1` and talk to it through a minimal HTTP/1.1 client over `tokio::net::TcpStream` in the test helpers (`Connection: close`, `Content-Length` bodies). No HTTP client dependency. | A crash of the parent can only be seen from outside the process; a client crate would be a new dependency for tests. |
| E8 | In-process tests (service, routers through `oneshot`) run with PDF isolation off, set in their settings helpers: a test binary cannot be the child. Isolation itself is tested through real binaries (02) and through a `harness = false` test of `lcp-publication` whose `main` enters the child first (01). | `current_exe()` of a libtest binary would run the test harness, not the child. |
| E9 | Concurrency tests drive the routers in process on a multi-thread runtime, every request spawned before any is awaited, on both engines; they assert only what holds in every interleaving (counts, final state, event order), never timing. | Same pattern as status-lifecycle 09 and interfaces E12; not flaky. |
| E10 | Backup of PostgreSQL is PostgreSQL's (`pg_dump --format=custom`, `pg_restore`); of SQLite, `lcp db backup <FILE>` (an online `VACUUM INTO` into a new `0o600` file). The restore test runs `pg_dump` and `pg_restore` inside the test's own PostgreSQL container through a new `TestPostgres::exec`. | Proposal D7; the documented commands are the tested ones. |
| E11 | Sections 09 (fuzz run) and 11 (security review) may land several commits each, all with their section's trailer: 09 one commit per finding fixed beyond the first, 11 one commit per finding fixed. Section 11 is run by the orchestrating session itself, which dispatches the read-only Opus reviewers and the Sonnet fix agents its plan describes. This overrides `/task-execute` step 3 (one agent, one commit) for those two sections. | `AGENTS.md`: Review agents use `opus`, start fresh and work read-only; implementation and fix agents use `sonnet`. |
| E12 | Section 01 writes the skeleton of `docs/testing.md` for the whole task: `## PDF isolation` (filled), then `## Fuzzing`, `## Dependency audit`, `## Concurrency and load`, `## Backup and restore`, each reading "Filled when built."; 03, 05, 06 and 07 replace only their line. | 05, 06 and 07 run in parallel; hunks apart cherry-pick cleanly. |
| E13 | No section adds a migration or changes the HTTP contract (`crates/lcp-api/openapi.json` unchanged; `.agents/scripts/regen-openapi.sh` leaves it so). The public additions are `lcp_publication::isolation`, `pdf::{PdfMetadata, read_metadata, protect_isolated}`, `LimitKind::PdfParser`, the `[pdf_isolation]` settings, `Store::backup_to`, `Service::backup_database`, `lcp db backup`, `TestPostgres::exec` and `certs::provider_under`. | Hardening changes no wire behaviour (proposal, Protocol and compatibility). |
| E14 | Load numbers are measurements of one run on the development machine, recorded with the machine, engine, commit and date; "broken" means an error status, a lost invariant, a timeout or a leak (proposal D10). A defect the load run finds is reported by 06 with its evidence and fixed in a commit the orchestrator schedules, not inside 06. | Proposal, Out: performance work beyond fixing what is broken. |

## Sections

| # | Section | Area | After | Covers | Est. lines |
|---|---|---|---|---|---|
| 01 | [pdf-isolation](01-pdf-isolation/plan.md) | `lcp-publication`, `lcp-test-support`, workspace, record 0029, `linux-test.sh`, docs | - | AC1 | 800 |
| 02 | [pdf-isolation-apps](02-pdf-isolation-apps/plan.md) | `lcp-service`, `lcp-cli`, `lcp-api`, docs | 01 | AC1, AC7 | 650 |
| 03 | [fuzz-harness](03-fuzz-harness/plan.md) | `fuzz/`, `fuzz.sh`, docs | 01 | AC2 | 800 |
| 04 | [fuzz-http](04-fuzz-http/plan.md) | `fuzz/` | 02, 03 | AC2 | 450 |
| 05 | [dependency-audit](05-dependency-audit/plan.md) | `deny.toml`, `audit.sh`, docs | 01, 04 | AC3 | 400 |
| 06 | [concurrency-load](06-concurrency-load/plan.md) | `lcp-api` tests, `load.sh`, docs | 02 | AC4 | 750 |
| 07 | [backup-restore](07-backup-restore/plan.md) | `lcp-store`, `lcp-service`, `lcp-cli`, `lcp-test-support`, docs | 02 | AC5, AC7 | 700 |
| 08 | [key-rotation](08-key-rotation/plan.md) | `lcp-cli` tests, `lcp-test-support` (`certs`), docs | 02 | AC6, AC7 | 550 |
| 09 | [fuzz-run](09-fuzz-run/plan.md) | fuzz run, parser fixes, docs | 04 | AC2 | 300 to 800 |
| 10 | [operations-docs](10-operations-docs/plan.md) | `docs/operations/` | 06, 07, 08 | AC7 | 600 |
| 11 | [security-review](11-security-review/plan.md) | whole repository (orchestrator) | 05, 09, 10 | AC8 | by findings |
| 12 | [interop-certification](12-interop-certification/plan.md) | interop scripts' results, `docs/implementation/` | 11 | AC7 | 450 |
| 13 | [project-docs](13-project-docs/plan.md) | root files, README | 11, 12 | AC7 | 600 |

04 is below the usual size but changes `fuzz/Cargo.toml` and `fuzz/Cargo.lock` after 02 has fixed the settings the HTTP targets build, so it cannot fold into 03 without making 03 wait for 02; it cannot fold into 09 either, because 05 audits the fuzz workspace's final dependencies while 09 runs.

## Waves

- Wave 1: 01
- Wave 2: 02, 03 (after 01)
- Wave 3: 04 (after 02, 03), 06, 07, 08 (after 02)
- Wave 4: 05 (after 01, 04), 09 (after 04), 10 (after 06, 07, 08)
- Wave 5: 11 (after 05, 09, 10)
- Wave 6: 12 (after 11)
- Wave 7: 13 (after 11, 12)

## Shared files

| File | Sections, in order | Rule |
|---|---|---|
| `Cargo.toml` (workspace) | 01 | Adds the `rustix` row only. |
| `Cargo.lock` | 01, 05 | 01 by cargo; 05 only `cargo update -p <crate> --precise <version>` to clear an advisory, each named in `deny.toml`'s notes and the commit message. Never a plain `cargo update`. |
| `fuzz/Cargo.toml`, `fuzz/Cargo.lock` | 03, 04, 05 | 03 creates them; 04 adds the HTTP dependencies and two `[[bin]]` rows; 05 only `--precise` updates for an advisory. 09 does not touch them: a fix that needs one stops and reports. |
| `.agents/scripts/fuzz.sh` | 03, 04 | 03 creates it; 04 adds its two targets to the fixed list of `run all` only. |
| `fuzz/src/lib.rs` | 03, 04 | 03 creates it with `pub mod seeds_support;` and `pub mod limits;`; 04 adds `pub mod http;` only. |
| `crates/lcp-publication/Cargo.toml`, `src/lib.rs`, `src/pdf/*`, `src/error.rs` | 01 | 09 may change `src/**` only to fix a finding, never the public API. |
| `crates/lcp-test-support/src/pdf.rs` | 01 | Adds `length_chain_pdf`. |
| `crates/lcp-publication/tests/pdf_isolation.rs` | 01, 09 | 01 creates it; 09 adds test functions for the contained `pdf_metadata` crash kinds, with generated inputs, at the end of its list. |
| `crates/lcp-test-support/src/postgres.rs` | 07 | Adds `exec`. |
| `crates/lcp-test-support/src/certs.rs` | 08 | Adds `provider_under`. |
| `crates/lcp-test-support/tests/builders.rs` | 01, 08 | 01: the `length_chain_pdf` test; 08: the `provider_under` test, at the file's end. |
| `crates/lcp-service/src/{settings,config,service,publications}.rs` | 02 | 07 does not touch them; it adds `src/backup.rs` and one `pub mod` line in `src/lib.rs`. |
| `crates/lcp-service/src/error.rs` | 07 | The `StoreError::BackupUnsupported` mapping only. |
| `crates/lcp-service/tests/common/mod.rs`, `crates/lcp-api/tests/common/mod.rs`, `crates/lcp-cli/tests/common/mod.rs` | 02 | Only where settings are built: isolation off (E8). Later sections put new helpers in their own test files. |
| `crates/lcp-api/tests/common/process.rs` | 02 | Created by 02 (the server process and the minimal client); 06 uses it unchanged and puts load helpers in `tests/load.rs`. |
| `crates/lcp-cli/src/lib.rs`, `src/offline.rs` | 02 | |
| `crates/lcp-cli/src/cli.rs`, `src/admin.rs`, `tests/arguments.rs` | 07 | `db backup` only. |
| `docs/testing.md` | 01, 03, 05, 06, 07 | 01 writes the skeleton (E12); each later section replaces the one line under its heading. 12 may add the run dates of the interop scripts under `## Interoperability` only. |
| `docs/operations/configuration.md` | 02, 10 | 02 adds `## PDF isolation` and rewrites `## Supervision and PDF uploads`; 10 reconciles the page. |
| `docs/crates/lcp-cli.md` | 02, 07 | 02: `encrypt` runs PDFs through the child; 07: `lcp db backup`. |
| `docs/crates/lcp-service.md` | 02, 07 | 02: the isolation setting under `## Publications`; 07: `## Backup`. |
| `docs/crates/lcp-publication-pdf.md` | 01 | |
| `docs/crates/lcp-test-support.md` | 01, 07, 08 | 01: `length_chain_pdf`; 07: `TestPostgres::exec`; 08: `provider_under`. 07 and 08 run in parallel: each adds its own row in a different part of the page (07 under the PostgreSQL section, 08 under the certificates section). |
| `docs/implementation/risk-register.md` | 02, 05, 11 | 02 replaces the row on the PDF abort; 05 adds the audit's accepted exceptions; 11 adds what the review leaves open. |
| `docs/implementation/fuzzing.md` | 03, 04, 09 | 03 creates it (method, inventory, not fuzzed, running); 04 adds two inventory rows; 09 fills `## Results` and `## Findings`. |
| `docs/decisions/0029-pdf-parser-isolation.md` | 01 | Written whole by 01. |
| `docs/decisions/0018-publication-processing-details.md` | 01 | One `- Amended …` line under its Status for record 0029, nothing else. |
| `docs/operations/README.md` | 10 | Index of the operations pages. |
| `docs/implementation/{interoperability,compatibility-matrix,certification}.md` | 12 | `interoperability.md`'s result tables also take rows from `--record` runs of 12 only. |
| `README.md`, `SECURITY.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `IMPLEMENTATION_STATUS.md`, `DECISIONS.md` | 13 | |
| `DECISIONS_FOR_REVIEW.md` | none | The run's file: the orchestrator updates row R17 when 02 lands. |
| `.tasks/hardening/proposal.md` | none | Decisions D4 to D11 were added with this plan. |

## Risks

- Phases 4 to 6 may land APIs that differ from their plans (`ServiceSettings` fields and how tests build it, `run`'s first lines, the reader router's signature, `TestApi`): every section reads the tip first and stops on a change that is not mechanical.
- On macOS the child has no memory limit (table above). Development machines can be exhausted by a hostile PDF; record 0029 and the configuration page say production runs on Linux. The Linux limit is proved by 01 through `.agents/scripts/linux-test.sh`, outside `cargo test` on macOS.
- `current_exe()` names the binary on disk: replacing it while the server runs starts children of another version. The versioned child argument turns that into a 500 on PDF uploads until restart; 10 documents "restart after replacing the binary".
- A fuzz finding may need a change larger than 09 can make: 09 records it as open with its artifact and reports; the orchestrator schedules the fix before 11, since AC2 allows no open finding.
- Fuzzing `pdf_metadata` in process crashes on the known `lopdf` recursion at once: 09 runs it with `-fork` and `-ignore_crashes=1`, checks every crash artifact against `protect_isolated` (refused, parent alive) and records the class as contained by record 0029, not open.
- Container scripts need the network for images, toolchains, crates and the advisory database the first time; without it they say "not run" and their checks are reported as such.
- The security review is by agents and is not called an audit (proposal D3).
- No reading app is tried; the compatibility matrix claims nothing new (12).

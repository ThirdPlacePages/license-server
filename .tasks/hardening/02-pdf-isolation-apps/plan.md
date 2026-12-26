# 02: PDF isolation in the service, the CLI and the API

After: 01-pdf-isolation

## Goal

Make every PDF the server or the CLI protects go through `lcp_publication::isolation`: a `[pdf_isolation]` configuration table with its limits, on by default; `lcp-service` protecting PDFs with `pdf::protect_isolated`; `lcp encrypt` doing the same; both binaries entering the child first. Prove over real processes that a PDF that aborts the parser is refused and the server answers the next request.

## Acceptance criteria

- AC1: "A PDF that aborts the parser is refused and the server answers the next request."
- AC7, in part: the configuration page describes the isolation as built.
- Proposal, Behaviour: "The API and the CLI protect, inspect and decrypt PDFs in a separate process with limits on memory, stack and time. A PDF that exceeds them is refused with a typed error; the server keeps serving." (Inspection and decryption run no PDF parser: proposal D4.)
- Proposal D5, D6.

## Specification

None (no wire behaviour). Record 0029 (01): what runs in the child, the limits, the outcomes. Record 0013: a refusal is `422 publication-rejected` (record 0027's admin problem), a processing failure `500`. Record 0024: settings come from the file and `LCP_` variables; the server refuses unsafe settings and names them.

## Files

Owns:
- `crates/lcp-service/src/settings.rs`: modify, the isolation setting
- `crates/lcp-service/src/config.rs`: modify, `[pdf_isolation]` read, checked and turned into settings; a `ConfigWarning` when off
- `crates/lcp-service/src/service.rs`: modify, resolve the `PdfIsolation` in `Service::open`; one `StartError` variant
- `crates/lcp-service/src/publications.rs`: modify, the PDF branch of `add_publication` only
- `crates/lcp-service/tests/common/mod.rs`, `crates/lcp-api/tests/common/mod.rs`, `crates/lcp-cli/tests/common/mod.rs`: modify, only where settings or configuration files are built (isolation off for in-process tests: plan E8)
- `crates/lcp-service/tests/config.rs`: modify, add the `[pdf_isolation]` tests
- `crates/lcp-cli/src/lib.rs`: modify, the child hook as the first statement of `run`
- `crates/lcp-cli/src/offline.rs`: modify, `encrypt` of a PDF through `protect_isolated`
- `crates/lcp-cli/tests/pdf_isolation.rs`: create
- `crates/lcp-api/src/serve.rs`: modify, the child hook as the first statement of `run` only
- `crates/lcp-api/tests/common/process.rs`: create (plan E7)
- `crates/lcp-api/tests/pdf_isolation.rs`: create
- `docs/operations/configuration.md`: modify, `## PDF isolation`, and rewrite `## Supervision and PDF uploads`
- `docs/crates/lcp-service.md`, `docs/crates/lcp-cli.md`, `docs/crates/lcp-api.md`: modify, one paragraph each
- `docs/implementation/risk-register.md`: modify, the row on a hostile PDF aborting the process

Must not touch:
- `crates/lcp-publication/**`: 01. A missing item is reported.
- `crates/lcp-api/openapi.json` and the admin routes: no contract change (plan E13).
- `Cargo.toml` files, `Cargo.lock`: nothing new is needed (`lcp-publication` is already a dependency of the three crates).

## Steps

1. Read record 0029, `crates/lcp-publication/src/isolation.rs`, `src/pdf/protect.rs`; `crates/lcp-service/src/{settings,config,service,publications,error}.rs` and `tests/common/mod.rs`; `crates/lcp-cli/src/{lib,main,offline}.rs`, `tests/common/mod.rs`, `tests/offline.rs`; `crates/lcp-api/src/{serve,main}.rs`, `tests/common/mod.rs`, `tests/listeners.rs` (it already talks to a real listener: reuse its client code if there is one); `docs/operations/configuration.md`, records 0024 and 0027.
2. `settings.rs`: `pub pdf_isolation: Option<lcp_publication::isolation::ChildLimits>` on `ServiceSettings` (`None`: in process), defaulting to `Some(ChildLimits::default())` wherever the settings get their defaults. Update every place that builds `ServiceSettings` by literal (search the workspace) mechanically.
3. `config.rs`: table `[pdf_isolation]` with `enabled = true`, `memory_mib = 4096`, `stack_mib = 16`, `time_seconds = 60`, each overridable by `LCP_PDF_ISOLATION_ENABLED`, `LCP_PDF_ISOLATION_MEMORY_MIB`, `LCP_PDF_ISOLATION_STACK_MIB`, `LCP_PDF_ISOLATION_TIME_SECONDS` (follow the loader's existing naming of variables; if it differs, follow it). Refusals with the setting named, in the loader's error style: `memory_mib` under 256 or over 1 048 576, `stack_mib` 0 or over 1024, `time_seconds` 0 or over 3600, and `memory_mib` MiB not above `publication_limits.max_input_bytes` plus `stack_mib` MiB ("pdf_isolation.memory_mib must exceed publication_limits.max_input_bytes"). `enabled = false` loads with a `ConfigWarning` saying PDFs are parsed in the server's own process (record 0018). Add the table to the configuration file example and to the unknown-key refusal (the loader uses `deny_unknown_fields`).
4. `service.rs`: `Inner` holds `pdf_isolation: Option<PdfIsolation>`; `Service::open` builds it with `PdfIsolation::current_exe(limits)` when the setting is `Some`; an error → `StartError::PdfIsolation` ("cannot find the server's own executable for PDF isolation; set pdf_isolation.enabled = false to parse PDFs in process"). Then, on a blocking thread, probe the child once: `read_metadata(b"not a pdf", &limits)` must give `Unreadable { kind: NotPdf, .. }` — the answer only a real child gives; anything else (an `Io` error because the binary does not call the hook first, a `LimitExceeded`) → `StartError::PdfIsolationProbe` ("the PDF child did not answer; call lcp_publication::isolation::run_child_if_requested() as the first line of main, or set pdf_isolation.enabled = false"). Nothing else in `open` changes.
5. `publications.rs`: in the blocking closure of `add_publication`, a PDF goes through `pdf::protect_isolated(.., isolation)` when `Inner.pdf_isolation` is `Some`, else `pdf::protect` as today. Check that `PublicationError::LimitExceeded { .. }` already maps to `AdminError::PublicationRejected` (interfaces 02: every variant but `InputTooLarge`, `Crypto` and `Io` is a refusal) and `Io` to `Internal`; adjust only if the tip differs. The blocking thread waits for the child; the publication semaphore already bounds how many children run at once.
6. `crates/lcp-cli/src/lib.rs`: the first statement of `pub fn run` is `if let Some(code) = lcp_publication::isolation::run_child_if_requested() { return code; }`. `offline.rs` `encrypt`: a PDF is protected with `pdf::protect_isolated(.., &PdfIsolation::current_exe(ChildLimits::default())?)` (an error to find the executable is printed and exits 1); `LimitExceeded { kind: PdfParser }` prints `lcp: the PDF exceeded the parser's limits` through the error's `Display` and removes the output, as other refusals do. `encrypt` takes no configuration file, so it always uses the defaults; say so in the docs.
7. `crates/lcp-api/src/serve.rs`: the same first statement in `pub fn run`.
8. Test helpers (plan E8): in `crates/lcp-service/tests/common/mod.rs` and `crates/lcp-api/tests/common/mod.rs`, the settings or configuration they build set isolation off (`pdf_isolation: None`, or `[pdf_isolation] enabled = false` in a written file); `crates/lcp-cli/tests/common/mod.rs` leaves it on (its tests run the real `lcp`, which is a valid child), so CLI PDF tests exercise isolation.
9. `crates/lcp-api/tests/common/process.rs` (module of `tests/common`; add `pub mod process;` to `tests/common/mod.rs`): `pub struct ServerProcess { child: std::process::Child, pub reader: SocketAddr, pub admin: SocketAddr, dir: TempDir }` started from `env!("CARGO_BIN_EXE_lcp-api")` with `--config <file>`, `env_clear()` plus `PATH` and `HOME`, standard error to a file in its directory; addresses from two ports found free by binding `127.0.0.1:0` and dropping the listener (retry once on a bind failure); `wait_ready` polls `GET /health` on both for up to 20 s; `Drop` kills and reaps it. `pub fn write_config(dir, engine_url, edit: impl FnOnce(&mut String))` writes keys at `0o600` (a KEK, `certs::chain()`'s provider key and certificate), `allow_test_profile = true`, one admin token whose value it returns, and leaves `[pdf_isolation]` at its defaults (on). `pub async fn http(addr, method, path_and_query, headers: &[(&str, &str)], body: &[u8]) -> (u16, Vec<(String, String)>, Vec<u8>)`: one HTTP/1.1 request with `Host`, `Content-Length` and `Connection: close` over `tokio::net::TcpStream`, response read to the end, head split at `\r\n\r\n`, `Content-Length` and `chunked` bodies decoded (the server may chunk). Everything with a 30 s timeout. 06 reuses this module unchanged.
10. Docs: `docs/operations/configuration.md` `## PDF isolation`: the four keys, defaults, variables and refusals; what each limit does on Linux and macOS (the plan's table: production on Linux; on macOS no memory limit); that a refused PDF is a `422 publication-rejected` and the server keeps serving; that container memory limits must leave room for `max_concurrent_publications` children of `memory_mib` each beside the server; `enabled = false` only for an embedding application that cannot re-execute itself; that isolation contains crashes and exhaustion, not code execution (record 0029). Rewrite `## Supervision and PDF uploads` (written by interfaces 08 for the unisolated parser) to say what remains: supervision still restarts the server after any crash. `docs/crates/lcp-service.md` (under `## Publications`), `docs/crates/lcp-cli.md` (`encrypt`) and `docs/crates/lcp-api.md` (`run` enters the child first; embedding: every `main` of a binary that opens a `Service` with isolation on, or calls `protect_isolated` with `current_exe`, must call `run_child_if_requested` as its very first line, and `Service::open` refuses to start otherwise). `docs/implementation/risk-register.md`: the row on a hostile PDF aborting the process becomes "contained by record 0029; on macOS memory is not bounded", and a new row: isolation contains crashes and resource exhaustion, not code execution — the child runs as the same user and could read the key files and the database if a parser defect let an attacker run code (no sandbox is built).

## Tests

New:
- `crates/lcp-api/tests/pdf_isolation.rs` (SQLite, the real binary through `ServerProcess`; AC1):
  - `hostile_pdf_is_refused_and_server_keeps_serving`: upload `length_chain_pdf(200_000)` to `POST /admin/v1/publications` → `422` with `application/problem+json` of kind `publication-rejected`; then `GET /health` on both listeners → `200`, and uploading `sample_pdf(2, None)` → `201`; the server process has not exited (`try_wait` is `None`); no `.part` file is left in the storage directory's `incoming/`.
  - `configured_stack_reaches_the_child`: configuration `stack_mib = 1`, upload `length_chain_pdf(20_000)` → `422` (it passes with 1024 MiB: upload it again to a second server started with `stack_mib = 1024` and expect `422 publication-rejected` for its page count of 0, not for the parser's limits: compare the problem `detail`). The time limit is tested in 01 with a fake child.
  - `five_hostile_uploads_in_a_row`: five hostile uploads, each `422`, then `/health` `200`: no child or file is leaked (count the processes named like the binary that are children of the server: on Linux read `/proc/<pid>/task/*/children` when present, else skip that check).
- `crates/lcp-cli/tests/pdf_isolation.rs` (the real `lcp`):
  - `encrypt_refuses_hostile_pdf`: `lcp encrypt hostile.pdf out.lcpdf --key-out key.hex` → exit 1, standard error names the parser's limits, neither output file exists; then `lcp encrypt sample.pdf …` → exit 0.
  - `publication_add_refuses_hostile_pdf`: with a SQLite configuration from the test helpers (isolation on), `lcp publication add hostile.pdf` → exit 1, `lcp publication list` shows no publication; `lcp publication add sample.pdf` → exit 0.
- `crates/lcp-service/tests/config.rs`: `pdf_isolation_defaults_and_refusals`: no table → `Some(ChildLimits::default())`; `enabled = false` → `None` and one warning; each out-of-range key → an error naming it; `memory_mib = 512` with `max_input_bytes = 1 GiB` → the error naming both settings; each `LCP_PDF_ISOLATION_*` variable overrides its key.
- `crates/lcp-service/tests/start.rs` or a new `tests/isolation.rs`: `service_with_isolation_probes_the_child`: `Service::open` with `Some(ChildLimits::default())` in the test binary (a libtest binary, which cannot be the child) → `StartError::PdfIsolationProbe`, whose message names `run_child_if_requested` and `pdf_isolation.enabled`. The probe's success is covered by the real binaries' tests (they start at all).

Run (affected only):
- `cargo fmt -p lcp-service -p lcp-cli -p lcp-api`
- `cargo clippy -p lcp-service -p lcp-cli -p lcp-api --all-targets -- -D warnings`
- `cargo test -p lcp-service --test config --test publications --test start`
- `cargo test -p lcp-cli --test pdf_isolation --test offline`
- `cargo test -p lcp-api --test pdf_isolation --test listeners`
- `cargo check --workspace --all-targets --all-features` (every `ServiceSettings` literal updated)

## Docs

- As in step 10.

## Flags

Public crate API (`ServiceSettings::pdf_isolation`, `StartError::{PdfIsolation, PdfIsolationProbe}`); configuration contract (`[pdf_isolation]`, proposal D6); no HTTP contract change. PostgreSQL is not needed by the new tests.

## Manual checks

None.

## Notes

- Do not set `pdf_isolation: None` in the helpers that write configuration files for the real binaries: those must prove the default.
- The admin listener may refuse the upload for its token; take the token `write_config` returned.
- Debug builds of `lopdf` use more stack per link than release builds: keep the link counts above (200 000) so the overflow happens in both.
- `DECISIONS_FOR_REVIEW.md` row R17 is the orchestrator's to update when this lands.

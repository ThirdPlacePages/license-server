# Production hardening (Phase 7)

## Problem

The features are built one phase at a time, each with its own tests. Nothing has attacked the whole: there is no fuzzing, no dependency audit, no load or recovery test and no operator's guide, and a crafted PDF can abort the process that protects it (record [0018](../../docs/decisions/0018-publication-processing-details.md)).

## Goal

The known ways to bring the server down or corrupt its data are closed or documented, and an operator can deploy it, back it up, restore it and rotate its keys by following the documentation.

## Who and where

| Who | What changes for them |
|---|---|
| Operator | Has deployment, backup, recovery and rotation procedures, and a server a bad upload cannot abort. |
| Embedding application | Can isolate PDF processing the same way. |
| Contributors and reporters | Have `SECURITY.md`, `CONTRIBUTING.md` and the current status and roadmap. |

Surfaces: HTTP API, CLI, ops, docs.

## Behaviour

- The API and the CLI protect, inspect and decrypt PDFs in a separate process with limits on memory, stack and time. A PDF that exceeds them is refused with a typed error; the server keeps serving.
- Fuzz targets cover every parser of outside input and run in a container by script.
- A dependency audit of advisories, licences and sources runs by script, with its policy in the repository.
- Load tests measure publication protection, licence issue and status requests, and hold the invariants under concurrent register, renew and return on both databases.
- A backup taken as documented restores to a server that serves the same licences and statuses, on both databases.
- Rotating the signing certificate and the key-encryption key as documented keeps existing licences working.
- A review of the whole code base for security, by fresh agents, has every finding of high severity fixed.

## Protocol and compatibility

| Specification section | What it requires here | Verified against |
|---|---|---|
| None new | Hardening changes no wire behaviour. | The existing tests and interoperability scripts stay green. |

The published EDRLab certification process is described from public sources; nobody is contacted.

## Scope

In:

- PDF process isolation
- Fuzz targets and their script, dependency audit and its script
- Concurrency, load, recovery and rotation tests
- Operations documentation: configuration, deployment, monitoring, backup, restore, rotation, upgrades
- `SECURITY.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `IMPLEMENTATION_STATUS.md`, `DECISIONS.md` (an index of `docs/decisions/`)
- Interoperability matrix brought up to date; certification requirements

Out:

- An audit by people, certification itself, and tries in reading apps: they need people.
- TLS termination, packaging and hosting: the operator's.
- Performance work beyond fixing what the load tests show to be broken.

## Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | PDF isolation is a child process of the same binary with operating-system limits, with no new service. | Closes the abort without changing how the server is deployed. |
| D2 | Fuzzing and auditing run in containers. | Fuzzing needs a nightly compiler; nothing is installed on the machine. |
| D3 | A security review by agents is recorded as such and is not called an audit. | `AGENTS.md`: claim only what is proven. |
| D4 | Isolation covers what runs a third-party PDF parser: `lopdf`'s metadata read when a PDF is protected, by the API and by the CLI. Inspection and decryption of PDF packages, and all EPUB processing, run only our own readers within their limits and stay in process. The child receives the PDF bytes only, never a key. Delegated decision of the planning run, 2026-12-26. | `lopdf` is called nowhere else (read on `main`); passing keys to a child would widen what a crash or a hostile parser can reach. |
| D5 | The child's limits are an address-space limit (Linux only), a CPU-time limit, the parser thread's stack size and a wall-clock deadline enforced by the parent; defaults 4 GiB, 16 MiB, 60 s, operator settings. macOS bounds no memory of the child, which is documented: production runs on Linux. Delegated decision of the planning run, 2026-12-26. | Probed on both systems (plan, What each limit does): macOS refuses `RLIMIT_AS` and `RLIMIT_DATA` below the process's virtual size, and the workspace forbids the `unsafe` code a custom allocator or `pre_exec` would need. |
| D6 | Isolation is on by default and can be turned off with `[pdf_isolation] enabled = false`, which loads with a warning; meant for an embedding application that cannot re-execute itself. Delegated decision of the planning run, 2026-12-26. | Fail safe by default; an embedder keeps a way to run without a child. |
| D7 | SQLite is backed up online by a new command, `lcp db backup <FILE>`; PostgreSQL by `pg_dump` and `pg_restore`; the publication directory after the database; keys and configuration apart. Delegated decision of the planning run, 2026-12-26. | A procedure that needs no tool beyond the server's own for SQLite, and the database's own tools for PostgreSQL, both testable as documented. |
| D8 | Licence policy of the audit: only permissive licences (MIT, Apache-2.0 with or without the LLVM exception, BSD-2-Clause, BSD-3-Clause, ISC, Zlib, 0BSD, MIT-0, CC0-1.0, Unlicense, BSL-1.0, Unicode-3.0, Unicode-DFS-2016); `CDLA-Permissive-2.0` for `webpki-root-certs` (test path) and `NCSA` for `libfuzzer-sys` (fuzzing only) as named exceptions; copyleft refused; crates.io as the only source. Delegated decision of the planning run, 2026-12-26. | Compatible with the MIT licence (record 0004); the two exceptions are permissive and outside the shipped binaries. |
| D9 | Security findings are rated critical, high, medium or low on the scale in section 11's plan; critical and high are fixed; medium and low may stay open with a reason in the risk register. Delegated decision of the planning run, 2026-12-26. | AC8 needs a scale, and a review by agents finds more low items than one task can close. |
| D10 | Load numbers are one measured run on the development machine, recorded with machine, engine, commit and date; "broken" means an error, a lost invariant, a timeout or a leak, never slowness alone. Delegated decision of the planning run, 2026-12-26. | Proposal, Out: no performance work beyond what is broken. |
| D11 | `SECURITY.md` carries a placeholder line for the reporting contact. Delegated decision of the planning run, 2026-12-26. | Constraints: no personal address; the owner fills it in. |

The product owner's role is delegated to this run.

## Constraints

- No confidential EDRLab material. Clean room: record 0016.
- `SECURITY.md` names no personal address; the owner fills in the reporting contact.

## Acceptance criteria

- AC1 A PDF that aborts the parser is refused and the server answers the next request.
- AC2 Every parser of outside input has a fuzz target that ran without a finding left open, with the duration recorded.
- AC3 The dependency audit passes, or each exception is written down with its reason.
- AC4 The concurrency tests hold the device limit, the loan limit and the status rules under parallel requests on both databases.
- AC5 A restore from backup is tested on both databases.
- AC6 Rotation of both kinds of key is tested end to end.
- AC7 The documented procedures and the files listed under Scope exist and describe the system as built.
- AC8 No finding of high or critical severity from the security review is open.

## Open questions

None.

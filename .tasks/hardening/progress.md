# Progress: Production hardening (Phase 7)

Stage: Prepare
Updated: 2026-12-26
Integration branch: task/hardening/integration

Execute starts only once tasks `status-lifecycle`, `interfaces` and `post-quantum` are merged into `main`: this plan relies on their crates, binaries and records 0021 to 0028.

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | pdf-isolation | - | - | planned | writes record 0029; new dependency `rustix`; runs Docker (`linux-test.sh`) |
| 02 | pdf-isolation-apps | 01 | - | planned | configuration contract `[pdf_isolation]`; orchestrator updates R17 of `DECISIONS_FOR_REVIEW.md` on landing |
| 03 | fuzz-harness | 01 | - | planned | new `fuzz/` workspace; nightly and `cargo-fuzz` in a container; runs Docker |
| 04 | fuzz-http | 02, 03 | - | planned | runs Docker |
| 05 | dependency-audit | 01, 04 | - | planned | `deny.toml`; precise `Cargo.lock` updates only; runs Docker |
| 06 | concurrency-load | 02 | - | planned | PostgreSQL tests need Docker |
| 07 | backup-restore | 02 | - | planned | CLI contract `lcp db backup`; PostgreSQL tests need Docker |
| 08 | key-rotation | 02 | - | planned | adds `certs::provider_under`; PostgreSQL tests need Docker |
| 09 | fuzz-run | 04 | - | planned | about two hours of fuzzing; may land several commits (plan E11) |
| 10 | operations-docs | 06, 07, 08 | - | planned | human step: deployment on a fresh Linux host |
| 11 | security-review | 05, 09, 10 | - | planned | run by the orchestrator (plan E11); several commits |
| 12 | interop-certification | 11 | - | planned | runs every interop script; human steps in `certification.md` |
| 13 | project-docs | 11, 12 | - | planned | human step: reporting contact in `SECURITY.md` |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
None.

## Checks
| Date | Commit | Result |
|---|---|---|

# Progress: Experimental post-quantum profile (Phase 6)

Stage: Prepare
Updated: 2026-12-26
Integration branch: task/post-quantum/integration

Execute starts only once tasks `licensing`, `status-lifecycle` and `interfaces` are merged into `main`: this plan relies on their crates.

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | crypto-ml-dsa | - | - | planned | writes record 0028; adds two default-feature workspace checks; Docker for the fixture |
| 02 | crypto-hybrid | 01 | - | planned | |
| 03 | license-render-status | 02 | - | planned | |
| 04 | license-verify | 03 | - | planned | |
| 05 | service-config | 02 | - | planned | runs beside 03 and 04 |
| 06 | service-licences | 04, 05 | - | planned | PostgreSQL tests need Docker |
| 07 | apps | 06 | - | planned | |
| 08 | interop-docs | 07 | - | planned | runs Docker and the interop scripts |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
None.

## Checks
Before the merge into `main`, the five checks of `docs/testing.md` (the three of `AGENTS.md` and, added by 01, clippy and tests of the workspace without `--all-features`).

| Date | Commit | Result |
|---|---|---|

# Progress: Status lifecycle and storage (Phase 4)

Stage: Prepare
Updated: 2026-12-26
Integration branch: task/status-lifecycle/integration

Execute starts only once tasks `crypto-publication` and `licensing` are merged into `main`: this plan relies on `lcp-crypto`, `lcp-test-support` and `lcp-license`.

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | lifecycle-model | - | - | planned | writes record 0021 |
| 02 | test-postgres | - | - | planned | new test dependencies; runs Docker |
| 03 | store-foundation | 01, 02 | - | planned | the task's only migration; new dependency `sqlx`; runs Docker |
| 04 | lifecycle-transitions | 01 | - | planned | |
| 05 | interaction-values | 01 | - | planned | makes `lcp_protocol::timestamp::parse_rfc3339` public |
| 06 | status-document | 01 | - | planned | |
| 07 | store-publications | 03 | - | planned | writes record 0022; runs Docker |
| 08 | store-licences | 01, 07 | - | planned | runs Docker |
| 09 | store-transitions | 04, 08 | - | planned | runs Docker |
| 10 | store-privacy | 06, 09 | - | planned | writes record 0023; runs Docker |
| 11 | store-admin | 10 | - | planned | runs Docker |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
None.

## Checks
| Date | Commit | Result |
|---|---|---|

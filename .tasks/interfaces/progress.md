# Progress: Service, HTTP API and CLI (Phase 5)

Stage: Execute
Updated: 2026-12-26
Integration branch: task/interfaces/integration

Tasks `crypto-publication`, `licensing` and `status-lifecycle` are merged into `main` (ce385d1, e21a98a, e3fcba9).

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | service-config | - | - | planned | |
| 02 | service-publications | 01 | - | planned | |
| 03 | cli-offline | 01, 02 | - | planned | |
| 04 | service-licences | 02 | - | planned | |
| 05 | service-lifecycle | 04 | - | planned | |
| 06 | api-reader | 05 | - | planned | |
| 07 | cli-admin | 03, 05 | - | planned | |
| 08 | api-admin-publications | 06 | - | planned | |
| 09 | api-admin-licences | 08 | - | planned | |
| 10 | interop-server | 07, 09 | - | planned | |
| 11 | local-setup | 07, 09 | - | planned | |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
Where Phases 3 and 4 were built or reviewed differently from what the section plans assume, the code on the tip wins:
- `StatusSettings` is built with `StatusSettings::new(url)?`; its field is private and `StatusError::InvalidBaseUrl` refuses a base that is not http or https or has a query, a fragment or a brace.
- `IssueSettings::status_url` comes from `status_url_template(&status_settings)`, so one base gives both (review of Phase 4, finding 06.3).
- `StoreOptions.sqlite_busy_timeout` is now `lock_timeout` and bounds lock waits on both engines: the setting is `lock_timeout_seconds`, not `sqlite_busy_timeout_seconds`. A lock not obtained is `DatabaseFailure::Timeout`.
- `StoreError::PublicationMismatch` exists: an Issue request's publication link must match the stored publication.
- `ErasureReport` has no `cleared`: erasure clears every licence of the user, running ones too. `PurgeReport` and `ErasureReport` have `wal_pending`, which the CLI and admin API report.
- A reader's renewal with an `end` under one hour after the current end is refused with `renew/date`, unless it reaches the maximum.

## Checks
| Date | Commit | Result |
|---|---|---|

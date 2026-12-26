# Progress: Service, HTTP API and CLI (Phase 5)

Stage: Review
Updated: 2026-12-26
Integration branch: task/interfaces/integration

Tasks `crypto-publication`, `licensing` and `status-lifecycle` are merged into `main` (ce385d1, e21a98a, e3fcba9).

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | service-config | - | 99fbfbe | reviewed | 38 lcp-service tests, clippy and workspace check green. Records 0024, 0025. New dependencies toml, lru. |
| 02 | service-publications | 01 | 14b1868 | reviewed | lcp-store files and 81 lcp-service tests on both engines, clippy and workspace check green. |
| 03 | cli-offline | 01, 02 | b7af516 | reviewed | 10 lcp-cli tests, clippy and workspace check green. New dependency clap. |
| 04 | service-licences | 02 | bbe8693 | reviewed | lcp-service tests on both engines, clippy and workspace check green. |
| 05 | service-lifecycle | 04 | 15fab09 | reviewed | lcp-service tests on both engines, clippy and workspace check green. |
| 06 | api-reader | 05 | c7cbc01 | reviewed | 33 lcp-api tests, clippy and workspace check green. Record 0026. New dependencies axum, tower, tower-http, governor, tracing, tracing-subscriber, http-body-util. |
| 07 | cli-admin | 03, 05 | 164a9a3 | reviewed | 26 lcp-cli tests (database commands on both engines), clippy and workspace check green. |
| 08 | api-admin-publications | 06 | 1a55c4b | reviewed | 50 lcp-api tests, clippy and workspace check green. Record 0027. New dependencies utoipa, utoipa-axum. |
| 09 | api-admin-licences | 08 | ae9378e | reviewed | Whole lcp-api crate on both engines, clippy and workspace check green. |
| 10 | interop-server | 07, 09 | dc61200 | reviewed | lcpchecker 2.1.0 (throwaway root) at level 4: no failure, loan and purchase, basic profile, SQLite. |
| 11 | local-setup | 07, 09 | f39ec96 | reviewed | Walk-through passed from a clean checkout on SQLite and PostgreSQL; cargo doc clean. |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
- Review 06 finding 8: no CORS headers until a browser client is in scope; record 0026 says so.
- Review 04 finding 3: a licence is signed by the first of an active credential covering `issued` and `updated`, a retired one covering both, an active one covering `updated`, a retired one covering `updated`. A retired credential covering both gives the licence its original bytes and keeps LCP-5.2.1-5. Record 0025 is amended.
- No PO test of the branch: the run is unsupervised.
- For Review, defect: `POST /admin/v1/licenses/{id}/renew` with a body and no `Content-Type` ignores the body and renews by the period (`Option<AdminJson<..>>`, `lcp-api/src/admin/licences.rs`). Fix, with its docs.
- For Review: `ROUTES` in `lcp-api/tests/openapi.rs` lists the publication routes only; extend it to the licence routes and erasure.
- 08: record 0027 is the admin contract, and 09 follows it over its plan: erasure answers `{licences, devices, events, wal_pending}`, with no `cleared`. 09 removes the `dead_code` allows of `AdminJson` and `BodyTooLarge`, and its log test covers the token.
- 06: `init_logging` returns a `Result`; `serve::log_targets` is public and turns `sqlx` off. For 10: equal reader and admin addresses are refused even when both ask for port 0.
- For Review: the one-hour minimum of a renewal also applies to an operator renewal without `beyond_maximum`, and `admin_from_store` words it "not after the current end", which is inaccurate (`lcp-service/src/error.rs`).
- 05: erasure empties the whole render cache; an admin renewal with an end outside the years 0000 to 9999 is a 409, which Review should look at.
- For 07: reuse `keys::load_config`, `keys::read_user_key`, `offline::read_cover` and `output`; 07 also owns removing the `#[allow(dead_code)]` of the database commands in `cli.rs`.
- For hardening: a PDF parser panic still prints its raw message through the default panic hook (sections 01 and 02 of that task).
- 02: `open_service` and `TestService::store` are async; `StartError::InvalidSetting` refuses hand-built values that would hang or panic; protection runs in its own task once it holds its permit.
- 01: the base URL and redirect base may hold no user information, and `database.url` no `?password=` (record 0024).
- For 03 and 06: read variables with `std::env::vars_os` (`vars` panics on non-Unicode) and print an error's source chain.
- For 06: `sqlx` logs unrecognised database URL parameters with their values, so the subscriber filters `sqlx` out.
- For 10: any unknown `LCP_` variable refuses the start, so the interop scripts' own variables must not reach the server.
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
| 2026-12-26 | 688bcb5 | After the review fixes: `check.sh` passed, 871 tests, 0 failed, 7 ignored. |
| 2026-12-26 | 998d2a8 | After the last section: `check.sh` passed, 845 tests, 0 failed, 7 interop tests ignored. |
| 2026-12-26 | 6747339 | Checkpoint after section 06: `check.sh` passed, 810 tests, 0 failed, 6 interop tests ignored. |

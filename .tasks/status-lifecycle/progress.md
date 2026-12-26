# Progress: Status lifecycle and storage (Phase 4)

Stage: Review
Updated: 2026-12-26
Integration branch: task/status-lifecycle/integration

Tasks `crypto-publication` and `licensing` are merged into `main` (ce385d1, e21a98a).

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | lifecycle-model | - | 638d7b4 | reviewed | lcp-license tests, clippy, workspace check green. Record 0021. New public API lifecycle. |
| 02 | test-postgres | - | f4104ac | reviewed | 3 container tests and builders green with and without the feature. New test dependencies. |
| 03 | store-foundation | 01, 02 | 0901969 | reviewed | 25 tests on SQLite and PostgreSQL, clippy and workspace check green. New dependency sqlx 0.9.1. New public API Store, StoreOptions, StoreError. |
| 04 | lifecycle-transitions | 01 | 63c9fe1 | reviewed | lcp-license tests and clippy green (11 new). Public API transition. |
| 05 | interaction-values | 01 | 4b1d86c | reviewed | lcp-license and lcp-protocol tests and clippy green (8 new). Public API interaction and parse_rfc3339. |
| 06 | status-document | 01 | dad3a3a | reviewed | lcp-license tests and clippy green (6 new). Public API status_document. |
| 07 | store-publications | 03 | cba0437 | reviewed | lcp-store tests on both engines and clippy green. Record 0022. |
| 08 | store-licences | 01, 07 | b7468ce | reviewed | 79 lcp-store tests on both engines and clippy green. New public API issue_license, license, record_certificate. |
| 09 | store-transitions | 04, 08 | 51f158a | reviewed | 106 lcp-store tests on both engines, concurrency included, and clippy green. New public API transitions. |
| 10 | store-privacy | 06, 09 | fff20db | reviewed | 128 lcp-store tests on both engines and clippy green. Record 0023. |
| 11 | store-admin | 10 | dd489a6 | reviewed | lcp-store tests on both engines and clippy green. New public API lists, reseal, key_usage, ping. |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
- For Review: `list_publications` reads each row in its own statement; make `publication::to_record` `pub(crate)` and read the page in one.
- No PO test: the run is unsupervised, so Execute goes to Review.
- 10: a licence that has not ended keeps its user fields when its user is erased; only its devices and events go (record 0023). For Review: the `#[allow(dead_code)]` on `license::replace_materials` is stale.
- For Review: the `#[allow(dead_code)]` on `license::update_license` and `StoredLicense::certificate_sha256` are stale since section 09.
- For Review: the "Errors." paragraph of docs/crates/lcp-license.md names neither `StatusError` nor `QueryRefusal`.
- 01: `updated` and `updated.status` move strictly forward (the later of now and stored + 1 s), so a client sees a change made within the same second; record 0021 says so. Sections 04 and 10 follow this instead of their plans' "later of now and stored".
- Drift from the licensing review: `issue` also refuses a shared status URL, fractional renewal periods and integers over `i64::MAX`; `lcp_protocol::canonical::is_signable` is public.

## Checks
| Date | Commit | Result |
|---|---|---|
| 2026-12-26 | cf70ace | `check.sh` passed with `main` merged in: 616 tests, 0 failed, 6 interop tests ignored. |
| 2026-12-26 | cfa7c8d | Checkpoint after nine sections: `check.sh` passed (fmt, clippy and tests of the workspace, all features). |

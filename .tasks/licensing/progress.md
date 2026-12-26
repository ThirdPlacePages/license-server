# Progress: Licensing engine (Phase 3)

Stage: Review
Updated: 2026-12-26
Integration branch: task/licensing/integration

Task `crypto-publication` is merged into `main` (ce385d1).

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | crypto-pki | - | c0fb005 | reviewed | per-crate fmt, clippy, tests green (lcp-crypto, lcp-test-support), lcp-publication builds, workspace check. Record 0019. New deps rustls-webpki, rustls-pki-types. New public API lcp_crypto::pki. |
| 02 | license-record-issue | 01 | 67e9e49 | reviewed | fmt, clippy, 14 tests green, workspace check. Record 0020. New crate lcp-license; public API record and issue. |
| 03 | license-render | 02 | 3749a1d | reviewed | fmt, clippy, lcp-license tests green (22). Public API render. |
| 04 | license-verify | 01, 02 | 544dcfc | reviewed | fmt, clippy green; lcp-license tests green after the pick. Public API verify. |
| 05 | interop-licensing | 03, 04 | 4d25295 | reviewed | interop-licensing.sh all checks PASS (OpenSSL, lcpchecker 2.1.0 level 1, lcpserver 2.1.0 to our verifier); levels 2-4 not run. Record 0016 amended. |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
- PO test skipped: the run is unsupervised.
- 04: with no root given, an unreadable certificate reports the path as not checked; a certificate with unreadable dates leaves revocation not run.
- 01: a certificate whose issuer matches no list after both passes is NotCovered (fails), not NotRevoked; a malformed extended key usage is refused; intermediates are checked at the clamped signing time.

## Checks
| Date | Commit | Result |
|---|---|---|
| 2026-12-26 | 21f9cdc | fmt, clippy and tests of the workspace green (`.agents/scripts/check.sh`). interop-licensing.sh passed after the review fixes. |

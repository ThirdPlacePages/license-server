# Progress: Legacy cryptography and publication protection (Phase 2)

Stage: Execute
Updated: 2026-12-26
Integration branch: task/crypto-publication/integration

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | crypto-values | - | 4347423 | landed | per-crate fmt, clippy, test green (NIST, OpenSSL vectors). Public API: lcp-crypto. New deps: aes, cbc, sha2, zeroize, getrandom, aws-lc-rs. |
| 02 | test-support | 01 | - | planned | |
| 03 | crypto-resources-profiles | 01 | 2c36c00 | landed | per-crate fmt, clippy, test green. Public API: resource, profile, license_values. |
| 04 | publication-crate | 02, 03 | - | planned | writes record 0018 |
| 05 | zip-reader | 04 | - | planned | |
| 06 | xml-paths-pipeline | 05 | - | planned | |
| 07 | pdf-package | 06 | - | planned | |
| 08 | epub-structure | 06 | - | planned | amends record 0013 |
| 09 | crypto-signing | 02, 07 | - | planned | |
| 10 | epub-protect | 07, 08 | - | planned | |
| 11 | epub-decrypt-inspect | 10 | - | planned | |
| 12 | interop-detection | 07, 09, 11 | - | planned | runs Docker |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
None.

## Checks
| Date | Commit | Result |
|---|---|---|

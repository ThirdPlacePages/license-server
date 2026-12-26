# Progress: Legacy cryptography and publication protection (Phase 2)

Stage: `Review`
Updated: 2026-12-26
Integration branch: task/crypto-publication/integration

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | crypto-values | - | 4347423 | reviewed | per-crate fmt, clippy, test green (NIST, OpenSSL vectors). Public API: lcp-crypto. New deps: aes, cbc, sha2, zeroize, getrandom, aws-lc-rs. |
| 02 | test-support | 01 | 361a1b7 | reviewed | per-crate fmt, clippy, test green (5); workspace check green after the pick. New test-only deps. |
| 03 | crypto-resources-profiles | 01 | 2c36c00 | reviewed | per-crate fmt, clippy, test green. Public API: resource, profile, license_values. |
| 04 | publication-crate | 02, 03 | 167e275 | reviewed | per-crate fmt, clippy, test green. Record 0018. |
| 05 | zip-reader | 04 | c2cdd80 | reviewed | per-crate fmt, clippy, test green (23); workspace check green after the pick. Raw checks run before zip (deviation from the plan's order). |
| 06 | xml-paths-pipeline | 05 | ad306ad | reviewed | per-crate fmt, clippy, test green (43). Signature change for 07, 10, 11 (see Decisions). |
| 07 | pdf-package | 06 | de8efd2 | reviewed | per-crate fmt, clippy, test green; crate tests green after the pick. |
| 08 | epub-structure | 06 | 6fce1c2 | reviewed | per-crate fmt, clippy, epub tests green (15). Record 0013 amended (Adobe fonts). |
| 09 | crypto-signing | 02, 07 | 4a2227f | reviewed | per-crate fmt, clippy, test green. Public API: signing. Ran ahead of 07 (only Cargo.toml was shared). Added the lcp-test-support workspace row. |
| 10 | epub-protect | 07, 08 | 210647d | reviewed | per-crate fmt, clippy, tests green. Refuses case variants of the names it writes. |
| 11 | epub-decrypt-inspect | 10 | 5c459f5 | reviewed | per-crate fmt, clippy, tests green. |
| 12 | interop-detection | 07, 09, 11 | 983304b | reviewed | 87 + 38 tests green; interop run PASS both ways (lcpencrypt 2.1.0, OpenSSL 3.5.10). |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
- Review P3: a 118 KB PDF with a /Length chain aborts the process (lopdf stack); recorded as a known limit until process isolation.
- PO test skipped: the run is unsupervised.
- 12: lcpencrypt encrypts an empty file that we keep clear; we decrypt it.
- 11: decrypt refuses a case variant of mimetype as protect does.
- 11, for Review: a non-integer OriginalLength is read as absent, so decrypt skips the length check for that entry.
- 10, for Review: protect can write output our readers refuse under the same limits (max_entries plus the added encryption.xml, an entry or output over the size limits, a stored entry compressing past 200:1, very long names past max_document_bytes).
- 07: decrypt refuses a PDF link with encrypted.compression other than none (UnsupportedEncryption) instead of writing deflated bytes.
- 07, for Review: protect can write a package our readers refuse under the same limits (PDF within 32 bytes of max_entry_bytes, huge title past max_document_bytes); max_xml_depth rustdoc does not say manifest.json is capped at 100.
- 08, for Review: a second manifest element in a package document is ignored, so what only it lists ships clear and is counted as unlisted.
- 06: encrypt_entry(name, source, source_len: u64, key, deflate, modified) and start_entry(name, deflated, max_len: u64, modified) take the size, for ZIP64. 07 passes the PDF length, 10 the input entry size, 11 OriginalLength else limits.max_entry_bytes.
- 05: our raw ZIP checks run before the zip crate, so some refusals carry an entry index or kind other than the plan pinned (exact duplicate Some(1); local name or method differs Some(0); falsified stored size SizeMismatch at open). OCF 3.4 name rules are not checked (not planned).
- 04: no one approved D7/D8 as product owner; plan wording fixed to say delegated.
- 04, for 07: lcp-protocol caps JSON depth at 100 (record 0017), so a max_xml_depth above 100 does not reach manifest.json; confirm in 07.
- 02: zip refuses a prefixed archive only when the offsets do not count the prefix; section 05's "first entry starts at 0" check must catch RawZip.prefix.

## Checks
| Date | Commit | Result |
|---|---|---|
| 2026-12-26 | c6df17c | fmt, clippy and tests of the workspace green (`.agents/scripts/check.sh`). lcpencrypt interoperability script passed after the review fixes. |

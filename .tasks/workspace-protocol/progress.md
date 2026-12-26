# Progress: Workspace and protocol foundations (Phase 1)

Stage: Review
Updated: 2026-12-26
Integration branch: task/workspace-protocol/integration

## Sections
| # | Section | After | Commit | Status | Notes |
|---|---|---|---|---|---|
| 01 | workspace-conventions | - | 35f7aa7 | reviewed | check.sh and per-crate fmt, clippy, test green (0 tests, no code yet). |
| 02 | json-parsing | 01 | b9fd231 | reviewed | per-crate fmt, clippy, test green (23 + 3), doc clean. Public API: lcp_protocol::json. New deps: serde, serde_json, thiserror, proptest. |
| 03 | canonical-form | 02 | 809256d | reviewed | per-crate fmt, clippy, test green (18 + 4 + 23 + 3). Public API: lcp_protocol::canonical, Value::to_json_bytes. |
| 04 | reading-engine-links | 03 | 99480dc | reviewed | per-crate fmt, clippy, test green (33 unit + earlier). Public API: violation, link::Link. New deps: time, base64, hex, iri-string. |
| 05 | status-reading | 04 | db21b0c | reviewed | per-crate fmt, clippy, test green. Public API: status::parse_status. New dev dep: jsonschema. |
| 06 | license-reading | 05 | ad3fc21 | reviewed | per-crate fmt, clippy, test green (29 new). Public API: license::parse_license. |
| 07 | license-building | 06 | eb7141f | reviewed | per-crate fmt, clippy, test green (17 new). Public API: license builders, timestamp, build_error, link::NewLink. |
| 08 | status-building-problem-details | 07 | 2163272 | reviewed | per-crate fmt, clippy, test green (all crate tests). Public API: status builder, problem. |

Stages: Prepare, Execute, PO test, Review.
Status: planned, landed, reviewed, blocked.

## Decisions during execution
- 02: the canonical-form gap is narrower than proposal D6 and plan E2 say: verification fails only when the signed strings hold both a short-escape control (U+0008, 9, A, C, D) and U+2028/9 or U+000B, E, F, 1A-1F. Record 0017 has the narrow statement; 03 documents that one.
- 02: the timing test used 1 KB names and did not catch a per-element pointer; names are now about 16 KB. 03 uses the same size.
- 05: iri-string 0.7.16 panics on "%" before a multi-byte character; text::is_uri_template now checks every "%" first. Not reported upstream (no outside contact).
- 08: LsdProblem::Registration and Return allow 404 as record 0014 (OD-50) says, where the section plan allowed only 400; about:blank covers 429.
- Checkpoint: the whole lcp-protocol tests passed on the tree of section 08.
- PO test: skipped, the run is unsupervised.

## Checks
| Date | Commit | Result |
|---|---|---|

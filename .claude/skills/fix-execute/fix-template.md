# Fix: <Title>

Stage: Propose
Updated: <YYYY-MM-DD>
Base: <SHA of HEAD when /fix-execute started>
Branch: <current branch>

## Proposal
Problem: <what is wrong or missing today, with file, doc or specification references>
Goal: <one or two sentences: what is true when this is done>

Out of scope:
- <item>: <why>

## Decisions
| # | Decision | Reason | By |
|---|---|---|---|
| D1 | | | PO |

"None." when there are none. By is `PO` or `agent`.

## Acceptance criteria
- AC1 <a testable statement of behaviour>

## Plan
Approach: <a short paragraph: the technical shape of the fix and the existing code it builds on>

| # | Step | Owns | Covers |
|---|---|---|---|
| 1 | <step> | `<path>` | AC1 |

Tests, affected only:
- New: `<test function or file>`: <what it proves>
- Run: `cargo test -p <crate>`

Docs:
- `docs/<file>.md`: <what changes>

Flags: <any of: database migration; HTTP contract change (regenerate the OpenAPI snapshot); public crate API change; new dependency; cryptographic design; human steps. "None." when there are none.>

## Progress
| # | Step | Status | Notes |
|---|---|---|---|
| 1 | <step> | planned | |

Status: planned, in progress, done, blocked.

## Review
| Round | Reviewers | Verdict | Findings | Outcome |
|---|---|---|---|---|

## Gates
| Date | Check | Result |
|---|---|---|

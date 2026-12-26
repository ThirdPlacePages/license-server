# Review: Workspace and protocol foundations (Phase 1)

## 07-license-building, 08-status-building-problem-details

Verdict: request changes. Matches plans and records, but the builders let through links LSD does not allow, and Problem Details cannot express the admin error format.

1. 08, Should fix, `status/build.rs:115`: non-templated `register` and `return` links are built; LSD §3.3, §3.4 require templates.
2. 07/08, Should fix, `link.rs:214`, `docs/crates/lcp-protocol.md:139`: status links can carry `length` and `hash`, which LSD §2.5 does not list, and the doc says no member beyond the specifications can be written.
3. 08, Should fix, `problem.rs:141`: no way to build the admin API's own problem types with an `errors` array (architecture proposal, Error format).
4. 08, Nit, `status/build.rs:82`, `license/build.rs:244`: "without warnings" is promised and not enforced.
5. 07, Nit, `link.rs:237`: a canonical-form error is silently discarded in `check_distinct`.
6. 07/08, Nit, `status/build.rs:111`: several `license` links without `profile` are accepted (LSD §3.2).
7. 08, Nit, `problem.rs:184`: `with_status` loses the problem on refusal and keeps a stale `/status` warning.
8. 07, Nit, `license/build.rs:68`: `NewUser`, `UserValue` print personal data in `Debug`.
9. 07, Nit, `link.rs:171`: an empty link `type` is written.
10. 08, Nit, `status/build.rs:103`: `StatusDocument::to_json_bytes` sits in the builder module.
11. 07/08, Nit: line comments in `link.rs`, `problem.rs` and tests.

## 06-license-reading

Verdict: approve with minor suggestions. The parsed tree keeps what signature verification needs.

1. Should fix, `extract.rs:179`: non-integer `print`/`copy` cites the schema rule, though draft-07 accepts `1E2`, `1.0`, `-0`; the refusal comes from the canonical form. Undocumented.
2. Nit, `license/parse.rs:189`: the templated-link warning fires on `templated: true` with a plain URI, which the schema accepts.
3. Nit, `license/parse.rs:89-115`: non-essential comments.
4. Nit, `tests/license_parse.rs:324`: the observed-server fixture's canonical bytes are not checked.
5. PO decision, `license/parse.rs:76`: `null` or a number in an optional member refuses the licence, where reading apps accept it.

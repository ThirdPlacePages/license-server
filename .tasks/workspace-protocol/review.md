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

Outcomes: 1, 2, 4 to 11 fixed in 7be1087. 3 rejected: the admin API's problem types are its own HTTP contract and belong to the API task.

## 06-license-reading

Verdict: approve with minor suggestions. The parsed tree keeps what signature verification needs.

1. Should fix, `extract.rs:179`: non-integer `print`/`copy` cites the schema rule, though draft-07 accepts `1E2`, `1.0`, `-0`; the refusal comes from the canonical form. Undocumented.
2. Nit, `license/parse.rs:189`: the templated-link warning fires on `templated: true` with a plain URI, which the schema accepts.
3. Nit, `license/parse.rs:89-115`: non-essential comments.
4. Nit, `tests/license_parse.rs:324`: the observed-server fixture's canonical bytes are not checked.
5. PO decision, `license/parse.rs:76`: `null` or a number in an optional member refuses the licence, where reading apps accept it.

Outcomes: 1 to 4 fixed in 7be1087 (2: the warning now needs a templated link with no URI). 5 decided by the run as strict: the specification gives these members a type and no known producer writes null.

## 01-workspace-conventions, 02-json-parsing, 03-canonical-form

Verdict: approve with minor suggestions.

1. 01, Should fix, `Cargo.toml:27`: `&s[..n]` and `unreachable!` pass the lints.
2. 02, Should fix, `json/pointer.rs:10`: the derived `Debug` prints hostile member names whole.
3. 02, Nit, `json/parse.rs:176`: parsed values take up to about 32 times the input, undocumented.
4. 02/03, Nit: comments and rustdoc on private items.
5. 02/03, Nit, `tests/json_parse.rs:400`: the 1 s timing bound adds flake risk and buys nothing.

Outcomes: 1 to 4 fixed in 7be1087. 5 rejected: a parser building a pointer per element was measured to pass the 3 s bound.

## 04-reading-engine-links, 05-status-reading

Verdict: approve with minor suggestions.

1. 05, Should fix: four divergences from the Status schema are neither listed nor tested; the empty `rel` error is in no record.
2. 05, Nit, `status/parse.rs:149`: the templated-link path relies on filtered indices.
3. 04, Nit, `link.rs:365`: `length`/`hash` warnings in Status Documents cite LCP ids.
4. 05, Nit, `status/parse.rs:84`: comment and an empty error on an impossible path.

Outcomes: 1 to 4 fixed in 7be1087.

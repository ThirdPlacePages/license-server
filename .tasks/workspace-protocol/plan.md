# Plan: Workspace and protocol foundations (Phase 1)

Proposal: [proposal.md](proposal.md)

## Approach

The repository has no code yet, so every path below is created by a section. Section 01 creates the Cargo workspace, its conventions and an empty `crates/lcp-protocol`. The crate is then filled bottom-up, one layer per section: strict parsing through `serde_json` with our own visitor into an ordered value tree, and decision record 0017 (02); the compact writer and the canonical form (03); the reading engine and Link Objects (04); the Status Document (05); the License Document (06); the builders that can only produce what records 0010 and 0011 allow, starting with the License Document (07); and the Status Document builder and Problem Details (08). Proposal decisions D6 to D11 are recorded in `docs/decisions/0017-reading-and-canonicalising-documents.md`, written by section 02.

Every parsed document keeps the whole JSON tree it was read from, unknown members included, and exposes typed, validated views beside it. The canonical form is computed from that tree, so it covers exactly what a foreign signer signed. A built document is turned into a tree by the builder and then read back by the same reading code, so built and parsed documents are one type and a built document always satisfies our own reader.

The sections form one chain: each needs the contract of the one before it, so nothing runs in parallel. That keeps every shared file sequential.

### Public API of `lcp-protocol` (the contract later tasks build on)

Modules are the API; the crate root re-exports nothing.

| Module | Section | Items |
|---|---|---|
| `json` | 02, 03 | `parse(&[u8], Limits) -> Result<Value, JsonError>`, `Limits { max_bytes, max_depth }` (`Limits::DEFAULT`, `MAX_DEPTH_CEILING`), `Value`, `Array`, `Object`, `Number`, `JsonType`, `JsonPointer`, `JsonError`; `Value::to_json_bytes` (03) |
| `canonical` | 03 | `canonical_bytes(&Value, CanonicalForm) -> Result<Vec<u8>, CanonicalError>`, `CanonicalForm { Specification, ObservedServer }`, `CanonicalError` |
| `violation` | 04 | `ProtocolError { Json, Invalid }`, `Violations`, `Violation { path, kind, requirement }`, `ViolationKind`, `MAX_VIOLATIONS` |
| `link` | 04, 07 | `Link` (read), `NewLink`, `LinkRelation` (07) |
| `status` | 05, 08 | `parse_status`, `StatusDocument`, `Status`, `Updated`, `Event`, `EventType`, `STATUS_MEDIA_TYPE`; `NewStatusDocument`, `NewEvent` (08) |
| `license` | 06, 07 | `parse_license`, `LicenseDocument`, `Encryption`, `ContentKey`, `UserKey`, `Rights`, `User`, `Signature`, `LICENSE_MEDIA_TYPE`; `NewLicense`, `NewEncryption`, `NewRights`, `NewUser`, `UserValue`, `NewSignature`, `UnsignedLicense` (07) |
| `timestamp` | 07 | `Timestamp` |
| `build_error` | 07 | `BuildError`, `Field` |
| `problem` | 08 | `parse_problem_details`, `ProblemDetails`, `ProblemType`, `LsdProblem`, `PROBLEM_MEDIA_TYPE` |

Every public enum that may grow is `#[non_exhaustive]`. Every error is a `thiserror` enum whose messages name the member or field at fault and never contain a value from the input.

### How strict parsing is built

`serde_json` tokenises; our `DeserializeSeed` visitor (`json/parse.rs`) builds our own tree and enforces what `serde_json` does not. A failure the visitor detects is stored in shared state (`RefCell<Option<JsonError>>`) before it returns `de::Error::custom`, and `parse` returns that stored value, so the public error stays typed. Behaviour of `serde_json` 1.0.157 below was probed for this plan.

| Concern | Who | How |
|---|---|---|
| Size | `parse` | `input.len() > limits.max_bytes` is `JsonError::TooLarge` before anything else. Default 1 MiB. |
| Invalid UTF-8 | `parse` | `std::str::from_utf8` on the whole input before `serde_json` sees it: `InvalidUtf8 { offset }` (`valid_up_to`). |
| Grammar, escapes, byte-order mark | `serde_json` | RFC 8259; any breach is `JsonError::Syntax { line, column }`. |
| Lone surrogates | `serde_json` | `\ud800`, `\udc00`, `\ud800\u0041`, `\ud800x` are refused by `serde_json` as syntax errors, surfacing as `Syntax`: a typed refusal, and none can reach the tree, since a Rust `String` cannot hold one. A test per case pins it. |
| Truncation | `serde_json` | `classify() == Eof` maps to `Truncated`. |
| Trailing data | `serde_json` | `Deserializer::end()`, called separately, maps to `TrailingData { line, column }`. |
| Paths | visitor | Child seeds borrow a `Path` chain from their parent; a `JsonPointer` is built only when an error is raised, so parsing stays linear (a per-value copy of the path measured over a second on 1 MiB of long names). The canonical writer does the same. |
| Depth | visitor | Each array or object adds one level; above `min(limits.max_depth, MAX_DEPTH_CEILING)` is `TooDeep`. Default 32; ceiling 100, below `serde_json`'s own recursion limit (128 refused), which stays as a backstop. |
| Duplicate member names | visitor | Decoded names per object in a `HashSet<String>` (SipHash with a random key); a repeat is `DuplicateMember { path }`. `"a"` and `"\u0061"` are the same name. |
| Numbers | visitor | `visit_u64` and `visit_i64` give exact integers. Whatever `serde_json` delivers as a float (a fraction, an exponent, `-0`, an integer beyond the `u64` and `i64` ranges) is kept as "not an integer", without its literal; the canonical form refuses it and typed members report `NotInteger`. |
| Wrong JSON types, missing members, encodings, dates | `extract.rs` (04) and each document module | Collected as `Violation`s with an RFC 6901 pointer and the feature-matrix requirement ID; errors refuse the document, warnings are kept on it. |

`serde_json::Value` is never used: it keeps the last of duplicate members. The features `arbitrary_precision` and `unbounded_depth` stay off; `float_roundtrip` is on, so floats parse the same in production as in tests (`jsonschema` enables it in test builds). `Array` and `Object` have no public constructor, so no caller can build a tree deeper than the parser allows, and the recursive writers are safe.

### Dependencies

| Crate | Version | Licence | Kind | Added by | Does |
|---|---|---|---|---|---|
| `serde` | 1.0.230, no `derive` | MIT OR Apache-2.0 | normal | 02 | The `DeserializeSeed` and `Visitor` traits of our visitor. No RustSec advisory. |
| `serde_json` | 1.0.157, feature `float_roundtrip` | MIT OR Apache-2.0 | normal | 02 | Tokenising JSON input; named by the architecture proposal. 1.0.157 is the first release past the three advisories of 2026-12-06 (RUSTSEC-2026-0650 among them). Also the input type of `jsonschema` in tests. |
| `thiserror` | 2.0.24 | MIT OR Apache-2.0 | normal | 02 | `Display` and `Error` for our error enums. No advisory. |
| `proptest` | 1.12.0 | MIT OR Apache-2.0 | dev | 02 | Property tests: no panic on arbitrary input, round trips. No advisory. |
| `time` | 0.3.55, features `parsing` | MIT OR Apache-2.0 | normal | 04 | RFC 3339 parsing; `OffsetDateTime` in the API. RUSTSEC-2020-0071 and RUSTSEC-2026-0009 closed in this version. |
| `base64` | 0.23.1 | MIT OR Apache-2.0 | normal | 04 | Standard padded Base64, which rejects missing padding and non-zero trailing bits. RUSTSEC-2017-0004 closed. |
| `hex` | 0.4.3 | MIT OR Apache-2.0 | normal | 04 | Reading a hex link `hash` (record 0011). No advisory. |
| `iri-string` | 0.7.16 | MIT OR Apache-2.0 | normal | 04 | RFC 3986 URI (`types::UriStr`) and RFC 6570 template (`template::UriTemplateStr`) checks. No advisory. |
| `jsonschema` | 0.67.0, `default-features = false` | MIT | dev | 05 | Validates our output against the Readium schemas, offline, draft-07 with formats asserted. No advisory. |

All versions, licences and advisories were read from crates.io and the RustSec advisory database on 2026-12-26. None is an HTTP framework, database or async runtime (AC6). `jsonschema` without default features pulls no HTTP client.

## Engineering decisions

| # | Decision | Reason |
|---|---|---|
| E1 | Input is tokenised by `serde_json` through our own `DeserializeSeed` visitor, which builds our tree, refuses duplicate names, counts depth and keeps its failures typed; UTF-8 is checked with `std` first; lone surrogates are refused by `serde_json` as `Syntax`; non-integer numbers are kept only as "not an integer", without their literal. | `AGENTS.md` asks for maintained crates and the smallest change, and the architecture names `serde_json`. Only integers are signable (record 0010), so no literal is needed. |
| E2 | The two canonical forms are `Specification` (every U+0000 to U+001F as `\u00XX` with upper-case hex, nothing else escaped) and `ObservedServer` (OBS-14: `\b \t \n \f \r`, other controls `\u00xx` lower-case, U+2028 and U+2029 escaped). OBS-14 names two readings of LCP §5.3 rule 5; the short-escape reading with upper-case hex and raw U+2028, U+2029 is produced by neither form, so a licence signed in it with a control character, U+2028 or U+2029 in a signed string does not verify. No third form (PO, proposal D6). | Record 0010 asks for the §5.3 form and the observed form; no producer of the third reading is known. Recorded in record 0017. |
| E3 | The canonical form refuses, as `CanonicalError::UnsupportedNumber`, every number `serde_json` delivers as a float: a fraction, an exponent (`1E2`), `-0`, and an integer beyond the `u64` and `i64` ranges. Integers within them are written in decimal. | Record 0010 refuses non-integers; `1E2` and `-0` have no single canonical text under LCP-5.3-5 and LCP-5.3-6, and AMB-CRY-9 says refuse rather than guess. |
| E4 | Reading collects violations in two lists. Errors refuse the document: structure, wrong JSON types, required members, Base64 of key material, dates, enum values, required links. Warnings are kept on the document: URI and URI Template formats, a `length` that is not a non-negative integer, a negative `print` or `copy` (read as unconstrained), a `hash` that is neither Base64 nor hex of 32 bytes, extra members in `user_key` and `signature`, identical links, a templated `license` link (LSD-2.5-9; OBS-19 shows the observed server writes one), `hint` or `publication` links that are all templated (LCP-schema-8, LCP-schema-9). Unknown members are kept silently. Recorded in record 0017 (proposal D7). | Records 0011 (string `length` reported, not refused; extra members warned) and LCP-3.6-8; LCP-7.2-1 for unknown members. Formats the schema checks but no consumer of ours relies on are not worth refusing a foreign licence. |
| E5 | Dates are read as RFC 3339 §5.6 `date-time`: `T` or `t` separator only, second `60` refused, any offset and fraction accepted. | LCP-schema-2, LSD-schema-2. `time` alone also accepts a space and turns `:60` into `:59.999999999`, which date libraries disagree on (LSD analysis, Hostile input). |
| E6 | `Limits::DEFAULT` is 1 MiB and depth 32; depth is capped at 100 whatever the caller asks; a leading byte-order mark is refused (`serde_json` does). Syntax errors carry line and column, not a byte offset. | LCP §3.2 sets no limit (LCP analysis, Reading a license we did not create). Observed licences are a few KiB and nest at most four levels. Recorded in record 0017 (proposal D9). The cap stays below `serde_json`'s recursion limit. RFC 8259 §8.1 lets a parser refuse a BOM. |
| E7 | At most `MAX_VIOLATIONS` (100) errors and 100 warnings are kept; the rest are counted in `Violations::omitted`. | A 1 MiB array of wrong items would otherwise allocate a violation per item. |
| E8 | Problem Details are read as RFC 9457 §3.1 says: a member of the wrong type is ignored, with a warning; only invalid JSON or a non-object refuses the document. `with_status` applies only to LSD types; `about_blank` knows only the ten status codes the architecture and records name. | RFC 9457 replaces RFC 7807, which LSD §3.1 cites; the observed server omits `status` (OBS-27). Recorded in record 0017 (proposal D10). |
| E9 | The licence builder refuses an empty `id` and empty key, check, certificate, signature or encrypted user bytes, writes no `rights` or `user` object when every field of it is absent, and accepts the LSD relations in a licence. | LCP-3.3-1 needs an identifier; LCP-3.6-6 makes an absent right unconstrained; LSD §4.1 lets its relations appear in a License Document. |
| E10 | Integration test files start with a `//!` line and `#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::indexing_slicing)]`; unit tests rely on `clippy.toml`'s `allow-*-in-tests`. | Probed with clippy 1.101.0: the `clippy.toml` options cover `#[test]` functions and `#[cfg(test)]` modules but not helpers in `tests/*.rs`, and `missing_docs` fires on integration test crates. |
| E11 | The toolchain is pinned to `1.101.0` in `rust-toolchain.toml`; edition 2024; `rust-version = "1.101"`. | Reproducible lints and formatting. |
| E12 | Cargo warns about unused dependencies and unused workspace dependencies (`cargo::unused_dependencies`, `cargo::unused_workspace_dependencies`), so each dependency is added by the section that first uses it. | Probed with cargo 1.101.0. |
| E13 | Section 04 adds the reading engine before any document uses it, so its crate-private items carry `#[cfg_attr(not(test), expect(dead_code, reason = ..))]` until section 05 removes them. | The PO asked for the split; `expect` turns into a warning the moment the code is used, so the attributes cannot be forgotten. |
| E14 | AC3 covers the documents our builders produce; a parsed document is served as read and may fail the schema where it was accepted with warnings. | Rewriting it would change what its signer signed. Recorded in record 0017 (proposal D11). |

## Sections

Line counts exclude copied schema files and spec examples.

| # | Section | Area | After | Covers | Est. lines |
|---|---|---|---|---|---|
| 01 | [workspace-conventions](01-workspace-conventions/plan.md) | workspace, docs | - | AC1, AC6, AC7 | 350 |
| 02 | [json-parsing](02-json-parsing/plan.md) | `lcp-protocol`, record 0017 | 01 | AC5 | 650 |
| 03 | [canonical-form](03-canonical-form/plan.md) | `lcp-protocol` | 02 | AC4 | 450 |
| 04 | [reading-engine-links](04-reading-engine-links/plan.md) | `lcp-protocol` | 03 | AC5 | 750 |
| 05 | [status-reading](05-status-reading/plan.md) | `lcp-protocol` | 04 | AC2, AC5 | 650 |
| 06 | [license-reading](06-license-reading/plan.md) | `lcp-protocol` | 05 | AC2, AC4, AC5 | 800 |
| 07 | [license-building](07-license-building/plan.md) | `lcp-protocol` | 06 | AC3, AC4 | 750 |
| 08 | [status-building-problem-details](08-status-building-problem-details/plan.md) | `lcp-protocol`, docs | 07 | AC2, AC3, AC5, AC6, AC7 | 750 |

AC1 holds after every section: each leaves fmt, clippy and tests green, and 01 adds the script that runs them.

## Waves

- Wave 1: 01
- Wave 2: 02 (after 01)
- Wave 3: 03 (after 02)
- Wave 4: 04 (after 03)
- Wave 5: 05 (after 04)
- Wave 6: 06 (after 05)
- Wave 7: 07 (after 06)
- Wave 8: 08 (after 07)

## Shared files

| File | Sections, in order | Rule |
|---|---|---|
| `Cargo.toml` (workspace) | 01, 02, 04, 05 | 01 creates it with no dependency; later sections add only their rows of the Dependencies table above. |
| `Cargo.lock` | 01, 02, 04, 05 | Regenerated by cargo; committed. |
| `crates/lcp-protocol/Cargo.toml` | 01, 02, 04, 05 | As for the workspace file. |
| `crates/lcp-protocol/src/lib.rs` | 01, 02, 03, 04, 05, 06, 07, 08 | Each section adds only its `mod` lines; 04 adds temporary `expect(dead_code)` attributes, 05 removes them; 07 makes `timestamp` public. |
| `crates/lcp-protocol/src/json/mod.rs` | 02, 03 | 03 adds `mod write;` only. |
| `crates/lcp-protocol/src/violation.rs`, `src/link.rs` | 04, 05, 07 | 05 only removes the attributes of 04; 07 adds `NewLink`, `LinkRelation` and their writing to `link.rs`. |
| `crates/lcp-protocol/src/text.rs`, `src/timestamp.rs`, `src/encoding.rs` | 04, 07 | 04 creates the reading checks; 07 adds `check_text`, `Timestamp`, `encode_base64`. |
| `crates/lcp-protocol/src/extract.rs` | 04, 06, 08 | Later sections may add helpers; they do not change the signature of an existing one. |
| `crates/lcp-protocol/src/license/mod.rs` | 06, 07 | 07 adds `mod build;` and its re-exports. |
| `crates/lcp-protocol/src/status/mod.rs` | 05, 08 | 08 adds `mod build;` and its re-exports. |
| `crates/lcp-protocol/tests/common/mod.rs` | 05, 06, 07, 08 | 05 creates the schema and prefix helpers; later sections add fixture readers. |
| `crates/lcp-protocol/tests/fixtures/readium/README.md` | 03, 05, 06 | Each section adds rows for the fixture files it copies. |
| `docs/crates/lcp-protocol.md` | 01 to 08 | 01 creates the page; each section appends or fills only its own heading; 08 reconciles the whole page with the code. |
| `README.md` | 01, 08 | 08 changes the crate summary only if it no longer matches. |

## Risks

- rustup must download the pinned `1.101.0` toolchain on first use: section 01 runs `cargo --version` in the worktree first; without network it stops and reports.
- The reading rules that are warnings rather than errors (E4) were settled by the PO at plan review (proposal D7, record 0017); tests pin each one so a change is deliberate.
- `jsonschema` checks `format` with its own URI grammar, which may differ from `iri-string`: sections 05 and 06's schema-agreement tests compare the two on every URI we write and read; a disagreement is reported, not papered over.
- Cherry-picking a long chain of sections: each section is cut from the integration tip after the one before it lands, so no section sees stale code.

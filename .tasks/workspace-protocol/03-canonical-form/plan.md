# 03: Compact writer and canonical form

After: 02-json-parsing

## Goal

Add `lcp_protocol::canonical`, which writes a value tree in the canonical form of LCP §5.3 in the two forms of record 0017, and `Value::to_json_bytes`, the compact writer every document serialises with.

## Acceptance criteria

- AC4: "The canonical form matches hand-written vectors for member sorting at every level, string escaping, and the refusals of record 0010."
- Proposal, Behaviour: "The canonical form is produced in two variants, the one of LCP §5.3 and the one the observed server signs (record 0010), so that a later verifier can check either."
- A string free of U+0000 to U+001F, U+2028 and U+2029 has the same bytes in both forms (record 0010).
- Canonicalising is linear in the tree: a path is built only when a number is refused.
- `to_json_bytes` output parses back to an equal tree.

## Specification

- [LCP 1.0 §5.3](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md#53-canonical-form-of-the-license-document), local copy `/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lcp/latest.md` lines 672 to 686. Rule 2: "All JSON object properties ... must be lexicographically sorted by Unicode Code Point. Note that this rule is recursive" (LCP-5.3-3). Rule 3: array order "must not be altered" (LCP-5.3-4). Rule 4: no insignificant zeroes; non-integers in normalised scientific notation (LCP-5.3-5, LCP-5.3-6). Rule 5: "Strings must use escaping only for those characters for which it is required by [JSON]: backslash (\\), double-quotation mark ("), and control characters (U+0000 through U+001F). When escaping control characters, the hexadecimal digits must be upper case." (LCP-5.3-7, LCP-5.3-8). Rule 6: no whitespace between tokens (LCP-5.3-9, LCP-5.3-10). Rule 1 (remove `signature`) belongs to the License Document, section 06.
- Record 0010, Canonical form: sort at every level, inside arrays too (AMB-CRY-1); UTF-8 without normalisation; no non-integer number; the observed form is "short escapes, lower-case hex, escaped U+2028 and U+2029: OBS-14" (`docs/implementation/observed-lcp-server.md`, OBS-14 table, which names two readings of rule 5).
- Record 0017 (section 02): the two forms, and the reading neither produces.
- `docs/specifications/cryptography-analysis.md`, Canonical form, AMB-CRY-1 to AMB-CRY-4.

## Files

Owns:
- `crates/lcp-protocol/src/lib.rs`: modify, add `pub mod canonical;`
- `crates/lcp-protocol/src/json/mod.rs`: modify, add `mod write;`
- `crates/lcp-protocol/src/json/write.rs`: create
- `crates/lcp-protocol/src/canonical.rs`: create
- `crates/lcp-protocol/tests/canonical.rs`, `tests/canonical_properties.rs`: create
- `crates/lcp-protocol/tests/fixtures/readium/LICENSE`, `README.md`: create
- `crates/lcp-protocol/tests/fixtures/readium/examples/lcp-5.3.1-document.json`, `lcp-5.3.1-canonical.json`: create
- `docs/crates/lcp-protocol.md`: modify, add `### canonical`

Must not touch:
- `src/json/{value,pointer,error,parse}.rs`: owned by 02; use `Path` and `JsonPointer` as they are.
- `Cargo.toml`, `Cargo.lock`, `crates/lcp-protocol/Cargo.toml`: no dependency is added.

## Steps

1. `json/write.rs`: one recursive writer over `Value` with options (sort members or not; escape style; refuse non-integers or not), carrying a borrowed `Path` (section 02) and building a `JsonPointer` only when it refuses a number. Depth is bounded because no public API builds a deeper tree than the parser allows (section 02, step 1). Add `impl Value { pub fn to_json_bytes(&self) -> Vec<u8> }` (rustdoc): tree order, no whitespace, strings escaped as `ObservedServer`, `Unsigned` and `Negative` in decimal, `NotInteger` as `format!("{:?}", f64::from_bits(bits))` (probed: always a JSON number with `.` or `e`, such as `100.0`, `-0.0`, `1e-7`, so it reads back as not an integer). Infallible.
2. `canonical.rs`:
   ```rust
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub enum CanonicalForm {
       /// LCP §5.3 rule 5 read literally: `\"`, `\\`, and every U+0000..=U+001F as `\u00XX` with
       /// upper-case hex; nothing else escaped.
       Specification,
       /// What the observed server signs (OBS-14): `\"`, `\\`, `\b \t \n \f \r`, other
       /// U+0000..=U+001F as `\u00xx` with lower-case hex, U+2028 as `\u2028`, U+2029 as `\u2029`.
       ObservedServer,
   }
   impl CanonicalForm { pub const ALL: [CanonicalForm; 2] = [Self::Specification, Self::ObservedServer]; }
   #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
   #[non_exhaustive]
   pub enum CanonicalError {
       /// A number that is not an integer (records 0010 and 0017).
       #[error("number at \"{path}\" has no canonical form")] UnsupportedNumber { path: JsonPointer },
   }
   pub fn canonical_bytes(value: &Value, form: CanonicalForm) -> Result<Vec<u8>, CanonicalError>;
   ```
   Rules, recursively: members ordered by name with `str`'s `Ord` (UTF-8 byte order is code-point order, LCP-5.3-3), names escaped like strings; arrays in order; strings escaped per `form`, every other character as its UTF-8 bytes (`/`, U+007F, non-ASCII, and U+2028, U+2029 under `Specification`); `Unsigned` and `Negative` in decimal; `NotInteger` → `UnsupportedNumber` with that value's pointer; no whitespace. Module rustdoc: the rules, the source of each form, the reading of rule 5 neither form produces (record 0017), and that the caller removes `signature` (LCP §5.3 rule 1; `LicenseDocument::canonical_bytes` does it). Cite records, never the plan.
3. `lib.rs`: `pub mod canonical;`. `json/mod.rs`: `mod write;`.
4. Fixtures: `tests/fixtures/readium/LICENSE` is the BSD 3-Clause text of `/Users/db/dev/tpp_drm_refs/lcp-specs/LICENSE`, verbatim. `README.md` says the files under this folder come from `https://github.com/readium/lcp-specs` at commit `812dd91d6b90087e657a5c94d04e6f16abd8873b` under that licence, one row per file (path, source file, line range). Copy verbatim, with a final newline: `examples/lcp-5.3.1-document.json` from `releases/lcp/latest.md` lines 694 to 715; `examples/lcp-5.3.1-canonical.json` from line 754 (its link object is not sorted: AMB-CRY-1).
5. `docs/crates/lcp-protocol.md`: `### canonical`: both forms with their sources, the refusals, the equality without forbidden characters, the reading neither produces (record 0017).

## Tests

Every expected byte string is written by hand from LCP §5.3 and OBS-14, never produced by running our code.

New, `tests/canonical.rs`:
- `sorts_members_at_every_level`: `{"b":1,"a":{"d":[{"z":1,"y":{"q":0,"p":0}}],"c":true}}` → `{"a":{"c":true,"d":[{"y":{"p":0,"q":0},"z":1}]},"b":1}`.
- `keeps_array_order`: `[3,1,[2,1]]` unchanged. `removes_whitespace_and_keeps_it_in_strings`.
- `sorts_by_code_point`: names `"é"`, `"z"`, `"Z"`, `"a"`, `"\uE000"`, `"\uD83D\uDE00"` → `Z`, `a`, `z`, `é`, U+E000, U+1F600 (code point, not UTF-16 order: AMB-CRY-4).
- `escapes_per_specification_form`: one string holding `"` `\` `/` U+0000 U+0001 U+0008 U+0009 U+000A U+000C U+000D U+001F U+007F U+2028 U+2029 `é` U+1F600 `<>&` → `\"\\/\u0000\u0001\u0008\u0009\u000A\u000C\u000D\u001F`, then DEL, U+2028, U+2029, `é`, U+1F600, `<>&` raw.
- `escapes_per_observed_server_form`: the same string → `\"\\/\u0000\u0001\b\t\n\f\r\u001f`, DEL raw, `\u2028\u2029`, the rest raw (OBS-14 table).
- `neither_form_is_the_short_escape_upper_hex_reading`: a string holding U+000A and U+001F gives `\u000A\u001F` and `\n\u001f`, neither of which is `\n\u001F` (record 0017 gap, pinned).
- `escapes_member_names_too`; `re_encodes_input_escapes` (`"\u0041\/"` → `"A/"`); `writes_integers_verbatim` (`0`, `-1`, `18446744073709551615`).
- `refuses_unsupported_numbers`: `1.5`, `1.0`, `0.0`, `1e2`, `1E2`, `-0`, `123456789012345678901234567890`, each inside `{"a":[0, X]}` → `UnsupportedNumber` with `path.to_string() == "/a/1"`, in both forms.
- `specification_example_sorted_everywhere`: `lcp-5.3.1-document.json` in both forms equals `lcp-5.3.1-canonical.json` with its link object written `{"href":"https://www.imaginaryebookretailer.com/lcp/hint","rel":"hint","type":"text/html"}` (written out in full in the test), and differs from the printed form only there (AMB-CRY-1; checked for this plan with Python's `json.dumps(sort_keys=True)`).
- `same_bytes_without_forbidden_characters`: the §5.3.1 example gives equal bytes in both forms.
- `to_json_bytes_keeps_order`: `{"b":1,"a":[true,null]}` → the same text; `{"x":1E2}` → `{"x":100.0}`.
- `canonical_is_linear_with_long_names`: the input shape of section 02's `parsing_is_linear_with_long_names`, canonicalised in under 3 seconds in a debug build.

New, `tests/canonical_properties.rs` (proptest), over JSON text from a recursive strategy (objects up to 6 members with names from a small alphabet including `é` and U+1F600, arrays, strings of any `char`, integers, booleans, null; depth up to 5), skipping inputs refused for duplicate names: `canonical_is_idempotent` (both forms), `canonical_members_are_sorted`, `writer_round_trips` (`parse(v.to_json_bytes()) == v`, floats included), `forms_agree_without_forbidden_characters`.

Run (affected only):
- `cargo test -p lcp-protocol --test canonical --test canonical_properties --test json_parse`

## Docs

- `docs/crates/lcp-protocol.md`: `### canonical` as in step 5.

## Flags

Public crate API change (module `canonical`, `Value::to_json_bytes`).

## Manual checks

None.

## Notes

- Do not use the §5.4.1 hash as a vector: it is of the unsorted form (AMB-CRY-1).
- `canonical_bytes` does not refuse U+2028, U+2029 or controls: a foreign document may hold them, and the two forms exist to verify it. Refusing them at input is the builders' job (section 07).

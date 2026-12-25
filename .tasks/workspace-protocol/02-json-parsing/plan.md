# 02: JSON value tree and strict parsing

After: 01-workspace-conventions

## Goal

Add `lcp_protocol::json`: strict, bounded parsing through `serde_json` with our own `DeserializeSeed` visitor, which builds an ordered value tree that cannot be nested deeper than the parser allows, and keeps every failure typed. Write decision record 0017.

## Acceptance criteria

- AC5: "Parsing rejects, with a typed error and without panicking, oversized input, excessive nesting, duplicate member names, invalid UTF-8, lone surrogates, truncated input and wrong JSON types." Here everything but wrong JSON types, which are document-level (sections 04 to 06).
- Proposal, Behaviour: "Parsing takes bytes, is bounded in size and depth, rejects duplicate member names, invalid UTF-8 and lone surrogates, and returns typed errors that name the member at fault without echoing its value."
- The tree keeps object members in document order and integers exactly (LCP-5.3-4, LCP-5.3-5); a number that is not an integer is marked so.
- Parsing is linear in the input: a path is built only when an error is raised (no per-value copy of the path).
- No input panics or overflows the stack, and no public API can build a tree deeper than the parser allows.
- Decision record 0017 exists and states proposal decisions D6 to D11.

## Specification

- [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259), the current text of the RFC 4627 that LCP §3.2 and LSD §2.1 cite. §4: "The names within an object SHOULD be unique." §8.1: UTF-8; a parser may refuse a byte-order mark.
- Record 0010 and AMB-CRY-9 (`docs/specifications/cryptography-analysis.md`): our verifier refuses duplicate member names, invalid UTF-8 and lone surrogates.
- LCP §3.2 and LSD §2.1: UTF-8 (LCP-3.2-2, LSD-2.1-3).
- Proposal decisions D6 to D11 (the content of record 0017).

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `serde = "1.0.230"` (no `derive`), `serde_json = { version = "1.0.157", features = ["float_roundtrip"] }`, `thiserror = "2.0.24"`, `proptest = "1.12.0"`
- `Cargo.lock`: modify
- `crates/lcp-protocol/Cargo.toml`: modify, `serde`, `serde_json`, `thiserror` under `[dependencies]`, `proptest` under `[dev-dependencies]`, all `.workspace = true`
- `crates/lcp-protocol/src/lib.rs`: modify, add `pub mod json;`
- `crates/lcp-protocol/src/json/mod.rs`, `value.rs`, `pointer.rs`, `error.rs`, `parse.rs`: create
- `crates/lcp-protocol/tests/json_parse.rs`, `tests/json_properties.rs`: create
- `docs/decisions/0017-reading-and-canonicalising-documents.md`: create
- `docs/crates/lcp-protocol.md`: modify, add `### json`

Must not touch:
- every other file: later sections own them.

## Steps

1. `json/value.rs`, all public items with rustdoc:
   ```rust
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub enum Value { Null, Bool(bool), Number(Number), String(String), Array(Array), Object(Object) }
   impl Value {
       pub fn json_type(&self) -> JsonType;
       pub fn as_object(&self) -> Option<&Object>; pub fn as_array(&self) -> Option<&[Value]>;
       pub fn as_str(&self) -> Option<&str>; pub fn as_bool(&self) -> Option<bool>; pub fn as_number(&self) -> Option<&Number>;
   }
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub enum JsonType { Null, Bool, Number, String, Array, Object }   // Display: "null", "boolean", "number", "string", "array", "object"

   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub struct Number(pub(crate) NumberKind);
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub(crate) enum NumberKind {
       Unsigned(u64),
       Negative(i64),                 // below zero
       /// Delivered by serde_json as a float: a fraction, an exponent, `-0`, or an integer beyond
       /// the u64 and i64 ranges. Stored as `f64::to_bits` so the tree stays `Eq`.
       NotInteger { bits: u64 },
   }
   impl Number {
       pub fn is_integer(&self) -> bool;
       pub fn as_u64(&self) -> Option<u64>;   // Unsigned only
       pub fn as_i64(&self) -> Option<i64>;   // Negative, or Unsigned within i64
   }

   /// Elements in order. Only the parser and the crate's builders create one.
   #[derive(Debug, Clone, PartialEq, Eq, Default)]
   pub struct Array { pub(crate) items: Vec<Value> }
   impl Array { pub fn as_slice(&self) -> &[Value]; pub fn iter(&self) -> std::slice::Iter<'_, Value>; pub fn len(&self) -> usize; pub fn is_empty(&self) -> bool; }

   /// Members in document order; names are unique (the parser refuses duplicates, the crate's
   /// builders write fixed, distinct names). Only the parser and the crate's builders create one.
   #[derive(Debug, Clone, PartialEq, Eq, Default)]
   pub struct Object { pub(crate) members: Vec<(String, Value)> }
   impl Object {
       pub fn get(&self, name: &str) -> Option<&Value>;
       pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)>;
       pub fn len(&self) -> usize; pub fn is_empty(&self) -> bool;
   }
   ```
   `Array` and `Object` have no public constructor and only `pub(crate)` fields, so outside the crate a `Value` can only nest by being parsed; inside, only the builders of sections 07 and 08 create them, at fixed shallow depth. That bounds the depth of every tree, so the recursive writers of section 03 cannot overflow the stack. The literal of a non-integer is not kept: only integers are signable (record 0010).
2. `json/pointer.rs`: `#[derive(Debug, Clone, PartialEq, Eq, Default)] pub struct JsonPointer` holding owned segments (member name or index), with `pub fn root() -> Self`, `pub fn member(&self, name: &str) -> Self`, `pub fn index(&self, index: usize) -> Self`, `pub fn is_root(&self) -> bool`, and `Display` in RFC 6901 (`""` for the root, `/links/0/length`; `~` as `~0`, `/` as `~1`). Member names come from the input, so `Display` also writes every character outside U+0020..=U+007E as `\u{XXXX}` (upper-case hex) and cuts a segment after 64 characters, appending `...`.
   Add, `pub(crate)`, the borrowed chain the parser and the canonical writer pass down instead:
   ```rust
   #[derive(Clone, Copy)]
   pub(crate) enum Path<'a> { Root, Member(&'a Path<'a>, &'a str), Index(&'a Path<'a>, usize) }
   impl Path<'_> { pub(crate) fn to_pointer(&self) -> JsonPointer; }   // walks to the root, called only when raising an error
   ```
3. `json/error.rs`:
   ```rust
   #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
   #[non_exhaustive]
   pub enum JsonError {
       #[error("the input is larger than {limit} bytes")]               TooLarge { limit: usize },
       #[error("the input nests deeper than {limit} levels")]          TooDeep { limit: usize },
       #[error("the input is not valid UTF-8 at byte {offset}")]        InvalidUtf8 { offset: usize },
       #[error("the input ends inside a JSON value")]                  Truncated,
       /// Any other breach of RFC 8259, lone surrogate escapes included, as serde_json reports it.
       #[error("invalid JSON at line {line}, column {column}")]        Syntax { line: usize, column: usize },
       #[error("data after the JSON value at line {line}, column {column}")] TrailingData { line: usize, column: usize },
       #[error("duplicate member name at \"{path}\"")]                 DuplicateMember { path: JsonPointer },
   }
   ```
   No message carries serde_json's own text, which could change between releases; only its line and column.
4. `json/parse.rs`:
   ```rust
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub struct Limits { pub max_bytes: usize, pub max_depth: usize }
   impl Limits { pub const DEFAULT: Limits = Limits { max_bytes: 1_048_576, max_depth: 32 }; }
   impl Default for Limits                         // Limits::DEFAULT
   /// The depth never exceeds this, whatever `Limits::max_depth` says. Below serde_json's own
   /// recursion limit (128 levels refused, 127 accepted: probed with 1.0.157), so `TooDeep` is ours.
   pub const MAX_DEPTH_CEILING: usize = 100;
   pub fn parse(input: &[u8], limits: Limits) -> Result<Value, JsonError>;
   ```
   In this order:
   1. `input.len() > limits.max_bytes` → `TooLarge { limit: limits.max_bytes }`.
   2. `std::str::from_utf8(input)`; on error → `InvalidUtf8 { offset: e.valid_up_to() }`. Invalid UTF-8 never reaches serde_json.
   3. `let failure = RefCell::new(None::<JsonError>); let mut de = serde_json::Deserializer::from_slice(input);` then `ValueSeed { depth: 0, max_depth: min(limits.max_depth, MAX_DEPTH_CEILING), path: &Path::Root, failure: &failure }.deserialize(&mut de)`, then `de.end()` separately.
   4. `ValueSeed<'a>` implements `serde::de::DeserializeSeed` (calling `deserialize_any`) and `serde::de::Visitor`: `visit_unit` → `Null`; `visit_bool`; `visit_u64` → `Unsigned`; `visit_i64` → `Negative` below zero, else `Unsigned`; `visit_f64` → `NotInteger { bits }`; `visit_str`/`visit_string` → `String`; `visit_seq` and `visit_map`: if `depth + 1 > max_depth`, store `TooDeep { limit: max_depth }` in `failure` and return `Err(de::Error::custom("too deep"))`; else read elements with child seeds whose `path` borrows a `Path::Index(self.path, i)` or `Path::Member(self.path, &name)` local to the loop iteration. No `JsonPointer` is built unless an error is stored. `visit_map` reads names with `next_key::<String>()` (escapes already decoded, so `"a"` and `"\u0061"` are equal), keeps them in a `HashSet<String>` (SipHash with a random key: hostile names cannot force collisions), and on a repeat stores `DuplicateMember { path: Path::Member(self.path, &name).to_pointer() }` and returns `Err(custom)`. Members are pushed in document order.
   5. Mapping a `serde_json::Error` from step 3: if `failure` holds a value, that value; else by `classify()`: `Eof` → `Truncated`; anything else → `Syntax { line, column }`. An error from `de.end()` → `TrailingData { line, column }`.
   What serde_json 1.0.157 does, probed for this plan (keep a test per row): `{"a":1,"a":2}` reaches the visitor as two keys; `"\ud800"`, `"\udc00"`, `"\ud800\u0041"`, `"\ud800x"` are `Syntax` (serde_json refuses lone surrogates itself: a typed refusal, and none can reach the tree, since a Rust `String` cannot hold one); `"\ud83d\ude00"` decodes to U+1F600; `-0`, `1.0`, `1E2` and `123456789012345678901234567890` arrive through `visit_f64`; `18446744073709551615` through `visit_u64`, `-9223372036854775808` through `visit_i64`; `1e400` is `Syntax`; a leading BOM and an unescaped control character are `Syntax`, `"\u0000"` is accepted; `{} x` fails only in `end()`; `{"a":` and empty input are `Eof`; 128 nested arrays exceed serde_json's own limit.
5. `json/mod.rs`: module rustdoc (what is strict, the limits, what serde_json does and what we add, citing record 0017), `mod value; mod pointer; mod error; mod parse;` and `pub use` of the public items. `lib.rs`: `pub mod json;`.
6. `docs/decisions/0017-reading-and-canonicalising-documents.md`, in the format of `docs/decisions/0015-api-access-and-privacy.md` (Status Accepted, Date 2026-12-26, Context, Decision, Consequences, Sources), saying the product owner role was delegated and the choices were confirmed at plan review. Decision, one heading each, from proposal D6 to D11:
   - Canonical forms (D6): `Specification` and `ObservedServer` as defined in section 03's step 2; numbers that are not integers refused; the gap: the short-escape reading of LCP §5.3 rule 5 with upper-case hex and raw U+2028, U+2029 (OBS-14 names it) is produced by neither form, so a foreign licence signed that way whose signed strings hold a control character, U+2028 or U+2029 does not verify; no producer of that reading is known.
   - Errors and warnings on reading (D7), with the list of warnings and that unknown members are kept.
   - Dates (D8). Limits (D9). Problem Details (D10). AC3 scope (D11).
   Sources: LCP §3, §5.3 and LSD §2, §3.1 at lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`; RFC 8259, RFC 3339, RFC 9457; records 0010, 0011; the observation document (OBS-14, OBS-19, OBS-27). No link into `.tasks/`.
7. Cargo files: the rows under Files. `float_roundtrip` makes serde_json parse floats exactly, in production as in tests (`jsonschema` turns it on in test builds anyway). Give the reasons of the plan's Dependencies table in the report.
8. `docs/crates/lcp-protocol.md`: `### json`: the table "How strict parsing is built" of `plan.md` in prose, defaults and ceiling, the errors, that lone surrogates are refused by serde_json as `Syntax`, that non-integer literals are not kept, how `JsonPointer` renders hostile names. Cite record 0017, never the plan or proposal.

## Tests

Expected values are written by hand from RFC 8259, never produced by running our code.

New, `tests/json_parse.rs`:
- `parses_every_value_kind`: `{"a":[1,-2,3.5,"x",true,false,null,{}],"b":{}}` → the expected tree, members in order.
- `classifies_numbers`: `0`, `18446744073709551615`, `-9223372036854775808` are integers with the expected `as_u64`/`as_i64`; `1.0`, `1E2`, `-0`, `123456789012345678901234567890` are not integers.
- `decodes_escapes`: `"\"\\\/\b\f\n\r\t\u0041\u00e9\ud83d\ude00\u0000"` → the expected `String`.
- `refuses_oversized_input`: `max_bytes: 10` refuses 11 bytes (`TooLarge { limit: 10 }`), accepts 10.
- `refuses_excessive_nesting`: 32 nested arrays accepted with defaults, 33 → `TooDeep { limit: 32 }`; `max_depth: usize::MAX` with 101 and with 10 000 nested arrays → `TooDeep { limit: 100 }`; 100 000 `[` with defaults → `TooDeep`; nesting through objects as well as arrays.
- `refuses_duplicate_members`: `{"a":1,"a":2}`, `{"a":1,"\u0061":2}`, `{"x":{"y":[{"k":1,"k":2}]}}` with path `/x/y/0/k`.
- `refuses_invalid_utf8`: a string holding `0xFF`; overlong `0xC0 0xAF`; encoded surrogate `0xED 0xA0 0x80`; a multi-byte sequence cut at the end → `InvalidUtf8` with the expected offset.
- One test per lone-surrogate case: `"\ud800"`, `"\udc00"`, `"\ud800\u0041"`, `"\ud800x"`, a high surrogate followed by the escape `\n` → `Syntax`.
- `refuses_truncated_input`: ``, `   `, `{`, `{"a"`, `{"a":`, `[1,`, `"abc`, `tru` → `Truncated`.
- `refuses_trailing_data`: `{} {}`, `{}x`, `1 2` → `TrailingData`.
- `refuses_syntax_errors`: a BOM, `{'a':1}`, `[1,]`, `{"a":1,}`, `01`, `+1`, `.5`, `NaN`, `Infinity`, `// c`, a raw `0x01` in a string, `"\x"`, `[1 2]`, `{"a" 1}`, `1e400` → `Syntax`.
- `pointer_display_escapes_hostile_names`: a duplicate name holding `/`, `~`, a newline, U+202E and 100 characters renders `~1`, `~0`, `\u{A}`, `\u{202E}` and is cut after 64 characters with `...`.
- `parsing_is_linear_with_long_names`: 30 nested objects whose names are each 1 000 characters, around an array of 250 000 `0` (about 1 MiB, under the limit), parses `Ok` in under 3 seconds in a debug build (a design that copies the path per value takes over a second in release); and the same with a duplicate name at the bottom gives the full pointer.
- `errors_never_echo_values`: for a duplicate member whose value is `"SECRET-1234"`, and for each error above, `to_string()` has no `SECRET`.

New, `tests/json_properties.rs` (proptest):
- `arbitrary_bytes_never_panic`: `vec(any::<u8>(), 0..4096)` through `parse`.
- `json_like_text_never_panics`: strings over `{}[]",:\\u0123456789abcdefABCDEF.eE+- tnrul` and some multi-byte characters, up to 512 long.
- `nesting_is_bounded`: depth 1 to 300 of matching `[` `]` → `Ok` (≤ 32) or `TooDeep`.

Run (affected only):
- `cargo test -p lcp-protocol`

## Docs

- `docs/crates/lcp-protocol.md`: `### json` as in step 8.
- `docs/decisions/0017-reading-and-canonicalising-documents.md`: created as in step 6.

## Flags

Public crate API change (module `json`). New dependencies: `serde`, `serde_json` (with `float_roundtrip`), `thiserror`; `proptest` (dev). New decision record 0017.

## Manual checks

None.

## Notes

- Do not use `serde_json::Value` anywhere in the crate: it silently keeps the last of duplicate members.
- Do not enable serde_json's `arbitrary_precision` or `unbounded_depth` features.
- The timing bound of `parsing_is_linear_with_long_names` is generous on purpose; if it ever flakes, record it under Known flaky tests in `docs/testing.md` rather than loosening the design.

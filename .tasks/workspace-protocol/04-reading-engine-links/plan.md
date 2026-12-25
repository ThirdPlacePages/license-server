# 04: Reading engine and Link Objects

After: 03-canonical-form

## Goal

Add the reading engine every document uses: violations and `ProtocolError`, typed member extraction that collects errors and warnings, the URI, date and Base64 checks, and the reading of Link Objects shared by the License and Status Documents.

## Acceptance criteria

- Proposal, Behaviour: "`rel` as a string or an array, a link `hash` in Base64 or hex, `links` as an array only, a `length` that is not an integer reported as a schema violation, and unknown members kept."
- AC5, for links: wrong JSON types of link members are typed errors.
- Each violation names the member by RFC 6901 pointer and the requirement by its feature-matrix ID, and never contains a value from the input.
- At most `MAX_VIOLATIONS` errors and warnings are kept; the rest are counted.
- Every crate-private helper is covered by a unit test.

## Specification

Local copy at `/Users/db/dev/tpp_drm_refs/lcp-specs` (commit `812dd91`).
- LCP §3.5 Link Object table (`releases/lcp/latest.md` lines 382 to 397): `href`, `rel` required; `title`, `type`, `templated`, `profile`, `length` (integer), `hash` (Base64 SHA-256) optional (LCP-3.5-2 to LCP-3.5-10). LSD §2.5 (`releases/lsd/latest.md` lines 172 to 190): the same members for Status Document links (LSD-2.5-2 to LSD-2.5-7).
- `schema/link.schema.json`: `rel` string or array of strings (LCP-schema-10); `href` in `uri` format unless `templated` is true, then `uri-template` (LCP-schema-11); `profile` in `uri` format (LCP-schema-12). `uniqueItems` links: LCP-schema-4, LSD-schema-3.
- Record 0011: `rel` read as string or array; `hash` read as Base64 or hex; a non-integer `length` reported, not converted.
- RFC 3339 §5.6 `date-time` (LCP-schema-2, LSD-schema-2) and record 0017, Dates; record 0017, Errors and warnings and Limits (the cap). Feature-matrix IDs: `docs/implementation/feature-matrix.md`.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `time = { version = "0.3.55", features = ["parsing"] }`, `base64 = "0.23.1"`, `hex = "0.4.3"`, `iri-string = "0.7.16"`
- `Cargo.lock`: modify
- `crates/lcp-protocol/Cargo.toml`: modify, `time`, `base64`, `hex`, `iri-string` under `[dependencies]`, `.workspace = true`
- `crates/lcp-protocol/src/lib.rs`: modify, add `pub mod violation; pub mod link;` and the private `mod extract; mod text; mod timestamp; mod encoding;` (step 7)
- `crates/lcp-protocol/src/violation.rs`, `extract.rs`, `text.rs`, `timestamp.rs`, `encoding.rs`, `link.rs`: create
- `docs/crates/lcp-protocol.md`: modify, add `### violation`, `### link`

Must not touch:
- `src/json/*`, `src/canonical.rs`: owned by 02 and 03.

## Steps

1. `violation.rs` (public, with rustdoc):
   ```rust
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct Violation {
       pub path: JsonPointer,
       pub kind: ViolationKind,
       /// Feature-matrix ID of the rule broken, such as "LCP-3.5-8" or "LSD-schema-2".
       pub requirement: &'static str,
   }   // Display: "\"{path}\": {kind} ({requirement})"

   #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
   #[non_exhaustive]
   pub enum ViolationKind {
       #[error("required member is missing")]                         MissingMember,
       #[error("expected {expected}")]                                WrongType { expected: JsonType },
       #[error("expected a string or a non-empty array of strings")]  RelNotStrings,
       #[error("not an integer")]                                     NotInteger,
       #[error("number out of range")]                                OutOfRange,
       #[error("not an RFC 3339 date-time")]                          NotRfc3339,
       #[error("not standard padded Base64")]                         NotBase64,
       #[error("value not allowed here")]                             UnknownValue,
       #[error("no link with the relation {rel}")]                    MissingLink { rel: &'static str },
       #[error("not a URI")]                                          NotUri,           // warning
       #[error("not a URI Template")]                                 NotUriTemplate,   // warning
       #[error("not a non-negative integer")]                         InvalidLength,    // warning (record 0011)
       #[error("not a SHA-256 in Base64 or hex")]                     InvalidHash,      // warning
       #[error("negative, read as unconstrained")]                    NegativeRight,    // warning (LCP-3.6-8), used by section 06
       #[error("member not allowed here, ignored")]                   ExtraMember,      // warning (LCP-schema-5, -6), used by section 06
       #[error("link repeats an earlier link")]                       DuplicateLink,    // warning
       #[error("templated where the specification expects no template")] TemplatedLink, // warning, used by sections 05 and 06
   }

   pub const MAX_VIOLATIONS: usize = 100;
   #[derive(Debug, Clone, PartialEq, Eq, Default)]
   pub struct Violations { list: Vec<Violation>, omitted: usize }
   impl Violations {
       pub fn iter(&self) -> std::slice::Iter<'_, Violation>;
       pub fn len(&self) -> usize; pub fn is_empty(&self) -> bool;
       /// Violations found beyond `MAX_VIOLATIONS`, counted but not kept.
       pub fn omitted(&self) -> usize;
       pub(crate) fn push(&mut self, violation: Violation);   // keeps the first MAX_VIOLATIONS
   }
   impl std::fmt::Display for Violations   // "the document breaks {len + omitted} rule(s), first {first}"

   #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
   #[non_exhaustive]
   pub enum ProtocolError {
       #[error(transparent)] Json(#[from] JsonError),
       #[error("{0}")] Invalid(Violations),
   }
   ```
2. `text.rs` (crate-private): `pub(crate) fn is_uri(s: &str) -> bool` (`iri_string::types::UriStr::new(s).is_ok()`: an RFC 3986 URI with a scheme, as JSON Schema's `uri` format) and `pub(crate) fn is_uri_template(s: &str) -> bool` (`iri_string::template::UriTemplateStr::new(s).is_ok()`, RFC 6570).
3. `timestamp.rs` (crate-private module; section 07 makes it public): `pub(crate) fn parse_rfc3339(text: &str) -> Option<time::OffsetDateTime>`: `None` unless the byte at index 10 is `T` or `t` and the two bytes at 17..19 are not `60`, then `OffsetDateTime::parse(text, &time::format_description::well_known::Rfc3339).ok()` (record 0017, Dates; `time` alone accepts a space and turns `:60` into `:59.999999999`). Use `get(..)`, not indexing.
4. `encoding.rs` (crate-private): `pub(crate) fn decode_base64(s: &str) -> Option<Vec<u8>>` with `base64::engine::general_purpose::STANDARD` (padding required, trailing bits checked); `pub(crate) fn decode_sha256(s: &str) -> Option<[u8; 32]>`: Base64 decoding to exactly 32 bytes, else exactly 64 hex characters of either case through `hex::decode_to_slice`, else `None` (record 0011; Base64 of 32 bytes is 44 characters, so the two never overlap).
5. `extract.rs` (crate-private): the collector the document readers share.
   ```rust
   pub(crate) enum Presence { Required, Optional }
   pub(crate) struct Checker { errors: Violations, warnings: Violations }
   impl Checker {
       pub(crate) fn new() -> Self;
       pub(crate) fn error(&mut self, path: JsonPointer, kind: ViolationKind, requirement: &'static str);
       pub(crate) fn warn(&mut self, path: JsonPointer, kind: ViolationKind, requirement: &'static str);
       pub(crate) fn object<'a>(&mut self, parent: &'a Object, at: &JsonPointer, name: &str, presence: Presence, requirement: &'static str) -> Option<&'a Object>;
       pub(crate) fn array<'a>(&mut self, parent: &'a Object, at: &JsonPointer, name: &str, presence: Presence, requirement: &'static str) -> Option<&'a [Value]>;
       pub(crate) fn string<'a>(&mut self, parent: &'a Object, at: &JsonPointer, name: &str, presence: Presence, requirement: &'static str) -> Option<&'a str>;
       pub(crate) fn boolean(&mut self, parent: &Object, at: &JsonPointer, name: &str, requirement: &'static str) -> Option<bool>;
       /// A string read as RFC 3339; `NotRfc3339` errors carry `format_requirement`.
       pub(crate) fn datetime(&mut self, parent: &Object, at: &JsonPointer, name: &str, presence: Presence, requirement: &'static str, format_requirement: &'static str) -> Option<OffsetDateTime>;
       /// `Ok(warnings)` when no error was recorded, else `Err(ProtocolError::Invalid(errors))`.
       pub(crate) fn finish(self) -> Result<Violations, ProtocolError>;
   }
   ```
   A missing required member is an error `MissingMember` at `at.member(name)`; a present member of the wrong JSON type is an error `WrongType { expected }` there, whether required or optional; an absent optional member is `None` with no violation. The pointers here are of fixed member names at fixed depth, so building them per check is cheap.
6. `link.rs`: the read side of the Link Object.
   ```rust
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct Link { href: String, rel: Vec<String>, title: Option<String>, media_type: Option<String>, templated: bool, profile: Option<String>, length: Option<u64>, hash: Option<[u8; 32]> }
   impl Link {
       pub fn href(&self) -> &str;
       pub fn rel(&self) -> &[String];          // always at least one
       pub fn has_rel(&self, rel: &str) -> bool;
       pub fn title(&self) -> Option<&str>;
       pub fn media_type(&self) -> Option<&str>;  // the `type` member
       pub fn templated(&self) -> bool;          // false when absent (LCP-3.5-6, LSD-2.5-6)
       pub fn profile(&self) -> Option<&str>;
       pub fn length(&self) -> Option<u64>;      // None when absent or invalid
       pub fn hash(&self) -> Option<&[u8; 32]>;  // None when absent or invalid
   }
   /// The requirement IDs a document names for each link rule.
   pub(crate) struct LinkRules { pub(crate) element: &'static str, pub(crate) href: &'static str, pub(crate) rel: &'static str, pub(crate) title: &'static str, pub(crate) media_type: &'static str, pub(crate) templated: &'static str, pub(crate) profile: &'static str, pub(crate) duplicate: &'static str }
   pub(crate) fn read_links(checker: &mut Checker, links: &[Value], at: &JsonPointer, rules: &LinkRules) -> Vec<Link>;
   ```
   `read_links` checks each element at `at.index(i)` with the rules below. The first ID of a row is the License Document's (section 06 defines `LICENSE_LINK_RULES` in `license/parse.rs`), the second the Status Document's (section 05 defines `STATUS_LINK_RULES` in `status/parse.rs`); rows with one ID use it for both and are not in `LinkRules`. A link with an error is left out of the result. Rules about which relation must be untemplated belong to the documents (sections 05 and 06).

   | Member | Rule | Severity | Requirement |
   |---|---|---|---|
   | element | an object, else `WrongType { Object }` | error | LCP-3.5-1 / LSD-2.5-1 |
   | `href` | required string | error | LCP-3.5-2 / LSD-2.5-2 |
   | `rel` | required; a string, or a non-empty array of strings, else `RelNotStrings` | error | LCP-3.5-3 / LSD-2.5-3 (array form: LCP-schema-10) |
   | `title`, `type` | optional strings | error | LCP-3.5-4, LCP-3.5-5 / LSD-2.5-4, LSD-2.5-5 |
   | `templated` | optional boolean | error | LCP-3.5-6 / LSD-2.5-6 |
   | `profile` | optional string; not a URI: `NotUri` | error for type, warning for format | LCP-3.5-7 / LSD-2.5-7; format LCP-schema-12 |
   | `href` format | `templated` true: URI Template, else URI; `NotUriTemplate` or `NotUri` | warning | LCP-schema-11 |
   | `length` | anything but an integer `Number` with `as_u64` `Some`: `InvalidLength`, `length()` is `None` | warning | LCP-3.5-8 |
   | `hash` | anything but a string that `decode_sha256` accepts: `InvalidHash`, `hash()` is `None` | warning | LCP-3.5-9 |
   | the array | two elements with equal `canonical_bytes(_, Specification)`: `DuplicateLink` at the later index (skip an element whose canonical form fails) | warning | LCP-schema-4 / LSD-schema-3 |

   Duplicate detection keeps the canonical bytes of each element in a `HashSet<Vec<u8>>`, so it is linear in the array. Unknown members are kept only in the tree.
7. Dead code until the next section: no document calls the engine yet, so in `lib.rs` write each of `mod extract; mod text; mod timestamp; mod encoding;` with `#[cfg_attr(not(test), expect(dead_code, reason = "used by the Status Document reader of the next section"))]`, and put the same attribute on `LinkRules`, `read_links` and `Violations::push`. In test builds the unit tests use every item, so the attribute is absent there. Section 05 removes every one of these attributes. Say so in the report, for the commit message.
8. Docs: under `## Modules` add `### violation` (errors versus warnings, the warnings, pointers and requirement IDs, the cap; cite record 0017) and `### link` (the table of step 6).

## Tests

Unit tests in `#[cfg(test)] mod tests` beside the code (the items are crate-private). Inputs are JSON text parsed with `json::parse`; expected outcomes are written by hand from the specification. Compare violation lists after sorting by `(path.to_string(), requirement)`. A test `LinkRules` constant with distinct IDs lets the tests see which ID each rule names.
- `timestamp`: `2016-08-05T00:00:00Z`, `2016-08-05t00:00:00z`, `2016-08-05T00:00:00.5+01:00`, `2016-08-05T00:00:00.123456789Z` accepted; `2016-08-05`, `2016-08-05 00:00:00Z`, `2016-08-05T00:00:60Z`, `2016-08-05T24:00:00Z`, `2016-08-05T00:00:00`, `2016-08-05T00:00Z` refused.
- `encoding`: Base64 of 32 bytes and 64-hex (both cases) → the same digest; Base64 without padding, with non-zero trailing bits, of 31 bytes, and 63 hex characters → `None`.
- `text`: `https://www.example.com/file.epub`, `mailto:support@example.org`, `tel:1800836482` are URIs; `relative/path` and `https://ex.org/a b` are not; `https://example.org/l/register{?id,name}` is a template, `https://ex.org/{bad` is not.
- `extract`: each `Checker` method for present, absent-optional, absent-required and wrong-typed members; `finish` with and without errors; `Violations` keeps 100 and counts `omitted`, and its `Display` counts both.
- `link`:
  - `reads_every_member`: a link with all eight members → every accessor; unknown members ignored.
  - `reads_rel_string_or_array`: `"rel":["license","self"]` → `has_rel("license")`; `"rel":[]`, `"rel":[1]`, `"rel":1` → `RelNotStrings`.
  - `reads_hash_and_length`: Base64 and hex hash → same `hash()`; `"length":"264929"`, `-1`, `1.5`, `true` → `InvalidLength` warnings and `length()` `None`; a 43-character Base64 hash → `InvalidHash`.
  - `warns_on_formats`: non-URI `href`, a templated `href` that is not a template, a non-URI `profile`, two identical links (members in a different order) → the matching warnings with paths, and the links kept.
  - `refuses_wrong_types`: each member of the table with each other JSON type → `WrongType` with the rule's ID, and the link left out; a non-object element → `WrongType { Object }`.
  - `messages_never_echo_values`: a wrong-typed `title` whose value is `"SECRET-1234"` → the violation's `to_string()` has no `SECRET`.

Run (affected only):
- `cargo test -p lcp-protocol --lib`

## Docs

- `docs/crates/lcp-protocol.md`: `### violation`, `### link` as in step 8.

## Flags

Public crate API change (modules `violation`, `link`). New dependencies: `time`, `base64`, `hex`, `iri-string`; give the reasons of the plan's Dependencies table in the report. Temporary `expect(dead_code)` attributes (step 7).

## Manual checks

None.

## Notes

- Do not refuse unknown members, unknown `rel` values or extension URIs (LCP-7.2-1).
- Do not use `serde_json::Value`; readers work on `json::Value`.

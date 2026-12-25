# 06: License Document reading

After: 05-status-reading

## Goal

Add `parse_license`, which reads an LCP License Document into a typed view while keeping every member of its tree, and `LicenseDocument::canonical_bytes`, the LCP §5.3 form of that tree without `signature`, so that a later verifier checks exactly what the signer signed.

## Acceptance criteria

- AC2: "`lcp-protocol` parses every License Document and Status Document example of the two specifications that is valid JSON, and reports a typed error for each example that breaks a rule, naming the rule." Here: the nine LCP examples.
- AC4, for parsed documents: the canonical form of a parsed licence leaves out `signature`, keeps unknown members at every level, and matches hand-written vectors.
- AC5: "Parsing rejects, with a typed error and without panicking, oversized input, excessive nesting, duplicate member names, invalid UTF-8, lone surrogates, truncated input and wrong JSON types." Here: for `parse_license`.
- Proposal, Behaviour: "A parsed document that we did not create keeps every member, known or not, so that its canonical form covers what its signer signed."
- Record 0011 on reading: `links` as an array only; extra members in `user_key` and `signature` give a warning and are not used; `rel`, `hash` and `length` as section 04 reads them.
- A licence shaped as the observed server writes it (OBS-3 to OBS-5) reads `Ok`.

## Specification

Local copy `/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lcp/latest.md` (commit `812dd91`).
- LCP §3.2 (lines 290 to 306): JSON, UTF-8 (LCP-3.2-1, LCP-3.2-2); media type `application/vnd.readium.lcp.license.v1.0+json` (LCP-3.2-4).
- LCP §3.3 (308 to 322): `id`, `issued`, `provider` required, `updated` optional (LCP-3.3-1 to LCP-3.3-4).
- LCP §3.4 (324 to 347): `encryption` with `profile`, `content_key` (`encrypted_value` in Base64, `algorithm`), `user_key` (`text_hint`, `algorithm`, `key_check` in Base64) (LCP-3.4-1 to LCP-3.4-11).
- LCP §3.5 (376 to 412): `links`, with a `hint` and a `publication` link (LCP-3.5-1, LCP-3.5-11, LCP-3.5-12).
- LCP §3.6 (464 to 492): `rights` with integer `print`, `copy`, dates `start`, `end`; "An absent name/value pair in the `rights` object indicates an unconstrained property"; "A negative value indicates an unconstrained property" (LCP-3.6-1 to LCP-3.6-8).
- LCP §3.7 (515 to 530): `user` with `id`, `email`, `name`, `encrypted` (LCP-3.7-1 to LCP-3.7-5).
- LCP §3.8 (553 to 562): `signature` with `algorithm`, `certificate` (Base64 DER), `value` (Base64) (LCP-3.8-1 to LCP-3.8-5).
- LCP §5.3 rule 1 (line 676): "Since the `signature` object of the License Document is the product of the calculation, it must be removed." (LCP-5.3-2).
- LCP §7.2 (line 909): unknown name/value pairs are ignored (LCP-7.2-1).
- `schema/license.schema.json`: `additionalProperties: false` in `user_key` and `signature` (LCP-schema-5, LCP-schema-6); `print`, `copy` integers of at least 0 (LCP-schema-7); `date-time` formats (LCP-schema-2); `links` an array (LCP-schema-3).
- Record 0011 and record 0017 (errors and warnings, dates, limits);
- `schema/license.schema.json`, `allOf`: at least one `hint` and one `publication` link whose `href` has `uri` format (LCP-schema-8, LCP-schema-9); a templated `href` fails it.
- `docs/implementation/observed-lcp-server.md`, OBS-3 (member order, `issued` with nanoseconds), OBS-4 (hex `hash`, `title` on the publication link), OBS-5 (`"rights":{}`): shapes we must read; `docs/specifications/lcp-analysis.md`, "Examples in §3 compared with the tables and schema" and "Reading a license we did not create".

## Files

Owns:
- `crates/lcp-protocol/src/lib.rs`: modify, add `pub mod license;`
- `crates/lcp-protocol/src/license/mod.rs`: create
- `crates/lcp-protocol/src/license/parse.rs`: create
- `crates/lcp-protocol/src/extract.rs`: modify only to add helpers (no signature change)
- `crates/lcp-protocol/tests/license_parse.rs`: create
- `crates/lcp-protocol/tests/common/mod.rs`: modify only to add helpers
- `crates/lcp-protocol/tests/fixtures/readium/examples/`: create `lcp-3.4-example-2.json` (`releases/lcp/latest.md` lines 352 to 372), `lcp-3.5-example-3.json` (418 to 460), `lcp-3.6-example-4.json` (497 to 512), `lcp-3.7-example-5.json` (535 to 550), `lcp-3.8-example-6.json` (569 to 583), `lcp-5.3.1-sorted.json` (722 to 747), `lcp-5.4.1-license.json` (795 to 823); verbatim plus a final newline. `lcp-5.3.1-document.json` and `lcp-5.3.1-canonical.json` exist (section 03).
- `crates/lcp-protocol/tests/fixtures/readium/README.md`: modify, one row per file added
- `crates/lcp-protocol/tests/fixtures/hand/`: create the licence files named in Tests
- `docs/crates/lcp-protocol.md`: modify, add `### license`

Must not touch:
- `src/json/*`, `src/canonical.rs`, `src/link.rs`, `src/status/*`, `src/violation.rs`, `src/text.rs`, `src/timestamp.rs`, `src/encoding.rs`: owned by 02 to 05. If one needs a change, stop and report.

## Steps

1. `license/parse.rs` and `license/mod.rs` (public items with rustdoc):
   ```rust
   pub const LICENSE_MEDIA_TYPE: &str = "application/vnd.readium.lcp.license.v1.0+json";
   pub fn parse_license(input: &[u8], limits: Limits) -> Result<LicenseDocument, ProtocolError>;

   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct LicenseDocument { json: Object, id: String, issued: OffsetDateTime, updated: Option<OffsetDateTime>, provider: String, encryption: Encryption, links: Vec<Link>, rights: Option<Rights>, user: Option<User>, signature: Signature, warnings: Violations }
   impl LicenseDocument {
       pub fn id(&self) -> &str; pub fn issued(&self) -> OffsetDateTime; pub fn updated(&self) -> Option<OffsetDateTime>;
       pub fn provider(&self) -> &str; pub fn encryption(&self) -> &Encryption; pub fn links(&self) -> &[Link];
       pub fn rights(&self) -> Option<&Rights>; pub fn user(&self) -> Option<&User>; pub fn signature(&self) -> &Signature;
       pub fn warnings(&self) -> &Violations;
       /// The whole tree as read, unknown members and `signature` included.
       pub fn as_json(&self) -> &Object;
       /// LCP §5.3 over the tree without its top-level `signature` member (LCP-5.3-2).
       pub fn canonical_bytes(&self, form: CanonicalForm) -> Result<Vec<u8>, CanonicalError>;
       /// The tree, compact, members in their order (`Value::to_json_bytes`).
       pub fn to_json_bytes(&self) -> Vec<u8>;
   }
   pub struct Encryption { profile: String, content_key: ContentKey, user_key: UserKey }      // profile(), content_key(), user_key()
   pub struct ContentKey { encrypted_value: Vec<u8>, algorithm: String }                       // encrypted_value() -> &[u8], algorithm()
   pub struct UserKey { text_hint: String, algorithm: String, key_check: Vec<u8> }              // text_hint(), algorithm(), key_check() -> &[u8]
   pub struct Rights { print: Option<u64>, copy: Option<u64>, start: Option<OffsetDateTime>, end: Option<OffsetDateTime> }  // None: unconstrained
   pub struct User { id: Option<String>, email: Option<String>, name: Option<String>, encrypted: Vec<String> }
       // id(), email(), name(): the string as stored (ciphertext Base64 when encrypted); encrypted() -> &[String]; is_encrypted(&self, field: &str) -> bool
   pub struct Signature { algorithm: String, certificate: Vec<u8>, value: Vec<u8> }            // algorithm(), certificate() -> &[u8] (DER), value() -> &[u8]
   pub(crate) fn read_license(json: Object) -> Result<LicenseDocument, ProtocolError>;
   ```
   All derive `Debug, Clone, PartialEq, Eq`. `canonical_bytes` clones `json`, drops the top-level member named `signature` from `members`, and calls `canonical::canonical_bytes` on it; `signature` members at deeper levels stay. `read_license` is separate so the builder of section 07 reads back what it built. A non-object root is `Invalid` with `WrongType { Object }` at the root, requirement LCP-schema-1.
2. Checks of `read_license`, in this order; all are errors unless marked:

   | Member | Rule | Requirement |
   |---|---|---|
   | `id` | required string | LCP-3.3-1 |
   | `issued` | required RFC 3339 date | LCP-3.3-2; format LCP-schema-2 |
   | `provider` | required string; not a URI: `NotUri` warning | LCP-3.3-3 |
   | `updated` | optional date | LCP-3.3-4; format LCP-schema-2 |
   | `encryption` | required object | LCP-3.4-1 |
   | `encryption.profile` | required string; `NotUri` warning | LCP-3.4-2 |
   | `encryption.content_key` | required object | LCP-3.4-3 |
   | `content_key.encrypted_value` | required string; not standard padded Base64: `NotBase64` | LCP-3.4-5 |
   | `content_key.algorithm` | required string; `NotUri` warning | LCP-3.4-6 |
   | `encryption.user_key` | required object | LCP-3.4-4 |
   | `user_key.text_hint` | required string | LCP-3.4-8 |
   | `user_key.algorithm` | required string; `NotUri` warning | LCP-3.4-9 |
   | `user_key.key_check` | required string; `NotBase64` | LCP-3.4-11 |
   | `user_key.*` other | `ExtraMember` warning at its path | LCP-schema-5 |
   | `links` | required (missing: LCP-3.5-1); not an array: `WrongType { Array }` | LCP-schema-3 |
   | `links[i]` | `read_links` with `LICENSE_LINK_RULES` (element LCP-3.5-1, href LCP-3.5-2, rel LCP-3.5-3, title LCP-3.5-4, media_type LCP-3.5-5, templated LCP-3.5-6, profile LCP-3.5-7, duplicate LCP-schema-4) | as section 04 |
   | `links` | no link with `rel` `hint`: `MissingLink { rel: "hint" }` at `/links`; likewise `publication` (only when `links` is an array) | LCP-3.5-11; LCP-3.5-12 |
   | `links` | `hint` links exist but every one has `templated` true: `TemplatedLink` **warning** at `/links`; likewise `publication` | LCP-schema-8; LCP-schema-9 |
   | `rights` | optional object | LCP-3.6-1 |
   | `rights.print`, `rights.copy` | optional; not a number: `WrongType { Number }`; a number that is not an integer (`Number::is_integer` false: a fraction, an exponent, `-0`, or beyond the `u64` and `i64` ranges): `NotInteger` (LCP-schema-7); negative: `NegativeRight` warning and `None` (LCP-3.6-8) | LCP-3.6-2; LCP-3.6-3 |
   | `rights.start`, `rights.end` | optional dates | LCP-3.6-4, LCP-3.6-5; format LCP-schema-2 |
   | `user` | optional object | LCP-3.7-1 |
   | `user.id`, `user.email`, `user.name` | optional strings (an encrypted value is a string too) | LCP-3.7-2, LCP-3.7-3, LCP-3.7-4 |
   | `user.encrypted` | optional array of strings | LCP-3.7-5 |
   | `signature` | required object | LCP-3.8-1 |
   | `signature.algorithm` | required string; `NotUri` warning | LCP-3.8-2 |
   | `signature.certificate` | required string; `NotBase64` | LCP-3.8-4 |
   | `signature.value` | required string; `NotBase64` | LCP-3.8-5 |
   | `signature.*` other | `ExtraMember` warning | LCP-schema-6 |

   Unknown members anywhere else (top level, `encryption`, `content_key`, `rights`, `user`, links) produce no violation and stay in the tree (LCP-7.2-1). The algorithm URIs are not compared with the profile (LCP-3.4-7, LCP-3.4-10, LCP-3.8-3): that needs the profile registry of `lcp-crypto`, a later phase. Add any helper this needs (an integer reader for `print` and `copy`, a Base64 string reader) to `extract.rs`, used here.
3. `lib.rs`: `pub mod license;`.
4. Docs: `### license`: the check table, what is kept, `canonical_bytes` and what it removes, and that the profile is not checked here.

## Tests

New, in `crates/lcp-protocol/tests/license_parse.rs`. Expected outcomes are written by hand from the specification; compare violation lists after sorting by `(path.to_string(), requirement)`. The examples are fragments where a whole member is `"..."` (LCP §1.4: examples are informative), which is a wrong type:
- `example_2_names_its_rules`: `lcp-3.4-example-2.json` → `Invalid` with exactly `WrongType { Array }` at `/links` (LCP-schema-3), `WrongType { Object }` at `/rights` (LCP-3.6-1) and at `/signature` (LCP-3.8-1).
- `example_3_names_its_rules`: `lcp-3.5-example-3.json` → `WrongType { Object }` at `/encryption` (LCP-3.4-1), `/rights` (LCP-3.6-1), `/signature` (LCP-3.8-1). Its links are read without error (string `length` and hex `hash` are not errors).
- `example_4_names_its_rules`: `lcp-3.6-example-4.json` → `/encryption` (LCP-3.4-1), `/links` (`WrongType { Array }`, LCP-schema-3), `/signature` (LCP-3.8-1).
- `example_5_names_its_rules`: `lcp-3.7-example-5.json` → `/encryption`, `/links`, `/rights`, `/signature`.
- `example_6_names_its_rules`: `lcp-3.8-example-6.json` → `/encryption`, `/links`, `/rights`, `/user` (`WrongType { Object }`, LCP-3.7-1).
- `example_5_3_1_names_its_rules`: `lcp-5.3.1-document.json`, `lcp-5.3.1-sorted.json` and `lcp-5.3.1-canonical.json` → `MissingLink { rel: "publication" }` at `/links` (LCP-3.5-12) and `MissingMember` at `/signature` (LCP-3.8-1).
- `example_5_4_1_names_its_rules`: `lcp-5.4.1-license.json` → `MissingMember` at `/provider` (LCP-3.3-3) and `MissingLink { rel: "publication" }` at `/links` (LCP-3.5-12).
- `reads_a_complete_license`: `hand/license-full.json`, written by hand from the §5.4.1 licence with a `provider`, a `publication` link (`length` integer, Base64 `hash`), a `status` link, `rights` with all four members and the `tweet` extension of Example 4, `user` with `id`, an encrypted `email` (valid Base64) and `encrypted: ["email"]` → `Ok`, no warnings, every accessor equal to the value written in the test; `encrypted_value()` and `key_check()` equal the Base64 decoding of the example strings (64 and 48 bytes).
- `reads_the_observed_server_shape`: `hand/license-observed-shape.json`, written by hand after OBS-3 to OBS-5 (no Go output, record 0016): members in the observed order (`provider` first), `issued` with a nanosecond fraction, `updated` to the second, a `publication` link with `type`, `title`, integer `length` and lower-case hex `hash`, `status` and `hint` links, `"rights":{}`, `user` with Base64 encrypted `name` and `email` listed in `encrypted` → `Ok`, no warnings; `rights()` has every right `None`; `hash()` the hex digest.
- `reads_record_0011_leniencies`: variants of `license-full.json` built in the test by replacing one member: `"length":"264929"` → `Ok`, `InvalidLength` warning at `/links/1/length`; hex `hash` → `Ok`, same `hash()`; `"rel":["publication"]` → `Ok`; `"print":-1` → `Ok`, `NegativeRight` warning, `print()` `None`; an extra member in `user_key` and in `signature` → `Ok`, `ExtraMember` warnings at their paths; `links` as an object → `Err`, `WrongType { Array }` (LCP-schema-3).
- `refuses_wrong_types`: table-driven over `license-full.json`: every member of the step 2 table replaced in turn by a value of each other JSON type → an error at that path; `print: 1.5`, `print: 1E2`, `print: -0` and `print: 18446744073709551616` → `NotInteger`; non-Base64 `key_check`, `encrypted_value`, `certificate`, `value` → `NotBase64`; the refused dates of section 04's `timestamp` unit tests, in `issued`; root `[]` → `WrongType { Object }` (LCP-schema-1).
- `refuses_hostile_input`: through `parse_license`: over 1 MiB → `Json(TooLarge)`; nesting 33 inside the `tweet` extension → `Json(TooDeep)`; a duplicate `key_check` → `Json(DuplicateMember)` at `/encryption/user_key/key_check`; invalid UTF-8 in `text_hint`; a lone surrogate in `user.name`; every `common::proper_prefixes` of `license-full.json` → `Err` without panic.
- `canonical_form_keeps_unknown_members_and_drops_signature`: `hand/license-extensions.json` (a short licence written by hand with an unknown top-level member, unknown members inside `encryption`, a link, `rights` and `user`, a nested object named `signature` inside an extension, and members in unsorted order) → `canonical_bytes` in both forms equals the byte string written out in the test: sorted at every level, top-level `signature` absent, the nested `signature` kept.
- `canonical_forms_differ_only_where_record_0010_says`: a licence whose `text_hint` holds U+000A, U+001F and U+2028 → `Specification` writes `\u000A`, `\u001F` and the raw U+2028; `ObservedServer` writes `\n`, `\u001f`, `\u2028` (both expected strings written in the test).
- `canonical_form_refuses_non_integers`: a licence whose `tweet` extension is `1.5` parses `Ok` and `canonical_bytes` gives `UnsupportedNumber` at `/rights/https:~1~1www.imaginaryebookretailer.com~1lcp~1rights~1tweet` (record 0010: unverifiable).
- `to_json_bytes_round_trips`: `parse_license(doc.to_json_bytes())` equals `doc`.
- `messages_never_echo_values`: an error about a member whose value is `"SECRET-1234"` has no `SECRET` in `to_string()`.
- `agrees_with_license_schema`: as in section 05's `agrees_with_status_schema`, with `common::license_schema()`. Rows: `license-full.json` (Ok; valid); each example of the list above (Err; invalid); missing `id` (Err; invalid); no `hint` link (Err; invalid); `links` object (Err; invalid); `print: -1` (Ok with warning; invalid: divergence, record 0017); string `length` (Ok with warning; invalid: divergence); extra member in `user_key` (Ok with warning; invalid: divergence); non-Base64 `key_check` (Err; invalid: `jsonschema` 0.67.0 asserts `contentEncoding` in draft-07); the only `hint` link templated with a template `href` (Ok with warning; invalid); the observed-shape licence (Ok; valid); hex `hash` (Ok; valid).

Run (affected only):
- `cargo test -p lcp-protocol --test license_parse --test status_parse --test canonical`

## Docs

- `docs/crates/lcp-protocol.md`: `### license` as in step 4.

## Flags

Public crate API change (module `license`).

## Manual checks

None.

## Notes

- Example 5's encrypted `email` is not valid Base64 (AMB-LCP-9); the reader does not check user fields for Base64, so that is not a violation.
- Do not use the examples' `key_check`, certificate or signature as cryptographic vectors (cryptography analysis, The §5.4.1 signature and certificate as a test vector). Here they are only strings to decode.
- The nested-depth test must stay under 1 MiB so that `TooDeep`, not `TooLarge`, is what fires.

# 07: License Document building

After: 06-license-reading

## Goal

Add the builders' common rules (`Timestamp`, the string rule, `BuildError`, `NewLink`) and the License Document builder, which can only produce what records 0010 and 0011 allow: it yields an unsigned licence whose canonical form a later signer signs, and then the signed `LicenseDocument`.

## Acceptance criteria

- AC3: "Every License Document and Status Document the crate serialises validates against the Readium JSON schema." Here: every License Document built (record 0017: AC3 covers the documents our builders produce).
- AC4, refusals at input: "the refusals of record 0010": a built string holding U+0000 to U+001F, U+2028 or U+2029 is refused with a typed error naming the field.
- Proposal, Behaviour: "A document we build can only hold what the decision records allow: no control characters, U+2028 or U+2029 in any string, integers only, RFC 3339 UTC dates to the second."
- A built licence reads back through `read_license` with no warning, and its two canonical forms are byte-equal.

## Specification

- LCP §3.3 to §3.8 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lcp/latest.md` lines 308 to 562): the members, as in section 06.
- Record 0010, Canonical form: "Every string we sign is refused at the input if it holds U+0000 to U+001F, U+2028 or U+2029"; "No signed document of ours holds a non-integer number"; "Member names we emit are ASCII".
- Record 0011: `length` an integer (LCP-3.5-8); `links` an array; no member in `user_key` or `signature` beyond those of LCP §3.4 and §3.8; every date `YYYY-MM-DDTHH:MM:SSZ`, UTC, no fraction, "whatever offset or fraction the request used" (AMB-LCP-6); one `rel` string per link (AMB-LCP-8); `hash` as standard padded Base64 of 32 bytes (LCP-3.5-9); `print` and `copy` never negative, an unlimited right omitted (LCP-3.6-6); "no link we write carries `templated`" (AMB-LCP-7); an encrypted user field is standard padded Base64 of IV and ciphertext (OD-34), listed in `encrypted` (LCP-3.7-5); no provider extension (OD-38).
- `schema/license.schema.json` and `schema/link.schema.json`: `uri` format for `provider`, `profile`, algorithms and `href`; `date-time` formats; at least one `hint` and one `publication` link with a `uri` `href`; `uniqueItems` links; `print`, `copy` at least 0.
- Record 0017 and the plan's E9: an empty `id`, and empty key, check, certificate or signature bytes, refused (LCP-3.4-5, LCP-3.4-11, LCP-3.8-4, LCP-3.8-5 each require a value); `rights` and `user` omitted when empty; LSD relations allowed in a licence (LSD §4.1).

## Files

Owns:
- `crates/lcp-protocol/src/lib.rs`: modify, `mod timestamp;` becomes `pub mod timestamp;`; add `pub mod build_error;`
- `crates/lcp-protocol/src/build_error.rs`: create
- `crates/lcp-protocol/src/timestamp.rs`: modify, add `Timestamp`; module rustdoc
- `crates/lcp-protocol/src/text.rs`: modify, add `check_text`
- `crates/lcp-protocol/src/encoding.rs`: modify, add `encode_base64`
- `crates/lcp-protocol/src/link.rs`: modify, add `NewLink`, `LinkRelation`, `write_link`
- `crates/lcp-protocol/src/license/mod.rs`: modify, add `mod build;` and its `pub use`
- `crates/lcp-protocol/src/license/build.rs`: create
- `crates/lcp-protocol/tests/license_build.rs`: create
- `crates/lcp-protocol/tests/common/mod.rs`: modify only to add helpers
- `docs/crates/lcp-protocol.md`: modify, add `### Building documents` and `### license` builder text

Must not touch:
- `src/json/*`, `src/canonical.rs`, `src/violation.rs`, `src/extract.rs`, `src/status/*`, `src/license/parse.rs`: owned by 02 to 06. Reuse `read_license` as it is; if it rejects or warns on what the builder writes, fix the builder.

## Steps

1. `build_error.rs` (public, rustdoc):
   ```rust
   /// A field of a document being built: `name` is a dotted path with `[]` for an array
   /// ("links[].href"), `index` the array position. Display: "links[2].href".
   #[derive(Debug, Clone, Copy, PartialEq, Eq)]
   pub struct Field { pub name: &'static str, pub index: Option<usize> }

   #[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
   #[non_exhaustive]
   pub enum BuildError {
       #[error("{field} holds a control character, U+2028 or U+2029")] ForbiddenCharacter { field: Field },
       #[error("{field} is empty")]                                    Empty { field: Field },
       #[error("{field} is not a URI")]                                 NotUri { field: Field },
       #[error("{field} is not a URI Template")]                        NotUriTemplate { field: Field },
       #[error("{field} is templated where no template is allowed")]   Templated { field: Field },
       #[error("no link with the relation {rel}")]                     MissingLink { rel: LinkRelation },
       #[error("link {index} repeats an earlier link")]                DuplicateLink { index: usize },
       #[error("the date is outside the years 0000 to 9999")]          DateOutOfRange,
       /// What the builder wrote was refused by the crate's own reader: a defect of the builder.
       #[error("the built document does not read back: {0}")]          NotReadable(ProtocolError),
   }
   ```
2. `timestamp.rs`: add, public with rustdoc:
   ```rust
   /// A date and time in UTC, whole seconds, years 0000 to 9999: what record 0011 lets us write.
   #[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
   pub struct Timestamp(OffsetDateTime);
   impl Timestamp {
       /// Converts to UTC (`checked_to_offset(UtcOffset::UTC)`) and drops any fraction
       /// (`truncate_to_second`); `DateOutOfRange` when the UTC year is outside 0..=9999.
       pub fn from_datetime(value: OffsetDateTime) -> Result<Self, BuildError>;
       pub fn as_datetime(self) -> OffsetDateTime;
   }
   impl std::fmt::Display for Timestamp   // "YYYY-MM-DDTHH:MM:SSZ", written with write!, zero-padded
   ```
   Keep `parse_rfc3339` of section 04 unchanged.
3. `text.rs`: `pub(crate) fn check_text(value: &str, field: Field) -> Result<(), BuildError>`: `ForbiddenCharacter` when any `char` is in U+0000..=U+001F, or is U+2028 or U+2029. U+007F and every other character are allowed (record 0010 names exactly those).
4. `encoding.rs`: `pub(crate) fn encode_base64(bytes: &[u8]) -> String` with `STANDARD` (padded).
5. `link.rs`: add, public with rustdoc:
   ```rust
   #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
   #[non_exhaustive]
   pub enum LinkRelation { Hint, Publication, SelfLink, Support, Status, License, Register, Return, Renew }
   impl LinkRelation { pub fn as_str(self) -> &'static str }   // "hint", "publication", "self", "support", "status", "license", "register", "return", "renew"
   impl std::fmt::Display for LinkRelation

   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct NewLink {
       pub rel: LinkRelation, pub href: String, pub media_type: Option<String>, pub title: Option<String>,
       pub profile: Option<String>, pub templated: bool, pub length: Option<u64>, pub hash: Option<[u8; 32]>,
   }
   impl NewLink { pub fn new(rel: LinkRelation, href: impl Into<String>) -> Self }   // every other field empty, templated false
   pub(crate) fn write_link(link: &NewLink, index: usize, allow_templated: bool) -> Result<Value, BuildError>;
   ```
   `write_link` checks, with `Field { name: "links[].<member>", index: Some(index) }`: `check_text` on `href`, `type`, `title`, `profile`; `templated` true and `allow_templated` false → `Templated` on `links[].href`; `templated` true → `href` must pass `is_uri_template`, else `is_uri` → `NotUriTemplate` / `NotUri`; `profile` must pass `is_uri`. It writes an object with members in the order `rel` (one string), `href`, `type`, `title`, `profile`, `templated` (only when true), `length` (an integer `Number` holding the `u64`), `hash` (`encode_base64` of the 32 bytes), each only when present. Build `Value`s through the `pub(crate)` fields of `Object` and `Array` and `Number(NumberKind::Unsigned(n))` (section 02).
6. `license/build.rs`, public with rustdoc, re-exported from `license/mod.rs`:
   ```rust
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct NewLicense {
       pub id: String, pub issued: Timestamp, pub updated: Option<Timestamp>, pub provider: String,
       pub encryption: NewEncryption, pub links: Vec<NewLink>, pub rights: NewRights, pub user: NewUser,
   }
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct NewEncryption {
       pub profile: String,
       pub content_key: Vec<u8>, pub content_key_algorithm: String,      // the encrypted Content Key
       pub text_hint: String, pub user_key_algorithm: String,
       pub key_check: Vec<u8>,                                          // the encrypted licence id
   }
   #[derive(Debug, Clone, PartialEq, Eq, Default)]
   pub struct NewRights { pub print: Option<u64>, pub copy: Option<u64>, pub start: Option<Timestamp>, pub end: Option<Timestamp> }
   #[derive(Debug, Clone, PartialEq, Eq, Default)]
   pub struct NewUser { pub id: Option<String>, pub email: Option<UserValue>, pub name: Option<UserValue> }
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub enum UserValue { Clear(String), Encrypted(Vec<u8>) }   // Encrypted: IV followed by ciphertext (record 0011, OD-34)
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct NewSignature { pub algorithm: String, pub certificate: Vec<u8>, pub value: Vec<u8> }   // certificate in DER

   impl NewLicense { pub fn build(self) -> Result<UnsignedLicense, BuildError> }

   /// A licence with every member but `signature`.
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct UnsignedLicense { json: Object }
   impl UnsignedLicense {
       /// The bytes to sign (LCP §5.4 step 1). Equal in both forms for a built licence.
       pub fn canonical_bytes(&self, form: CanonicalForm) -> Result<Vec<u8>, CanonicalError>;
       pub fn as_json(&self) -> &Object;
       pub fn with_signature(self, signature: NewSignature) -> Result<LicenseDocument, BuildError>;
   }
   ```
   `build` checks, then writes:
   - `id`: `check_text`, `Empty` if `""`. `Empty` also for an empty `encryption.content_key` (field `encryption.content_key.encrypted_value`), `encryption.key_check` (`encryption.user_key.key_check`) and `UserValue::Encrypted` bytes (`user.email`, `user.name`). `provider`, `encryption.profile`, `encryption.content_key.algorithm`, `encryption.user_key.algorithm`: `check_text` and `is_uri`. `encryption.user_key.text_hint`: `check_text`. `user.id` and every `UserValue::Clear`: `check_text`.
   - `links`: `write_link(link, i, false)` for each; then `MissingLink { rel: Hint }` and `MissingLink { rel: Publication }` when absent; then `DuplicateLink { index }` for the first link whose `canonical_bytes(_, Specification)` equals an earlier one's.
   - Writes `id`, `issued` (`Timestamp` `Display`), `updated` when set, `provider`, `encryption` { `profile`, `content_key` { `encrypted_value` (`encode_base64`), `algorithm` }, `user_key` { `text_hint`, `algorithm`, `key_check` (`encode_base64`) } }, `links`, `rights` { `print`, `copy`, `start`, `end`, each when set } only when at least one is set, `user` { `id`, `email`, `name`, `encrypted` } only when at least one of `id`, `email`, `name` is set. `encrypted` lists `"email"` then `"name"`, each when that field is `UserValue::Encrypted` (written with `encode_base64`), and is omitted when empty.
   - A built tree holds only integer numbers, so `canonical_bytes` cannot fail on it; the test `canonical_bytes_match_hand_written_vector` pins that, and `build` does not call it.
   `with_signature`: `check_text` and `is_uri` on `signature.algorithm`; `Empty` for an empty `certificate` (`signature.certificate`) or `value` (`signature.value`); appends `signature` { `algorithm`, `certificate` (`encode_base64`), `value` (`encode_base64`) }; returns `read_license(json)` with an error mapped to `NotReadable`.
7. Docs: `### Building documents`: the rules every builder enforces (strings, dates, integers, URIs, ASCII member names, no extensions), `Timestamp`, `BuildError` and `Field`; and under `### license`, the builder, `UnsignedLicense` and the signing flow (`build` → `canonical_bytes` → sign elsewhere → `with_signature`).

## Tests

New, in `crates/lcp-protocol/tests/license_build.rs`. A helper `sample()` returns a `NewLicense` with fixed values written in the test (throwaway byte strings, no real key material): `issued` 2026-01-02T03:04:05Z, `updated` set, a `hint` and a `publication` link (`type`, `length`, `hash`), a `status` link, `rights` with all four members, `user` with `id`, encrypted `email` and clear `name`:
- `built_license_validates_against_schema`: `sample().build()?.with_signature(..)?.to_json_bytes()` is valid under `common::license_schema()` (formats asserted); also with `rights` and `user` empty, and with no `updated` (AC3).
- `built_license_reads_back_without_warnings`: the `LicenseDocument` from `with_signature` has no warnings, and `parse_license(doc.to_json_bytes())` equals it; every accessor equals the input (`issued()` equals `Timestamp::as_datetime`, `hash()` the bytes, `user().email()` the Base64 of the bytes, `is_encrypted("email")` true, `is_encrypted("name")` false).
- `canonical_bytes_match_hand_written_vector`: `sample().build()?.canonical_bytes(Specification)` equals the full canonical string written out by hand in the test from the rules of LCP §5.3 (sorted at every level, no whitespace); `ObservedServer` gives the same bytes.
- `signed_canonical_form_equals_unsigned`: `doc.canonical_bytes(form)` equals `unsigned.canonical_bytes(form)` (the signature is left out, LCP-5.3-2).
- `refuses_forbidden_characters`: for each string field (`id`, `provider`, `encryption.profile`, the two algorithms, `text_hint`, each link member, `user.id`, clear `user.name`, `signature.algorithm`) and each of U+0000, U+000A, U+001F, U+2028, U+2029 → `ForbiddenCharacter` with that `Field` (index for links); U+007F, `é`, U+1F600 and `<>&` accepted.
- `refuses_non_uris`: relative `provider`, `href` with a space, non-URI `profile` → `NotUri` with the field.
- `refuses_templated_links`: a link with `templated: true` → `Templated` (AMB-LCP-7).
- `requires_hint_and_publication`: without either → `MissingLink`; a duplicate of the hint link → `DuplicateLink { index }`.
- `refuses_empty_values`: `id` `""`, empty `content_key`, `key_check`, encrypted `email`, and in `with_signature` empty `certificate` and `value` → `Empty` naming the field.
- `timestamps_are_utc_seconds`: `2013-11-04T01:08:15.9+01:00` → `Display` `2013-11-04T00:08:15Z`; `0000-01-01T00:00:00Z` accepted; a date in year `-1` → `DateOutOfRange`.
- `writes_hash_as_base64_and_length_as_integer`: the link object in `as_json()` holds `hash` as a 44-character padded Base64 string and `length` as a number (record 0011).
- `writes_no_unlimited_rights_and_no_empty_objects`: `print: None` leaves no `print`; empty `NewRights` and `NewUser` leave no `rights` and no `user`.
- `member_names_are_ascii`: every name in `as_json()`, recursively, is ASCII (record 0010).

Run (affected only):
- `cargo test -p lcp-protocol --test license_build --test license_parse`

## Docs

- `docs/crates/lcp-protocol.md`: as in step 7.

## Flags

Public crate API change (modules `timestamp`, `build_error`; `NewLink`, `LinkRelation`; the licence builder).

## Manual checks

None.

## Notes

- No cryptography here: `content_key`, `key_check`, encrypted user values, the certificate and the signature value arrive as bytes made elsewhere (proposal, Scope: Out).
- Test byte strings are arbitrary fixed bytes, never real keys (`AGENTS.md`, Secrets).
- `check_text` and `NewLink` are reused by section 08; keep their signatures as above.

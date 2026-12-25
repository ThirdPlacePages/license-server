# 05: Status Document reading

After: 04-reading-engine-links

## Goal

Add `parse_status`, which reads an LSD Status Document into a typed view while keeping its whole tree, the Readium schema fixtures and test helpers, and the schema-agreement check.

## Acceptance criteria

- AC2: "`lcp-protocol` parses every License Document and Status Document example of the two specifications that is valid JSON, and reports a typed error for each example that breaks a rule, naming the rule." Here: the five LSD examples.
- AC5: "Parsing rejects, with a typed error and without panicking, oversized input, excessive nesting, duplicate member names, invalid UTF-8, lone surrogates, truncated input and wrong JSON types." Here: for `parse_status`.
- A Status Document shaped as the observed server writes it (OBS-19, OBS-20) reads `Ok`.
- Our verdict agrees with the Readium status schema on every hand-written document of the schema-agreement table, except the divergences listed there.
- The temporary `expect(dead_code)` attributes of section 04 are gone.

## Specification

Local copy at `/Users/db/dev/tpp_drm_refs/lcp-specs` (commit `812dd91`).
- LSD §2.1 (`releases/lsd/latest.md` lines 123 to 135): a single JSON object in UTF-8 (LSD-2.1-1 to LSD-2.1-3); media type `application/vnd.readium.license.status.v1.0+json` (LSD-2.1-6).
- LSD §2.2: `id`, `status`, `message` must be present (LSD-2.2-1 to LSD-2.2-3). §2.3: the six values of `status` (LSD-2.3-1).
- LSD §2.4: `updated` with `license` and `status` (LSD-2.4-1, LSD-2.4-2).
- LSD §2.5: `links`, an array of Link Objects (LSD-2.5-1); at least one `license` link (LSD-2.5-8), "Templated? No" (LSD-2.5-9).
- LSD §2.6: `potential_rights.end` (LSD-2.6-1, LSD-2.6-2). §2.7: `events` with `type`, `name`, `id`, `timestamp`; `type` one of five (LSD-2.7-1 to LSD-2.7-7).
- `schema/status.schema.json`: required members, `date-time` formats (LSD-schema-2), `uniqueItems` links (LSD-schema-3); no event member required.
- `docs/implementation/observed-lcp-server.md`, OBS-19 (the `license` link marked `templated: true` without a template) and OBS-20 (events with `device_name`, `device_id`): shapes we must read.
- Record 0017: errors and warnings, dates, limits.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `jsonschema = { version = "0.67.0", default-features = false }`
- `Cargo.lock`: modify
- `crates/lcp-protocol/Cargo.toml`: modify, `jsonschema.workspace = true` under `[dev-dependencies]` (the tests use `serde_json` from `[dependencies]`)
- `crates/lcp-protocol/src/lib.rs`: modify, add `pub mod status;`; remove the `cfg_attr(.., expect(dead_code))` attributes of section 04
- `crates/lcp-protocol/src/link.rs`, `src/violation.rs`: modify, only to remove those attributes
- `crates/lcp-protocol/src/status/mod.rs`, `status/parse.rs`: create
- `crates/lcp-protocol/tests/common/mod.rs`, `tests/status_parse.rs`: create
- `crates/lcp-protocol/tests/fixtures/readium/schema/license.schema.json`, `link.schema.json`, `status.schema.json`: create (verbatim copies of `/Users/db/dev/tpp_drm_refs/lcp-specs/schema/`)
- `crates/lcp-protocol/tests/fixtures/readium/examples/lsd-1.3-status.json` (`releases/lsd/latest.md` lines 61 to 110), `lsd-3.3-register.json` (294 to 303), `lsd-3.4-return.json` (341 to 350), `lsd-3.5-renew.json` (396 to 405), `lsd-3.5-renew-interactive.json` (411 to 419): create, verbatim plus a final newline
- `crates/lcp-protocol/tests/fixtures/readium/README.md`: modify, one row per file added
- `crates/lcp-protocol/tests/fixtures/hand/`: create the documents named in Tests
- `docs/crates/lcp-protocol.md`: modify, add `### status`

Must not touch:
- `src/json/*`, `src/canonical.rs`, `src/extract.rs`, `src/text.rs`, `src/timestamp.rs`, `src/encoding.rs`: owned by 02 to 04 (only the `lib.rs` attributes change). If a helper is missing, stop and report.

## Steps

1. `status/parse.rs` and `status/mod.rs`:
   ```rust
   pub const STATUS_MEDIA_TYPE: &str = "application/vnd.readium.license.status.v1.0+json";
   pub fn parse_status(input: &[u8], limits: Limits) -> Result<StatusDocument, ProtocolError>;

   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct StatusDocument { json: Object, id: String, status: Status, message: String, updated: Updated, links: Vec<Link>, potential_rights_end: Option<OffsetDateTime>, events: Vec<Event>, warnings: Violations }
   impl StatusDocument {
       pub fn id(&self) -> &str; pub fn status(&self) -> Status; pub fn message(&self) -> &str;
       pub fn updated(&self) -> &Updated; pub fn links(&self) -> &[Link];
       pub fn potential_rights_end(&self) -> Option<OffsetDateTime>;
       pub fn events(&self) -> &[Event];
       pub fn warnings(&self) -> &Violations;
       /// The whole tree as read, unknown members included.
       pub fn as_json(&self) -> &Object;
   }
   #[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Updated { license: OffsetDateTime, status: OffsetDateTime }   // accessors license(), status()
   #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
   pub enum Status { Ready, Active, Revoked, Returned, Cancelled, Expired }   // as_str(): the LSD §2.3 value
   #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
   pub enum EventType { Register, Renew, Return, Revoke, Cancel }               // as_str(): the LSD §2.7 value
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct Event { event_type: Option<EventType>, name: Option<String>, id: Option<String>, timestamp: Option<OffsetDateTime> }   // accessors
   pub(crate) fn read_status(json: Object) -> Result<StatusDocument, ProtocolError>;
   const STATUS_LINK_RULES: LinkRules = /* element LSD-2.5-1, href LSD-2.5-2, rel LSD-2.5-3, title LSD-2.5-4, media_type LSD-2.5-5, templated LSD-2.5-6, profile LSD-2.5-7, duplicate LSD-schema-3 */;
   ```
   `Status` and `EventType` are closed lists fixed by LSD §2.3 and §2.7, so they are not `#[non_exhaustive]`. `parse_status` is `json::parse` then, for a non-object root, `Invalid` with `WrongType { Object }` at the root (LSD-2.1-2); otherwise `read_status`, which is separate so section 08's builder can read back what it built. Checks, in this order; all are errors unless marked:

   | Member | Rule | Requirement |
   |---|---|---|
   | `id`, `message` | required strings | LSD-2.2-1, LSD-2.2-3 |
   | `status` | required string; not one of the six values: `UnknownValue` | LSD-2.2-2; value LSD-2.3-1 |
   | `updated` | required object | LSD-2.4-1 |
   | `updated.license`, `updated.status` | required RFC 3339 dates | LSD-2.4-1, LSD-2.4-2; format LSD-schema-2 |
   | `links` | required array, read with `read_links(.., &STATUS_LINK_RULES)` | LSD-2.5-1 |
   | `links` | no link whose `rel` holds `license`: `MissingLink { rel: "license" }` at `/links` (only when `links` is an array) | LSD-2.5-8 |
   | `links[i]` | a `license` link with `templated` true: `TemplatedLink` **warning** at `/links/i/templated` (OBS-19 shows the observed server does this) | LSD-2.5-9 |
   | `potential_rights` | optional object; `end` optional date | LSD-2.6-1, LSD-2.6-2; format LSD-schema-2 |
   | `events` | optional array of objects | LSD-2.7-1 |
   | event `type` | optional string; not one of the five: `UnknownValue` | LSD-2.7-3; value LSD-2.7-7 |
   | event `name`, `id` | optional strings | LSD-2.7-4, LSD-2.7-5 |
   | event `timestamp` | optional date | LSD-2.7-6; format LSD-schema-2 |

   Event members are optional because the schema requires none; unknown ones (`device_name`, OBS-20) stay in the tree.
2. Remove the `#[cfg_attr(not(test), expect(dead_code, ..))]` attributes section 04 put in `lib.rs`, `link.rs` and `violation.rs`. If an item of the engine is still unused, report it rather than keep an attribute.
3. `tests/common/mod.rs`, with a `//!` line and `#![allow(dead_code)]` (each test crate uses a subset; say so in the report, for the commit message), plus the allow list of `docs/testing.md`: `pub fn fixture(path: &str) -> Vec<u8>` reading under `concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/")`; `pub fn status_schema() -> jsonschema::Validator` and `pub fn license_schema() -> jsonschema::Validator`, each built as
   ```rust
   let registry = jsonschema::Registry::new()
       .add("https://readium.org/lcp-specs/schema/link.schema.json", link_schema_json)?
       .prepare()?;
   jsonschema::draft7::options().offline().should_validate_formats(true).with_registry(&registry).build(&schema_json)
   ```
   (checked against `jsonschema` 0.67.0: the validator does not borrow the registry; this draft-07 validator also asserts `contentEncoding`); `pub fn schema_valid(validator: &jsonschema::Validator, bytes: &[u8]) -> bool` through `serde_json::from_slice`; `pub fn proper_prefixes(bytes: &[u8]) -> impl Iterator<Item = &[u8]>`: every prefix of `bytes` with trailing ASCII whitespace trimmed first, shorter than the trimmed input.
4. Docs: `### status`: the check table, the warnings, and that the tree is kept. Cite record 0017.

## Tests

New, `crates/lcp-protocol/tests/status_parse.rs`. Expected outcomes are written by hand from the specification; compare violation lists after sorting by `(path.to_string(), requirement)`:
- `parses_lsd_1_3_example`: `lsd-1.3-status.json` → `Ok`, no warnings; `id` `234-5435-3453-345354`, `Status::Active`, four links, the `license` one first, `templated()` true on the other three, `potential_rights_end` 2014-09-13T00:00:00Z, one `Register` event with its `name`, `id` and timestamp.
- `lsd_fragments_name_their_rules`: each of `lsd-3.3-register.json`, `lsd-3.4-return.json`, `lsd-3.5-renew.json`, `lsd-3.5-renew-interactive.json` → `Invalid` with exactly `MissingMember` at `/id` (LSD-2.2-1), `/message` (LSD-2.2-3), `/status` (LSD-2.2-2), `/updated` (LSD-2.4-1), and `MissingLink { rel: "license" }` at `/links` (LSD-2.5-8).
- `reads_the_observed_server_shape`: `hand/status-observed-shape.json`, written by hand after OBS-19 and OBS-20 (no Go output, record 0016): members in the observed order, a `license` link with `templated: true` and a plain URI, `register`, `renew`, `return` templated links, `updated` with nanosecond fractions, `potential_rights`, two events with `timestamp`, `type`, `device_name`, `device_id` → `Ok` with exactly one `TemplatedLink` warning (LSD-2.5-9); the events have no `name()` or `id()`, and `as_json()` keeps `device_name`.
- `keeps_unknown_members`: `hand/status-extensions.json` (the 1.3 example plus an unknown top-level member, an unknown member in a link and in an event) → no violation; `as_json()` holds all three.
- `refuses_wrong_types`: table-driven over `hand/status-full.json` (every member of the table present): every member replaced in turn by a value of each other JSON type → `WrongType` at that path; `links` as an object → `WrongType { Array }` at `/links`; root `[]` → `WrongType { Object }` (LSD-2.1-2).
- `refuses_bad_values`: `status` `"open"`, event `type` `"lend"` → `UnknownValue`; a `date` of `2016-08-05T00:00:60Z` and of `2016-08-05` → `NotRfc3339` (LSD-schema-2).
- `refuses_hostile_input`: through `parse_status`: 1 MiB + 1 byte → `Json(TooLarge)`; nesting 33 inside an unknown member → `Json(TooDeep)`; a duplicate `status` → `Json(DuplicateMember)` at `/status`; invalid UTF-8 inside `message`; a lone surrogate in an event `name`; every `common::proper_prefixes` of `lsd-1.3-status.json` → `Err` without panic.
- `caps_violations`: a document whose `links` holds 1000 numbers → 100 errors kept and `omitted()` counting the rest.
- `messages_never_echo_values`: a wrong-typed `message` whose value is `"SECRET-1234"`, and a duplicate member holding it → no `SECRET` in `to_string()`.
- `agrees_with_status_schema`: hand-written documents in `tests/fixtures/hand/`, each with our expected outcome (`Ok`, `Ok` with warnings, `Err`) and the schema's expected verdict (`common::status_schema()`); assert both. Rows: the 1.3 example (Ok; valid); each LSD fragment (Err; invalid); missing `updated.status` (Err; invalid); bad `status` value (Err; invalid); bad date (Err; invalid); `links` without `license` (Err; invalid); non-URI `href` (Ok with warning; invalid: divergence, record 0017); duplicate links (Ok with warning; invalid: divergence); `length` string (Ok with warning; invalid: divergence); templated `license` link with a plain URI, the observed shape (Ok with warning; valid); hex `hash` (Ok; valid); unknown members (Ok; valid).

Run (affected only):
- `cargo test -p lcp-protocol --test status_parse --lib`

## Docs

- `docs/crates/lcp-protocol.md`: `### status` as in step 4.

## Flags

Public crate API change (module `status`). New dev-dependency `jsonschema`.

## Manual checks

None.

## Notes

- `jsonschema`'s `uri` format may judge a URI differently from `iri-string`; if a row of `agrees_with_status_schema` fails for that reason, report it with the URI rather than changing the expectation.
- Hand-written fixtures under `tests/fixtures/hand/` are our own work (MIT) and are listed in no README of Readium material.

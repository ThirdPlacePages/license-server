# 08: Status Document building and Problem Details

After: 07-license-building

## Goal

Add the Status Document builder and `lcp_protocol::problem` (reading and writing LSD §3.1 Problem Details), then close the task's documentation and the dependency guard.

## Acceptance criteria

- AC3: "Every License Document and Status Document the crate serialises validates against the Readium JSON schema." Here: every Status Document built (record 0017: AC3 covers the documents our builders produce).
- AC2, for Status Documents: a Status Document built from the values of the LSD §1.3 example reads back equal to `parse_status` of that example.
- AC5, for Problem Details: `parse_problem_details` refuses oversized input, excessive nesting, duplicate member names, invalid UTF-8, lone surrogates and truncated input with a typed error and without panicking; wrong member types are handled as RFC 9457 §3.1 says (record 0017).
- Problem Details shaped as the observed server writes them (OBS-27: `type`, `title`, `detail`, no `status`) read `Ok`.
- AC6: "The crate depends on no HTTP framework, database or async runtime, and its public items have rustdoc." A test pins the crate's normal dependencies.
- AC7: "`docs/` describes the conventions and the crate as built."
- Problem Details carry the LSD failure types and titles of LSD §3.3 to §3.5 exactly.

## Specification

Local copies under `/Users/db/dev/tpp_drm_refs/lcp-specs` (commit `812dd91`).
- LSD §2 (`releases/lsd/latest.md` lines 121 to 225): members of the Status Document, as section 05 reads them. §2.5: "A Status Document must include at least one link where the relation is set to `license`", not templated (LSD-2.5-8, LSD-2.5-9).
- LSD §3.3 to §3.5 (lines 254 to 420): `register`, `return` and `renew` links are templated (`{?id,name}`, `{?end,id,name}`), typed with the Status Document media type; the interactive `renew` link is not templated.
- LSD §3.1 (lines 231 to 238): "all servers must handle errors using the Problem Details JSON object as defined in [RFC7807] ... The server must return a `title` and a `type`" (LSD-3.1-1, LSD-3.1-2); each interaction lists its failure types (LSD-3.1-4).
- Failure types and titles: §3.3 lines 284 to 289 (`registration` 400, `server` 5xx), §3.4 lines 329 to 336 (`return` 400, `return/already` 403, `return/expired` 403, `server` 5xx), §3.5 lines 385 to 391 (`renew` 4xx, `renew/date` 403, `server` 5xx); each type is `http://readium.org/license-status-document/error/` followed by the name. `docs/specifications/lsd-analysis.md`, Failures, lists them.
- [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457) §3 and §3.1 (replacing RFC 7807, which LSD cites): members `type` (default `about:blank`), `status`, `title`, `detail`, `instance`; "If a member's value type does not match the specified type, the member MUST be ignored"; media type `application/problem+json` (§6.1). §4.2.1: with `about:blank`, `title` should be the HTTP status phrase.
- [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110) §15.5 and §15.6, and RFC 6585 §4 for 429: the reason phrases.
- Record 0014: unknown licence on retrieval is 404 `about:blank` (OD-50); `title` and `detail` are English only, kept in one place per string (OD-61); the failure codes of AMB-LSD-10.
- Record 0010 and section 07: the builders' string, date and URI rules.

## Files

Owns:
- `crates/lcp-protocol/src/lib.rs`: modify, add `pub mod problem;`
- `crates/lcp-protocol/src/status/mod.rs`: modify, add `mod build;` and its `pub use`
- `crates/lcp-protocol/src/status/build.rs`: create
- `crates/lcp-protocol/src/problem.rs`: create
- `crates/lcp-protocol/src/extract.rs`: modify only to add helpers
- `crates/lcp-protocol/tests/status_build.rs`: create
- `crates/lcp-protocol/tests/problem.rs`: create
- `crates/lcp-protocol/tests/dependencies.rs`: create
- `crates/lcp-protocol/tests/common/mod.rs`: modify only to add helpers
- `docs/crates/lcp-protocol.md`: modify, add `### status` builder text and `### problem`; finish the page
- `README.md`: modify only if the crate summary needs a line on Problem Details

Must not touch:
- `src/json/*`, `src/canonical.rs`, `src/violation.rs`, `src/link.rs`, `src/text.rs`, `src/timestamp.rs`, `src/encoding.rs`, `src/build_error.rs`, `src/license/*`, `src/status/parse.rs`: owned by 02 to 07. Reuse `read_status`, `write_link`, `check_text`, `is_uri`, `Timestamp`, `BuildError` as they are; if a change seems needed, stop and report.

## Steps

1. `status/build.rs`, public with rustdoc, re-exported from `status/mod.rs`:
   ```rust
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct NewStatusDocument {
       pub id: String, pub status: Status, pub message: String,
       pub updated_license: Timestamp, pub updated_status: Timestamp,
       pub links: Vec<NewLink>, pub potential_rights_end: Option<Timestamp>, pub events: Vec<NewEvent>,
   }
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct NewEvent { pub event_type: EventType, pub timestamp: Timestamp, pub id: Option<String>, pub name: Option<String> }
   impl NewStatusDocument { pub fn build(self) -> Result<StatusDocument, BuildError> }
   impl StatusDocument { pub fn to_json_bytes(&self) -> Vec<u8> }   // Value::to_json_bytes of the tree
   ```
   `build` checks `check_text` on `id` (and `Empty` if `""`), `message`, each event `id` and `name` (fields `events[].id`, `events[].name`); writes each link with `write_link(link, i, true)`; refuses a `License` link with `templated` true (`Templated` on `links[].href`, LSD-2.5-9); `MissingLink { rel: License }` when there is none; `DuplicateLink` as the licence builder does. It writes `id`, `status` (`Status::as_str`), `message`, `updated` { `license`, `status` }, `links`, `potential_rights` { `end` } when set, `events` (each `type`, `name`, `id`, `timestamp`, the two optional ones only when set) when not empty, then returns `read_status(json)` with an error mapped to `BuildError::NotReadable`.
2. `problem.rs`, public with rustdoc:
   ```rust
   pub const PROBLEM_MEDIA_TYPE: &str = "application/problem+json";

   /// The failure types of LSD §3.3 to §3.5.
   #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
   pub enum LsdProblem { Registration, Return, ReturnAlready, ReturnExpired, Renew, RenewDate, Server }
   impl LsdProblem {
       pub fn type_uri(self) -> &'static str;      // "http://readium.org/license-status-document/error/registration", ...
       pub fn title(self) -> &'static str;          // the LSD titles, verbatim
       pub fn default_status(self) -> u16;          // 400, 400, 403, 403, 400, 403, 500
       pub fn allows_status(self, status: u16) -> bool;   // Registration 400; Return 400; ReturnAlready 403; ReturnExpired 403; Renew 400..=499; RenewDate 403; Server 500..=599
   }
   #[derive(Debug, Clone, PartialEq, Eq)]
   #[non_exhaustive]
   pub enum ProblemType { AboutBlank, Lsd(LsdProblem), Other(String) }   // Other: a type read from a document

   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct ProblemDetails { json: Object, problem_type: ProblemType, title: Option<String>, status: Option<u16>, detail: Option<String>, warnings: Violations }
   impl ProblemDetails {
       /// `type`, the LSD title and `default_status`.
       pub fn lsd(problem: LsdProblem) -> Self;
       /// `about:blank` with the reason phrase of `status` as title; `None` for a code outside the table.
       pub fn about_blank(status: u16) -> Option<Self>;
       /// `Some` only for an `Lsd(problem)` type whose `LsdProblem::allows_status(status)` is true;
       /// `None` for `AboutBlank` (its title is the phrase of its status, RFC 9457 §4.2.1) and `Other`.
       pub fn with_status(self, status: u16) -> Option<Self>;
       /// `check_text` on the detail (field `detail`).
       pub fn with_detail(self, detail: String) -> Result<Self, BuildError>;
       pub fn problem_type(&self) -> &ProblemType; pub fn title(&self) -> Option<&str>;
       pub fn status(&self) -> Option<u16>; pub fn detail(&self) -> Option<&str>;
       pub fn warnings(&self) -> &Violations; pub fn as_json(&self) -> &Object;
       pub fn to_json_bytes(&self) -> Vec<u8>;
   }
   pub fn parse_problem_details(input: &[u8], limits: Limits) -> Result<ProblemDetails, ProtocolError>;
   ```
   - Writing: members `type`, `title`, `status`, `detail` in that order, each when set; `lsd` and `about_blank` build the tree; `with_status` and `with_detail` replace or append that one member in the existing tree (keeping every other member, extensions of a parsed document included), so `as_json` and `to_json_bytes` always match the fields.
   - `about_blank` table, only the codes the architecture proposal (Error format, Endpoints) and records 0014 and 0015 name, with their RFC 9110 §15.5 and §15.6 reason phrases: 400 Bad Request, 401 Unauthorized, 403 Forbidden, 404 Not Found, 405 Method Not Allowed, 409 Conflict, 413 Content Too Large, 414 URI Too Long, 422 Unprocessable Content, 503 Service Unavailable. A later task adds a code when it needs one.
   - Reading (record 0017, Problem Details): `json::parse`; a non-object root is `Invalid` with `WrongType { Object }` at the root (requirement `LSD-3.1-1`); otherwise never an error. `type`: a string → `AboutBlank` for `about:blank`, `Lsd(_)` for one of the seven URIs, else `Other`; absent → `AboutBlank` with a `MissingMember` warning (LSD-3.1-2); not a string → ignored, `WrongType { String }` warning, `AboutBlank`. `title`: absent → `MissingMember` warning (LSD-3.1-2); not a string → ignored with `WrongType` warning. `status`: an integer `Number` in 100..=599 → `Some`; anything else → ignored with a `WrongType { Number }` or `OutOfRange` warning (requirement `LSD-3.1-1`). `detail`: not a string → ignored with a `WrongType { String }` warning (requirement `LSD-3.1-1`). Other members are kept in the tree. Implement the ignore-with-warning readers locally in `problem.rs` (or as new `extract.rs` helpers used here).
3. `tests/dependencies.rs`: reads `concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")` as text, collects the keys under `[dependencies]` (lines up to the next `[` header), and asserts they are exactly `base64`, `hex`, `iri-string`, `serde`, `serde_json`, `thiserror`, `time`, failing with a message that a new normal dependency must not be an HTTP framework, database or async runtime (AC6) and must update this list.
4. `lib.rs`: `pub mod problem;`.
5. Run `cargo doc -p lcp-protocol --no-deps` with `RUSTDOCFLAGS="-D warnings"` and fix any rustdoc warning in the files this section owns; report any in files it does not own.
6. `docs/crates/lcp-protocol.md`: under `### status`, the builder, its rules and the link rules of LSD §2.5 and §3; `### problem`: the seven LSD types with titles and statuses, `about:blank`, reading per RFC 9457 §3.1, the media type. Then read the whole page against the code and make it describe the crate as built: a table of the public modules and their main items (the API table of `plan.md`, as built), the dependencies and why, and a short "Not in this crate" list (signing, verification, profiles, lifecycle rules, HTTP: later phases). No link into `.tasks/`.

## Tests

New, in `crates/lcp-protocol/tests/status_build.rs`:
- `built_status_validates_against_schema`: a `NewStatusDocument` with a `license` link (with `profile`), templated `register`, `return` and `renew` links typed `STATUS_MEDIA_TYPE`, `potential_rights_end` and two events, built and serialised, is valid under `common::status_schema()` with formats asserted; also with no events and no `potential_rights_end` (AC3).
- `rebuilds_the_lsd_1_3_example`: a `NewStatusDocument` written in the test with the values of `fixtures/readium/examples/lsd-1.3-status.json` (copied by hand from LSD §1.3) builds to a document whose accessors equal those of `parse_status` of the example (AC2: checked against the specification's own document).
- `reads_back_without_warnings`: `parse_status(doc.to_json_bytes())` equals `doc`, with no warnings.
- `refuses_bad_input`: `ForbiddenCharacter` for U+000A or U+2028 in `message`, an event `name` and `id`, and a link `title`, naming the field; a templated `license` link → `Templated`; a `register` link whose `href` is not a template → `NotUriTemplate`; no `license` link → `MissingLink { rel: License }`; empty `id` → `Empty`.

New, in `crates/lcp-protocol/tests/problem.rs` (expected JSON written by hand from LSD §3.3 to §3.5 and RFC 9457):
- `lsd_problems_match_the_specification`: each `LsdProblem` → `to_json_bytes()` equals the hand-written `{"type":"http://readium.org/license-status-document/error/<name>","title":"<LSD title>","status":<code>}`.
- `statuses_follow_lsd`: `with_status(422)` on `Renew` → `Some`; on `Registration` → `None`; `with_status(503)` on `Server` → `Some`; `with_status(404)` on `Server` → `None`; `with_status(500)` on `about_blank(404)` → `None`.
- `with_status_keeps_other_members`: a parsed LSD problem with an extension member, after `with_status`, still holds the extension in `as_json()`.
- `about_blank_uses_reason_phrases`: `about_blank(404)` → `{"type":"about:blank","title":"Not Found","status":404}`; `about_blank(418)` and `about_blank(500)` → `None`; each of the ten codes gives its phrase.
- `detail_is_checked`: `with_detail` with U+000A → `ForbiddenCharacter { field: detail }`; a plain detail appears last in the bytes.
- `reads_problem_details`: our own output reads back equal; a document with an extension member keeps it in `as_json()`; missing `title` → `Ok` with a `MissingMember` warning; `status: "400"` and `status: 1000` → `Ok`, `status()` `None`, a warning; `type` absent → `AboutBlank`; a wrong-typed `detail` → `WrongType` warning (LSD-3.1-1); an unknown `type` URI → `Other`.
- `refuses_hostile_input`: `[]` → `Invalid` with `WrongType { Object }`; over the size limit, nesting 33, a duplicate `title`, invalid UTF-8, a lone surrogate and every `common::proper_prefixes` of a valid document → `Err` without panic.
- `reads_the_observed_server_shape`: `{"type":"about:blank","title":"Invalid request","detail":"..."}` and `{"type":"http://readium.org/license-status-document/error/registration","title":"Error registering a device","detail":"..."}` (written by hand after OBS-27) → `Ok`, no warnings, `status()` `None`, types `AboutBlank` and `Lsd(Registration)`.

New, `crates/lcp-protocol/tests/dependencies.rs`: `normal_dependencies_are_the_allowed_set` (step 3).

Run (affected only):
- `cargo test -p lcp-protocol --test status_build --test status_parse --test problem --test dependencies`
- `RUSTDOCFLAGS="-D warnings" cargo doc -p lcp-protocol --no-deps`

## Docs

- `docs/crates/lcp-protocol.md`: as in step 6.

## Flags

Public crate API change (module `problem`; the Status Document builder).

## Manual checks

None.

## Notes

- The LSD titles end with a full stop; copy them exactly as the specification prints them.
- `LsdProblem::Server` is never paired with a specific 5xx by the specification; `default_status` 500 is ours, and record 0010 uses 503 for a signer refusal through `with_status(503)`.
- Problem Details are not signed, so they have no canonical form.

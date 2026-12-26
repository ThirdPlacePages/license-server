# 01: lcp-license: the lifecycle model

After: -

## Goal

Add `lcp_license::lifecycle`: the derived status of a record at a time, when it ended, its two `updated` timestamps, what the status offers (`register`, `renew`, `return`, `potential_rights.end`), the checked values a client sends, the event, device, policy, refusal and transition types that sections 04 to 11 use, and the repeated-`reference` rule. Declare the modules 04, 05 and 06 fill, write their shared test helpers, and write record 0021.

## Acceptance criteria

- AC1 (part): "Every cell of record 0014's transition table has a test, including a loan whose end has passed while stored `active`." Here: the derived status of every stored status, with an end in the future, exactly now, past and absent, so that a loan stored `active` whose end has passed reads `expired`. The cells themselves are tested in 04.
- AC3 (part): the cap and known-device inputs (`Registrations`, `Policy`) that 04 decides on.
- AC9: "No licence id, user data or key appears in `Debug` output or errors." Here: every type of `lifecycle`.
- Proposal, Behaviour: "Interaction values (`id`, `name`, `end`) are checked by the library as record 0014, Requests, says." Here: `ClientValue`; 05 reads them from the query string.
- Proposal, Behaviour: "A repeated operator `reference` returns the first licence." Here: `repeated_issue`, the rule; the store applies it in 08.

## Specification

- LSD 1.0 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lsd/latest.md`) §2.3 (line 149): the six statuses; `expired`, "no longer active because it has expired" (LSD-2.3-8). §2.4 (line 163): `updated.license`, `updated.status` (LSD-2.4-1, LSD-2.4-2). §2.6 (line 193): `potential_rights.end`. §2.7 (line 203): event members and types. §3.3 (line 254), §3.4 (line 306), §3.5 (line 354): the failure types with their HTTP codes.
- Record 0014: Statuses and time (expiry derived; every transition acts on the derived status; `updated.license` is `updated` else `issued`; `updated.status` is the last stored change, and `rights_end` once expired); Status Document content (links offered per status; `potential_rights.end` is the maximum end, omitted when no renewal is offered); Requests (`id`, `name` at most 255 characters, no control character or line break; return and renew without them); the codes of the table (OD-50: unknown licence on an interaction is 404 with that interaction's type).
- Record 0015, Admin API contract: a repeated `reference` returns the existing licence when its publication and `user.id` match, `409` otherwise; Reader-facing access: the device cap is a setting, over it 400 `registration`.
- `lcp_protocol::problem::{LsdProblem, ProblemDetails}` (`crates/lcp-protocol/src/problem.rs`): `LsdProblem::default_status` is exactly the code of record 0014's table for each type; `ProblemDetails::with_status(404)` is allowed for `registration`, `return` and `renew`.

## Files

Owns:
- `crates/lcp-license/src/lib.rs`: modify, declare `pub mod interaction; pub mod lifecycle; pub mod status_document; pub mod transition;` beside the four modules of the licensing task, and extend the crate `//!` doc by one sentence (the lifecycle and the Status Document)
- `crates/lcp-license/src/lifecycle.rs`: create
- `crates/lcp-license/src/transition.rs`, `src/interaction.rs`, `src/status_document.rs`: create, each holding a `//!` line only ("Register, renew, return, revoke and cancel as pure functions; filled by the next change." and the like)
- `crates/lcp-license/tests/lifecycle_common/mod.rs`: create
- `crates/lcp-license/tests/lifecycle.rs`: create
- `docs/crates/lcp-license.md`: modify, add `## Lifecycle` (filled), `## Transitions`, `## Interaction values`, `## Status Document` (each "Filled when built.") after the last section, and the four modules in the module table
- `docs/decisions/0021-lifecycle-details.md`: create

Must not touch:
- `crates/lcp-license/src/{record,issue,render,verify}.rs`, `Cargo.toml`, `tests/common/mod.rs` and the licensing tests: task `licensing`. A missing item stops the section.
- `crates/lcp-test-support/**`, `Cargo.toml` (workspace), `Cargo.lock`: section 02, in parallel.
- `crates/lcp-store/**`: section 03 and later, which come after this one.

## Steps

1. Read on the tip: `crates/lcp-license/src/{lib,record,issue}.rs`, `crates/lcp-license/tests/common/mod.rs` (`issue_sample`, `sample_request`), `crates/lcp-protocol/src/{problem,timestamp}.rs`, `crates/lcp-protocol/src/status/mod.rs` (`Status`, `EventType`), `crates/lcp-protocol/tests/common/mod.rs` (the schema validator), `docs/decisions/0014-status-lifecycle.md`, `docs/decisions/0015-api-access-and-privacy.md`.
2. `src/lifecycle.rs`, `//!` doc citing LSD §2.3, §2.4, §2.6, §2.7 and records 0014, 0015, 0021. Status values are `lcp_protocol::status::Status` and event types `lcp_protocol::status::EventType`; times are `lcp_protocol::timestamp::Timestamp`. Items, each with rustdoc:
   - `pub fn status_at(record: &LicenseRecord, now: Timestamp) -> Status`: `StoredStatus::Returned`, `Cancelled`, `Revoked` map to the same `Status`; `Ready` and `Active` map to `Expired` when `record.rights.end` is `Some(end)` with `end <= now` (record 0021: a licence ends at its end), else to `Ready` and `Active`.
   - `pub fn license_updated(record: &LicenseRecord) -> Timestamp`: `record.updated.unwrap_or(record.issued)`.
   - `pub fn status_updated_at(record: &LicenseRecord, now: Timestamp) -> Timestamp`: when `status_at` is `Expired`, `record.rights.end` (present by construction; fall back to `record.status_updated` if not, without panicking); else `record.status_updated`.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub struct Offers { pub register: bool, pub renew: bool, pub return_license: bool }` and `pub fn offers(record: &LicenseRecord, now: Timestamp) -> Offers`: with `open = matches!(status_at(..), Ready | Active)`: `register = open`; for `LicenseKind::Loan(terms)`: `return_license = open`, `renew = open && record.rights.end.is_some_and(|end| end < terms.max_end)`; for `Purchase` both false.
   - `pub fn potential_end(record: &LicenseRecord, now: Timestamp) -> Option<Timestamp>`: `Some(terms.max_end)` when `offers(..).renew`, else `None`.
   - `pub fn ended_at(record: &LicenseRecord, now: Timestamp) -> Option<Timestamp>`: when the licence ended, for the purge of record 0015: `record.ended_at` for `Returned`, `Revoked` and `Cancelled` (falling back to `record.status_updated` if absent, without panicking); `record.rights.end` when `status_at` is `Expired`; `None` for `Ready` and `Active`. The store's purge SQL implements the same rule; section 10 tests that both agree.
   - `#[derive(Clone, PartialEq, Eq)] pub struct ClientValue(String)`: `pub const MAX_CHARS: usize = 255;` `pub fn new(value: impl Into<String>) -> Result<Self, ClientValueError>`: empty → `Empty`; more than 255 `char`s → `TooLong`; any `char::is_control` (Unicode Cc: U+0000 to U+001F, U+007F to U+009F) or U+2028, U+2029 → `ForbiddenCharacter`. `pub fn as_str(&self) -> &str`. `Debug` writes `ClientValue(<redacted>)`; no `Display`.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] #[non_exhaustive] pub enum ClientValueError { Empty, TooLong, ForbiddenCharacter }`, messages naming the rule ("a device value is at most 255 characters" …), never the value.
   - `#[derive(Clone, Default, PartialEq, Eq)] pub struct Client { pub id: Option<ClientValue>, pub name: Option<ClientValue> }`: what the client sent in an interaction; `Debug` shows `id: present/absent`, `name: present/absent` only.
   - `#[derive(Clone, PartialEq, Eq)] pub struct LicenseEvent { pub event_type: EventType, pub timestamp: Timestamp, pub client: Client }`: rustdoc: an element of `events` (LSD §2.7), oldest first; admin actions carry an empty `Client`. `Debug` shows `event_type`, `timestamp` and the client's presence only.
   - `#[derive(Clone, PartialEq, Eq)] pub struct Device { pub id: ClientValue, pub name: ClientValue, pub first_registered: Timestamp }`; `Debug` shows `first_registered` only.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)] pub struct Registrations { pub count: u32, pub known: bool }`: the devices already registered for the licence and whether the registering `id` is one of them, read by the caller under the licence's lock.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Policy { pub max_devices: u32 }`: the device cap of record 0015 (a setting; no default here).
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)] pub enum Interaction { Register, Renew, Return }` with `pub fn problem(self) -> LsdProblem` (`Registration`, `Renew`, `Return`) and `pub fn not_found(self) -> ProblemDetails`: `ProblemDetails::lsd(self.problem()).with_status(404)`, taking either side of the `Result` (record 0014, OD-50).
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] #[non_exhaustive] pub enum Refusal { Interaction(LsdProblem), Conflict }`: `Interaction` is answered with `LsdProblem::default_status` (400 or 403, 500 for `Server`); `Conflict` is an admin action the status forbids, 409. Messages: `"refused with the LSD problem type {}"` with `type_uri()`, and `"the licence's status does not allow this action"`. `pub fn http_status(self) -> u16`; `pub fn problem_details(self) -> ProblemDetails`: `ProblemDetails::lsd(problem)` or `ProblemDetails::about_blank(409)`, falling back to `ProblemDetails::lsd(LsdProblem::Server)` when `about_blank` gives `None` (it cannot for 409; no `expect`).
   - `#[derive(Clone, PartialEq, Eq)] pub struct Transition { pub record: LicenseRecord, pub event: Option<LicenseEvent>, pub new_device: Option<Device>, pub changed: bool }`: rustdoc: `record` is the record to store, its `version` already raised when `changed`; `changed == false` means nothing is written (record 0014: revoke on `revoked`). `Debug` shows the record's own `Debug`, the event type, whether a device is added and `changed`.
   - `pub fn repeated_issue(existing: &LicenseRecord, request: &IssueRequest) -> Result<(), Refusal>`: `Ok(())` when `existing.publication_id == request.publication_id` and `existing.user.id == request.user.id`, else `Err(Refusal::Conflict)` (record 0015). Rustdoc: the caller answers `Ok` with the existing licence (`200`) and does not issue.
3. `src/lib.rs`: add the four `pub mod` lines in alphabetical order with the existing ones; one sentence in the crate doc. The three stub files hold one `//!` line each.
4. `tests/lifecycle_common/mod.rs` (`//!` line, `#![allow(dead_code)]` and the allowances of `docs/testing.md`; it uses `crate::common::issue_sample`, so every test file that declares `mod lifecycle_common;` also declares `mod common;`):
   - `pub fn at(time: OffsetDateTime) -> Timestamp` (`Timestamp::from_datetime(..).unwrap()`).
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum Stage { Ready, Active, ExpiredReady, ExpiredActive, Returned, Cancelled, Revoked }` and `pub const STAGES: [Stage; 7]`.
   - `pub fn loan_in(stage: Stage, now: OffsetDateTime) -> LicenseRecord`: `issue_sample(now)` (a loan: end now + 14 days, maximum now + 40 days, period 7 days), then: `Active` → `status = Active`, `status_updated = now − 1 hour`; `ExpiredReady`, `ExpiredActive` → stored `Ready` or `Active`, `rights.end = now − 1 day`; `Returned`, `Cancelled`, `Revoked` → that status, `rights.end`, `updated`, `status_updated` and `ended_at` = now − 1 hour, as the transitions leave them.
   - `pub fn purchase_in(stage: Stage, now: OffsetDateTime) -> LicenseRecord`: the same with `kind = LicenseKind::Purchase` and `rights.end = None` for `Ready` and `Active`; the other stages set `rights.end` exactly as for a loan (a purchase only gets an end from a transition, but derived expiry must still hold for it).
   - `pub fn value(text: &str) -> ClientValue` and `pub fn client(id: &str, name: &str) -> Client`.
   - `pub fn status_schema() -> jsonschema::Validator` and `pub fn schema_valid(validator, bytes) -> bool`, as `crates/lcp-protocol/tests/common/mod.rs`, reading `concat!(env!("CARGO_MANIFEST_DIR"), "/../lcp-protocol/tests/fixtures/readium/schema/")` (licensing E7; one copy of the BSD-3-Clause files).
5. `docs/decisions/0021-lifecycle-details.md`, in the form of record 0014 (Status Accepted, Date, Context naming the unsupervised run in which the product owner role was delegated and what record 0014 leaves open, Documents that bear on it, Decision, Consequences, Sources with lcp-specs commit `812dd91d6b90087e657a5c94d04e6f16abd8873b`). Decision, in these groups:
   - **Time.** A `ready` or `active` licence is `expired` from its `rights.end` on (`end <= now`): the end is when it "ends" (LSD §2.6, LCP §3.6). `updated.status` of an expired licence is its `rights.end` (record 0014, OD-52). A licence ended when it became `returned`, `revoked` or `cancelled`, or at its `rights.end` when it expired (record 0015). Timestamps never move back: every transition sets `updated` (when it moves it) to the later of now and `updated` else `issued`, and `updated.status` to the later of now and its stored value, so a server clock set back cannot make a client miss a change (LSD §3.2 compares `updated.license` with the local copy); `rights.end` and the end time are now, as LSD-3.4-7 says.
   - **Register.** Allowed in `ready` and `active` (derived). A new device over the cap is refused with 400 `registration`; the cap counts distinct registered devices, so a known device registers at the cap. A new device: status `active`, `updated.status` = now, one `register` event with `id` and `name`, one device row. A known device: status `active`, `updated.status` = now, no event and no device row: LSD-3.3-17 requires the timestamp to move, record 0014 forbids the event; the observed server changes nothing (OBS-21). `updated.license` never moves on a registration.
   - **Renew.** Order of checks: a purchase → 400 `renew` (OD-47, the link is absent); a derived status other than `ready` or `active` → 400 `renew`; a loan whose end is not before its maximum (no `renew` link offered, record 0014) → 400 `renew`, as a purchase; with `end`: not after now or not after the current end → 403 `renew/date`, else the earlier of it and the maximum; without `end`: the current end plus the period, capped at the maximum; an addition that leaves years 0000 to 9999 is capped at the maximum. Effects: `rights.end`, `updated` and `updated.status` = now (LSD-3.5-13), status unchanged, one `renew` event with what the client sent. The admin renew past the maximum (record 0014) skips the maximum check and cap, refuses an end outside years 0000 to 9999 with 400 `renew`, and raises the loan's maximum to the new end so that `potential_rights.end` is never before `rights.end`.
   - **Return.** A purchase → 400 `return` (OD-47) before any status check; then the table of record 0014. Effects: `rights.end`, `updated`, `updated.status` and the end time used by the purge = now (LSD-3.4-7, LSD-3.4-11); `active` → `returned`, `ready` → `cancelled` (LSD-3.4-9, LSD-3.4-10); one `return` event in both cases, with what the client sent.
   - **Revoke and cancel.** Effects as return, with `rights.end` = now also on a purchase, which then carries an end: in a client that follows LSD §3.2 a revocation takes effect only through a licence with a past end and a later `updated` (LSD analysis, Link with the License Document; OBS-26). Revoke of `ready` gives `cancelled` with a `cancel` event, the status reached (LSD §2.7); of `active`, `revoked` with a `revoke` event; of `revoked`, success with no change and no event; otherwise 409. Cancel of `ready` gives `cancelled` with a `cancel` event; otherwise 409. Admin events carry no `id` or `name` (record 0014: the event carries only what was sent).
   - **Starts in the future.** An action that sets the end to now leaves `rights.start` as it is, even when that start is later; the licence then opens at no time.
   - **Interaction values.** Read from the query string only (LSD §3.3 to §3.5 name query parameters): pieces split on `&`, each at its first `=` (none: an empty value); `+` read as a space, then `%HH` decoded strictly (a `%` not followed by two hex digits refuses the request) and the bytes read as UTF-8; names compared after decoding; `id` and `name` on every interaction, `end` on renew only, other names ignored (LSD analysis, Hostile input); a known name given twice refuses the request, even when one value is empty; an empty value is absent (record 0014, OD-54); `id` and `name` are `ClientValue`s; `end` is an RFC 3339 date-time (`T` or `t`, `Z`, `z` or an offset `±HH:MM`) or the same with an offset `±HHMM` (Swift's `+0000`), with every space in it read as `+`, second `60` refused, a fraction dropped (record 0011), and a UTC year outside 0000 to 9999 refused. A query over 8 KiB is refused with 414 `about:blank` before it is read (record 0014, OD-70); any other refusal is 400 with the interaction's type (LSD-3.1-4); register without `id` or `name` is 400 `registration` (LSD-3.3-12, LSD-3.3-13).
   - **Status Document.** Links in the order `license`, `register`, `renew`, `return` (the observed order, OBS-19; LSD sets none), each only when offered (record 0014). The Status Document itself is served at `{base}/lsd/{license_id}`, the URL a licence's `status` link holds, so both URLs come from one base: `license` at `{base}/licenses/{license_id}` typed as a License Document, not templated (LSD-2.5-8, LSD-2.5-9); `register` at `{base}/lsd/{license_id}/register{?id,name}`, `renew` at `{base}/lsd/{license_id}/renew{?end,id,name}`, `return` at `{base}/lsd/{license_id}/return{?id,name}`, each templated and typed with the Status Document media type (the variables of the LSD §3 examples; Thorium needs the type, LSD analysis, What these apps need). `{base}` is the public base URL of the reader-facing routes, a setting. Events are the licence's stored events, oldest first; `message` is one English sentence per status, kept in one function (record 0014, OD-61).
   - **Repeated reference.** The existing licence matches when its publication id and `user.id` (both absent counts as equal) equal the request's (record 0015).
   - Consequences: a known device's repeated registration is visible only in `updated.status`; a revoked purchase carries an end; an operator who extends a loan past its maximum leaves readers nothing to renew; a renewal asked with only part of a period left before the maximum gets the rest; ids with control characters are refused at registration, the observed server accepts them (OBS-16).
6. `docs/crates/lcp-license.md`: the four modules in the module table; `## Lifecycle`: derived status and its two timestamps, `Offers` and `potential_end`, the value, event, device and policy types, `Refusal` and its HTTP codes, `Interaction::not_found`, `ended_at`, `repeated_issue`, records 0014, 0015, 0021; then `## Transitions`, `## Interaction values` and `## Status Document`, each with the single line "Filled when built.". No link into `.tasks/`.

## Tests

New, `crates/lcp-license/tests/lifecycle.rs` (header of `docs/testing.md`; declares `mod common; mod lifecycle_common;`):
- `derived_status` (AC1): for each `StoredStatus` and an end one second ahead, exactly now, one second past and absent, `status_at` gives the status of step 2; explicitly, a loan stored `Active` whose end has passed reads `Expired`, and so does one stored `Ready`.
- `ended_times`: `ended_at` is `None` for `Ready` and `Active`, the record's `ended_at` for `Returned`, `Revoked`, `Cancelled`, and `rights.end` for both expired stages.
- `timestamps`: `license_updated` is `issued` until `updated` is set; `status_updated_at` is `status_updated` for every stage but the expired ones, and `rights.end` for those.
- `offers_per_status`: for every stage of `loan_in` and `purchase_in`, `offers` and `potential_end` are those of record 0014: a loan `Ready` or `Active` offers all three with `potential_end == max_end`; the same loan with `rights.end == max_end` offers no `renew` and has no `potential_end`; expired, returned, cancelled and revoked offer nothing; a purchase offers `register` only in `Ready` and `Active`.
- `client_values`: accepts 255 `é`, `"+&= ?#"`, an emoji and a UUID; refuses 256 characters (`TooLong`), `""` (`Empty`), and a value holding each of U+0000, U+0009, U+000A, U+000D, U+001F, U+007F, U+0085, U+009F, U+2028, U+2029 (`ForbiddenCharacter`).
- `refusals`: for each `LsdProblem` of record 0014's table, `Refusal::Interaction(p).http_status()` is `p.default_status()` and `problem_details()` has the type URI and status; `Conflict` is 409 `about:blank`; `Interaction::not_found()` is 404 with the type of each interaction.
- `repeated_reference`: the same publication and `user.id` → `Ok`; another publication → `Conflict`; another `user.id`, and `Some` against `None` → `Conflict`; both `None` → `Ok`.
- `debug_redacts` (AC9): `Debug` of a `ClientValue`, `Client`, `LicenseEvent`, `Device`, a hand-built `Transition`, `Refusal`, and the message of each `ClientValueError`, hold neither the licence id, the device id and name used, `user-1`, nor the reference.

Run (affected only):
- `cargo test -p lcp-license`

## Docs

- `docs/crates/lcp-license.md`: as step 6.
- `docs/decisions/0021-lifecycle-details.md`: created.

## Flags

Public crate API change (`lcp_license::lifecycle`, three new module names). No new dependency. Protocol behaviour: settled by records 0014 and 0015; the choices they leave open are written into record 0021 here, under the delegated product-owner role.

## Manual checks

None.

## Notes

- `render.rs`, `verify.rs`, `record.rs`, `issue.rs` belong to the licensing task; read them, do not edit them.
- The three stub files must stay a `//!` line only, so 04, 05 and 06 own them.
- `status_at` is the only place expiry is decided; 04 and 06 call it rather than comparing dates.

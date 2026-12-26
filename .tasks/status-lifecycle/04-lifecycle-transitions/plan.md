# 04: lcp-license: the five transitions

After: 01

## Goal

Fill `lcp_license::transition`: register, renew, return, revoke and cancel, each a pure function of the record, the request and the current time that gives the new record, its event and its new device, or the refusal with its LSD problem type, exactly as record 0014's table and record 0021 say.

## Acceptance criteria

- AC1: "Every cell of record 0014's transition table has a test, including a loan whose end has passed while stored `active`."
- AC3: "A registration over the cap is refused; registering a known device again adds no event."
- AC9: `RenewRequest` and every result show no licence id, device value or user data in `Debug` or messages.
- Proposal, Behaviour: "Each transition of record 0014's table is a pure function of the record, the request and the current time: it gives the new record and the event, or the refusal with its LSD problem type."

## Specification

- LSD 1.0 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lsd/latest.md`) §3.3 (line 254): register updates `updated.status` (LSD-3.3-17) and moves `ready` to `active` (LSD-3.3-18); may add an event (LSD-3.3-19); failure 400 `registration`. §3.4 (line 306): return sets the end to now (LSD-3.4-7), `active` → `returned` (LSD-3.4-9), `ready` → `cancelled` (LSD-3.4-10), both timestamps (LSD-3.4-11); failures 400 `return`, 403 `return/already`, 403 `return/expired`. §3.5 (line 354): renew updates the end to the date asked or by a period the server controls (LSD-3.5-10, LSD-3.5-11), both timestamps (LSD-3.5-13); failures 4xx `renew`, 403 `renew/date`. §2.3 (line 149): `revoked` by the issuer, `cancelled` before activation. §2.7 (line 203): event types.
- Record 0014, Transitions: the table (From derived × Register, Renew, Return, Revoke, Cancel) and its bullets; Statuses and time: every function takes the current time and acts on the derived status.
- Record 0021, Register, Renew, Return, Revoke and cancel, Starts in the future: the order of checks and the effects on `rights.end`, `updated`, `status_updated`, `ended_at`, `version`, the event and the device.
- Record 0015: the device cap; a registration over it is 400 `registration`.

## Files

Owns:
- `crates/lcp-license/src/transition.rs`: replace the one-line stub of 01
- `crates/lcp-license/tests/transition.rs`: create
- `docs/crates/lcp-license.md`: modify, the line under `## Transitions` only

Must not touch:
- `crates/lcp-license/src/lib.rs`, `src/lifecycle.rs`, `tests/lifecycle_common/mod.rs`, `docs/decisions/0021-lifecycle-details.md`: section 01. If `lifecycle` lacks something, stop and report.
- `src/interaction.rs`, `src/status_document.rs` and their tests: sections 05 and 06, in parallel.
- `Cargo.toml` files, `Cargo.lock`.

## Steps

1. Read on the tip: `crates/lcp-license/src/{lifecycle,record}.rs`, `tests/lifecycle_common/mod.rs`, `tests/common/mod.rs`, `docs/decisions/0014-status-lifecycle.md` (Transitions), `docs/decisions/0021-lifecycle-details.md`.
2. `src/transition.rs`, `//!` doc citing LSD §3.3 to §3.5, §2.3, §2.7 and records 0014, 0015, 0021: every function returns a new record and never mutates its argument; it decides on `lifecycle::status_at(record, now)`. A private `fn changed(record: &LicenseRecord, now: Timestamp) -> LicenseRecord` clones the record and sets `status_updated = max(now, record.status_updated)` and `version = record.version + 1` (saturating; a version at `u64::MAX` cannot occur from 1 in practice). A private `fn ended(next: &mut LicenseRecord, now)` sets `rights.end = Some(now)`, `updated = Some(moved(record, now))`, `ended_at = Some(now)`, where the private `fn moved(record, now) -> Timestamp` is `max(now, lifecycle::license_updated(record))` (record 0021, Time: timestamps never move back).
   - `pub fn register(record: &LicenseRecord, id: ClientValue, name: ClientValue, registrations: Registrations, policy: Policy, now: Timestamp) -> Result<Transition, Refusal>`:
     1. status not `Ready` or `Active` → `Refusal::Interaction(LsdProblem::Registration)`;
     2. `!registrations.known && registrations.count >= policy.max_devices` → the same;
     3. next = `changed(..)` with `status = StoredStatus::Active`; known → `event: None, new_device: None`; new → `event: Some(LicenseEvent { event_type: EventType::Register, timestamp: now, client: Client { id: Some(id.clone()), name: Some(name.clone()) } })`, `new_device: Some(Device { id, name, first_registered: now })`; `changed: true`. `updated` is not touched.
   - `#[derive(Clone, Default, PartialEq, Eq)] pub struct RenewRequest { pub end: Option<Timestamp>, pub client: Client, pub beyond_maximum: bool }`: rustdoc: `beyond_maximum` is the admin renew of record 0014 ("may exceed the maximum when the operator asks"), never set from a reader's request. `Debug` shows `end`, `beyond_maximum` and the client's presence only.
   - `pub fn renew(record: &LicenseRecord, request: &RenewRequest, now: Timestamp) -> Result<Transition, Refusal>`, with `renew = Refusal::Interaction(LsdProblem::Renew)` and `date = Refusal::Interaction(LsdProblem::RenewDate)`:
     1. `LicenseKind::Purchase` → `renew`;
     2. status not `Ready` or `Active` → `renew`;
     3. `current = record.rights.end` (`None` → `Refusal::Interaction(LsdProblem::Server)`: a loan always has an end, so the record is inconsistent);
     4. `!beyond_maximum && current >= terms.max_end` → `renew`;
     5. with `Some(end)`: `end <= now || end <= current` → `date`; new end = `end` when `beyond_maximum`, else `min(end, terms.max_end)`;
     6. without `end`: `current.as_datetime().checked_add(terms.renew_period)` then `Timestamp::from_datetime`; on failure, `terms.max_end` unless `beyond_maximum`, which refuses with `renew`; new end = the sum when `beyond_maximum`, else `min(sum, terms.max_end)`;
     7. next = `changed(..)`, `rights.end = Some(new_end)`, `updated = Some(moved(record, now))`; when the new end is after `terms.max_end`, `kind = LicenseKind::Loan(LoanTerms { max_end: new_end, ..terms })`; event `Renew` with `request.client.clone()`; no device; `changed: true`.
   - `pub fn return_license(record: &LicenseRecord, client: Client, now: Timestamp) -> Result<Transition, Refusal>`:
     1. `Purchase` → `Interaction(Return)`;
     2. by status: `Ready` → `Cancelled`; `Active` → `Returned`; `Expired` → `Interaction(ReturnExpired)`; `Returned` and `Cancelled` → `Interaction(ReturnAlready)`; `Revoked` → `Interaction(Return)`;
     3. next = `changed(..)`, `ended(..)`, the new status; event `Return` with `client`; `changed: true`.
   - `pub fn revoke(record: &LicenseRecord, now: Timestamp) -> Result<Transition, Refusal>`: `Ready` → `Cancelled` with event `Cancel`; `Active` → `Revoked` with event `Revoke`; both `changed(..)` and `ended(..)`, purchase included, event client empty; `Revoked` → `Ok(Transition { record: record.clone(), event: None, new_device: None, changed: false })`; `Expired`, `Returned`, `Cancelled` → `Refusal::Conflict`.
   - `pub fn cancel(record: &LicenseRecord, now: Timestamp) -> Result<Transition, Refusal>`: `Ready` → `Cancelled`, event `Cancel`, `changed(..)` and `ended(..)`; any other status → `Conflict`.
   - Map `Status` to `StoredStatus` with an exhaustive `match`; the derived `Expired` is never stored.
3. `docs/crates/lcp-license.md`, `## Transitions`: replace "Filled when built." with: each function, its inputs (what the caller reads under the lock: `Registrations`), the table of record 0014 as implemented, the fields each changes, `changed == false`, admin renew past the maximum; records 0014, 0015, 0021.

## Tests

New, `crates/lcp-license/tests/transition.rs` (header of `docs/testing.md`; `mod common; mod lifecycle_common;`), with `now` a fixed `OffsetDateTime` truncated to the second:
- `transition_table` (AC1): one table of rows `(Stage, action, expected)` for the loan, covering the 7 stages × 5 actions of `lifecycle_common::STAGES` (35 cells; `ExpiredReady` and `ExpiredActive` both stand for the `expired` row, the second being the loan stored `active` whose end has passed). `expected` is either the stored status reached and the event type (or none), or the `Refusal`. Register uses a new device with `Registrations { count: 0, known: false }`, renew a `RenewRequest::default()`, return `Client::default()`. Each failing row also checks that no record is returned (the function gave `Err`).
- `effects`: on the loan in `Ready` and `Active`: register sets `status_updated = now` and `version + 1` and leaves `updated` and `rights` unchanged; renew sets `rights.end`, `updated` and `status_updated` to the values of step 2 and keeps the status; return, revoke and cancel set `rights.end`, `updated`, `status_updated` and `ended_at` to `now`; every event's `timestamp` is `now`; revoke of `Revoked` returns the same record with `changed == false` and no event.
- `registration_cap` (AC3): with `Policy { max_devices: 2 }`: `count: 1, known: false` → added; `count: 2, known: false` → `Registration`; `count: 2, known: true` → accepted, no event, no device, `status_updated` = now; the known device on a `Ready` record moves it to `Active`.
- `renewal_rules`: on the loan (end now + 14 d, maximum now + 40 d, period 7 d): without `end` → end + 7 d; renewals in a row give now + 21, 28 and 35 days, the fourth is capped at the maximum (now + 40 d), the fifth → `Renew` (end at the maximum); with `end` now + 20 d → that end; with `end` now + 60 d → the maximum; with `end` equal to the current end, before it, equal to now, and in the past → `RenewDate`; with `beyond_maximum` and `end` now + 60 d → that end and `max_end` raised to it; with `beyond_maximum` and no `end` at the maximum → end + 7 d; a period that overflows year 9999 (a record with `max_end` 9999-12-31T00:00:00Z, end one day before, period 30 d) → the maximum, and with `beyond_maximum` → `Renew`; the event carries the client sent, and an empty client when none.
- `purchases`: a purchase in `Ready` and `Active` → renew and return refused with `Renew` and `Return`; register moves `Ready` to `Active`; revoke of `Active` → `Revoked` with `rights.end = now` (it had none); cancel of `Ready` → `Cancelled`; a purchase stored `Returned` refuses return with `Return`, not `ReturnAlready` (record 0021: the kind is checked first).
- `future_start`: a record whose `rights.start` is now + 2 days, returned → `rights.end == now`, `rights.start` unchanged.
- `clock_set_back`: on a loan whose `updated` and `status_updated` are now + 1 hour (a clock moved back), renew and return leave `updated` and `status_updated` at now + 1 hour, while `rights.end` (return) and `ended_at` are `now`; register leaves `status_updated` at now + 1 hour.
- `pure`: each function leaves its argument equal to a clone taken before the call.
- `debug_redacts` (AC9): `Debug` of a `RenewRequest` with a client and of each `Transition` produced above holds neither the licence id nor the device id and name used.

Run (affected only):
- `cargo test -p lcp-license`

## Docs

- `docs/crates/lcp-license.md`: `## Transitions`.

## Flags

Public crate API change (`lcp_license::transition`). Protocol behaviour settled by records 0014, 0015 and 0021; nothing new.

## Manual checks

None.

## Notes

- Write the expected values of `transition_table` from record 0014's table, not from running the code.
- `LsdProblem::default_status` already gives 400 or 403 per type; the functions return types, not HTTP codes.
- A refused transition must not compute a new record; return `Err` before `changed(..)`.

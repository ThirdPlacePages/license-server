# 09: lcp-store: the transitions, one locking transaction each

After: 04, 08

## Goal

Fill `lcp_store::transition`: register, renew, return, revoke and cancel, each one write transaction that locks the licence row, reads what the pure function needs (the device count and whether the device is known, for register), calls the function of `lcp_license::transition` with the current time, writes the row with the new `version`, inserts the device and the event, and returns the licence's state: record, events oldest first, devices and certificate fingerprint. Show on both engines that concurrent transitions lose no update.

## Acceptance criteria

- AC1 (store part): the transitions through the store, including a loan whose end has passed while stored `active`.
- AC3: "A registration over the cap is refused; registering a known device again adds no event." Here: with the device count read from the database under the lock, also concurrently.
- AC4: "Concurrent transitions on one licence … leave consistent rows and events on both engines."
- AC9: `LicenseState` shows no licence id, device value or user data in `Debug`.
- Proposal, Behaviour: "Each transition is one database transaction that locks the licence row; concurrent requests never lose an update (record 0014, Concurrency)."

## Specification

- Record 0014, Concurrency: lock the licence row, compute the transition from the record and the current time, write the row with `version + 1`, insert the event and the device, in one transaction; PostgreSQL `SELECT … FOR UPDATE`, SQLite `BEGIN IMMEDIATE` with WAL and a busy timeout.
- Architecture proposal, Transaction boundaries: the rows each transition writes (Register: `devices`, `licenses.status`, `status_updated`, `events` if new device; Return, Renew, Revoke, Cancel: the `licenses` columns and `events`).
- LSD analysis (`docs/specifications/lsd-analysis.md`), Design inputs, Concurrency: the same `id` twice at once gives one registration and one event; renew, return and revoke check and write as one step, so a late renew cannot revive a returned licence.
- Record 0015: the device cap is counted in the database, so it holds across instances.
- Records 0014 and 0021 through `lcp_license::transition` (section 04); the store takes no decision (proposal D2).

## Files

Owns:
- `crates/lcp-store/src/transition.rs`: replace the one-line stub of 03
- `crates/lcp-store/tests/transitions.rs`, `tests/concurrency.rs`: create
- `docs/crates/lcp-store.md`: modify, the line under `## Transitions` only

Must not touch:
- `crates/lcp-store/src/{lib,store,engine,options,schema,keys,error}.rs`, `Cargo.toml`, migrations, `tests/common/mod.rs`: section 03.
- `src/publication.rs`: 07. `src/license.rs`, `tests/common/licensing.rs`: 08. If a `pub(crate)` item is missing there, stop and report.
- `src/privacy.rs`, `src/admin.rs`: 10, 11.
- `crates/lcp-license/**`: earlier sections.

## Steps

1. Read on the tip: `crates/lcp-store/src/{license,engine,error,store}.rs`, `tests/common/{mod,licensing}.rs`, `crates/lcp-license/src/{lifecycle,transition}.rs`, `docs/decisions/0014-status-lifecycle.md` (Concurrency).
2. `src/transition.rs`, `//!` doc citing record 0014 (Concurrency), record 0015 and the architecture proposal's Transaction boundaries:
   - `#[derive(Clone, PartialEq, Eq)] pub struct LicenseState { pub record: LicenseRecord, pub events: Vec<LicenseEvent>, pub devices: Vec<Device>, pub certificate_sha256: Option<[u8; 32]> }`: rustdoc: what `render_status` (events), the admin status view (devices) and rendering (record) need. `Debug` shows the record's `Debug`, the number of events and of devices.
   - Private reads, each with constant SQL bound by licence id: `events_of(tx, id) -> Vec<LicenseEvent>` (`SELECT event_type, device_id, device_name, occurred_at FROM events WHERE license_id = $1 ORDER BY id`; `ClientValue::new` on stored values, `EventType` from its name; anything else `CorruptValue`), `devices_of(tx, id) -> Vec<Device>` (`ORDER BY first_registered, device_id`), `registrations(tx, id, device_id) -> Registrations` (`SELECT count(*)`, an `i64`: negative → `CorruptValue { column: "devices.count" }`, above `u32::MAX` → `u32::MAX` with `u32::try_from(..).unwrap_or(u32::MAX)`, which is still over any cap; then whether a row with that `device_id` exists).
   - Private `async fn apply(&self, id: &LicenseId, device: Option<&ClientValue>, decide: impl FnOnce(&LicenseRecord, Registrations) -> Result<Transition, Refusal>) -> Result<LicenseState, StoreError>`:
     1. `begin_write`; `license::load_license(&mut tx, &self.keys, id, true)` → `LicenseNotFound` when absent (rolled back);
     2. `Registrations` from `registrations(..)` when `device` is given, else the default;
     3. `decide(&stored.record, registrations)`; `Err(refusal)` → roll back, `StoreError::Refused(refusal)`;
     4. when `changed`: `license::update_license(&mut tx, &transition.record, stored.record.version)`; the new device, if any, `INSERT INTO devices (license_id, device_id, device_name, first_registered) VALUES (…)`; the event, if any, `INSERT INTO events (license_id, event_type, device_id, device_name, occurred_at) VALUES (…)`;
     5. read events and devices in the same transaction, commit, return the state with `transition.record`.
   - `impl Store`, each with rustdoc naming the LSD section and the refusal types:
     - `pub async fn license_state(&self, id: &LicenseId) -> Result<Option<LicenseState>, StoreError>` (no lock; `license::load_license`, `events_of` and `devices_of` in one `begin_read` transaction, plan E17, so the record, its events and devices are one state; for the Status Document, the admin view and the fresh licence).
     - `pub async fn register(&self, id: &LicenseId, device_id: ClientValue, device_name: ClientValue, policy: Policy, now: Timestamp) -> Result<LicenseState, StoreError>` → `apply(id, Some(&device_id), |record, registrations| transition::register(record, device_id.clone(), device_name.clone(), registrations, policy, now))`.
     - `pub async fn renew(&self, id: &LicenseId, request: &RenewRequest, now: Timestamp) -> Result<LicenseState, StoreError>`.
     - `pub async fn return_license(&self, id: &LicenseId, client: Client, now: Timestamp) -> Result<LicenseState, StoreError>`.
     - `pub async fn revoke(&self, id: &LicenseId, now: Timestamp) -> Result<LicenseState, StoreError>` and `pub async fn cancel(&self, id: &LicenseId, now: Timestamp) -> Result<LicenseState, StoreError>`.
     Rustdoc of the five: `StoreError::Refused` carries the LSD problem or the 409 of the transition; `LicenseNotFound` is answered as record 0014 says (`Interaction::not_found` on an interaction, 404 on the admin API); a refused transition writes nothing.
3. `docs/crates/lcp-store.md`, `## Transitions`: the steps of `apply`, what each operation writes, the lock on each engine, the errors, `LicenseState`, and what the concurrency tests show.

## Tests

New, every test on both engines (`on_both_engines!`), licences from `tests/common/licensing.rs`; times are passed explicitly, so a test can act in the past:
- `tests/transitions.rs`:
  - `lifecycle_rows`: register a new device → `status = 'active'`, one `devices` row, one `register` event with its `id` and `name`, `version = 2`; register it again → no new row or event, `version = 3`; renew without `end` → `rights_end` + 7 days, `updated = now`, one `renew` event; return → `status = 'returned'`, `rights_end = ended_at = updated = now`, one `return` event; `license_state` gives the events in that order and equals what the last call returned; reading the row through `raw()` agrees.
  - `expired_while_stored_active` (AC1): an issued loan registered, then its `rights_end` set to yesterday through `raw()` (stored `active`): register → `Refused(Interaction(Registration))`, renew → `Refused(Interaction(Renew))`, return → `Refused(Interaction(ReturnExpired))`, revoke and cancel → `Refused(Conflict)`; the row's `version`, `status` and the event count are unchanged after each.
  - `admin_actions`: revoke of a `ready` loan → `cancelled` with a `cancel` event; of a loan made `active` by registering a device first → `revoked` with a `revoke` event and `rights_end = now`; revoke again → success, same `version`, no new event; cancel of `active` → `Refused(Conflict)`; revoke of a purchase made `active` by a registration gives it `rights_end = now`; an admin renew (`beyond_maximum`) past the maximum raises `max_end` in the row.
  - `refusals_write_nothing`: renew of a purchase, return of a returned loan, and a registration over the cap leave `version`, `status_updated` and the event count as they were.
  - `unknown_licence`: each of the five on a generated `LicenseId` never issued → `LicenseNotFound`; `license_state` → `None`.
- `tests/concurrency.rs` (AC3, AC4), every task over a clone of the store, all spawned before any is awaited, with `Policy { max_devices: 3 }`; assertions hold in every interleaving:
  - `registrations_respect_the_cap`: ten distinct devices at once → exactly three succeed, seven `Refused(Interaction(Registration))`; three `devices` rows, three `register` events, `version = 4`, status `active`.
  - `one_device_twice`: eight registrations of one device at once → all succeed; one `devices` row, one `register` event, `version = 9`.
  - `renewals_stop_at_the_maximum`: eight renewals without `end` at once on the sample loan (end now + 14 d, maximum now + 40 d, period 7 d) → four succeed and four are `Refused(Interaction(Renew))`; `rights_end` is the maximum; four `renew` events; `version = 5`.
  - `return_against_renewals`: a device is registered first, so the loan is `active` (`version = 2`); then one return and six renewals at once → final `returned` with `rights_end = ended_at`; one `return` event; every renewal is either successful (its event precedes the `return` event) or `Refused(Interaction(Renew))`; `version` is 2 plus the number of successful calls (the return and the renewals that succeeded).
  - `reads_are_one_state` (plan E17): a device is registered first (`active`, one event, `version = 2`); one return and twenty `license_state` calls at once: every state read is either `active` with one event and `version = 2`, or `returned` with two events (the last `return`) and `version = 3`, never a mix.
  - `revoke_against_registrations`: one revoke and five registrations of distinct devices at once on a `ready` loan → exactly one `cancel` or `revoke` event; `cancelled` with no device, or `revoked` with at least one device whose `register` events all precede the `revoke` event.

Run (affected only):
- `docker ps` first
- `cargo test -p lcp-store`

## Docs

- `docs/crates/lcp-store.md`: `## Transitions`.

## Flags

Public crate API change (`lcp_store::transition`). Runs Docker.

## Manual checks

None.

## Notes

- The closure passed to `apply` is called once, inside the transaction, without any `.await` in it: it is the pure function.
- Never decide a status in the store: call `lcp_license::transition` and write what it returns.
- Event order is the `events.id` order; every event of a licence is inserted under its row lock, so that order is the order of the transitions.
- On SQLite every `BEGIN IMMEDIATE` waits up to the busy timeout (5 s); the concurrency tests use at most eleven tasks, well inside it.

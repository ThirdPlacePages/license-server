# 06: lcp-license: rendering the Status Document

After: 01

## Goal

Fill `lcp_license::status_document`: render the Status Document of a record at a time, with its events, through `lcp_protocol::status::NewStatusDocument`, holding the derived status, its message, both `updated` timestamps, exactly the links the status offers and `potential_rights.end` when a renewal is offered.

## Acceptance criteria

- AC2: "A Status Document in each status validates against the Readium schema and offers exactly the links of record 0014."
- AC9: `StatusSettings` and `StatusError` show no licence id in `Debug` or messages.
- Proposal, Behaviour: "The Status Document is rendered from the record as record 0014, Status Document content, says, with the links the status offers."

## Specification

- LSD 1.0 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lsd/latest.md`) §2.1 (line 123) media type; §2.2 (line 137) `id`, `status`, `message`; §2.3 (line 149) statuses; §2.4 (line 163) `updated.license`, `updated.status`; §2.5 (line 172) links, at least one `license` (LSD-2.5-8), not templated (LSD-2.5-9); §2.6 (line 193) `potential_rights.end`; §2.7 (line 203) events, ordered (LSD-2.7-2); §3.3 to §3.5 the `register`, `return` and `renew` links, templated, typed with the Status Document media type (examples at lines 296, 345, 408).
- Readium status schema, `crates/lcp-protocol/tests/fixtures/readium/schema/status.schema.json` (identical to `schema/status.schema.json` of lcp-specs `812dd91`): `id`, `status`, `message`, `updated` with both members, `links` with a `license` link; dates in `date-time` format.
- Record 0014, Status Document content (OD-43, OD-53, OD-61) and Statuses and time (OD-42, OD-52); Profiles: with one enabled profile, one `license` link without `profile` (second profile links are out of scope, proposal).
- Record 0021, Status Document: link order, URLs from the base, events oldest first, one English message per status.

## Files

Owns:
- `crates/lcp-license/src/status_document.rs`: replace the one-line stub of 01
- `crates/lcp-license/tests/status_document.rs`: create
- `docs/crates/lcp-license.md`: modify, the line under `## Status Document` only

Must not touch:
- `crates/lcp-license/src/{lib,lifecycle}.rs`, `tests/lifecycle_common/mod.rs`, record 0021: section 01.
- `src/transition.rs`, `src/interaction.rs` and their tests: sections 04 and 05, in parallel.
- `Cargo.toml` files, `Cargo.lock`.

## Steps

1. Read on the tip: `crates/lcp-license/src/{lifecycle,record}.rs`, `crates/lcp-protocol/src/status/{mod,build}.rs` (`NewStatusDocument`, `NewEvent`, what `build` refuses), `crates/lcp-protocol/src/link.rs` (`NewLink`, `LinkRelation::{License, Register, Renew, Return}`), `crates/lcp-protocol/tests/status_build.rs` (how links are built there), `tests/lifecycle_common/mod.rs`, record 0021.
2. `src/status_document.rs`, `//!` doc citing LSD §2 and records 0014, 0021:
   - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct StatusSettings { pub base_url: String }`: rustdoc: the public base URL of the reader-facing routes, such as `https://lcp.example.org`, without the routes; a trailing `/` is ignored. (`Debug` may show it: it holds no licence id.)
   - `pub fn status_url_template(settings: &StatusSettings) -> String`: `{base}/lsd/{license_id}`, with `{license_id}` literally (`lcp_license::issue::LICENSE_ID_PLACEHOLDER`), the value for `IssueSettings::status_url`, so the licence's `status` link and the Status Document's links come from one base (record 0021, Status Document).
   - `pub fn status_message(status: Status) -> &'static str`, the one place the English text lives (record 0014, OD-61): `ready` "The license is ready to be used."; `active` "The license is active."; `revoked` "The license has been revoked by its provider."; `returned` "The license has been returned."; `cancelled` "The license has been cancelled."; `expired` "The license has expired.".
   - `pub fn render_status(record: &LicenseRecord, events: &[LicenseEvent], settings: &StatusSettings, now: Timestamp) -> Result<StatusDocument, StatusError>`: `status = lifecycle::status_at(record, now)`, `offers = lifecycle::offers(record, now)`, `base = settings.base_url.trim_end_matches('/')`, `id = record.id.as_str()`; links in this order, each built with `NewLink::new(rel, href)` and its members set:
     - `License`, `{base}/licenses/{id}`, `media_type: Some(LICENSE_MEDIA_TYPE)`, not templated;
     - when `offers.register`: `Register`, `{base}/lsd/{id}/register{?id,name}`, `media_type: Some(STATUS_MEDIA_TYPE)`, `templated: true`;
     - when `offers.renew`: `Renew`, `{base}/lsd/{id}/renew{?end,id,name}`, the same;
     - when `offers.return_license`: `Return`, `{base}/lsd/{id}/return{?id,name}`, the same.
     Then `NewStatusDocument { id, status, message: status_message(status).to_owned(), updated_license: lifecycle::license_updated(record), updated_status: lifecycle::status_updated_at(record, now), links, potential_rights_end: lifecycle::potential_end(record, now), events }` with each event as `NewEvent { event_type, timestamp, id: client.id as string, name: client.name as string }` in the order given, and `.build()`. Rustdoc: `events` are the licence's stored events, oldest first; the caller serves `StatusDocument::to_json_bytes()` with `STATUS_MEDIA_TYPE`.
   - `#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum StatusError { Build(#[from] BuildError) }`: a base URL that makes an `href` not a URI is reported by the builder, which names the field only.
3. `docs/crates/lcp-license.md`, `## Status Document`: replace "Filled when built." with: inputs, the members and where each comes from, the links per status (a table), `potential_rights`, events, messages; records 0014, 0021.

## Tests

New, `crates/lcp-license/tests/status_document.rs` (header of `docs/testing.md`; `mod common; mod lifecycle_common;`), with `settings = StatusSettings { base_url: "https://lcp.example.org".into() }`:
- `valid_in_every_status` (AC2): for each of `lifecycle_common::STAGES`, for the loan and the purchase, `render_status(..)?.to_json_bytes()` is valid for `status_schema()` and its `status` member is the expected one (`ExpiredReady` and `ExpiredActive` both `expired`).
- `links_per_status` (AC2): the `(rel, href, type, templated)` of the links, read back with `serde_json`, are exactly, in order: loan `Ready` and `Active`: `license`, `register`, `renew`, `return`; the same loan with `rights.end == max_end`: `license`, `register`, `return`; purchase `Ready` and `Active`: `license`, `register`; every other stage, loan or purchase: `license` only. The `license` href is `https://lcp.example.org/licenses/<id>` with the License Document type and no `templated`; `register`, `renew`, `return` hrefs end in `/lsd/<id>/register{?id,name}`, `/renew{?end,id,name}`, `/return{?id,name}`, typed exactly `application/vnd.readium.license.status.v1.0+json`, `templated: true` (written by hand from LSD §3 and record 0021).
- `members`: `id` is the licence id; `message` is `status_message(status)`; `updated.license` is `issued` until `updated` is set, then `updated`; `updated.status` is `status_updated`, and `rights.end` for the expired stages; `potential_rights.end` is `max_end` exactly when `renew` is offered and the member is absent otherwise; no `events` member with no events.
- `events_in_order`: three events (register with id and name, renew with neither, return with only `id`) appear in the given order with `type`, `timestamp`, and `id` and `name` only where given; the document still validates.
- `base_url`: `status_url_template` of `https://lcp.example.org/` is `https://lcp.example.org/lsd/{license_id}`, and with the id expanded it is the `register` href without `/register{?id,name}`; a trailing `/` gives the same document; a base `not a uri` → `StatusError::Build(..)`.
- `debug_redacts` (AC9): `Debug` of the returned `StatusDocument` and of a `StatusError` holds neither the licence id nor a device value of the events.

Run (affected only):
- `cargo test -p lcp-license`

## Docs

- `docs/crates/lcp-license.md`: `## Status Document`.

## Flags

Public crate API change (`lcp_license::status_document`). Protocol behaviour settled by records 0014 and 0021; nothing new.

## Manual checks

None.

## Notes

- `NewStatusDocument::build` already refuses a `register` or `return` link that is not templated, a `length` or `hash` on a link, and duplicate links; do not repeat those checks.
- The `license` link carries no `profile` while one profile is enabled (record 0014); `?profile=` links come with the second profile.

# 09: lcp-api: admin licence operations, the full flow over HTTP and the log check

After: 08

## Goal

Add the licence operations to the admin router and the OpenAPI document (issue, get, list, document, status, renew, return, revoke, cancel) and the erasure of a user's data, then prove the whole flow over HTTP on both listeners and that its logs hold no secret, licence id or personal data.

## Acceptance criteria

- AC1: "Every admin operation works over HTTP and from the CLI through the same service method, on both databases." Here: the licence operations over HTTP.
- AC2: "Over HTTP: issue, fetch status, register, renew, fetch the fresh licence, return; statuses, problem types and schemas are right and the licences verify."
- AC5: "The committed OpenAPI document matches the server." Here: regenerated with the licence routes.
- AC8: "A test reads the logs of a full flow and finds no licence id, User Key, Content Key, token or user data."

## Specification

- Architecture proposal, Admin API (proposal D1) and record 0027 (08): `POST /admin/v1/licenses` (publication id, `kind`, User Key, `text_hint`, hint URL, `user` with `id`, optional `name`, `email` and which to leave in clear, `print`, `copy`, for a loan `start`, `end` and renewal limits, optional `reference`) → `201` with the signed License Document (`application/vnd.readium.lcp.license.v1.0+json`, LCP-3.2-4) and its id, `200` with the existing licence on a matching repeat of `reference`, `409` on another, `409` on a withdrawn publication; `GET /admin/v1/licenses/{id}`, `?reference=`, `?user=&publication=&status=`; `GET …/{id}/document`; `GET …/{id}/status` (the Status Document as a reader gets it, plus the stored devices); `POST …/{id}/renew` (`end` or none; beyond the maximum when the operator asks), `…/return`, `…/revoke`, `…/cancel`.
- Record 0012 (AMB-CRY-8): the User Key is 32 bytes as hex or Base64; any other length is refused.
- Record 0011 and record 0015: `user.name` and `user.email` encrypted by default, either left in clear on request; record 0010: a string with U+0000 to U+001F, U+2028 or U+2029 is refused with `400` naming the field.
- Record 0015 and the architecture proposal, Zeroising: no request or response body of admin routes is logged (they carry User Keys); the licence id is never logged.

## Files

Owns:
- `crates/lcp-api/src/admin/licences.rs`: replace 08's empty `routes()`
- `crates/lcp-api/openapi.json`: regenerated
- `crates/lcp-api/tests/admin_licences.rs`, `tests/flow.rs`: create
- `docs/crates/lcp-api.md`: modify, the line under `### Licences`

Must not touch:
- `crates/lcp-api/src/admin/{mod,auth,dto,publications}.rs`, `src/openapi.rs`, 06's files: a missing shared piece (a problem kind, a DTO used by both) is defined in `licences.rs`; a change to 08's files is reported.
- `crates/lcp-service/**`, `docs/decisions/0027-admin-api-contract.md` (08 wrote it from this plan; a difference found is reported).

## Steps

1. Read the 08 code (`dto.rs`, `auth.rs`, `admin_problem`, the `routes!` pattern), the `lcp-service` licence and lifecycle APIs (04, 05) and record 0027.
2. DTOs in `licences.rs` (`serde`, `ToSchema`, `deny_unknown_fields` on requests):
   ```text
   IssueLicenseJson { publication_id: String, kind: "purchase" | "loan", user_key: SecretString, text_hint: String, hint_url: String,
                      user: UserJson { id?, name?, email?, clear?: ["name" | "email"] },
                      rights?: { print?: u64, copy?: u64, start?: RFC 3339, end?: RFC 3339 },
                      renewal?: { max_end: RFC 3339, period_days: u32 },   // required for a loan, refused for a purchase
                      reference?: String }
   LicenseJson { id, publication_id, reference?, kind, status, issued, updated?, status_updated, ended_at?,
                 rights: { print?, copy?, start?, end? }, renewal?: { max_end, period_days },
                 user: { id?, name? (only when in clear), email? (only when in clear), encrypted: ["name" | "email"] },
                 devices?: u64, certificate_sha256?: hex, version: u64 }
   LicensePage { items: [LicenseJson], next? }
   LicenseListQuery { reference?, user?, publication?, status?, after?, limit? }
   ErasureJson { licences, cleared, devices, events }
   AdminStatusJson { status_document: object, devices: [{ id, name, first_registered }] }
   RenewJson { end?: RFC 3339, beyond_maximum?: bool }
   ```
   - `SecretString` wraps `zeroize::Zeroizing<String>`, deserialises from a JSON string, has a `Debug` that prints `<redacted>` and no `Serialize`; its OpenAPI schema is a string. `user_key` is 64 hex digits (`UserKey::from_hex`) or Base64 (`UserKey::from_base64`); anything else is `validation` on `user_key`.
   - Dates are parsed with `lcp_protocol::timestamp::parse_rfc3339` and `Timestamp::from_datetime`; a refusal is `validation` on the field (`rights.start`, `rights.end`, `renewal.max_end`, `end`). `period_days` 1 to 36 500 becomes `time::Duration::days`. `status` is one of the six LSD statuses.
   - The shape checks (a loan without `renewal`, a purchase with it) are `validation` here; every rule of issuing is the service's.
   - `devices` and `certificate_sha256` are filled from `LicenseView.state`; list items leave them out (the store's list returns records only).
   - `status_document` embeds the Status Document's bytes parsed with `serde_json::from_slice::<serde_json::Value>` (they are ours and valid).
3. Handlers with `#[utoipa::path]` (tag `licences`, bearer security, every answer and problem), each one service call:
   - `POST /licenses` → `issue_license`; `201` (`created`) or `200`, body the licence bytes with `LICENSE_MEDIA_TYPE`, `Location: /admin/v1/licenses/{id}`, `Cache-Control: no-store`. In OpenAPI the body is `application/vnd.readium.lcp.license.v1.0+json`, described as a License Document (LCP §3).
   - `GET /licenses/{id}` → `license`; `GET /licenses` → `license_by_reference` (a page of zero or one) when `reference` is given, else `list_licenses(LicenseFilter { user_id: user, publication_id: publication, status }, after, limit)`.
   - `GET /licenses/{id}/document` → `license_document`; the licence media type.
   - `GET /licenses/{id}/status` → `license_status` → `AdminStatusJson`.
   - `POST /licenses/{id}/renew` with `Option<Json<RenewJson>>` (probed in `axum` 0.8.9: `None` when no `Content-Type`; a non-JSON type is a rejection) → `admin_renew`; `…/return` → `admin_return`; `…/revoke` → `revoke`; `…/cancel` → `cancel`; each `200` with `LicenseJson`.
   - `POST /users/{id}/erase` (tag `users`) → `erase_user`; `200` with `ErasureJson`. It lives in `licences.rs`'s `routes()`, so 08's router needs no change.
   - A `RenderedDocument` with `credential: UpdatedOnly` or `retired: true` is logged as 06 does on the reader route (version and fingerprint, never the id).
4. Run `.agents/scripts/regen-openapi.sh` and commit `crates/lcp-api/openapi.json`.
5. `docs/crates/lcp-api.md`, `### Licences`: each operation with its request, answers and problems, an example `curl` for issuing a loan (the User Key read from a file: `--data @request.json`, never on the command line).

## Tests

New:
- `crates/lcp-api/tests/admin_licences.rs`, on both engines:
  - `issue_and_repeat` (AC1): issue a loan → 201, `Location`, licence media type, valid against `license.schema.json`, verifies against the chain's root with the key check; the same `reference`, publication and user → 200, the same id; another user → 409 `conflict`; a withdrawn publication → 409; a purchase with `name` in clear → `user.name` in the licence in clear and absent from `user.encrypted`.
  - `issue_validation`: `user_key` of 31 bytes, of 33, not hex or Base64 → 400 on `user_key`; a tab in `user.name` → 400 naming `user.name`; a loan without `renewal`, a purchase with it, `rights.end` not RFC 3339, `max_end` before `end` → 400 with the field; an unknown member → 400; a body of 70 KiB → 413 `body-too-large`; no body detail or log line holds the submitted User Key.
  - `read_operations`: `GET` by id and by `reference`, list by `user`, `publication` and `status` (`ready` then `active` after a registration through the reader router), paging with `next`; `document` → the licence bytes; `status` → the Status Document and one device after a registration.
  - `erase_user_route`: `POST /admin/v1/users/{id}/erase` without a token → 401; with one, after a returned loan → 200 with the counts, and `GET /admin/v1/licenses/{id}` of that loan shows no user id; an id of 300 characters → 400 `validation`.
  - `transitions_and_codes`: `renew` with no body → end + 7 days; with `end` in the past → 400 on `end`; with `beyond_maximum` → past the maximum; `return` → `returned`; `return` again → 409 naming `return/already`; `revoke` of an active loan → `revoked`, again → 200 unchanged; `cancel` of an active loan → 409; `cancel` of a ready one → `cancelled`; unknown and malformed ids → 404 `not-found`; every refusal `application/problem+json`.
- `crates/lcp-api/tests/flow.rs`, on both engines:
  - `full_flow_over_http` (AC2): with only HTTP calls: upload an EPUB (admin), issue a loan (admin), `GET /lsd/{id}` (reader: `ready`, status media type, valid against the status schema, the links of record 0014), `POST register` (`active`), `PUT renew` (end moved, `updated.license` later), `GET /licenses/{id}` (verifies, `updated` equals the Status Document's `updated.license`, the `publication` link's `hash` and `length` equal the bytes `GET /publications/{publication_id}` serves, SHA-256 with `sha2`), `PUT return` (`returned`), `PUT return` again (403 `…/return/already`), `PUT renew` (400 `…/renew`); the admin `status` shows the device.
  - `logs_of_a_full_flow_hold_no_secret` (AC8; `#[tokio::test(flavor = "current_thread")]`, since 06's capture is thread-local): run `full_flow_over_http` under 06's `capture_logs` and call `lcp_api::serve::log_start` with the test's configuration and readiness inside the capture; the captured bytes contain none of: the licence id, the publication's Content Key in hex and Base64 (read with `Store::publication_content_key` through a second store opened with the test's KEK), the User Key in hex and Base64, the passphrase, the admin token, the user id, name and email, the device id and name, the query strings sent; they do contain the route templates `/lsd/{license_id}/register` and `/admin/v1/licenses`.
- `crates/lcp-api/tests/openapi.rs` (08's) passes after step 4.

Run (affected only):
- `cargo fmt -p lcp-api`
- `cargo clippy -p lcp-api --all-targets -- -D warnings`
- `.agents/scripts/regen-openapi.sh`
- `cargo test -p lcp-api`

## Docs

- `docs/crates/lcp-api.md`: `### Licences`.

## Flags

HTTP contract change: regenerate the OpenAPI snapshot. PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- `user.id` is the operator's opaque id but still personal data in logs: the AC8 test covers it.

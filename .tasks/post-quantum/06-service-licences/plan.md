# 06: Hybrid licences, status links and the profile query in the service

After: 04-license-verify, 05-service-config

## Goal

With the experimental profile enabled, the service renders the hybrid licence (with the credential order of record 0025 and the cache of record 0010), lists it as the second `license` link of the Status Document, reader and admin views alike, and serves it for the exact `?profile=` query; and migration tests show what happens to licences when the profile is turned on and off.

## Acceptance criteria

- AC1: "A default build and default settings expose nothing of the profile, and legacy licences and Status Documents are byte for byte what they were."
- AC2: "Enabled, a licence of the experimental profile is issued, listed second and served for `?profile=`, on PostgreSQL and SQLite." Here: the service half; 07 adds HTTP.
- Proposal, Behaviour: "A licence issued before the profile was enabled keeps its bytes and gets the second link only if it holds the profile's values." "Asking for an unknown or disabled profile is refused with a problem response."
- Proposal, Scope: "Migration tests".

## Specification

- Record 0014, Profiles, and the Profile Upgrade note: link order, `profile` members, `/licenses/{license_id}?profile=<URI>`.
- Record 0010, Rendered-licence cache; record 0025: active credentials first, then retired ones that cover the licence; `NoValidCredential` → 503.
- Record 0014 (OD-50): an unknown licence is 404 `about:blank`; plan E5: with a further profile enabled, a query holding `profile=` that is not an advertised one is the same 404.
- Record 0028 (01).

## Files

Owns:
- `crates/lcp-service/src/licences.rs`, `lifecycle.rs`: modify
- `crates/lcp-service/tests/experimental.rs`: create (`#![cfg(feature = "experimental-pq")]`)
- `crates/lcp-service/tests/common/mod.rs`: modify, append at its end
- `docs/crates/lcp-service.md`: modify, the line under `### Licences and status`

Must not touch:
- `crates/lcp-service/src/{settings,config,service}.rs`: 05 (if `further_profiles` or `ml_dsa_key` is missing, stop and report).
- `crates/lcp-store/**`, `crates/lcp-license/**`, `Cargo.toml`, `Cargo.lock`.

## Steps

1. Read record 0028, `crates/lcp-service/src/{service,licences,lifecycle,error}.rs`, `tests/common/mod.rs`, `tests/licences.rs`, `tests/rotation.rs`, `tests/lifecycle.rs`, `crates/lcp-license/src/{render,status_document,verify}.rs`.
2. `licences.rs`:
   - The private render step takes the profile: for `EXPERIMENTAL_HYBRID_PROFILE_URI` (feature) it calls `render_hybrid_license(&record, creds, key)` with `self.ml_dsa_key()`, active credentials first and retired ones on `NoValidCredential`, exactly as the legacy path does (share the code: pass the render function or match on the profile in one place); any other profile goes through `render_license` as today. The cache key is unchanged (licence id, profile, `version`); fingerprint recording is unchanged.
   - Feature only: `pub async fn fresh_license_query(&self, id: &str, query: Option<&str>) -> Result<RenderedDocument, ReaderError>` (record 0028, Offering it, reading of the proposal's "disabled profile refused"):
     - `self.further_profiles()` empty (setting off): `self.fresh_license(id)`, unchanged; the query is ignored, as in the default build.
     - Otherwise, a query that does not contain `profile=` (none, empty, or other parameters only) is ignored: `fresh_license(id)`.
     - A query containing `profile=` is judged: equal to `profile_query(default)` → the default; equal to `profile_query(p)` for `p` in `further_profiles()` with `record.material(p)` present → `p`; anything else → `not_found()`. The id is parsed and the state loaded as `fresh_license` does (malformed or unknown → `not_found()`, no lookup for a malformed id). Render as above.
   - Feature only: `pub async fn license_document_in(&self, id: &str, profile: &str) -> Result<RenderedDocument, AdminError>` for the CLI and tests: the default or an enabled further profile with material, else `AdminError::NotFound { License }` (or the nearest existing variant).
3. `lifecycle.rs`: one private helper, `fn status_bytes(&self, state, now) -> Result<.., StatusError>`, calls `render_status_with_profiles(.., self.further_profiles(), now)`, and every place that renders a Status Document goes through it: `status_document` (reader), `license_status` (admin), and the Status Documents returned by `register`, `renew` and `return_license` (reader) and by the admin renew, return, revoke and cancel if they return one. `grep -n "render_status" crates/lcp-service/src` afterwards shows only the helper. Without the feature, or with the setting off, the list is empty and the bytes are those of `render_status`.
4. `tests/common/mod.rs`, appended (feature): a `TestService` constructor with the experimental profile on (the 05 helpers) and one reopening the same database and storage with it off or on, so a test can switch between them; a `verify_hybrid` helper (`verify_hybrid_license` with the chain's root, the User Key, `Profiles` with `BasicProfile` and `HybridProfile`, the key's `MlDsaPublicKey`).
5. Docs: `docs/crates/lcp-service.md` `### Licences and status`: what changes with the profile on, the query rule, the migration behaviour.

## Tests

New, `tests/experimental.rs` (feature), every test on both engines (`on_both_engines!`):
- `issues_lists_and_serves` (AC2): issue a loan with the profile on; `status_document` validates against `status.schema.json`; its `license` links are, in order, `/licenses/<id>` with `profile` the basic URI and `/licenses/<id>?profile=<experimental URI>` with the experimental `profile` and the License Document type; `fresh_license_query(id, Some(that query))` gives a licence valid against `license.schema.json` whose `verify_hybrid` report is valid with the key check; the admin `license_status` shows the same links.
- `legacy_bytes_unchanged` (AC1): `fresh_license(id)` with the profile on and, after reopening with it off, `fresh_license(id)` give identical bytes, and both equal `render_license(&record, BASIC_PROFILE_URI, ..)` of the stored record.
- `turned_on_later` (migration): a licence issued with the profile off; reopened with it on: its legacy bytes unchanged; its Status Document has the first link with `profile` and no second link; `fresh_license_query` with the experimental query → 404 `about:blank`.
- `turned_off_later` (migration): a licence issued with it on; reopened with it off: the Status Document equals what `render_status` gives (one link, no `profile`); `fresh_license_query` with the experimental query → the legacy bytes (query ignored with the setting off); the stored record still holds both materials and reads without error; reopened on again → the second link is back and the licence verifies.
- `every_status_response_lists_both` (step 3): the Status Documents returned by `register`, `renew` and `return_license`, and by the admin `license_status`, carry the same two `license` links as `status_document`.
- `queries` (hostile input): `None`, `Some("")`, `x=1`, the default profile's query → the legacy bytes; `profile=` alone, the experimental URI with a trailing `/`, upper-case `PROFILE=`, `profile=<URI>&profile=<URI>`, `profile=<URI>&x=1`, percent-encoded `profile=https%3A%2F%2F…`, 8 KiB of `a`, a NUL byte → 404 `about:blank`; a malformed licence id with the experimental query → 404 without a lookup.
- `renewed_hybrid_licence`: after `renew`, the experimental licence is rendered again with the new `updated` (a new `version`, not the cached entry) and verifies.
- `retired_credential_signs_hybrid` (record 0025): as `rotation.rs` `retired_credential_signs_what_it_covers`, for the experimental profile: `retired: true`, verifies at `issued`.
- `cache_keys_by_profile`: the legacy and the experimental document of one licence are cached apart; a second `fresh_license_query` is `cached: true` with the same bytes as the first.

Existing `tests/*.rs` pass unchanged with and without the feature.

Run (affected only), each as written and with `--features experimental-pq`:
- `cargo fmt -p lcp-service`
- `cargo clippy -p lcp-service --all-targets -- -D warnings`
- `cargo test -p lcp-service` (`docker ps` first; without Docker name the PostgreSQL tests not run)

## Docs

- `docs/crates/lcp-service.md`.

## Flags

Public crate API behind the feature. Product behaviour of record 0028 and record 0014. PostgreSQL tests need Docker. No migration.

## Manual checks

None.

## Notes

- Do not change `fresh_license` itself: the default build's reader route calls it and must stay as it is.

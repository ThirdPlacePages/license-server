# 03: Rendering a hybrid licence and the Profile Upgrade links

After: 02-crypto-hybrid

## Goal

Render a licence record in the experimental profile with the hybrid signature (`render_hybrid_license`, behind the feature), keep `render_license` from ever signing that profile with RSA alone, and let the Status Document offer further profiles as extra `license` links (`render_status_with_profiles`, no feature) while `render_status` stays byte for byte what it was.

## Acceptance criteria

- AC1: "…legacy licences and Status Documents are byte for byte what they were." Here: `render_status` and `render_license` give the same bytes as before; `render_status_with_profiles(.., &[], ..)` equals `render_status`.
- AC2: "Enabled, a licence of the experimental profile is issued, listed second and served for `?profile=`…" Here: the licence is rendered and the link listed second.
- Proposal, Behaviour: "A licence issued before the profile was enabled … gets the second link only if it holds the profile's values."

## Specification

- LCP §5.3, §5.4: the canonical form as worded (`CanonicalForm::Specification`) is what both halves sign; the licence carries the Provider Certificate (LCP-5.4-6). Record 0010, Signing credential: the RSA credential is chosen by `choose_credential`.
- Profile Upgrade note (`/Users/db/dev/tpp_drm_refs/lcp-specs/notes/lcp-profile-upgrade.md`, "Status Document Server" and the example `status.lsd`): one `license` link per profile, each with `profile` and the License Document type; "the first license will be fetched by legacy client implementations" (NOTE-PU-1).
- LSD 1.0 §2.5 (LSD-2.5-8, LSD-2.5-9): at least one `license` link, not templated.
- Record 0014, Profiles: with a second profile enabled the first link gets its `profile`, followed by one `license` link per further enabled profile for which the licence has material, URL `/licenses/{license_id}?profile=<URI>`; an experimental profile is never first.
- Record 0028 (01): layout, URIs, hedged signing.

## Files

Owns:
- `crates/lcp-license/src/render.rs`: modify
- `crates/lcp-license/src/status_document.rs`: modify
- `crates/lcp-license/tests/hybrid_render.rs`: create
- `crates/lcp-license/tests/status_profiles.rs`: create
- `crates/lcp-license/tests/render_default_build.rs`: create (`#![cfg(not(feature = "experimental-pq"))]`)
- `docs/crates/lcp-license.md`: modify, `## Rendering` and `## Status Document` only

Must not touch:
- `crates/lcp-license/src/verify.rs`, `docs/crates/lcp-license-verification.md`: 04.
- `crates/lcp-license/tests/common/mod.rs`, `tests/lifecycle_common/mod.rs`: use as they are; put a missing helper in the new test files.
- `Cargo.toml`, `Cargo.lock`.

## Steps

1. Read record 0028, `crates/lcp-license/src/{record,issue,render,status_document,lifecycle}.rs`, `tests/common/mod.rs`, `tests/lifecycle_common/mod.rs`, `tests/status_document.rs`, `crates/lcp-crypto/src/{hybrid,profile,ml_dsa}.rs`, `crates/lcp-protocol/src/link.rs` (`NewLink::profile`), `docs/crates/lcp-license.md`.
2. `src/render.rs`:
   - In every build (no feature), at the top of `render_license`: `profile == EXPERIMENTAL_HYBRID_PROFILE_URI` → `Err(RenderError::NeedsMlDsaKey)` (new variant, no `cfg`; message "the experimental profile is never signed with RSA alone"), so no build can write an RSA-only licence of the profile (record 0028). The rest of `render_license` is unchanged.
   - `#[cfg(feature = "experimental-pq")] pub fn render_hybrid_license(record: &LicenseRecord, credentials: &[SigningCredential], ml_dsa: &MlDsaSigningKey) -> Result<RenderedLicense, RenderError>`: `choose_credential` as `render_license`; `record.unsigned(EXPERIMENTAL_HYBRID_PROFILE_URI)?` (a record without that material is `RenderError::Record`); canonical bytes of `CanonicalForm::Specification`; `lcp_crypto::hybrid::sign_hybrid(credential, ml_dsa, &canonical)?`; `NewSignature { algorithm: HYBRID_SIGNATURE_URI, certificate: credential.certificate_der(), value }`; `RenderedLicense` as `render_license` fills it. Share the common steps with `render_license` through a private function taking the profile and a signing closure rather than copying them. Rustdoc: record 0028; the bytes differ at each call (hedged ML-DSA) while everything but `signature.value` is the same.
3. `src/status_document.rs` (no feature):
   - `pub fn profile_query(profile: &str) -> String`: `profile=<URI>`, the query of a further profile's licence URL (rustdoc: the reader route compares the raw query to it, plan E5 and record 0028).
   - `pub fn render_status_with_profiles(record: &LicenseRecord, events: &[LicenseEvent], settings: &StatusSettings, further_profiles: &[&str], now: Timestamp) -> Result<StatusDocument, StatusError>`: as `render_status`, except that when `further_profiles` is not empty the first `license` link gets `profile: record.default_profile()` and, right after it, for each URI of `further_profiles` (in order, skipping the default's URI and any URI without `record.material(uri)`), a `license` link `{base}/licenses/{id}?{profile_query(uri)}`, `media_type: LICENSE_MEDIA_TYPE`, `profile: Some(uri)`. A further URI holding a character outside `A-Z a-z 0-9 - . _ ~ : / @` → `StatusError::ProfileNotQuerySafe` (new variant; the message names no URI). `render_status` becomes a call with `&[]`.
   - Keep the `register`, `renew`, `return` links after all `license` links, as the note's example does.
4. `docs/crates/lcp-license.md`: under `## Rendering`, `render_hybrid_license` and the refusal in `render_license`; under `## Status Document`, the further-profile links with a short example.

## Tests

New:
- `crates/lcp-license/tests/status_profiles.rs` (no feature: generic code; a record with a second material is built by issuing with a `Profiles` holding `BasicProfile` and a test-only `UserKeyDerivation` with spec URI `https://profile.example/second`, `legacy: true`, `experimental: false`, the basic algorithms, defined in the test file):
  - `no_further_profile_is_unchanged` (AC1): for each stage of `lifecycle_common::STAGES`, `render_status_with_profiles(.., &[], ..)` and `render_status(..)` give equal `to_json_bytes()`, and the `license` link has no `profile`.
  - `further_profile_listed_second`: with the second URI, links are `license` (with the default `profile`, href `/licenses/<id>`), `license` (profile the second URI, href `/licenses/<id>?profile=https://profile.example/second`, the License Document type), then `register`, `renew`, `return` as before; valid against `status.schema.json`.
  - `no_link_without_material`: a record issued with `BasicProfile` alone and `further_profiles` naming the second URI → one `license` link (with its `profile`), no second link.
  - `unsafe_profile_uri_refused`: a further URI with a space, `&`, `#`, `%` or `?` → `ProfileNotQuerySafe`.
- `crates/lcp-license/tests/render_default_build.rs` (no feature): a record whose material names the experimental profile URI (built by hand from an issued basic record, its material copied with `profile` changed) → `render_license(.., EXPERIMENTAL_HYBRID_PROFILE_URI, ..)` is `NeedsMlDsaKey`.
- `crates/lcp-license/tests/hybrid_render.rs`, `#![cfg(feature = "experimental-pq")]`, issuing with `Profiles` holding `BasicProfile` and `HybridProfile`:
  - `renders_a_hybrid_licence` (AC2): valid against `license.schema.json`; `encryption.profile` is the experimental URI; `signature.algorithm` is `HYBRID_SIGNATURE_URI`; the Base64-decoded value splits by hand into 3309 bytes that verify with the key's `MlDsaPublicKey` over the canonical form computed by the independent canonicaliser of `tests/common/mod.rs`, and the rest that verifies with `aws-lc-rs` RSA and the certificate's key read by `x509-cert` (as the existing render tests do).
  - `legacy_bytes_unchanged` (AC1): `render_license(&record, BASIC_PROFILE_URI, ..)` of a record issued with both profiles, and of the same record with the hybrid material removed from `materials`, are identical bytes (the hybrid material changes nothing of the legacy licence).
  - `refuses_rsa_only_for_the_profile`: `render_license(record, EXPERIMENTAL_HYBRID_PROFILE_URI, ..)` → `NeedsMlDsaKey`.
  - `hedged_but_stable_elsewhere`: two renderings differ only in `signature.value` (compare the parsed documents without it).
  - `needs_material`: a record without hybrid material → `RenderError::Record(_)`.
  - `credential_choice_applies`: with a credential valid only at `updated`, the choice is `UpdatedOnly`, as for `render_license`.

The existing `tests/render.rs` and `tests/status_document.rs` pass unchanged with and without the feature.

Run (affected only), each as written and with `--features experimental-pq`:
- `cargo fmt -p lcp-license`
- `cargo clippy -p lcp-license --all-targets -- -D warnings`
- `cargo test -p lcp-license`

## Docs

- `docs/crates/lcp-license.md`: `## Rendering`, `## Status Document`.

## Flags

Public crate API: `render_hybrid_license` (feature), `render_status_with_profiles`, `profile_query`, two error variants. Protocol behaviour from record 0014 and the Profile Upgrade note.

## Manual checks

None.

## Notes

- `RenderError` and `StatusError` are `#[non_exhaustive]`; a `cfg` variant is fine.
- The test-only second profile must not be marked experimental: it exercises the generic link code, not the hybrid one.

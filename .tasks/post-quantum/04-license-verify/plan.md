# 04: Verifying a hybrid licence

After: 03-license-render-status

## Goal

Add `verify_hybrid_license`, behind the feature: every check of `verify_license`, plus the ML-DSA half against the caller's pinned ML-DSA public keys, reported apart, with the rules of record 0028 for a licence whose profile and signature algorithm do not agree.

## Acceptance criteria

- AC3: "Verification fails when either signature is altered, missing or made with another key, each with a test."
- Proposal, Behaviour: "`lcp verify` reports each of the two signatures. A licence with either missing or wrong is invalid." Here: the report the CLI (07) prints.

## Specification

- Record 0010, What our tools verify, and record 0019: the checks and their outcomes, unchanged for the RSA half and the certificate, except the profile rule of step 3.
- LCP-3.8-3: `signature/algorithm` must match the profile. Record 0028: a licence of the experimental profile whose algorithm is not the hybrid one, or a hybrid signature in another profile, is invalid; only the canonical form as worded is tried for a hybrid licence; trust in ML-DSA comes only from the keys the caller gives.

## Files

Owns:
- `crates/lcp-license/src/verify.rs`: modify
- `crates/lcp-license/tests/hybrid_verify.rs`: create
- `crates/lcp-license/tests/verify_default_build.rs`: create (`#![cfg(not(feature = "experimental-pq"))]`)
- `docs/crates/lcp-license-verification.md`: modify, `## Experimental hybrid profile`
- `docs/crates/lcp-license.md`: modify, one link line to that heading under the verification part only

Must not touch:
- `crates/lcp-license/src/{render,status_document}.rs`: 03.
- `Cargo.toml`, `Cargo.lock`.

## Steps

1. Read record 0028, `crates/lcp-license/src/verify.rs`, `docs/crates/lcp-license-verification.md`, `crates/lcp-crypto/src/{hybrid,ml_dsa,profile}.rs`, `tests/verify*.rs` and `tests/hybrid_render.rs` (03).
2. Refactor `verify.rs` privately so the checks after parsing run from one function that takes the parsed document and the `SignatureCheck` to report: `verify_license` passes `signature_check(&document, options)`.
3. In every build (no feature; record 0028, LCP-3.8-3): `signature_check` returns `SignatureCheck::UnsupportedAlgorithm`, before any RSA check, when `encryption.profile` is `EXPERIMENTAL_HYBRID_PROFILE_URI`, and when `options.profiles.get(profile)` is a registered profile whose `spec().signature_algorithm` is not the licence's `signature.algorithm`. So an RSA-only copy of a hybrid licence never passes `verify_license`, in any build. Licences of unregistered profiles from other servers are checked as before. Update the rustdoc of `SignatureCheck::UnsupportedAlgorithm` and `verify_license`.
4. Under the feature:
   ```rust
   #[derive(Debug, Clone, PartialEq, Eq)] #[non_exhaustive]
   pub enum MlDsaCheck {
       Valid { public_key_sha256: [u8; 32] }, Invalid, NoTrustedKey, Malformed,
       Missing,          // experimental profile, signature algorithm not the hybrid one
       ProfileMismatch,  // hybrid signature, profile not the experimental one
       NotApplicable,    // neither: a licence of another profile
       NotRun,           // document refused
   }
   #[derive(Debug, Clone, PartialEq, Eq)]
   pub struct HybridReport { pub report: VerificationReport, pub ml_dsa: MlDsaCheck }
   impl HybridReport {
       pub fn is_valid(&self) -> bool;          // report.is_valid() && ml_dsa is Valid or NotApplicable
       pub fn is_valid_hybrid(&self) -> bool;   // report.is_valid() && ml_dsa is Valid: the caller requires the profile
   }
   pub fn verify_hybrid_license(input: &[u8], options: &VerifyOptions<'_>, ml_dsa_keys: &[MlDsaPublicKey]) -> HybridReport;
   ```
   - Document refused: the refused report, `NotRun`.
   - Profile experimental and algorithm hybrid: canonical bytes of `CanonicalForm::Specification` (`NoCanonicalForm` when there are none, ML-DSA `NotRun`); `lcp_crypto::hybrid::verify_hybrid(certificate, ml_dsa_keys, &bytes, value)`; the RSA result mapped to `SignatureCheck` as `signature_check` maps it (`Valid(Specification)`, `Invalid`, `CertificateUnusable(..)`); `MlDsaOutcome` → `MlDsaCheck` one to one.
   - Profile experimental, algorithm not hybrid: the report as `verify_license` gives it (its signature `UnsupportedAlgorithm`, step 3), `Missing`.
   - Algorithm hybrid, profile not experimental: the report with `signature: UnsupportedAlgorithm`, `ProfileMismatch`.
   - Otherwise: `verify_license`'s report, `NotApplicable`.
   Rustdoc: the key check needs `HybridProfile` in `options.profiles`; the report holds no key, signature or value (only the pinned key's SHA-256).
5. Docs: the verification page gains `## Experimental hybrid profile` (the table of cases above, what passes, pinned keys); `docs/crates/lcp-license.md` links to it.

## Tests

New, `crates/lcp-license/tests/hybrid_verify.rs`, `#![cfg(feature = "experimental-pq")]`; licences from `render_hybrid_license` (03) issued with `BasicProfile` and `HybridProfile`, roots from `lcp_test_support::certs`, keys from `lcp_test_support::ml_dsa`; altered licences are rebuilt by editing the parsed JSON with `serde_json` and re-serialising, never through our signing:
- `valid_hybrid_licence`: valid; `signature: Valid(Specification)`; `ml_dsa: Valid` with the key's SHA-256; key check `Valid` with the User Key.
- `altered_ml_dsa_half` (AC3): a byte of the first 3309 flipped → `Invalid`, not valid; RSA still `Valid`.
- `altered_rsa_half` (AC3): a byte after 3309 flipped → `signature: Invalid`, ML-DSA `Valid`, not valid.
- `altered_document` (AC3): `rights.print` changed → both halves invalid.
- `missing_ml_dsa` (AC3): the value replaced by its RSA half and the algorithm by `RSA_SHA256_URI` → `signature: UnsupportedAlgorithm` and `Missing`, not valid, and `verify_license` alone also not valid; the value replaced by its RSA half with the hybrid algorithm kept → `Malformed`, not valid.
- `missing_rsa` (AC3): the value replaced by its ML-DSA half → `Malformed`, `signature: Invalid`, not valid.
- `another_ml_dsa_key` (AC3): verified with another pinned key only → `Invalid`; with both keys → `Valid` naming the right one; with none → `NoTrustedKey`, not valid.
- `another_rsa_key` (AC3): a licence signed by a second chain's provider with the first chain's certificate substituted → `signature: Invalid`; a second chain's certificate against the first root → path invalid.
- `profile_mismatch`: `encryption.profile` set to the basic URI on a hybrid licence → `signature: UnsupportedAlgorithm` and `ProfileMismatch` (the halves are not run), not valid.
- `legacy_licence_not_applicable`: a basic licence → `NotApplicable`, `is_valid()` equals `verify_license(..).is_valid()` and the reports are equal; `is_valid_hybrid()` is false for it and for `ProfileMismatch`, true only for a valid hybrid licence.
- `hostile_input_never_panics` (`proptest`, 256 cases): arbitrary bytes, and a hybrid licence with `signature.value` replaced by arbitrary Base64 of 0 to 8000 bytes.
- `report_holds_no_secret`: `Debug` of the report holds neither the licence id nor any Base64 of the signature.

New, `crates/lcp-license/tests/verify_default_build.rs` (no feature; the blocker case): a basic licence rebuilt by hand with `encryption.profile` set to the experimental URI, signed with RSA alone over that canonical form by `SigningCredential::sign` (what an RSA-only copy of a hybrid licence is) → `verify_license` gives `signature: UnsupportedAlgorithm`, not valid; a licence of the basic profile with `BasicProfile` registered and `signature.algorithm` another URI → `UnsupportedAlgorithm`; a licence of an unregistered profile with RSA → checked as before (valid signature).

The existing verify tests pass unchanged with and without the feature.

Run (affected only), each as written and with `--features experimental-pq`:
- `cargo fmt -p lcp-license`
- `cargo clippy -p lcp-license --all-targets -- -D warnings`
- `cargo test -p lcp-license`

## Docs

- `docs/crates/lcp-license-verification.md`, `docs/crates/lcp-license.md` (one line).

## Flags

Public crate API behind the feature; a verification rule changed in every build (step 3, record 0028).

## Manual checks

None.

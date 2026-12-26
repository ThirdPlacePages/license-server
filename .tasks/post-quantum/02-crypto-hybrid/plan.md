# 02: The hybrid signature and the experimental profile in `lcp-crypto`

After: 01-crypto-ml-dsa

## Goal

Add `lcp_crypto::hybrid` (the signature value of record 0028: ML-DSA-65 then RSA, signed and verified over one message) and, in `lcp_crypto::profile`, the experimental profile's URIs, its `ProfileSpec`, its User Key derivation and its registration, all behind `experimental-pq`.

## Acceptance criteria

- AC3: "Verification fails when either signature is altered, missing or made with another key, each with a test." Here: at the byte level, for both halves.
- AC5 (part): the spec is `experimental: true`, `legacy: false`, so the default-profile checks of `issue` and `Service::open` refuse it as default.
- Record 0028, Signature layout and Identifiers (01).

## Specification

- LCP §5.4 (LCP-5.4-3, LCP-5.4-4): the RSA half is RSASSA-PKCS1-v1_5 with SHA-256 by the Provider Certificate's key, `lcp_crypto::signing` unchanged.
- LCP §6.2 (LCP-6.2-1, LCP-6.2-3) and LCP-3.8-3: a profile names an algorithm per target and `signature/algorithm` matches the profile.
- FIPS 204: the ML-DSA half through `lcp_crypto::ml_dsa` (01).
- Record 0028 (01): the URIs and the layout. Read it; do not restate it differently.

## Files

Owns:
- `crates/lcp-crypto/src/hybrid.rs`: create
- `crates/lcp-crypto/src/profile.rs`: modify
- `crates/lcp-crypto/src/lib.rs`: modify, one `#[cfg(feature = "experimental-pq")] pub mod hybrid;` line
- `crates/lcp-crypto/tests/hybrid.rs`: create
- `docs/crates/lcp-crypto.md`: modify, `## Hybrid signature (experimental)` and the profile section's new lines
- `crates/lcp-crypto/tests/profile_default_build.rs`: create (`#![cfg(not(feature = "experimental-pq"))]`)

Must not touch:
- `crates/lcp-crypto/src/{ml_dsa,signing}.rs`: 01 and earlier tasks (use them as they are).
- Any `Cargo.toml`, `Cargo.lock`.

## Steps

1. Read record 0028, `crates/lcp-crypto/src/{profile,signing,ml_dsa}.rs`, `crates/lcp-crypto/tests/{signing,ml_dsa}.rs`, `docs/crates/lcp-crypto.md`.
2. `src/profile.rs`:
   - In every build (plain consts, no feature, so the legacy code can refuse the profile, record 0028): `pub const EXPERIMENTAL_HYBRID_PROFILE_URI: &str = "https://lcp-server.invalid/profiles/experimental/rsa-sha256-ml-dsa-65/v1";` and `pub const HYBRID_SIGNATURE_URI: &str = "https://lcp-server.invalid/algorithms/experimental/rsa-sha256-ml-dsa-65/v1";`, rustdoc saying the profile is experimental and that without the feature they only serve to refuse it.
   - Under `#[cfg(feature = "experimental-pq")]`:
   - `ProfileSpec::EXPERIMENTAL_HYBRID`: that URI; resource and content key `AES256_CBC_URI`; user key `SHA256_URI`; signature `HYBRID_SIGNATURE_URI`; `legacy: false`; `experimental: true`. Rustdoc: experimental, never the default, never issued to a legacy reader, record 0028.
   - `#[derive(Debug, Default, Clone, Copy)] pub struct HybridProfile;` implementing `UserKeyDerivation` like `BasicProfile` (the licence key is the User Key, LCP-4.2-3), with `spec()` returning `&ProfileSpec::EXPERIMENTAL_HYBRID`.
   - `Profiles::register`: the signature check accepts `RSA_SHA256_URI` for any profile, and, with the feature, `HYBRID_SIGNATURE_URI` only for a spec that is experimental (and so not legacy); any other case stays `UnsupportedAlgorithm { target: "signature" }`. Update the rustdoc of `register` and of the module. Without the feature the function is byte for byte what it was.
3. `src/hybrid.rs`, module rustdoc citing record 0028:
   ```rust
   pub use crate::profile::HYBRID_SIGNATURE_URI;
   pub fn sign_hybrid(rsa: &SigningCredential, ml_dsa: &MlDsaSigningKey, message: &[u8]) -> Result<Vec<u8>, SignatureError>;
   pub struct HybridParts<'a> { pub ml_dsa: &'a [u8], pub rsa: &'a [u8] }
   pub fn split_hybrid(value: &[u8]) -> Option<HybridParts<'_>>;
   #[derive(Debug, Clone, PartialEq, Eq)] #[non_exhaustive]
   pub enum MlDsaOutcome { Valid { public_key_sha256: [u8; 32] }, Invalid, NoTrustedKey, Malformed }
   #[derive(Debug)] pub struct HybridVerification { pub rsa: Result<(), SignatureError>, pub ml_dsa: MlDsaOutcome }
   pub fn verify_hybrid(certificate_der: &[u8], trusted: &[MlDsaPublicKey], message: &[u8], value: &[u8]) -> HybridVerification;
   ```
   - `sign_hybrid`: `ml_dsa.sign(message)` (`MlDsaError::SigningFailed` → `SignatureError::SigningFailed`), then `rsa.sign(message)`; the value is the ML-DSA signature followed by the RSA one.
   - `split_hybrid`: `None` unless the value is 3309 + 256 to 3309 + 1024 bytes (an RSA part of 2048 to 8192 bits, the sizes `signing` accepts); the first 3309 bytes are `ml_dsa`, the rest `rsa` (`split_at_checked`, no indexing). `verify_signature` then checks that the RSA part is exactly the modulus length.
   - `verify_hybrid`: `split_hybrid`; `None` → `rsa: Err(SignatureError::Invalid)`, `ml_dsa: Malformed`. Otherwise `rsa = signing::verify_signature(certificate_der, message, parts.rsa)`; `ml_dsa`: `NoTrustedKey` when `trusted` is empty, else the first trusted key that verifies (`Valid` with its `sha256()`), else `Invalid`. Both halves are always checked, whatever the other gave. Rustdoc: the caller decides validity (both must pass), and checks neither the certificate's path nor dates.
4. `docs/crates/lcp-crypto.md`: `## Hybrid signature (experimental)` (layout, the order, what `verify_hybrid` reports, trust by pinned keys, record 0028) and, in the profile section, the experimental spec, `HybridProfile` and the registration rule.

## Tests

New, `crates/lcp-crypto/tests/hybrid.rs`, `#![cfg(feature = "experimental-pq")]`, keys from `lcp_test_support::certs::chain()` and `lcp_test_support::ml_dsa::ml_dsa_key()`:
- `layout_is_ml_dsa_then_rsa`: `sign_hybrid` of a message gives 3309 + 256 bytes for the 2048-bit test key; the first 3309 verify with `MlDsaPublicKey::verify`, the rest with `signing::verify_signature` (so the layout is checked by splitting by hand, not only by `split_hybrid`).
- `verifies_both_halves`: `verify_hybrid` gives `rsa: Ok`, `ml_dsa: Valid` with the key's SHA-256; with two trusted keys, the second the right one, `Valid` names the second.
- `each_half_fails_alone` (AC3): a byte flipped in the ML-DSA half → `ml_dsa: Invalid`, `rsa: Ok`; in the RSA half → `rsa: Err(Invalid)`, `ml_dsa: Valid`; the ML-DSA half of another key or of another message → `Invalid`; the RSA half made by another provider key (`certs::chain_with` a second chain) with the first certificate → `rsa: Err(Invalid)`.
- `missing_halves` (AC3): the RSA signature alone (256 bytes), the ML-DSA signature alone (3309 bytes), empty, 3310 bytes, 3309 + 255 and 3309 + 1025 bytes → `Malformed` and `rsa: Err(Invalid)`; `split_hybrid` of 3309 + 256 and 3309 + 1024 bytes is `Some`; an RSA half one byte short or long → `rsa: Err(_)`.
- `no_trusted_key`: `trusted` empty → `NoTrustedKey`, RSA still checked.
- `register_rules`: `Profiles::register(Box::new(HybridProfile))` succeeds next to `BasicProfile`; a hand-made `UserKeyDerivation` whose spec is the hybrid signature with `experimental: false` → `UnsupportedAlgorithm { target: "signature" }`; a second `HybridProfile` → `Duplicate`.
- `hybrid_profile_derives_the_user_key`: `HybridProfile.derive` gives the User Key's bytes, as `BasicProfile`.
- `hostile_values_never_panic` (`proptest`, 256 cases): arbitrary values and certificate bytes into `verify_hybrid`.

New, `crates/lcp-crypto/tests/profile_default_build.rs` (no feature): a hand-made `UserKeyDerivation` with the experimental URI and `HYBRID_SIGNATURE_URI` → `register` refuses it (`UnsupportedAlgorithm { target: "signature" }`); the two consts exist and are the record's strings.

The existing `tests/signing.rs` and the profile unit tests pass unchanged, with and without the feature.

Run (affected only), each as written and with `--features experimental-pq`:
- `cargo fmt -p lcp-crypto`
- `cargo clippy -p lcp-crypto --all-targets -- -D warnings`
- `cargo test -p lcp-crypto`

## Docs

- `docs/crates/lcp-crypto.md`.

## Flags

Cryptographic design implemented as record 0028 settles it. Public crate API behind the feature.

## Manual checks

None.

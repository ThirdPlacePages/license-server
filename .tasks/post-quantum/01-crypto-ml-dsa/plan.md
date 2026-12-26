# 01: ML-DSA keys, signing and verifying; the feature; record 0028

After: -

## Goal

Add the `experimental-pq` feature to every crate that will carry the profile, the `lcp_crypto::ml_dsa` module (ML-DSA-65 private and public keys, signing and verifying through `aws-lc-rs`), a test helper that makes throwaway ML-DSA keys in each PKCS#8 form, a committed OpenSSL 3.5 fixture, the two default-feature workspace checks, and record 0028, which settles the whole design.

## Acceptance criteria

- AC3: "Verification fails when either signature is altered, missing or made with another key, each with a test." Here: the ML-DSA half: an altered, truncated, extended or foreign-key signature does not verify.
- AC4: "An independent implementation verifies our ML-DSA signature and we verify its." Here: we verify a signature OpenSSL 3.5 made (committed fixture); 08 adds the other direction.
- AC1: "A default build and default settings expose nothing of the profile…" Here: the module exists only with the feature, and the default build is checked by the two new workspace checks.
- Proposal, Constraints: "ML-DSA private keys are loaded from files like the RSA key and never logged."

## Specification

- FIPS 204 (ML-DSA), §5.2 and §5.3: pure ML-DSA signing and verifying with a context string `ctx`; ML-DSA-65 has a 1952-byte public key and a 3309-byte signature. We use the empty context (the stable `aws-lc-rs` API; plan E1).
- RFC 9881 (October 2025) §2 and §6: `id-ml-dsa-65` is 2.16.840.1.101.3.4.3.18 and its AlgorithmIdentifier parameters MUST be absent; the SPKI `subjectPublicKey` is the raw 1952-byte key; the PKCS#8 private key is the CHOICE `seed [0] OCTET STRING (SIZE (32))`, `expandedKey OCTET STRING (SIZE (4032))` or `both SEQUENCE { seed, expandedKey }`; a reader SHOULD check that `both` agrees (`aws-lc-rs` `from_pkcs8` does). Text: https://www.rfc-editor.org/rfc/rfc9881.txt.
- No LCP specification defines a post-quantum profile (proposal); record 0028 is ours.

## Files

Owns:
- `crates/lcp-crypto/Cargo.toml`: modify, `[features] experimental-pq = ["dep:pkcs8"]` and the optional `pkcs8` row (step 3)
- `crates/lcp-license/Cargo.toml`: modify, `[features] experimental-pq = ["lcp-crypto/experimental-pq"]`
- `crates/lcp-service/Cargo.toml`: modify, `[features] experimental-pq = ["lcp-license/experimental-pq", "lcp-crypto/experimental-pq"]`
- `crates/lcp-api/Cargo.toml`, `crates/lcp-cli/Cargo.toml`: modify, `[features] experimental-pq = ["lcp-service/experimental-pq", "lcp-license/experimental-pq", "lcp-crypto/experimental-pq"]` (drop any of the three the crate does not depend on)
- `crates/lcp-test-support/Cargo.toml`: modify, add `aws-lc-rs.workspace = true`
- `crates/lcp-cli/Cargo.toml`: also add `serde_json.workspace = true` under `[dev-dependencies]` if absent (07's tests edit licences as JSON)
- `Cargo.lock`: regenerated
- `crates/lcp-crypto/src/lib.rs`: modify, one `#[cfg(feature = "experimental-pq")] pub mod ml_dsa;` line and the crate rustdoc sentence
- `crates/lcp-crypto/src/ml_dsa.rs`: create
- `crates/lcp-crypto/tests/ml_dsa.rs`: create
- `crates/lcp-crypto/tests/fixtures/openssl/ml-dsa-65-public.pem`, `ml-dsa-message.bin`, `ml-dsa-65.sig`: create
- `crates/lcp-crypto/tests/fixtures/README.md`: modify, a `## ML-DSA` section
- `crates/lcp-test-support/src/lib.rs`: modify, `pub mod ml_dsa;`
- `crates/lcp-test-support/src/ml_dsa.rs`: create
- `docs/decisions/0028-experimental-hybrid-profile.md`: create
- `docs/crates/lcp-crypto.md`, `docs/crates/lcp-test-support.md`: modify
- `docs/testing.md`: modify, `## Running the checks` only
- `.agents/scripts/check.sh`: modify

Must not touch:
- `crates/lcp-crypto/src/{profile,signing}.rs`: 02 changes `profile.rs`; `signing.rs` stays.
- Any other source file of the five crates.

## Steps

1. Read `Cargo.toml`, `docs/conventions.md`, `docs/testing.md`, `crates/lcp-crypto/src/{lib,signing,secret}.rs` (the PEM handling of `private_key_pair` and `pem_block` is the pattern to follow), `crates/lcp-crypto/tests/signing.rs`, `crates/lcp-crypto/tests/fixtures/README.md`, `crates/lcp-test-support/src/{lib,certs}.rs`, records 0010, 0012, 0014, 0016, 0026, 0027, the plan (Approach, Library choice, ML-KEM, E1 to E8) and the proposal.
2. Feature rows (Files). Check with `cargo tree -p lcp-api -e features -i lcp-crypto` that the default build does not enable `experimental-pq`, and with `--features experimental-pq` that it does.
3. `crates/lcp-crypto/src/ml_dsa.rs`, module rustdoc citing FIPS 204, RFC 9881 and record 0028, that it exists only with `experimental-pq` and that its profile is experimental and never issued to a legacy reader:
   ```rust
   pub const ML_DSA_65_OID: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.16.840.1.101.3.4.3.18");
   pub const ML_DSA_65_SIGNATURE_LEN: usize = 3309;
   pub const ML_DSA_65_PUBLIC_KEY_LEN: usize = 1952;

   pub struct MlDsaSigningKey { key: aws_lc_rs::signature::PqdsaKeyPair, public: MlDsaPublicKey }   // no Clone
   impl MlDsaSigningKey {
       pub fn from_pem_or_der(private_key: &[u8]) -> Result<Self, MlDsaKeyError>;
       pub fn public_key(&self) -> &MlDsaPublicKey;
       pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, MlDsaError>;     // 3309 bytes, hedged
   }
   #[derive(Clone, PartialEq, Eq)]
   pub struct MlDsaPublicKey { spki_der: Vec<u8>, raw: Vec<u8> }
   impl MlDsaPublicKey {
       pub fn from_pem_or_der(public_key: &[u8]) -> Result<Self, MlDsaKeyError>;
       pub fn spki_der(&self) -> &[u8];
       pub fn to_pem(&self) -> String;                                         // label PUBLIC KEY
       pub fn sha256(&self) -> [u8; 32];                                       // of the SPKI DER
       pub fn verify(&self, message: &[u8], signature: &[u8]) -> Result<(), MlDsaError>;
   }
   #[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] #[non_exhaustive]
   pub enum MlDsaKeyError { PrivateKeyUnreadable, EncryptedPrivateKey, PublicKeyUnreadable, NotMlDsa65 }
   #[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] #[non_exhaustive]
   pub enum MlDsaError { Invalid, SigningFailed }
   ```
   - `MlDsaSigningKey::from_pem_or_der`: bytes that start (after ASCII whitespace) with `-----BEGIN` are one PEM block, decoded into a `Zeroizing` buffer as `signing::private_key_pair` does: label `PRIVATE KEY` is PKCS#8, `ENCRYPTED PRIVATE KEY` is `EncryptedPrivateKey`, any other label `PrivateKeyUnreadable`; other bytes are PKCS#8 DER. Before calling `aws-lc-rs`, read the DER with `pkcs8::PrivateKeyInfoRef::from_der` (`pkcs8` 0.11.0, the workspace row, added to `lcp-crypto` as an optional dependency enabled by `experimental-pq`: `pkcs8 = { workspace = true, optional = true }` and `experimental-pq = ["dep:pkcs8"]`; it is already in the lock file through `lcp-test-support`) to tell `NotMlDsa65` (another OID, or parameters present) from `PrivateKeyUnreadable` (unreadable or trailing bytes); then `PqdsaKeyPair::from_pkcs8(&ML_DSA_65_SIGNING, der)`, a rejection being `PrivateKeyUnreadable`. It accepts the seed, expanded and both forms (probed). Build `public` from `key.public_key().as_der()` (`aws_lc_rs::encoding::AsDer<PublicKeyX509Der>`).
   - `sign`: a buffer of `ML_DSA_65_SIGNATURE_LEN`, `PqdsaKeyPair::sign`, the length returned must equal it, else `SigningFailed`.
   - `MlDsaPublicKey::from_pem_or_der`: one PEM block labelled `PUBLIC KEY`, or DER; `x509_cert::spki::SubjectPublicKeyInfoOwned::from_der` (trailing bytes refused); the algorithm OID must be `ML_DSA_65_OID` with parameters absent and the bit string must have no unused bits and be exactly `ML_DSA_65_PUBLIC_KEY_LEN` bytes, else `NotMlDsa65` (a wrong OID) or `PublicKeyUnreadable`; keep the DER as given re-encoded (`to_der`) and the raw key.
   - `verify`: a signature of another length is `Invalid` without calling the backend; else `UnparsedPublicKey::new(&ML_DSA_65, &self.raw).verify(message, signature)`, failure `Invalid`.
   - `Debug` of both types prints `public_key_sha256` (hex) only; `MlDsaSigningKey` adds `key: "<redacted>"`. Error messages name the rule, never bytes.
4. `crates/lcp-crypto/src/lib.rs`: the module line and one sentence of the crate rustdoc ("with the `experimental-pq` feature, ML-DSA-65 keys and signatures for the experimental hybrid profile").
5. `crates/lcp-test-support/src/ml_dsa.rs` (no feature; rustdoc: throwaway keys for tests, made at test time):
   ```rust
   pub struct TestMlDsaKey { pub seed_pkcs8_pem: String, pub seed_pkcs8_der: Vec<u8>, pub expanded_pkcs8_der: Vec<u8>,
                             pub both_pkcs8_der: Vec<u8>, pub public_key_pem: String, pub public_key_der: Vec<u8> }
   pub fn ml_dsa_key() -> TestMlDsaKey;
   pub fn pkcs8_seed(seed: &[u8; 32]) -> Vec<u8>;
   pub fn pkcs8_expanded(expanded: &[u8]) -> Vec<u8>;
   pub fn pkcs8_both(seed: &[u8; 32], expanded: &[u8]) -> Vec<u8>;
   ```
   `ml_dsa_key` uses `PqdsaKeyPair::generate(&ML_DSA_65_SIGNING)`, `seed()`, `private_key().as_raw_bytes()` and `public_key().as_der()`. The three `pkcs8_*` write the RFC 9881 forms by hand with the `der` types already in the crate (through `pkcs8` / `x509-cert`): `SEQUENCE { INTEGER 0, SEQUENCE { OID 2.16.840.1.101.3.4.3.18 }, OCTET STRING { <form> } }` with `<form>` = `80 20 <seed>` (seed), `04 82 0f c0 <4032 bytes>` (expanded), `30 82 0f e6 04 20 <seed> 04 82 0f c0 <expanded>` (both); these bytes match what OpenSSL 3.5 wrote when probed. Test helpers may `expect` (as `certs.rs` does). Also `pub fn ml_dsa_key_with_seed(seed: &[u8; 32]) -> TestMlDsaKey` through `PqdsaKeyPair::from_seed`, for a second, distinct key.
6. OpenSSL fixture (Docker; the image `tpp-interop-runtime:faa19aad47c2` of `.agents/scripts/interop-lcpencrypt.sh`, Debian trixie with OpenSSL 3.5; build it with that script's Dockerfile lines if absent). In a scratch directory outside the repository, run in a container named `tpp-pq-fixture`, `--network none`, removed afterwards:
   ```sh
   openssl version                                   # record it
   openssl genpkey -algorithm ML-DSA-65 -out key.pem
   openssl pkey -in key.pem -pubout -out ml-dsa-65-public.pem
   printf 'lcp-crypto ml-dsa vector\n' > ml-dsa-message.bin
   openssl pkeyutl -sign -inkey key.pem -rawin -in ml-dsa-message.bin -out ml-dsa-65.sig
   ```
   Delete `key.pem`; commit the other three under `crates/lcp-crypto/tests/fixtures/openssl/`. Document the commands, the date and the version in the fixtures README `## ML-DSA` (only public material is committed).
7. `docs/decisions/0028-experimental-hybrid-profile.md` (record format of 0010: Status Accepted, today's date, "Decided during an unsupervised run in which the product owner role was delegated"; amends record 0006). Context: record 0006 left room only; the proposal (Phase 6) asks for a hybrid RSA and ML-DSA signature, opt-in twice; no LCP specification defines a post-quantum profile; no reading app accepts one (cryptography analysis, Room for a post-quantum profile). Decision, as subsections:
   - **Identifiers**: the two URIs of plan Approach, plain constants in every build (02), why `.invalid` (RFC 2606; precedent record 0027), versioned, a change of format gets a new URI; the profile's four algorithms; `legacy: false`, `experimental: true`.
   - **Signature layout**: `signature.algorithm`, `certificate`, `value` as plan Approach; ML-DSA-65 first (fixed 3309 bytes), RSA second (modulus length); both over the canonical form of LCP §5.3 as worded only (the observed server's form of record 0010 is not tried: only our tools write the profile); pure ML-DSA with the empty context; domain separation by the profile URI inside the signed form; a licence of the profile with any other signature algorithm, and a hybrid signature in another profile, are invalid; in every build, with or without the feature, the legacy verifier answers `UnsupportedAlgorithm` for a licence of the profile and for a licence of any registered profile whose signature algorithm is not the licence's (LCP-3.8-3), and `render_license` refuses the profile, so an RSA-only copy of a hybrid licence never verifies and is never written; `lcp verify` given an ML-DSA key requires the hybrid profile. Hedged signing: bytes differ per rendering (plan E2); the cache of record 0010 still bounds signatures.
   - **ML-DSA key and trust**: the private key file and its forms (RFC 9881 seed, expanded, both; PEM `PRIVATE KEY` or DER; encrypted refused; the permission rule of record 0010; never logged); one key at a time; the licence carries no ML-DSA key; verifiers pin the provider's SPKI public keys, given out of band (`lcp key ml-dsa-public-key` prints it, 07, or `openssl pkey -pubout`); without a pinned key a licence of the profile is not valid; rotation: a new key signs every later rendering, verifiers keep earlier keys while copies signed with them are in use; revocation: remove the key from the verifiers' list and replace it in the settings. Why not an ML-DSA certificate or a key bound by the RSA certificate: no ML-DSA PKI exists for LCP, and binding to RSA would make ML-DSA trust fall with RSA.
   - **Offering it**: the `experimental-pq` feature and `[experimental] hybrid_ml_dsa`, both off by default; only beside the basic profile as default, which needs `allow_test_profile = true` (record 0014; `issue` refuses the basic profile otherwise), so the profile takes three opt-ins in the settings (the licence key is the basic profile's, so the profile never accompanies a production profile's licence); never the default (refused at start-up); offered only as the second `license` link (record 0014), at `/licenses/{id}?profile=<URI>`; the query rule of plan E5, recorded as the reading of the proposal's "asking for an unknown or disabled profile is refused" (with the setting off the query is ignored, as in a build without the feature); `Service::open` refuses an experimental profile registered without the setting; values computed at issue only while enabled; a licence issued before keeps its bytes and gets the second link only with material.
   - **Library**: the Library choice table of the plan, with the facts and their date, and the probe results.
   - **ML-KEM**: the plan's ML-KEM paragraph.
   Consequences: no reading app opens such a licence; not for production, not reviewed by people; operators need OpenSSL 3.5 or our CLI to make and export keys; licences of the profile are larger by about 4.4 KiB of Base64. Sources: FIPS 204, RFC 9881, RFC 2606, the Profile Upgrade note, the documents above (read on the day). In record 0006 add only `- Amended: <date> by [record 0028](0028-experimental-hybrid-profile.md) (the experimental hybrid profile)` under its Date.
8. Do not edit `AGENTS.md` (the owner's rules file); the plan leaves adding these checks there to the owner. `.agents/scripts/check.sh`: after the `--all-features` clippy and test lines, add `run cargo clippy --workspace --all-targets -- -D warnings` and `run cargo test --workspace`, with a comment line naming the reason (code behind features off by default must also build and pass without them). `docs/testing.md` `## Running the checks`: the five checks and why.
9. Docs: `docs/crates/lcp-crypto.md` `## ML-DSA (experimental)` (the feature, the types, key forms, the empty context, hedged signing, record 0028); `docs/crates/lcp-test-support.md`: the `ml_dsa` module row.

## Tests

New, `crates/lcp-crypto/tests/ml_dsa.rs`, starting `#![cfg(feature = "experimental-pq")]` (file header of `docs/testing.md`):
- `loads_each_pkcs8_form`: for one `TestMlDsaKey`, the seed, expanded and both forms in DER, and the seed form in PEM, load; each `public_key()` equals the helper's public key.
- `refuses_bad_private_keys`: `pkcs8_both` with a seed of another key (mismatch) → `PrivateKeyUnreadable`; an ML-DSA-44 PKCS#8 (OID .17, built by hand) → `NotMlDsa65`; an RSA PKCS#8 from `lcp_test_support::certs::chain()` → `NotMlDsa65`; `ENCRYPTED PRIVATE KEY` PEM → `EncryptedPrivateKey`; a `CERTIFICATE` PEM, empty input, a truncated DER, a 31-byte seed form, trailing bytes after the DER → `PrivateKeyUnreadable`.
- `refuses_bad_public_keys`: wrong OID, parameters present (NULL), 1951 and 1953 raw bytes, unused bits, a `PRIVATE KEY` PEM, trailing bytes, empty → the expected variant.
- `signs_and_verifies`: a signature is 3309 bytes and verifies; two signatures of one message differ and both verify (hedged).
- `refuses_altered_signatures` (AC3): a flipped byte at the start, middle and end; 3308 and 3310 bytes; empty; another message; another key's public key → `Invalid`.
- `verifies_openssl_signature` (AC4): the committed fixture verifies with `MlDsaPublicKey::from_pem_or_der` of the committed PEM; with one byte changed it does not.
- `debug_hides_the_key`: `Debug` of the signing key holds neither the seed nor the expanded key's hex, and shows the public key's SHA-256.
- `hostile_input_never_panics` (`proptest`, 256 cases): arbitrary bytes into both `from_pem_or_der` and into `verify`.

Run (affected only), each twice: as written and with `--features experimental-pq`:
- `cargo fmt -p lcp-crypto -p lcp-test-support`
- `cargo clippy -p lcp-crypto --all-targets -- -D warnings`
- `cargo clippy -p lcp-test-support --all-targets -- -D warnings` (no feature)
- `cargo test -p lcp-crypto`
- `cargo test -p lcp-test-support`
- `cargo build -p lcp-api` and `cargo build -p lcp-cli` with and without the feature (the rows of step 2 parse)

## Docs

- `docs/decisions/0028-experimental-hybrid-profile.md`: created; record 0006: the Amended line.
- `docs/crates/lcp-crypto.md`, `docs/crates/lcp-test-support.md`, `docs/testing.md`.

## Flags

Cryptographic design and protocol identifiers (record 0028, under the delegated product-owner role, proposal D6 to D10). Public crate API behind a feature. New dependency row: `aws-lc-rs` in `lcp-test-support` (already in the workspace; say so in the commit message). Tooling: two more workspace checks. Docker for the fixture.

## Manual checks

None.

## Notes

- Record 0006 is the only other record changed, by one line.
- Never print, log or commit a private key; the scratch directory is removed.
- If `PqdsaKeyPair::from_pkcs8` turns out to accept trailing bytes or parameters that RFC 9881 forbids, the pre-check of step 3 is what refuses them; test it.

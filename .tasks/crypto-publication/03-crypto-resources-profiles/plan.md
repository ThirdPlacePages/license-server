# 03: Streamed resources, profiles and licence values

After: 01

## Goal

Add to `lcp-crypto` the streamed AES-256-CBC encryption and decryption of publication resources in bounded memory, the profile registry with the basic profile, and the encrypted values a licence carries (`content_key`, `key_check`, user fields), checked against NIST and OpenSSL vectors.

## Acceptance criteria

- AC1: "The basic profile's User Key, content key, `key_check` and field encryption round-trip, and match vectors produced by OpenSSL."
- AC2: "Decryption accepts any pad bytes XML Encryption allows and rejects an invalid pad length; encryption writes PKCS#7 bytes." Here: for resources.
- Protecting a publication works "without buffering whole resources larger than a fixed block in memory" (proposal, Behaviour): the encryptor and decryptor hold fixed-size buffers only.

## Specification

- LCP §6.2 (`releases/lcp/latest.md`, line 863) and §6.3: a profile names one algorithm for each of four targets and identifies itself by a URI (LCP-6.2-1, LCP-6.2-3); the basic profile is `http://readium.org/lcp/basic-profile` with `http://www.w3.org/2001/04/xmlenc#aes256-cbc` for resources and the content key, `http://www.w3.org/2001/04/xmlenc#sha256` for the user key and `http://www.w3.org/2001/04/xmldsig-more#rsa-sha256` for the signature (LCP-6.3-1 to LCP-6.3-5; table in `docs/specifications/cryptography-analysis.md`, Basic Encryption Profile 1.0).
- LCP §3.4 (line 324): `content_key/encrypted_value` is the Content Key encrypted with the User Key (LCP-3.4-5); `key_check` is the licence `id` encrypted with the User Key (LCP-3.4-11, LCP-3.4-12). LCP §3.7 (line 515): user fields are encrypted with the User Key and the `content_key` algorithm (LCP-3.7-10); encoding as observed, base64 of IV ‖ ciphertext over the UTF-8 value (AMB-CRY-7; Base64 is applied by the licence builder of `lcp-protocol`, not here).
- LCP §2.2 and the cryptography analysis, Publication Resources: a resource is IV ‖ AES-256-CBC(Content Key, IV, R ‖ pad), R after optional Deflate (LCP-6.3-2, LCP-2.2-3).
- Profile Upgrade note (`/Users/db/dev/tpp_drm_refs/lcp-specs/notes/lcp-profile-upgrade.md`), NOTE-PU-2: a new profile may change the user-key routine; publications and Content Keys stay the same. Architecture proposal, Profile abstraction: `ProfileSpec`, `UserKeyDerivation`, `Profiles`; record 0009: only the basic profile is in the repository.
- `AGENTS.md`, Protocol and cryptography: experimental profiles are never issued to a legacy reader.

## Files

Owns:
- `crates/lcp-crypto/src/lib.rs`: modify, add `pub mod license_values; pub mod profile; pub mod resource;`
- `crates/lcp-crypto/src/resource.rs`, `src/profile.rs`, `src/license_values.rs`: create
- `crates/lcp-crypto/tests/resources.rs`, `tests/license_values.rs`: create
- `crates/lcp-crypto/tests/fixtures/README.md`: modify, add the commands of this section's vectors
- `docs/crates/lcp-crypto.md`: modify, fill `## Resources` and `## Profiles and licence values`

Must not touch:
- `crates/lcp-crypto/Cargo.toml`, `src/error.rs`, `src/secret.rs`, `src/padding.rs`, `src/value.rs`, `src/seal.rs`, `tests/vectors.rs`: section 01. Every `CryptoError` variant needed exists; if one is missing, stop and report.
- `Cargo.toml`, `Cargo.lock`: no new dependency in this section.
- `crates/lcp-test-support/**`: section 02, running in parallel.

## Steps

1. `src/resource.rs`:
   - `pub fn encrypted_resource_len(plaintext_len: u64) -> Option<u64>`: `16 + 16 * (n / 16 + 1)` with checked arithmetic.
   - `pub struct ResourceEncryptor<W: Write>`: holds the inner writer, a `cbc::Encryptor<aes::Aes256>`, the IV (written before the first ciphertext byte), a partial block of up to 15 bytes, and a fixed output buffer of 4 KiB. `pub fn new(key: &ContentKey, inner: W) -> Result<Self, CryptoError>` draws the IV with `random::fill` and calls `pub(crate) fn with_iv(key: &ContentKey, iv: [u8; 16], inner: W) -> Self`, which the known-answer test also uses (so it is not dead code outside tests). `impl Write`: encrypts whole blocks as they fill, through `BlockModeEncrypt::encrypt_block`, writing with `write_all`; `flush` flushes the inner writer. `pub fn finish(self) -> std::io::Result<W>`: writes the IV if nothing was written yet, then `padding::padded_final_block(partial)` encrypted, then flushes and returns the writer. Rustdoc: dropping without `finish` leaves the output truncated; memory is fixed whatever the resource size.
   - `pub struct ResourceDecryptor<R: Read>`: `pub fn new(key: &ContentKey, inner: R) -> Self`, `pub fn into_inner(self) -> R`. `impl Read`: reads the 16-byte IV first, then ciphertext in chunks of at most 4 KiB, keeps any partial block, decrypts whole blocks with `BlockModeDecrypt::decrypt_block`, and always holds back the last decrypted block until the inner reader returns end of file; then strips `padding::pad_len(&last, total_decrypted)` bytes. A total below 32 bytes, a length that is not a multiple of 16, or an invalid pad is `std::io::Error::new(ErrorKind::InvalidData, CryptoError::MalformedCiphertext | CryptoError::InvalidPadding)`; rustdoc says callers recover the `CryptoError` with `err.get_ref().and_then(|e| e.downcast_ref::<CryptoError>())`.
   No `unwrap` or indexing: use `split_at`, `chunks_exact` and `copy_from_slice` on checked ranges, or `get`.
2. `src/profile.rs`:
   - Constants `BASIC_PROFILE_URI`, `AES256_CBC_URI`, `SHA256_URI`, `RSA_SHA256_URI` with the values of the Specification.
   - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct ProfileSpec { pub uri: &'static str, pub resource_algorithm: &'static str, pub content_key_algorithm: &'static str, pub user_key_algorithm: &'static str, pub signature_algorithm: &'static str, pub legacy: bool, pub experimental: bool }` (not `non_exhaustive`: a profile crate outside the repository constructs it) and `pub const BASIC: ProfileSpec` (legacy, not experimental) as an associated constant.
   - `pub trait UserKeyDerivation: Send + Sync { fn spec(&self) -> &ProfileSpec; fn derive(&self, user_key: &UserKey) -> Result<LicenseKey, ProfileError>; }` with rustdoc on what an outside profile implements (record 0009).
   - `#[derive(Debug, Default, Clone, Copy)] pub struct BasicProfile;`: `spec` is `&ProfileSpec::BASIC`; `derive` is the identity, the 32-byte User Key (LCP-4.2-3), copied through `Zeroizing`.
   - `#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum ProfileError { Duplicate { uri: &'static str }, LegacyAndExperimental { uri: &'static str }, UnsupportedAlgorithm { uri: &'static str, target: &'static str }, Derivation { reason: &'static str } }`. The profile URI is ours or the operator's, not outside input, so naming it is allowed.
   - `pub struct Profiles` (a `Vec<Box<dyn UserKeyDerivation>>`) with `new`, `Default`, `pub fn register(&mut self, profile: Box<dyn UserKeyDerivation>) -> Result<(), ProfileError>` refusing a URI already present, a spec that is both legacy and experimental, and a resource or content key algorithm other than `AES256_CBC_URI` or a signature algorithm other than `RSA_SHA256_URI` (only those are implemented; architecture proposal, Profile abstraction: a new algorithm adds a function first); `pub fn get(&self, uri: &str) -> Option<&dyn UserKeyDerivation>`; `pub fn uris(&self) -> impl Iterator<Item = &'static str> + '_`; `len`, `is_empty`; `Debug` listing the URIs. Which profile is the default and `allow_test_profile` belong to the service (Phase 4).
3. `src/license_values.rs`, each over `value::encrypt_value` / `decrypt_value`:
   - `pub fn encrypt_content_key(key: &LicenseKey, content_key: &ContentKey) -> Result<Vec<u8>, CryptoError>` (64 bytes; LCP-3.4-5).
   - `pub fn decrypt_content_key(key: &LicenseKey, value: &[u8]) -> Result<ContentKey, CryptoError>` (`KeyLength { what: "content key", .. }` unless 32 bytes).
   - `pub fn key_check(key: &LicenseKey, license_id: &str) -> Result<Vec<u8>, CryptoError>` (UTF-8 bytes of the id as written; LCP-3.4-11).
   - `pub fn verify_key_check(key: &LicenseKey, license_id: &str, value: &[u8]) -> Result<(), CryptoError>`: any failure, padding included, is `KeyCheckMismatch`; compare with `aws_lc_rs::constant_time::verify_slices_are_equal`.
   - `pub fn encrypt_user_field(key: &LicenseKey, value: &str) -> Result<Vec<u8>, CryptoError>` and `pub fn decrypt_user_field(key: &LicenseKey, value: &[u8]) -> Result<String, CryptoError>` (`NotUtf8 { what: "user field" }`).
   Rustdoc cites the LCP rows and says the caller Base64-encodes.
4. Vectors (throwaway constants; same OpenSSL as section 01, commands added to `tests/fixtures/README.md`): (f) a 1000-byte plaintext of your choosing encrypted with `openssl enc -aes-256-cbc -K $K -iv $IV`; (g) the same plaintext with 7 random pad bytes and `08`, encrypted `-nopad`; (h) a `key_check` for the id `a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3d` and (i) an encrypted 32-byte content key, both under a User Key that is `openssl dgst -sha256` of a passphrase you choose; (j) a user field `reader@example.org`.
5. `docs/crates/lcp-crypto.md`: fill `## Resources` (format, bounded memory, `finish`, recovering a `CryptoError` from `io::Error`) and `## Profiles and licence values` (the four URIs, the trait, the registry's refusals, the six functions and their LCP rows).

## Tests

New, unit test in `src/resource.rs` (it needs `with_iv`):
- `cbcmmt256_streamed`: for the CBCMMT256 `[ENCRYPT]` COUNT 2 vector of section 01, writing the plaintext in chunks of 1, 7, 16 and 33 bytes always gives IV ‖ CIPHERTEXT ‖ one pad block.

New, `crates/lcp-crypto/tests/resources.rs`:
- `decrypts_openssl_resources`: (f) and (g) through `ResourceDecryptor`, read with buffers of 1, 5 and 4096 bytes, give the plaintext (AC2).
- `refuses_bad_resources`: only an IV, 31 bytes, 1000 + 16 + 5 bytes, and a value whose last decrypted byte is `00` or `11` give `InvalidData` with the expected `CryptoError` inside.
- `encryptor_writes_pkcs7`: an encrypted resource of 0, 15, 16 and 70000 bytes decrypts with `cbc::Decryptor::<aes::Aes256>::decrypt_padded_vec::<Pkcs7>` (dev feature from section 01) to the plaintext, and its length is `encrypted_resource_len`.
- `memory_is_bounded`: after 1 MiB written to a `ResourceEncryptor` over a `Vec<u8>` (before `finish`), the vector already holds at least 1 MiB − 4 KiB; a `ResourceDecryptor` over a reader that counts the bytes it has served returns its first 4 KiB of plaintext after at most 12 KiB were served from a 1 MiB resource.
- `stream_properties` (proptest, 128 cases): plaintexts up to 8 KiB written in random chunk sizes decrypt (independent `cbc`) to the plaintext; `ResourceDecryptor` over arbitrary bytes up to 512 never panics.

New, `crates/lcp-crypto/tests/license_values.rs`:
- `openssl_license_values`: (h) passes `verify_key_check` with its id and fails with `KeyCheckMismatch` for another id and another key; (i) through `decrypt_content_key` equals the content key; (j) through `decrypt_user_field` equals the address (AC1).
- `license_values_round_trip`: `UserKey::from_passphrase` → `BasicProfile.derive` → `encrypt_content_key`, `key_check`, `encrypt_user_field` decrypt with independent `cbc` + PKCS#7 to the plaintexts; `decrypt_content_key` of a 48-byte plaintext is `KeyLength`.
- `profiles`: `BasicProfile.spec()` has the four URIs and is legacy; `Profiles` refuses a duplicate URI, a legacy and experimental spec, and a spec whose resource algorithm is another URI; `get` finds the basic profile; `Debug` of `Profiles` lists URIs.

Run (affected only):
- `cargo test -p lcp-crypto`

## Docs

- `docs/crates/lcp-crypto.md`: `## Resources`, `## Profiles and licence values`.

## Flags

Public crate API change (`lcp-crypto`: `resource`, `profile`, `license_values`). Cryptographic design: settled by records 0009 and 0012 and the architecture proposal; nothing new.

## Manual checks

None.

## Notes

- `verify_key_check` must not tell a padding failure from a wrong id: both are `KeyCheckMismatch` (architecture proposal, Zeroising and keeping secrets out of logs).
- Section 05 wraps `ResourceEncryptor` around a `zip::ZipWriter` entry and `ResourceDecryptor` around an entry reader; keep both generic over `Write` and `Read` with no `Seek` bound.

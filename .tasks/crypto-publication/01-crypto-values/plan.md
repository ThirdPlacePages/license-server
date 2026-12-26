# 01: Crypto values, secrets and sealing

After: -

## Goal

Create `lcp-crypto` with its error type, the secret key types, random bytes, SHA-256, the AES-256-CBC value format of the basic profile with XML Encryption padding, and AES-256-GCM sealing for data at rest, each checked against NIST and OpenSSL vectors.

## Acceptance criteria

- AC1: "The basic profile's User Key, content key, `key_check` and field encryption round-trip, and match vectors produced by OpenSSL." Here: the User Key from a passphrase and the value format that `key_check`, `content_key` and user fields use (section 03 adds the named functions).
- AC2: "Decryption accepts any pad bytes XML Encryption allows and rejects an invalid pad length; encryption writes PKCS#7 bytes." Here: for values.
- AC8: "The crates take no HTTP framework, database or async runtime; public items have rustdoc; `docs/` describes them as built." Here: `lcp-crypto` and `docs/crates/lcp-crypto.md`.
- Secrets have types that redact `Debug`, cannot be displayed or serialised, and zeroise on drop (proposal, Behaviour).

## Specification

- LCP 1.0 Rev 5 §4.2 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lcp/latest.md`, line 595): the User Key is SHA-256 of the UTF-8 passphrase, with no processing before hashing (LCP-4.2-3, LCP-4.2-5).
- LCP §6.3 (line 879 onwards): Content Key and user fields are AES-256-CBC (LCP-6.3-3); the User Key algorithm is SHA-256 (LCP-6.3-4).
- XML Encryption 1.1 §5.2 and §5.2.1 (https://www.w3.org/TR/xmlenc-core1/): value = 16-byte IV ‖ ciphertext; padding is N−1 arbitrary bytes and a final byte N, 1 ≤ N ≤ 16; a decryptor takes the last byte and strips that many. Summarised in `docs/specifications/cryptography-analysis.md`, AES-256-CBC wire format, and its consumer table.
- Record 0012 (`docs/decisions/0012-cryptography-and-keys-at-rest.md`): we write PKCS#7 bytes; decryption checks only 1 ≤ N ≤ 16 and N ≤ the decrypted length; random IVs from `getrandom`; AES-256-GCM with a fresh 96-bit nonce per seal, the key ID stored beside the value and associated data binding the row; User Keys are 32 bytes, as hex or Base64.
- NIST SP 800-38A Appendix C: the IV must be unpredictable (cryptography analysis).

## Files

Owns:
- `Cargo.toml` (workspace): modify, add to `[workspace.dependencies]`: `aes = "0.9.4"`, `cbc = { version = "0.2.1", default-features = false, features = ["zeroize"] }`, `sha2 = { version = "0.11.3", features = ["zeroize"] }`, `getrandom = "0.4.4"`, `zeroize = "1.9.2"`, `aws-lc-rs = "1.20.0"`
- `Cargo.lock`: modify
- `crates/lcp-crypto/Cargo.toml`: create
- `crates/lcp-crypto/src/lib.rs`: create
- `crates/lcp-crypto/src/error.rs`, `src/secret.rs`, `src/random.rs`, `src/hash.rs`, `src/padding.rs`, `src/value.rs`, `src/seal.rs`: create
- `crates/lcp-crypto/tests/vectors.rs`: create
- `crates/lcp-crypto/tests/fixtures/README.md`: create
- `docs/crates/lcp-crypto.md`: create

Must not touch:
- `crates/lcp-protocol/**`, `docs/crates/lcp-protocol.md`, `docs/conventions.md`, `docs/testing.md`: Phase 1, not this section.
- `crates/lcp-crypto/src/resource.rs`, `profile.rs`, `license_values.rs`: section 03. `src/signing.rs`: section 09.

## Steps

1. Read `Cargo.toml`, `clippy.toml`, `docs/conventions.md`, `docs/testing.md` and `crates/lcp-protocol/Cargo.toml` on the tip, and follow their patterns (package keys `.workspace = true`, `[lints] workspace = true`, integration-test header of `docs/testing.md`).
2. `crates/lcp-crypto/Cargo.toml`: `name = "lcp-crypto"`, `description = "Readium LCP cryptography: the basic encryption profile, AES-256-CBC values and resources with XML Encryption padding, SHA-256, RSA signing, sealing at rest and secret types."`; `[dependencies]` `aes`, `cbc`, `sha2`, `getrandom`, `zeroize`, `aws-lc-rs`, `thiserror`, `hex`, `base64`, all `.workspace = true`; `[dev-dependencies]` `proptest.workspace = true` and `cbc = { workspace = true, features = ["block-padding", "alloc"] }` (the independent PKCS#7 check).
3. `src/lib.rs`: crate `//!` doc (what it does, no HTTP framework, database, async runtime or logging; modules are the API; secrets never appear in `Debug`, errors or logs), `#![deny(clippy::print_stdout, clippy::print_stderr)]`, then `pub mod error; pub mod hash; pub mod random; pub mod seal; pub mod secret; pub mod value; mod padding;`.
4. `src/error.rs`: `#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum CryptoError` with exactly these variants (section 03 uses some; it does not change this file): `Random`; `KeyLength { what: &'static str, expected: usize, actual: usize }`; `Encoding { what: &'static str, encoding: &'static str }`; `MalformedCiphertext` (length not a multiple of 16 or below 32); `InvalidPadding`; `KeyCheckMismatch`; `NotUtf8 { what: &'static str }`; `InvalidKeyId`; `KeyIdMismatch`; `Seal`; `Open`. Messages say what failed, never a value (for `Open`: "the sealed value could not be opened: wrong key, associated data or value").
5. `src/secret.rs`: `ContentKey`, `UserKey`, `LicenseKey`, each a newtype over `zeroize::Zeroizing<[u8; 32]>`, with `pub const LEN: usize = 32`, `pub fn from_bytes(bytes: [u8; 32]) -> Self`, `pub fn from_slice(bytes: &[u8]) -> Result<Self, CryptoError>` (`KeyLength`), `pub fn expose_secret(&self) -> &[u8; 32]`, a `Debug` impl writing `ContentKey(<redacted>)` (and likewise), and `impl zeroize::ZeroizeOnDrop`. No `Display`, `Clone`, `PartialEq` or serde (the crate has no serde dependency). Plus:
   - `ContentKey::generate() -> Result<Self, CryptoError>`: 32 bytes from `random::fill`.
   - `UserKey::from_passphrase(passphrase: &str) -> Self`: `hash::sha256(passphrase.as_bytes())` moved straight into the `Zeroizing` field (the hasher's state is zeroised by the `sha2` `zeroize` feature), no trimming or normalisation (LCP-4.2-3, LCP-4.2-5).
   - `UserKey::from_hex(text: &str) -> Result<Self, CryptoError>`: exactly 64 hex digits, either case (record 0012, OBS-7); `UserKey::from_base64(text: &str)`: standard alphabet, padded, 32 bytes decoded (`base64::engine::general_purpose::STANDARD`); anything else `Encoding` or `KeyLength`. Intermediate buffers in `Zeroizing`.
   Rustdoc of `from_bytes` says the caller's array is a copy the type cannot zeroise. A doc test marked `compile_fail` shows `format!("{}", key)` does not compile.
6. `src/random.rs`: `pub fn fill(dest: &mut [u8]) -> Result<(), CryptoError>` over `getrandom::fill`, mapping failure to `Random`; no fallback (architecture proposal, Content keys, IVs and random numbers).
7. `src/hash.rs`: `pub fn sha256(data: &[u8]) -> [u8; 32]`; `pub struct Sha256` with `new`, `update(&mut self, &[u8])`, `finalize(self) -> [u8; 32]`, `Default`, and `impl std::io::Write` (so a stream can be hashed with `io::copy`), over `sha2::Sha256` (0.11 API: `sha2::Digest`). Its rustdoc names its caller: the `hash` of the licence's `publication` link (LCP §3.5, LCP-3.5-9), which later tasks compute over the protected file without loading it into memory.
8. `src/padding.rs` (crate-private; section 03 reuses it): `pub(crate) const BLOCK: usize = 16`; `pub(crate) fn padded_final_block(tail: &[u8]) -> Option<[u8; 16]>`: `tail.len() < 16`, appends N = 16 − len bytes each of value N (PKCS#7, record 0012), `None` if `tail.len() >= 16`; `pub(crate) fn pad_len(last_block: &[u8; 16], decrypted_len: usize) -> Result<usize, CryptoError>`: N = last byte, `InvalidPadding` unless 1 ≤ N ≤ 16 and N ≤ `decrypted_len`; nothing else is checked (record 0012, AMB-CRY-6).
9. `src/value.rs`:
   - `pub const fn encrypted_value_len(plaintext_len: usize) -> usize`: `16 + 16 * (plaintext_len / 16 + 1)` (publication analysis, Producing).
   - `pub fn encrypt_value(key: &LicenseKey, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError>`: a fresh 16-byte IV from `random::fill`, then `encrypt_with_iv`.
   - `pub(crate) fn encrypt_with_iv(key: &[u8; 32], iv: &[u8; 16], plaintext: &[u8]) -> Vec<u8>`: `cbc::Encryptor::<aes::Aes256>::new(&(*key).into(), &(*iv).into())`, whole blocks with `BlockModeEncrypt::encrypt_block`, the last with `padding::padded_final_block`; output IV ‖ ciphertext. Use `chunks_exact`, not indexing. Block temporaries that hold plaintext (a Content Key, for instance) are `Zeroizing`.
   - `pub fn decrypt_value(key: &LicenseKey, value: &[u8]) -> Result<zeroize::Zeroizing<Vec<u8>>, CryptoError>`: `MalformedCiphertext` unless `value.len() >= 32` and a multiple of 16; split the IV; decrypt block by block with `cbc::Decryptor::<aes::Aes256>` and `BlockModeDecrypt::decrypt_block` into the returned `Zeroizing` buffer (no plaintext in plain temporaries); strip `padding::pad_len` bytes by truncating that buffer (consumer table of the cryptography analysis).
   Rustdoc: the format, that encryption writes PKCS#7 bytes and decryption accepts any pad bytes, and that a failed decryption says nothing about the key.
10. `src/seal.rs` (record 0012, Keys at rest):
    - `#[derive(Debug, Clone, PartialEq, Eq, Hash)] pub struct KeyId(String)` with `pub fn new(id: &str) -> Result<Self, CryptoError>` (1 to 64 characters of `A-Z a-z 0-9 . _ -`, else `InvalidKeyId`), `as_str`, and `Display`. The key ID is not secret.
    - `pub struct KeyEncryptionKey { id: KeyId, key: aws_lc_rs::aead::LessSafeKey }` with `pub fn new(id: KeyId, key: [u8; 32]) -> Result<Self, CryptoError>` and `pub fn from_slice(id: KeyId, key: &[u8]) -> Result<Self, CryptoError>` (`KeyLength`), built with `UnboundKey::new(&aead::AES_256_GCM, ..)` from a `Zeroizing` copy; rustdoc of `new` says the caller's array is a copy the type cannot zeroise (prefer `from_slice` over a `Zeroizing` buffer); `pub fn id(&self) -> &KeyId`; `Debug` printing the id and `<redacted>`.
    - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct SealedValue { pub key_id: KeyId, pub nonce: [u8; 12], pub ciphertext: Vec<u8> }` where `ciphertext` ends with the 16-byte tag. No byte encoding: storage (Phase 4) decides how to store the three fields.
    - `pub fn seal(&self, plaintext: &[u8], associated_data: &[u8]) -> Result<SealedValue, CryptoError>`: a fresh nonce from `random::fill`, then `pub(crate) fn seal_with_nonce(&self, nonce: [u8; 12], ..)` using `seal_in_place_append_tag(Nonce::assume_unique_for_key(nonce), Aad::from(associated_data), &mut buf)` (`Seal` on failure).
    - `pub fn open(&self, sealed: &SealedValue, associated_data: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError>`: `KeyIdMismatch` if `sealed.key_id != self.id`; else copy the ciphertext into a `Zeroizing<Vec<u8>>`, `open_in_place` on it and truncate it in place to the plaintext length; any failure is `Open`.
    Rustdoc names what the associated data must be for a Content Key (the publication id) and for licence material (licence id and profile URI), citing record 0012.
11. Fixtures and vectors (the values are throwaway test constants, not secrets):
    - NIST: download `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/aes/aesmmt.zip` (file `CBCMMT256.rsp`, `[ENCRYPT]` COUNT 0, 1 and 2), `.../documents/shs/shabytetestvectors.zip` (`SHA256ShortMsg.rsp`: `Len = 0`, `8`, `16`, `512`) and `.../documents/mac/gcmtestvectors.zip` (`gcmEncryptExtIV256.rsp`, block `[Keylen = 256] [IVlen = 96] [PTlen = 128] [AADlen = 128] [Taglen = 128]`, `Count = 0`: Key `92e11dcdaa866f5ce790fd24501f92509aacf4cb8b1339d50c9c1240935dd08b`, IV `ac93a1a6145299bde902f21a`, PT `2d71bcfa914e4ac045b2aa60955fad24`, AAD `1e0889016f67601c8ebea4943bc23ad6`, CT `8995ae2e6df3dbf96fac7b7137bae67f`, Tag `eca5aa77d51d4a0a14d9c51e1da474ab`). Download into a scratch folder outside the repository, copy the values into the tests as hex constants, and do not commit the `.rsp` files. Check every value you copy against the file.
    - OpenSSL: with `openssl version` (record it; 4.1.1 at `/opt/homebrew/bin/openssl` was available when this plan was written), make with a fixed throwaway key `K` and IV `IV`: (a) `printf '%s' "$ID" | openssl enc -aes-256-cbc -K $K -iv $IV | xxd -p` for a 36-character UUID-like `$ID` (12 pad bytes); (b) the same for 32 bytes of key-like plaintext (a full pad block); (c) a random-pad value: plaintext ‖ 11 bytes from `openssl rand 11` ‖ `0c`, encrypted with `-nopad`; (d) two invalid values encrypted with `-nopad` whose last decrypted byte is `00` and `11`; (e) `printf '%s' 'pässphrase ' | openssl dgst -sha256` (non-ASCII and a trailing space, LCP-4.2-5). Write the commands, the OpenSSL version and the date in `tests/fixtures/README.md`, and the outputs as constants in `tests/vectors.rs`, each next to its letter.
12. `docs/crates/lcp-crypto.md`: title, purpose and boundary (cite the architecture proposal, Crates; records 0012, 0010); headings `## Secrets`, `## Random bytes and hashing`, `## Values`, `## Sealing` filled from the code; and empty headings `## Resources`, `## Profiles and licence values` (section 03) and `## Signing` (section 09), each with "Filled when built." No link into `.tasks/`.

## Tests

New, unit (`#[cfg(test)] mod tests` in the file named):
- `value.rs` `cbcmmt256_encrypt`: for COUNT 0 to 2, `encrypt_with_iv(KEY, IV, PLAINTEXT)` starts with `IV` and continues with `CIPHERTEXT`, followed by exactly one more block (the pad block, since the vectors are whole blocks).
- `value.rs` `openssl_encrypt_vectors`: `encrypt_with_iv(K, IV, ..)` equals OpenSSL's output for (a) and (b), byte for byte (PKCS#7, AC2).
- `seal.rs` `gcm_kat`: `seal_with_nonce` gives `CT ‖ Tag` of the NIST vector; `open` returns PT.
- `padding.rs`: `padded_final_block` for tail lengths 0 and 15; `pad_len` accepts 1 and 16 and rejects 0, 17, and N above the decrypted length.

New, `crates/lcp-crypto/tests/vectors.rs` (header of `docs/testing.md`):
- `sha256_short_msg`: the four NIST vectors through `hash::sha256` and through `Sha256` fed in two parts.
- `user_key_from_passphrase_matches_openssl`: vector (e).
- `decrypts_openssl_values`: (a), (b) and the random-pad (c) through `decrypt_value` give the plaintexts (AC2).
- `rejects_invalid_padding`: (d) both give `InvalidPadding`.
- `rejects_malformed_values`: lengths 0, 16, 31, 33, 47 give `MalformedCiphertext`.
- `encrypt_value_writes_pkcs7`: `encrypt_value` output, split at 16, decrypts with `cbc::Decryptor::<aes::Aes256>::decrypt_padded_vec::<Pkcs7>` (dev feature) to the plaintext; length is `encrypted_value_len`; two encryptions of the same plaintext differ.
- `value_properties` (proptest, 256 cases): `decrypt_value` on arbitrary bytes up to 256 never panics; `encrypt_value` then `decrypt_value` round-trips plaintexts up to 1 KiB.
- `user_key_parsing`: hex upper and lower case accepted; 63 and 65 digits, a non-hex digit, URL-safe Base64, unpadded Base64 and 31-byte Base64 refused with `Encoding` or `KeyLength`.
- `secrets_redact_debug`: `format!("{:?}", key)` for each type contains `redacted` and none of the hex of the key. (Zeroising on drop comes from the `Zeroizing` field and is not tested: a marker-trait test would only check the impl written in step 5.)
- `sealing`: `open(seal(x, ad), ad) == x`; wrong associated data, a flipped ciphertext bit, another key with the same id, and another key id give `Open` or `KeyIdMismatch`; two seals have different nonces; `KeyId::new` refuses `""`, 65 characters, a space and `é`.

Run (affected only):
- `cargo test -p lcp-crypto`

## Docs

- `docs/crates/lcp-crypto.md`: created as in step 12.

## Flags

New crate and public crate API (`lcp-crypto`: `error`, `secret`, `random`, `hash`, `value`, `seal`). New dependencies: `aes`, `cbc`, `sha2` (with `zeroize`), `getrandom`, `zeroize`, `aws-lc-rs` (record 0012 names each; say so in the commit message with the licences and advisories of the plan's Dependencies table). `aws-lc-sys` needs a C compiler. Cryptographic design: settled by record 0012; nothing new.

## Manual checks

None.

## Notes

- `cipher` 0.5 converts arrays with `(&key).into()` / `&(*key).into()` into its `Key` and `Iv` types; this compiled in the probe for this plan.
- `aws-lc-rs` is used here only for AES-256-GCM; never call `EncryptingKey::encrypt` or anything that draws its own IV (record 0012).
- Do not add `Clone` to the secret types; a later section adds it when a caller needs it.

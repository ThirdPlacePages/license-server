# lcp-crypto

`lcp-crypto` is the cryptography library of LCP: the secret key types, random bytes, SHA-256, the AES-256-CBC value format of the basic encryption profile with XML Encryption padding, the encrypted values of a licence, streamed encryption of publication resources, the registry of encryption profiles, and AES-256-GCM sealing of data at rest ([architecture proposal, Crates](../architecture/architecture-proposal.md#crates)). It takes no HTTP framework, database or async runtime, emits no logs and takes bytes, never file paths. The backends are those of [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md): RustCrypto `aes`, `cbc` and `sha2`, `getrandom`, and `aws-lc-rs` for AES-256-GCM; RSA signing ([record 0010](../decisions/0010-canonical-form-and-signing.md)) comes with the Signing module.

## Modules

The modules are the API; the crate root re-exports nothing.

| Module | Main items |
|---|---|
| `error` | `CryptoError` |
| [`secret`](#secrets) | `ContentKey`, `UserKey`, `LicenseKey` |
| [`random`](#random-bytes-and-hashing) | `fill` |
| [`hash`](#random-bytes-and-hashing) | `sha256`, `Sha256` |
| [`value`](#values) | `encrypt_value`, `decrypt_value`, `encrypted_value_len` |
| [`resource`](#resources) | `ResourceEncryptor`, `ResourceDecryptor`, `encrypted_resource_len` |
| [`profile`](#profiles-and-licence-values) | `ProfileSpec`, `UserKeyDerivation`, `BasicProfile`, `Profiles`, `ProfileError` |
| [`license_values`](#profiles-and-licence-values) | `encrypt_content_key`, `decrypt_content_key`, `key_check`, `verify_key_check`, `encrypt_user_field`, `decrypt_user_field` |
| [`seal`](#sealing) | `KeyEncryptionKey`, `KeyId`, `SealedValue` |

**Errors.** `CryptoError` is one `#[non_exhaustive]` enum. Its messages name what failed (a key kind, an encoding, the pad length) and never hold a key, a plaintext, a ciphertext or other input.

## Secrets

`ContentKey`, `UserKey` and `LicenseKey` each hold 32 bytes in a `zeroize::Zeroizing` buffer, overwritten on drop ([architecture proposal, Zeroising](../architecture/architecture-proposal.md#zeroising-and-keeping-secrets-out-of-logs)). `Debug` writes `ContentKey(<redacted>)` and the like. There is no `Display`, `Clone`, comparison or serialisation; `expose_secret` gives the bytes to the code that needs them.

- `from_bytes` takes an array by value, a copy the type cannot zeroise; `from_slice` copies from the caller's buffer and refuses any length but 32 (`KeyLength`).
- `ContentKey::generate` draws 32 bytes from `random::fill`.
- `UserKey::from_passphrase` is SHA-256 of the passphrase's UTF-8 bytes, with no trimming or normalisation (LCP §4.2, LCP-4.2-3, LCP-4.2-5). The API and CLI take the User Key, not a passphrase (record 0012): `UserKey::from_hex` takes exactly 64 hexadecimal digits in either case, and `UserKey::from_base64` padded Base64 of the standard alphabet decoding to 32 bytes. Anything else is `Encoding` or `KeyLength`.
- `LicenseKey` is the key of a licence's values, derived from the User Key by the encryption profile. Values take a `LicenseKey` and resources a `ContentKey`, so the types cannot be swapped.

## Random bytes and hashing

`random::fill` fills a buffer from the operating system through `getrandom`, with no fallback: a failure is `Random`. Content Keys, IVs and AES-GCM nonces all come from it ([architecture proposal, Content keys, IVs and random numbers](../architecture/architecture-proposal.md#content-keys-ivs-and-random-numbers)).

`hash::sha256` hashes a slice. `hash::Sha256` hashes incrementally and implements `std::io::Write`, so a file can be hashed with `std::io::copy` without being loaded; it is meant for the `hash` of the licence's `publication` link (LCP §3.5, LCP-3.5-9). The `sha2` `zeroize` feature clears the hasher's state.

## Values

The format of a licence's `content_key`, `key_check` and encrypted user fields (LCP §6.3, LCP-6.3-3): a 16-byte IV followed by AES-256-CBC of the padded plaintext (XML Encryption 1.1 §5.2). `encrypted_value_len(n)` is `16 + 16 * (n / 16 + 1)`.

- `encrypt_value` takes a fresh IV from `random::fill` and pads with N bytes each of value N, 1 ≤ N ≤ 16 (PKCS#7, one of the paddings XML Encryption 1.1 §5.2.1 allows). No public function takes an IV.
- `decrypt_value` refuses a value shorter than 32 bytes or not a whole number of blocks (`MalformedCiphertext`). It decrypts block by block into a `Zeroizing` buffer, reads the last byte N, checks 1 ≤ N ≤ 16 and N ≤ the decrypted length (`InvalidPadding`), and removes N bytes without checking the others, so values with arbitrary pad bytes decrypt too (record 0012, Pad bytes).
- CBC has no integrity check. A wrong key usually gives `InvalidPadding` but may give garbage, so a failed decryption says nothing about the key; `key_check` is what checks it.

Encryption and decryption run block by block through `cbc`'s `Encryptor` and `Decryptor`, with no padding of the crate's own.

**Tests.** NIST CAVP `CBCMMT256` encryption vectors, and values made by OpenSSL 4.1.1: PKCS#7 pads of 12 and 16 bytes, random pad bytes, and pad lengths 0 and 17. Encrypted values also decrypt with `cbc`'s own PKCS#7 check. The commands are in `crates/lcp-crypto/tests/fixtures/README.md`.

## Sealing

AES-256-GCM under a key-encryption key, for data at rest (record 0012, Keys at rest), through `aws-lc-rs`'s `LessSafeKey` with a nonce we supply.

- `KeyId` is 1 to 64 characters of `A-Z a-z 0-9 . _ -`; it is not secret.
- `KeyEncryptionKey` holds a `KeyId` and a 32-byte key. `from_slice` refuses other lengths (`KeyLength`); `new` takes an array by value, a copy the type cannot zeroise. `Debug` shows the ID and `<redacted>`.
- `seal(plaintext, associated_data)` takes a fresh 96-bit nonce from `random::fill` and returns a `SealedValue`: the key ID, the nonce and the ciphertext followed by the 16-byte tag. How the three fields are stored is the caller's.
- `open(sealed, associated_data)` gives `KeyIdMismatch` if the value names another key ID, and `Open` for a wrong key, wrong associated data or an altered value. The plaintext comes back in a `Zeroizing` buffer.
- The associated data binds a value to its row: the publication id for a Content Key, and the licence id and profile URI for a licence's material.

**Tests.** The NIST CAVP `gcmEncryptExtIV256` vector with a 96-bit IV and 128-bit AAD and tag.

## Resources

A publication resource is a 16-byte IV followed by AES-256-CBC, under the Content Key, of the resource and its pad bytes: the value format applied to a stream (LCP §2.2, LCP-2.2-3; LCP-6.3-2). Deflate, when the resource is compressed first, is the caller's. `encrypted_resource_len(n)` is `16 + 16 * (n / 16 + 1)`, or `None` on overflow.

- `ResourceEncryptor::new(content_key, writer)` takes a fresh IV from `random::fill` and implements `std::io::Write`: whole blocks are encrypted as they fill and written to the inner writer through a 4 KiB buffer that starts with the IV. `finish` writes what is buffered, the last block with PKCS#7 pad bytes, flushes the inner writer and returns it. Dropping the encryptor without `finish` leaves the output truncated, with no error.
- `ResourceDecryptor::new(content_key, reader)` implements `std::io::Read`: it reads the IV, then at most 4 KiB of ciphertext at a time, and holds back the last decrypted block until the inner reader reaches end of file, where it reads the pad length N, checks 1 ≤ N ≤ 16, and removes N bytes without checking the others (record 0012, Pad bytes). `into_inner` returns the reader.
- Memory is fixed whatever the resource size: a partial plaintext block and 4 KiB of ciphertext in the encryptor; 4 KiB of ciphertext, 4 KiB of plaintext and the held block in the decryptor. Plaintext buffers and the decryptor's copy of the key are zeroised. Neither needs `Seek`, so they wrap a ZIP entry writer or reader.
- Errors come back as `std::io::Error`. A resource shorter than 32 bytes or not a whole number of blocks is `MalformedCiphertext`, and an invalid pad length `InvalidPadding`, inside an error of kind `InvalidData`; recover the `CryptoError` with `err.get_ref().and_then(|e| e.downcast_ref::<CryptoError>())`. Other errors are the inner reader's or writer's.

**Tests.** The NIST CAVP `CBCMMT256` COUNT 2 vector written in chunks of 1, 7, 16 and 33 bytes; OpenSSL resources of 1000 bytes with PKCS#7 and with random pad bytes, read with buffers of 1, 5 and 4096 bytes; truncated resources and pad lengths 0 and 17; resources of 0, 15, 16 and 70000 bytes that `cbc`'s own PKCS#7 check decrypts; the bound on what is buffered after 1 MiB; and property tests over random chunk sizes and arbitrary input.

## Profiles and licence values

A profile names one algorithm for each of four targets and is identified by a URI (LCP §6.2, LCP-6.2-1, LCP-6.2-3). The `profile` module has the URIs of the basic profile (LCP §6.3, LCP-6.3-1 to LCP-6.3-5):

| Constant | URI | Target |
|---|---|---|
| `BASIC_PROFILE_URI` | `http://readium.org/lcp/basic-profile` | the profile |
| `AES256_CBC_URI` | `http://www.w3.org/2001/04/xmlenc#aes256-cbc` | resources, the Content Key and user fields |
| `SHA256_URI` | `http://www.w3.org/2001/04/xmlenc#sha256` | the User Key |
| `RSA_SHA256_URI` | `http://www.w3.org/2001/04/xmldsig-more#rsa-sha256` | the signature |

- `ProfileSpec` holds a profile's URI, its four algorithm URIs, and whether it is `legacy` (existing readers support it) or `experimental`. `ProfileSpec::BASIC` is legacy and not experimental.
- `UserKeyDerivation` is what a profile implements: `spec`, and `derive`, from the `UserKey` to the `LicenseKey` of the licence's values. A new profile may change that routine while publications and Content Keys stay the same (Profile Upgrade note, NOTE-PU-2). Only the basic profile is in this repository (record 0009); a profile kept elsewhere implements the trait.
- `BasicProfile::derive` is the identity: the licence key is the User Key, SHA-256 of the passphrase (LCP-4.2-3).
- `Profiles` is the registry of the profiles a server can issue, empty when made. `register` refuses a URI already registered (`Duplicate`), a spec both legacy and experimental (`LegacyAndExperimental`: an experimental profile is never issued to a legacy reader), and a resource or Content Key algorithm other than AES-256-CBC or a signature algorithm other than RSA with SHA-256 (`UnsupportedAlgorithm`), the only ones implemented. `get` finds a profile by its exact URI; `uris`, `len` and `is_empty` list it; `Debug` shows the URIs. Which profile is the default belongs to the service.

The `license_values` module encrypts and decrypts a licence's values under the `LicenseKey`, in the value format. They take and give raw bytes; the licence builder applies Base64.

| Function | Value | Rows |
|---|---|---|
| `encrypt_content_key`, `decrypt_content_key` | `content_key/encrypted_value`, 64 bytes; decryption refuses any plaintext but 32 bytes (`KeyLength`) | LCP-3.4-5 |
| `key_check`, `verify_key_check` | `user_key/key_check`: the UTF-8 bytes of the licence `id`, as written | LCP-3.4-11, LCP-3.4-12 |
| `encrypt_user_field`, `decrypt_user_field` | an encrypted user field: UTF-8 text; decryption refuses other bytes (`NotUtf8`) | LCP-3.7-10 |

`verify_key_check` compares in constant time (`aws_lc_rs::constant_time`) and gives `KeyCheckMismatch` for every failure, a malformed value and an invalid pad length included, so a caller cannot tell a padding failure from a wrong id.

**Tests.** A `key_check`, an encrypted Content Key and an encrypted user field made by OpenSSL 4.1.1 under the User Key of a throwaway passphrase; round trips through `UserKey::from_passphrase` and `BasicProfile`, checked by `cbc`'s own PKCS#7 decryption; and each refusal of `Profiles`.

## Signing

Filled when built.

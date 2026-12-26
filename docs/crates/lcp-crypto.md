# lcp-crypto

`lcp-crypto` is the cryptography library of LCP: the secret key types, random bytes, SHA-256, the AES-256-CBC value format of the basic encryption profile with XML Encryption padding, and AES-256-GCM sealing of data at rest ([architecture proposal, Crates](../architecture/architecture-proposal.md#crates)). It takes no HTTP framework, database or async runtime, emits no logs and takes bytes, never file paths. The backends are those of [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md): RustCrypto `aes`, `cbc` and `sha2`, `getrandom`, and `aws-lc-rs` for AES-256-GCM; RSA signing ([record 0010](../decisions/0010-canonical-form-and-signing.md)) comes with the Signing module.

## Modules

The modules are the API; the crate root re-exports nothing.

| Module | Main items |
|---|---|
| `error` | `CryptoError` |
| [`secret`](#secrets) | `ContentKey`, `UserKey`, `LicenseKey` |
| [`random`](#random-bytes-and-hashing) | `fill` |
| [`hash`](#random-bytes-and-hashing) | `sha256`, `Sha256` |
| [`value`](#values) | `encrypt_value`, `decrypt_value`, `encrypted_value_len` |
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

Filled when built.

## Profiles and licence values

Filled when built.

## Signing

Filled when built.

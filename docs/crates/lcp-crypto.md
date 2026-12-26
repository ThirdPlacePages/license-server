# lcp-crypto

`lcp-crypto` is the cryptography library of LCP: the secret key types, random bytes, SHA-256, the AES-256-CBC value format of the basic encryption profile with XML Encryption padding, the encrypted values of a licence, streamed encryption of publication resources, the registry of encryption profiles, AES-256-GCM sealing of data at rest, RSA signing with the Provider Certificate, and the Provider Certificate's path, validity and revocation checks ([architecture proposal, Crates](../architecture/architecture-proposal.md#crates)). It takes no HTTP framework, database or async runtime, emits no logs and takes bytes, never file paths. The backends are those of [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md): RustCrypto `aes`, `cbc` and `sha2`, `getrandom`, `aws-lc-rs` for AES-256-GCM and RSA, `rustls-webpki` with its `aws-lc-rs` provider for certificate paths and CRLs, and `x509-cert` to parse certificates and CRLs; RSA signing follows [record 0010](../decisions/0010-canonical-form-and-signing.md).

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
| [`signing`](#signing) | `SigningCredential`, `verify_signature`, `certificate_der`, `CredentialError`, `SignatureError` |
| [`pki`](#certificate-checks) | `CertificateCheck`, `certificate_validity`, `Validity`, `RevocationStatus`, `PkiError`, `PathError` |

**Errors.** `CryptoError` is one `#[non_exhaustive]` enum; `signing` has its own, `CredentialError` and `SignatureError`, and `pki` has `PkiError` and `PathError`. Their messages name what failed (a key kind, an encoding, the pad length) and never hold a key, a plaintext, a ciphertext or other input.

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

The format of a licence's `content_key`, `key_check` and encrypted user fields (LCP §6.3, LCP-6.3-3): a 16-byte IV followed by AES-256-CBC of the padded plaintext (XML Encryption 1.1 §5.2). `encrypted_value_len(n)` is `16 + 16 * (n / 16 + 1)`, or `None` on overflow.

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

- `ResourceEncryptor::new(content_key, writer)` takes a fresh IV from `random::fill` and implements `std::io::Write`: whole blocks are encrypted as they fill and written to the inner writer through a 4 KiB buffer that starts with the IV. `finish` writes what is buffered, the last block with PKCS#7 pad bytes, flushes the inner writer and returns it. Dropping the encryptor without `finish` leaves the output truncated, with no error. After an error from `write`, `flush` or `finish` the output is unusable: drop the encryptor.
- `ResourceDecryptor::new(content_key, reader)` implements `std::io::Read`: it reads the IV, then at most 4 KiB of ciphertext at a time, and holds back the last decrypted block until the inner reader reaches end of file, where it reads the pad length N, checks 1 ≤ N ≤ 16, and removes N bytes without checking the others (record 0012, Pad bytes). `into_inner` returns the reader.
- Memory is fixed whatever the resource size: a partial plaintext block and 4 KiB of ciphertext in the encryptor; 4 KiB of ciphertext, 4 KiB of plaintext and the held block in the decryptor. Plaintext buffers, the decryptor's copy of the key and the cipher key schedules (the `aes` and `cbc` `zeroize` features, here and in Values) are zeroised on drop. Neither needs `Seek`, so they wrap a ZIP entry writer or reader.
- Errors come back as `std::io::Error`. A resource shorter than 32 bytes or not a whole number of blocks is `MalformedCiphertext`, and an invalid pad length `InvalidPadding`, inside an error of kind `InvalidData`; recover the `CryptoError` with `err.get_ref().and_then(|e| e.downcast_ref::<CryptoError>())`. Other errors are the inner reader's or writer's.

**Tests.** The NIST CAVP `CBCMMT256` COUNT 2 vector written in chunks of 1, 7, 16 and 33 bytes; OpenSSL resources of 1000 bytes with PKCS#7 and with random pad bytes, read with buffers of 1, 5 and 4096 bytes; decryption of up to 10 000 bytes through a reader that returns 1 to 17 bytes at a time with `Interrupted` errors in between; truncated resources and pad lengths 0 and 17; resources of 0, 15, 16 and 70000 bytes that `cbc`'s own PKCS#7 check decrypts; the bound on what is buffered after 1 MiB; and property tests over random chunk sizes and arbitrary input.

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
- `Profiles` is the registry of the profiles a server can issue, empty when made. `register` refuses a URI already registered (`Duplicate`), a spec both legacy and experimental (`LegacyAndExperimental`: an experimental profile is never issued to a legacy reader), and a resource or Content Key algorithm other than AES-256-CBC or a signature algorithm other than RSA with SHA-256 (`UnsupportedAlgorithm`), the only ones implemented. The registry keeps the spec it validated at `register`: `get` finds a profile by the exact URI of that spec; `uris`, `len` and `is_empty` list it; `Debug` shows the URIs. Which profile is the default belongs to the service.

The `license_values` module encrypts and decrypts a licence's values under the `LicenseKey`, in the value format. They take and give raw bytes; the licence builder applies Base64.

| Function | Value | Rows |
|---|---|---|
| `encrypt_content_key`, `decrypt_content_key` | `content_key/encrypted_value`, 64 bytes; decryption refuses any plaintext but 32 bytes (`KeyLength`) | LCP-3.4-5 |
| `key_check`, `verify_key_check` | `user_key/key_check`: the UTF-8 bytes of the licence `id`, as written | LCP-3.4-11, LCP-3.4-12 |
| `encrypt_user_field`, `decrypt_user_field` | an encrypted user field: UTF-8 text; decryption refuses other bytes (`NotUtf8`) | LCP-3.7-10 |

`verify_key_check` compares in constant time (`aws_lc_rs::constant_time`) and gives `KeyCheckMismatch` for every failure, a malformed value and an invalid pad length included, so a caller cannot tell a padding failure from a wrong id.

**Tests.** A `key_check`, an encrypted Content Key and an encrypted user field made by OpenSSL 4.1.1 under the User Key of a throwaway passphrase; round trips through `UserKey::from_passphrase` and `BasicProfile`, checked by `cbc`'s own PKCS#7 decryption; and each refusal of `Profiles`.

## Signing

A licence is signed with RSASSA-PKCS1-v1_5 and SHA-256 over its canonical form, by the private key of the Provider Certificate, an X.509 v3 certificate; the licence carries Base64 of the signature and of the certificate's DER, and `signature/algorithm` is `RSA_SHA256_URI` (LCP §5.2.1, LCP-5.2.1-1, LCP-5.2.1-4; LCP §5.4, LCP-5.4-3 to LCP-5.4-6). The `signing` module signs and verifies bytes; the canonical form and Base64 are the licence code's. Signing and verification are `aws-lc-rs` (`RSA_PKCS1_SHA256`, `RSA_PKCS1_2048_8192_SHA256`), which blinds every private-key operation, and certificates are parsed with `x509-cert` ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md), Backend).

**Certificates.** `certificate_der` takes a certificate in PEM or DER and returns its DER. Bytes that, after leading ASCII whitespace, start with `-----BEGIN` are one PEM block labelled `CERTIFICATE`, with nothing but whitespace after it; other bytes are DER. Either way the result must parse as an X.509 certificate (`CertificateUnreadable`).

**Credentials.** A `SigningCredential` is the Provider Certificate and its RSA private key. `SigningCredential::from_pem_or_der(certificate, private_key, at)` loads both and checks them at the time `at` ([record 0010](../decisions/0010-canonical-form-and-signing.md), Private key loading), in this order; the first that fails is the error:

| Check | Error |
|---|---|
| The certificate reads as by `certificate_der` | `CertificateUnreadable` |
| It is X.509 version 3 (LCP-5.2.1-1) | `NotVersion3` |
| Its key is RSA (`rsaEncryption`, `1.2.840.113549.1.1.1`) | `NotRsa` |
| The modulus has 2048 to 8192 bits | `UnsupportedKeySize { bits }` |
| The private key is unencrypted PKCS#8 (PEM `PRIVATE KEY`) or PKCS#1 (PEM `RSA PRIVATE KEY`); in DER, PKCS#8 is tried, then PKCS#1 | `PrivateKeyUnreadable`; a PEM `ENCRYPTED PRIVATE KEY` is `EncryptedPrivateKey` |
| The private key's public half is the certificate's key (LCP-5.2.1-4) | `KeyMismatch` |
| `notBefore` ≤ `at` ≤ `notAfter`, both inclusive (RFC 5280 §4.1.2.5) | `NotYetValid`, `Expired` |

Decoded PEM key bytes are held in a `Zeroizing` buffer. The key is held by `aws-lc-rs`. Encrypted PKCS#8 is not built, and checking the key file's permissions belongs to the code that opens it. A credential gives `certificate_der`, `certificate_sha256` (kept with each licence it signs), `not_before`, `not_after`, `is_valid_at` (inclusive) and `key_bits`. `Debug` shows the SHA-256 fingerprint in hex, the validity and the key size, never the key; there is no `Clone`.

**Signing.** `sign(message)` returns the RSASSA-PKCS1-v1_5 SHA-256 signature, as many bytes as the modulus. The scheme is deterministic, so the same key and message give the same signature (LCP-5.4-3); a backend failure is `SigningFailed`.

**Verification.** `verify_signature(certificate_der, message, signature)` parses the DER certificate (`CertificateUnreadable`), checks for an RSA key (`NotRsa`) of 2048 to 8192 bits (`UnsupportedKeySize`), and verifies; a signature that does not verify is `Invalid`. It checks neither the certificate's validity nor its path to a root: licence verification does that (record 0010, What our tools verify).

Error messages name the rule that failed, never key or certificate bytes.

**Tests.** Every key form (PKCS#8 and PKCS#1, PEM and DER) with the certificate in PEM and DER; sign then verify, with a flipped message bit, a flipped signature bit and another certificate refused; a signature made by OpenSSL 4.1.1 that verifies; each refusal: a mismatched key, the X.509 version 1 certificate of LCP §3.8 Example 6, an EC certificate, a 1024-bit certificate made by OpenSSL, a time one second outside the validity on each side and both bounds accepted, an encrypted key, and truncated certificate and key bytes; property tests over arbitrary and altered input. The commands are in `crates/lcp-crypto/tests/fixtures/README.md`; the live round trips with OpenSSL are in the [interoperability script](../implementation/interoperability.md).

## Certificate checks

The `pki` module checks a Provider Certificate the way LCP asks: issued by the License Authority's root, X.509 v3, valid at the licence's times and not revoked (LCP §5.2.1, LCP-5.2.1-1, LCP-5.2.1-5, LCP-5.2.1-6; LCP §5.5.1, LCP-5.5.1-1, LCP-5.5.1-3, LCP-5.5.1-4). What our tools verify is [record 0010](../decisions/0010-canonical-form-and-signing.md), What our tools verify; the semantics below are [record 0019](../decisions/0019-certificate-checks-in-verification.md); the backend is `rustls-webpki` with its `aws-lc-rs` provider for paths and CRLs, and `x509-cert` for parsing ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md), Backend). Each check has its own typed result, so a caller reports the path, the dates and revocation apart.

**Validity.** `certificate_validity(der)` reads `notBefore` and `notAfter` into a `Validity`; a certificate that does not parse, or a date `time` cannot hold, is `CertificateUnreadable`, and `notBefore` after `notAfter` is `InvertedValidity`, so a `Validity` always has `not_before <= not_after`. `contains(at)` is inclusive at both ends (RFC 5280 §4.1.2.5). `clamp(at)` moves `at` into the period; the licence code checks the path at the signing time clamped this way, so a certificate outside its dates is reported by the dates, not as a broken path.

**Inputs.** `CertificateCheck::new(roots, intermediates, crls)` takes one or more roots, any intermediates and any CRLs. Certificates are PEM (`CERTIFICATE`) or DER, as `signing::certificate_der` reads them; CRLs are PEM (`X509 CRL`) or DER. Refusals name the input and its position: `NoRoot`, `RootUnreadable { index }`, `IntermediateUnreadable { index }`, `CrlUnreadable { index }` (also any list `webpki` does not support: not version 2, no `nextUpdate`, delta, indirect, an unsupported issuing distribution point or reason) and `DuplicateCrlIssuer { index }` for the later of two lists with the same issuer, so that no list can hide another. `has_crls()` says whether any list was given. `Debug` prints the three counts only.

**Path.** `verify_path(der, at)` builds the path from the certificate through the intermediates to a root, every certificate valid at `at`. Any extended key usage is accepted and none is required; signatures may use any algorithm of the `aws-lc-rs` provider except ML-DSA (RSA PKCS#1 v1.5, RSA-PSS, ECDSA P-256, P-384 and P-521, Ed25519). The roots' own dates are not checked: a trust anchor carries no validity period (RFC 5280 §6.1).

| `PathError` | Meaning |
|---|---|
| `Unreadable` | A certificate of the path does not parse |
| `NotVersion3` | The certificate is not X.509 v3 (LCP-5.2.1-1) |
| `UnknownIssuer` | No path leads to a root given |
| `BadSignature` | A signature of the path does not verify, as with a root of the same name and another key |
| `UnsupportedAlgorithm` | A signature algorithm outside the list above |
| `NotYetValid`, `Expired` | A certificate of the path is outside its dates at `at` |
| `CaAsEndEntity` | The certificate is a CA |
| `InvalidChain` | Basic constraints, path length, depth or extensions are broken |
| `TimeOutOfRange` | `at` is before 1970 |
| `Rejected` | Any other refusal |

**Revocation.** `check_revocation(der, path_time, now)` checks the certificate against the lists given, with the path built at `path_time` and the lists' freshness judged at `now`: the path runs at the licence's signing time, a list is current or not when the check is made. With no list it is `NotCovered`. Otherwise two passes run: the provider certificate against the list of its issuer, which must be given; then every certificate of the path against any list given, a missing list for an intermediate being no failure (RFC 5280 §6.1.3 (a)(3)). A path that does not verify is the `Err(PathError)`, and revocation is not checked then.

| `RevocationStatus` | Meaning |
|---|---|
| `NotRevoked` | Covered, on no list given, and the provider's list is fresh |
| `Revoked` | The certificate is on its issuer's list, whatever that list's dates |
| `IssuerRevoked` | An intermediate of the path is on a list given |
| `NotCovered` | No list given covers the certificate |
| `ListExpired` | Not revoked, but the provider's list has `nextUpdate` at or before `now` |
| `ListUnusable` | A list does not verify: its signature, algorithm, or its issuer's right to sign CRLs |

Nothing is fetched from the network: roots, intermediates and lists all come from the caller. No error or `Debug` output holds certificate or CRL bytes.

**Tests.** `crates/lcp-crypto/tests/pki.rs`, with chains and CRLs that `lcp-test-support` generates at test time: a path to a root in PEM and DER, through an intermediate with the TLS server extended key usage, and without the intermediate; a root of the same name and another key, an unrelated root, a root as end entity, the version 1 certificate of LCP §3.8 Example 6, garbage and a time before 1970; the path one second outside each bound and at both bounds; validity, `contains`, `clamp` and inverted dates; every revocation status, including a root list revoking an intermediate, a stale list revoking the provider (`Revoked`) and a list due exactly at `now` (`ListExpired`); every input refusal, a stale list followed by a fresh one (`DuplicateCrlIssuer`), PEM and DER lists and a `Debug` without certificate bytes; and a property test over arbitrary and altered certificates and CRLs. No test uses EDRLab's or Thorium's list. The [interoperability script](../implementation/interoperability.md#licences) compares `NotRevoked` and `Revoked` with `openssl verify -crl_check`.

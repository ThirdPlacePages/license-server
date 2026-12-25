# 0012: Cryptographic backend, padding and keys at rest

- Status: Accepted
- Date: 2026-12-25

## Context

The server needs AES-256-CBC with XML Encryption padding, streamed over large resources, SHA-256, RSA PKCS#1 v1.5 signing, and a way to keep Content Keys and the material of fresh licences safe at rest (cryptography analysis, Primitives an implementation needs; Secrets). The architecture review found that `aws-lc-rs` streams CBC only with PKCS#7 padding, that the stored licence material is a passphrase-guessing oracle, and that AWS-LC blinds RSA signing. Decided during an unsupervised run in which the product owner role was delegated. OD-14, OD-25, OD-26 and OD-40 take the recommended option; OD-13 departs from it, taking option (c).

Documents that bear on it:

- [Architecture proposal](../architecture/architecture-proposal.md#third-party-crates): crates and advisories; [RSA and the timing advisory](../architecture/architecture-proposal.md#rsa-and-the-timing-advisory); [Secrets](../architecture/architecture-proposal.md#secrets-what-is-held-and-how).
- [Cryptography analysis](../specifications/cryptography-analysis.md#amb-cry-6-pad-bytes): AMB-CRY-6, AMB-CRY-8, the secrets table.
- [Open decisions](../implementation/open-decisions.md): OD-13, OD-14, OD-25, OD-26, OD-40.

## Decision

### Backend (OD-13, ARCH-15)

| Use | Crate |
| --- | --- |
| RSA PKCS#1 v1.5 SHA-256 signing and verification (LCP-5.4-3, LCP-6.3-5) | `aws-lc-rs` (`RSA_PKCS1_SHA256` to sign; `RSA_PKCS1_2048_8192_SHA256` to verify) |
| AES-256-GCM for data at rest | `aws-lc-rs` (`aead::LessSafeKey` with a nonce we supply) |
| AES-256-CBC for the LCP value and resource format (LCP-6.3-2, LCP-6.3-3) | RustCrypto `aes` with `cbc`, block by block, no built-in padding |
| SHA-256 (LCP-4.2-3, LCP-6.3-4, LCP-3.5-9) | RustCrypto `sha2` |
| X.509 path and CRL checks | `rustls-webpki` with its `aws-lc-rs` feature; `x509-cert` for parsing |
| Random bytes: Content Keys, IVs, AES-GCM nonces | `getrandom`, behind one `lcp-crypto` function |

- `cbc`'s `Encryptor` and `Decryptor` process blocks through `&mut self`, keeping the chaining state, so a resource streams in bounded memory and decryption without padding needs no mode chained by hand.
- RSA blinding uses AWS-LC's own generator: AWS-LC blinds every private-key operation and exponentiates in constant time (`crypto/fipsmodule/rsa/rsa_impl.c`). No other operation draws randomness inside `aws-lc-rs`; `EncryptingKey::encrypt`, which makes its own IV, is not used.
- The `rsa` crate is not a dependency.

### Pad bytes (OD-14, AMB-CRY-6)

- Encryption pads to the 16-byte block with N bytes each of value N, 1 ≤ N ≤ 16: a PKCS#7 padding, which is one choice of the arbitrary bytes XML Encryption 1.1 §5.2.1 allows.
- Decryption reads the last byte N, checks 1 ≤ N ≤ 16 and N ≤ the plaintext length, removes N bytes and checks nothing else, so values with random pad bytes (OBS-8) decrypt too.

### Fresh licences and the User Key (OD-25, ARCH-4)

- At issue the service encrypts `content_key`, `key_check` and the user fields under the licence key derived from the User Key, for the default legacy profile and every other enabled profile, and keeps those encrypted values. Every fresh licence reuses them unchanged; only `updated`, `rights` and `signature` change.
- The server stores no User Key and no passphrase. A profile enabled after issue reaches an existing licence only when the operator supplies the User Key again.

### Passphrases (OD-26, ARCH-5)

- The admin API and the CLI take the User Key only: 32 bytes, as hex or Base64; any other length is refused (AMB-CRY-8, LCP-4.2-3). No passphrase is accepted, so none travels or is stored (LCP-4.4-4, LCP-4.4-5, LCP-4.4-7).

### Keys at rest (OD-40, ARCH-3)

- A key-encryption key of 32 bytes is read at start from a file outside the database, at a path in the settings, refused if others can read it. Several may be configured, each with a key ID; one is current for new writes.
- Sealed under it with AES-256-GCM, with a fresh 96-bit nonce from `getrandom` per seal and the key ID stored beside the value:
  - each publication's Content Key, with the publication id as associated data;
  - each licence's material, that is the encrypted `content_key`, `key_check` and encrypted user fields, as one value per licence and profile, with the licence id and profile URI as associated data.
- `text_hint`, the hint URL and the clear `user.id` stay in clear.
- Rotation: values sealed under a retired key ID are opened with it and sealed again under the current one by an operator command; a key ID is removed from the settings only when nothing refers to it.
- Each publication and each licence profile is sealed once at creation and once per rotation, so the number of seals per key grows with the catalogue and the licences issued, not with requests.

## Consequences

- The build needs a C compiler for `aws-lc-sys`, and the distribution keeps its BSD-3-Clause and MIT-0 notices.
- Two cryptographic code bases are in the build: AWS-LC for RSA and GCM, RustCrypto for CBC and SHA-256.
- Values also decrypt where PKCS#7 is checked, and test vectors are simpler.
- A database dump without the key-encryption key opens no Content Key and gives no offline test of any user's passphrase. Each licence file still holds its own `key_check`, as LCP requires.
- Losing the key-encryption key loses every Content Key and every stored licence: the operator keeps a copy apart from database backups.
- The operator's platform hashes passphrases; a change of passphrase does not reach existing licences.

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT); [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3.4, §4, §5.4, §6.3, Revision 5, BSD 3-Clause; [XML Encryption 1.1](https://www.w3.org/TR/xmlenc-core1/) §5.2.1, W3C; docs.rs pages of `aws-lc-rs` 1.20.0, `cbc` 0.2.1 and `rustls-webpki` 0.103.17, and [AWS-LC `rsa_impl.c`](https://github.com/aws/aws-lc/blob/main/crypto/fipsmodule/rsa/rsa_impl.c), listed under Sources in the architecture proposal.

# 09: RSA signing, verification and signing credentials

After: 02, 07

## Goal

Add `lcp_crypto::signing`: load a signing credential (provider certificate and RSA private key, PEM or DER, PKCS#8 or PKCS#1), refuse it unless the key matches the certificate, the certificate is X.509 v3 with an RSA key of 2048 to 8192 bits and the given time is inside its validity; sign bytes with RSASSA-PKCS1-v1_5 SHA-256; and verify such a signature with a certificate.

## Acceptance criteria

- AC7: "RSA signatures made by the library verify with OpenSSL and the reverse; a certificate that does not match its key, is not X.509 v3 or is outside its validity is refused." Here: the refusals, and the OpenSSL-made vector committed as public material; the live round trips with OpenSSL run in section 12.
- AC8: here, rustdoc and `docs/crates/lcp-crypto.md`, `## Signing`.
- Signing credentials are checked when loaded (proposal, Behaviour; record 0010, Private key loading).

## Specification

- LCP §5.2.1 (`releases/lcp/latest.md`, line 662): the Provider Certificate is X.509 v3 (LCP-5.2.1-1); the signing key is the private key of that certificate (LCP-5.2.1-4). LCP §5.4 (line 758): RSASSA-PKCS1-v1_5 with SHA-256 over the canonical form, Base64 of the signature, Base64 of the DER certificate (LCP-5.4-3 to LCP-5.4-6); `signature/algorithm` is `http://www.w3.org/2001/04/xmldsig-more#rsa-sha256` (LCP-3.8-2, RFC 9231 §2.3.2). The canonical form and Base64 are `lcp-protocol`'s and Phase 3's; this section signs and verifies bytes.
- Record 0010, Private key loading: unencrypted PKCS#8 or PKCS#1, PEM or DER; at load: the key matches the certificate, the certificate is X.509 v3, the key is RSA of 2048 to 8192 bits, the time is inside the validity (`notBefore` ≤ t ≤ `notAfter`, RFC 5280 §4.1.2.5, inclusive). Encrypted PKCS#8 is not built. The Unix file-mode check belongs to the code that opens the file (plan decision E2, Phase 5).
- Record 0012, Backend: `aws-lc-rs` `RSA_PKCS1_SHA256` to sign and `RSA_PKCS1_2048_8192_SHA256` to verify; AWS-LC blinds private-key operations; `x509-cert` parses certificates. RSA PKCS#1 v1.5 is deterministic (LCP-5.4-3), so the same key and message give the same signature.
- `docs/specifications/cryptography-analysis.md`, The §5.4.1 signature and certificate as a test vector: the specification's example certificate is X.509 version 1, a ready-made refusal case; its signature is not an RSA-SHA256 vector.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `x509-cert = { version = "0.3.2", features = ["pem"] }`
- `Cargo.lock`: modify
- `crates/lcp-crypto/Cargo.toml`: modify, add `x509-cert` and `time` to `[dependencies]` and `lcp-test-support` to `[dev-dependencies]`
- `crates/lcp-crypto/src/lib.rs`: modify, add `pub mod signing;`
- `crates/lcp-crypto/src/signing.rs`: create
- `crates/lcp-crypto/tests/signing.rs`: create
- `crates/lcp-crypto/tests/fixtures/README.md`: modify, the commands for the files below
- `crates/lcp-crypto/tests/fixtures/openssl/rsa2048-cert.pem`, `message.bin`, `message.sig`, `rsa1024-cert.pem`: create (public material only; the private keys are deleted after use)
- `crates/lcp-crypto/tests/fixtures/readium/lcp-3.8-example-certificate.b64`, `tests/fixtures/readium/README.md`: create
- `docs/crates/lcp-crypto.md`: modify, fill `## Signing`

Must not touch:
- `crates/lcp-crypto/src/error.rs`, `secret.rs`, `value.rs`, `seal.rs`, `resource.rs`, `profile.rs`, `license_values.rs`: sections 01 and 03 (signing has its own error types).
- `crates/lcp-publication/**`: section 10 runs in parallel.

## Steps

1. `src/signing.rs`:
   - `#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum CredentialError { CertificateUnreadable, NotVersion3, NotRsa, UnsupportedKeySize { bits: usize }, PrivateKeyUnreadable, EncryptedPrivateKey, KeyMismatch, NotYetValid, Expired }` and `#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum SignatureError { CertificateUnreadable, NotRsa, UnsupportedKeySize { bits: usize }, Invalid, SigningFailed }`; messages name the rule, never bytes.
   - `pub fn certificate_der(certificate: &[u8]) -> Result<Vec<u8>, CredentialError>`: PEM when the bytes, after leading ASCII whitespace, start with `-----BEGIN`: `x509_cert::der::pem::decode_vec`, label `CERTIFICATE`, nothing but whitespace after the block; otherwise DER as given. Then `x509_cert::Certificate::from_der` must succeed (`CertificateUnreadable`).
   - Private key bytes: PEM label `PRIVATE KEY` → `aws_lc_rs::rsa::KeyPair::from_pkcs8`; `RSA PRIVATE KEY` → `KeyPair::from_der`; `ENCRYPTED PRIVATE KEY` → `EncryptedPrivateKey`; any other label → `PrivateKeyUnreadable`; DER: `from_pkcs8`, then `from_der`, else `PrivateKeyUnreadable`. Decoded PEM bytes live in `Zeroizing`.
   - `pub struct SigningCredential { certificate_der: Vec<u8>, key: aws_lc_rs::rsa::KeyPair, not_before: OffsetDateTime, not_after: OffsetDateTime, fingerprint: [u8; 32], bits: usize }` and `pub fn from_pem_or_der(certificate: &[u8], private_key: &[u8], at: time::OffsetDateTime) -> Result<Self, CredentialError>`, checking in this order: certificate readable; `tbs_certificate().version()` is `V3` (`NotVersion3`); SPKI algorithm OID `1.2.840.113549.1.1.1` (`NotRsa`); the modulus size from `aws_lc_rs::rsa::PublicKey::from_der(spki.subject_public_key.raw_bytes())` (`modulus_len() * 8`) between 2048 and 8192 (`UnsupportedKeySize`); the private key readable; `key.public_key().as_ref()` equal to the SPKI's `RSAPublicKey` bytes (`KeyMismatch`; probed: these bytes are equal for a matching pair); `at` before `notBefore` (`NotYetValid`) or after `notAfter` (`Expired`), with times from `Validity` through `to_unix_duration()` and `OffsetDateTime::from_unix_timestamp`.
   - Accessors: `certificate_der(&self) -> &[u8]`, `certificate_sha256(&self) -> [u8; 32]` (`hash::sha256` of the DER; record 0010 keeps it per licence), `not_before`, `not_after`, `is_valid_at(&self, at) -> bool` (inclusive), `key_bits(&self) -> usize`.
   - `pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, SignatureError>`: `self.key.sign(&aws_lc_rs::signature::RSA_PKCS1_SHA256, &aws_lc_rs::rand::SystemRandom::new(), message, &mut signature)` into a buffer of `public_modulus_len()` bytes (`aws-lc-rs` ignores the random source; record 0012).
   - `Debug` for `SigningCredential` prints the fingerprint in hex, the validity and the key size, never the key.
   - `pub fn verify_signature(certificate_der: &[u8], message: &[u8], signature: &[u8]) -> Result<(), SignatureError>`: parse the certificate (`CertificateUnreadable`), RSA OID (`NotRsa`), size check, then `aws_lc_rs::signature::UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, spki.subject_public_key.raw_bytes()).verify(message, signature)` (`Invalid`). It checks neither the certificate's validity nor its path: that is `verify_license` in Phase 3 (record 0010, What our tools verify).
   Rustdoc on each item cites the LCP rows and record 0010.
2. Fixtures (public material only; record the OpenSSL version and date in `tests/fixtures/README.md`):
   - `openssl req -x509 -newkey rsa:2048 -nodes -keyout /tmp-outside-repo/key.pem -out rsa2048-cert.pem -subj "/CN=lcp-crypto openssl vector" -days 3650`; `message.bin` holding `lcp-crypto signing vector\n`; `openssl dgst -sha256 -sign key.pem -out message.sig message.bin`; then delete `key.pem`. Check `openssl x509 -in rsa2048-cert.pem -noout -text` says Version 3.
   - `openssl req -x509 -newkey rsa:1024 -nodes -keyout <outside>/k1024.pem -out rsa1024-cert.pem -subj "/CN=lcp-crypto 1024" -days 3650` (if OpenSSL refuses 1024 bits under its security level, add `-sigopt` or `-config` options as needed and write them in the README); delete the key.
   - `lcp-3.8-example-certificate.b64`: the `certificate` value of LCP §3.8 Example 6 (`releases/lcp/latest.md`, line 580), verbatim; `tests/fixtures/readium/README.md` gives the source, commit `812dd91d6b90087e657a5c94d04e6f16abd8873b` and the BSD 3-Clause notice (follow `crates/lcp-protocol/tests/fixtures/readium/README.md`).
3. `docs/crates/lcp-crypto.md`, `## Signing`: what a credential is, the load checks and their order, signing, verification and what it does not check, records 0010 and 0012.

## Tests

New, `crates/lcp-crypto/tests/signing.rs` (header of `docs/testing.md`), with `lcp_test_support::certs`:
- `loads_every_key_form`: the provider of `shared_chain()` loads with the certificate in PEM and DER and the key as PKCS#8 PEM, PKCS#8 DER, PKCS#1 PEM and PKCS#1 DER; `key_bits()` is 2048; `certificate_sha256()` equals `hash::sha256(certificate_der)`; `Debug` holds no key bytes (compare with the hex of `private_key_pkcs8_der`).
- `sign_then_verify`: `sign` then `verify_signature` with the provider certificate succeeds; a flipped message bit, a flipped signature bit and the root's certificate give `Invalid`; signing twice gives the same bytes (deterministic, LCP-5.4-3).
- `verifies_openssl_vector`: `verify_signature(certificate_der(rsa2048-cert.pem), message.bin, message.sig)` succeeds; with one byte of the message changed, `Invalid` (an independent signer, AC7).
- `refuses_bad_credentials` (AC7): provider certificate with the root's key → `KeyMismatch`; the LCP §3.8 example certificate (version 1) with the provider key → `NotVersion3`; `ec_certificate_der()` → `NotRsa`; `rsa1024-cert.pem` → `UnsupportedKeySize { bits: 1024 }`; a chain built with `chain_with` and validity 2030-01-01 to 2031-01-01 at 2029-12-31T23:59:59Z → `NotYetValid`, at 2031-01-01T00:00:01Z → `Expired`, at both bounds exactly → accepted; a key PEM labelled `ENCRYPTED PRIVATE KEY` → `EncryptedPrivateKey`; truncated certificate and key bytes → `CertificateUnreadable`, `PrivateKeyUnreadable`.
- `verify_refuses_unusable_certificates`: `verify_signature` with the 1024-bit certificate → `UnsupportedKeySize`; with garbage → `CertificateUnreadable`; with the EC certificate → `NotRsa`.
- `parsers_never_panic` (proptest, 128 cases): `from_pem_or_der` and `verify_signature` over arbitrary bytes up to 2 KiB, and over the provider certificate with random bytes overwritten.

Run (affected only):
- `cargo test -p lcp-crypto --test signing`
- `cargo test -p lcp-crypto` (the vectors of sections 01 and 03 still pass)

## Docs

- `docs/crates/lcp-crypto.md`: `## Signing`.

## Flags

Public crate API change (`lcp_crypto::signing`). New dependency `x509-cert` (reason, licence, no advisory; say so in the commit message); `time` from the workspace. Cryptographic design: settled by records 0010 and 0012. Committed OpenSSL material is certificates, a message and a signature only; no private key.

## Manual checks

None.

## Notes

- OpenSSL 4.x may refuse a 1024-bit key at its default security level; the refusal case only needs the certificate, which any tool may produce: note the command that worked.
- Keep `SigningCredential` free of `Clone` until a caller needs it; the service holds credentials behind its own types (Phase 4).

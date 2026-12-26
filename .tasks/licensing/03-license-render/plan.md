# 03: Rendering and signing a licence

After: 02

## Goal

Add `lcp_license::render`: choose the signing credential as record 0010 says, build the License Document from a record for a profile, sign its canonical form with RSA-SHA256 and return the bytes, the document, the certificate fingerprint and which step of the choice applied. The same record always renders the same bytes.

## Acceptance criteria

- AC1: "An issued licence validates against the Readium schema and OpenSSL verifies its signature over the canonical form." Here: the schema in `cargo test` and an independent canonicaliser and verifier (plan E8); OpenSSL in section 05.
- AC2: here, the rendered document's `content_key`, `key_check` and user fields, read back from its JSON, decrypt with the independent decryptor to the Content Key, the id and the values.
- AC3: "Rendering a record twice gives the same bytes; changing its end date changes only `updated`, `rights` and `signature`."
- AC5: "The credential choice of record 0010 holds, including the refusal when no certificate is valid."
- AC7: `RenderedLicense`, `CredentialChoice` and `RenderError` show no licence id, key or personal data in `Debug` or messages.
- Proposal, Behaviour: "Rendering takes a record and the signing credentials and returns the signed License Document; the same record renders the same bytes."

## Specification

- LCP 1.0 Rev 5 §5.3 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lcp/latest.md`, line 672) and §5.4 (line 758): the canonical form without `signature`, RSASSA-PKCS1-v1_5 with SHA-256 over it, Base64 of the signature and of the DER certificate (LCP-5.4-2 to LCP-5.4-6); `signature/algorithm` is `http://www.w3.org/2001/04/xmldsig-more#rsa-sha256` (LCP-3.8-2). RSA PKCS#1 v1.5 is deterministic (LCP-5.4-3), so a record renders the same bytes.
- LCP §5.2.1 (line 662): the licence carries the Provider Certificate (LCP-5.2.1-3) and is signed with its private key (LCP-5.2.1-4).
- Record 0010, Signing credential and certificate time: in order, (1) a credential valid at both `issued` and `updated`; (2) else one valid at `updated`, with a warning naming the record version and the certificate fingerprint, never the licence id; (3) else refuse. A licence never updated signs at `issued`. Validity is `notBefore` ≤ t ≤ `notAfter` (RFC 5280 §4.1.2.5).
- Record 0012 and the architecture proposal, Producing a fresh licence: a fresh licence reuses the encrypted values of the first issue; only `updated`, `rights` and `signature` change.
- Record 0020: links and their order (built by `LicenseRecord::unsigned`), the `Specification` form is signed, the first credential in the caller's order wins, step 2 is reported to the caller, and rendering takes no current time: record 0010 is applied exactly, by `issued` and `updated` (LCP-5.5.1-4, LCP-5.2.1-5); an expired credential cannot be loaded, so re-rendering never-updated licences after a certificate expires is Phase 5's decision.

## Files

Owns:
- `crates/lcp-license/src/render.rs`: replace the one-line stub of section 02
- `crates/lcp-license/tests/render.rs`: create
- `docs/crates/lcp-license.md`: modify, fill `## Rendering` only

Must not touch:
- `crates/lcp-license/src/lib.rs`, `src/record.rs`, `src/issue.rs`, `Cargo.toml`, `tests/common/mod.rs`, `tests/issue.rs`: section 02. If `record.rs` lacks something rendering needs, stop and report.
- `crates/lcp-license/src/verify.rs`, `tests/verify.rs`, `docs/crates/lcp-license-verification.md`: section 04, in parallel.
- `Cargo.lock`, any `Cargo.toml`: no dependency change.

## Steps

1. Read on the tip: `crates/lcp-license/src/record.rs`, `tests/common/mod.rs`, `crates/lcp-crypto/src/signing.rs` (`SigningCredential::{is_valid_at, sign, certificate_der, certificate_sha256}`, `SignatureError`), `crates/lcp-protocol/src/license/build.rs` (`UnsignedLicense::{canonical_bytes, with_signature}`, `NewSignature`) and `docs/decisions/0010-canonical-form-and-signing.md`, Signing credential and certificate time.
2. `src/render.rs` (`//!` doc citing LCP §5.4, records 0010 and 0020):
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub enum CredentialChoice { IssuedAndUpdated, UpdatedOnly }`: rustdoc of `UpdatedOnly` quotes record 0010 step 2 and says the caller logs the warning with the record version and the fingerprint, never the licence id.
   - `pub fn choose_credential<'a>(credentials: &'a [SigningCredential], issued: Timestamp, updated: Option<Timestamp>) -> Result<(&'a SigningCredential, CredentialChoice), RenderError>`: with `signing = updated.unwrap_or(issued)`, the first credential with `is_valid_at(issued) && is_valid_at(signing)` → `IssuedAndUpdated`; else the first with `is_valid_at(signing)` → `UpdatedOnly`; else `NoValidCredential`. Times through `Timestamp::as_datetime`.
   - `pub struct RenderedLicense { pub bytes: Vec<u8>, pub document: LicenseDocument, pub certificate_sha256: [u8; 32], pub credential: CredentialChoice }`: rustdoc says `bytes` are what is served with `LICENSE_MEDIA_TYPE`, and that storage keeps `certificate_sha256` (record 0020). `Debug` shows `certificate_sha256` in hex, `credential`, `bytes.len()` and the document's own redacted `Debug`; never `bytes`.
   - `pub fn render_license(record: &LicenseRecord, profile: &str, credentials: &[SigningCredential]) -> Result<RenderedLicense, RenderError>`: `choose_credential(credentials, record.issued, record.updated)?`; `record.unsigned(profile)?`; `canonical_bytes(CanonicalForm::Specification)?`; `credential.sign(&canonical)?`; `with_signature(NewSignature { algorithm: RSA_SHA256_URI.to_owned(), certificate: credential.certificate_der().to_vec(), value })?`; `bytes = document.to_json_bytes()`. Rustdoc: the profile is usually `record.default_profile()`; the result is deterministic for a record, a profile and a credential.
   - `#[derive(Debug, thiserror::Error)] #[non_exhaustive] pub enum RenderError { NoValidCredential, Record(#[from] RecordError), Canonical(#[from] CanonicalError), Signing(#[from] SignatureError), Build(#[from] BuildError) }`. `NoValidCredential`'s message: "no signing certificate is valid at the licence's last update". Check that `SignatureError` and `BuildError` messages hold no input value (Phase 2 and Phase 1 rules); do not wrap a third-party error.
3. `docs/crates/lcp-license.md`, `## Rendering`: what it takes and returns, the credential choice with the three steps and the caller's warning, determinism and why (record 0012, LCP-5.4-3), the served bytes and media type, the fingerprint, records 0010 and 0020.

## Tests

New, `crates/lcp-license/tests/render.rs` (header of `docs/testing.md`), with `tests/common/mod.rs` and `lcp_test_support::certs`:
- `valid_against_the_schema` (AC1): `render_license(&issue_sample(now), default, &[credential(&shared_chain().provider, now)])` bytes are valid for `license_schema()`; so are a purchase without rights and a licence with the name in clear and no status URL.
- `signature_verifies_independently` (AC1): `independent_verify(certificate from the bytes' signature, independent_canonical(bytes), signature value)` is true; with one character of `rights.end` changed in the JSON it is false; the certificate in the licence equals the credential's DER; `signature.algorithm` is the RSA-SHA256 URI.
- `values_decrypt_from_the_document` (AC2): `content_key.encrypted_value`, `user_key.key_check`, `user.email` and `user.name` read from the bytes with `serde_json` and `base64_decode` decrypt with `independent_decrypt` under the User Key to `CONTENT_KEY`, the id, the email and the name; `user.encrypted` lists `email` and `name`; `user.id` is in clear.
- `wire_format`: every date in the bytes matches `^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z$`; the publication link has `type`, `title`, `length` as an integer and `hash` as Base64 of the 32 bytes; no link has `templated`; the hint link's `href` holds the licence id (record 0011).
- `deterministic` (AC3): rendering the same record twice gives the same bytes; then setting `rights.end` to a later `Timestamp` and `updated` to `Some(now + 1 hour)` and rendering again: the two trees parsed with `serde_json` differ only in the top-level members `updated`, `rights` and `signature`, and every other member is equal, `content_key` and `key_check` included.
- `credential_choice` (AC5), with `chain_with` credentials of chosen validity loaded at a time inside their own validity: A valid 2030-01-01 to 2031-01-01, B valid 2030-06-01 to 2032-01-01; a record (from `issue_sample` with `issued` and `updated` overwritten) issued 2030-03-01, never updated → A, `IssuedAndUpdated`; issued 2030-03-01, updated 2031-06-01 → B, `UpdatedOnly`; issued 2030-07-01, updated 2030-08-01 with `[A, B]` → A (the first), and with `[B, A]` → B; updated 2032-06-01 → `NoValidCredential`; no credential → `NoValidCredential`; the bounds `notBefore` and `notAfter` themselves count as valid; the returned `certificate_sha256` is the chosen credential's.
- `render_errors`: an unknown profile → `Record(UnknownProfile)`; a record whose material lost its email ciphertext → `Record(MissingEncryptedValue { .. })`.
- `debug_redacts` (AC7): `Debug` of a `RenderedLicense` and of each `RenderError` built here holds neither the licence id, the user values nor the Base64 of `content_key`, `key_check` and the signature.

Run (affected only):
- `cargo test -p lcp-license`

## Docs

- `docs/crates/lcp-license.md`: `## Rendering`.

## Flags

Public crate API change (`lcp_license::render`). Cryptographic design: settled by records 0010, 0012 and 0020; nothing new.

## Manual checks

None.

## Notes

- Do not add a `now` argument or a check of the credential against the current time: record 0020 explains why.

- `SigningCredential::from_pem_or_der` checks validity at the load time it is given; load each test credential at a time inside its own validity, then render at any time.
- `UnsignedLicense::with_signature` reads the built document back and refuses warnings, so a rendering error there is a defect of the builder or the record: report it rather than working around it.

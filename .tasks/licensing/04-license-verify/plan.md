# 04: Verifying a licence from any server

After: 01, 02

## Goal

Add `lcp_license::verify::verify_license`, which reads any License Document and reports separately: the document, the signature (both canonical forms of record 0010), the certificate path to the caller's roots, the certificate dates at the signing time and at `issued`, revocation when CRLs are given, the rights dates and the key check when a User Key is given.

## Acceptance criteria

- AC4: "A licence with a wrong signature, a certificate outside the path or its dates, a revoked certificate, a missing required member or a wrong User Key is reported as such, each with a test."
- AC7: the report, the options and their `Debug` hold no key, licence id or personal data.
- Proposal, Behaviour: "Verification checks signature, schema, certificate path to a root the caller gives, certificate dates, rights dates, revocation when a CRL is given and the key check when a User Key is given, and reports each result separately (record 0010, 'What our tools verify')."
- Parsing hostile input: malformed and hostile licences give a report, never a panic (`AGENTS.md`, Definition of done).

## Specification

- Record 0010, What our tools verify (`docs/decisions/0010-canonical-form-and-signing.md`): against a root the operator supplies and at a time that defaults to now: the signature (LCP-5.5.2-1 to LCP-5.5.2-5) and the schema (LCP-7.2-3); the path to the root (LCP-5.5.1-1) with `rustls-webpki`, the certificate date at `updated`, else `issued` (LCP-5.5.1-4), and at `issued` (LCP-5.2.1-5), each reported separately; the rights dates (LCP-7.5-1); revocation (LCP-5.5.1-2, LCP-5.5.1-3) when a CRL file is given; the key check when a User Key is given. Canonical form: the verifier checks the signature over the LCP §5.3 form and, failing that, over the observed server's form; a licence with a non-integer number is unverifiable.
- LCP 1.0 Rev 5 §5.5.2 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lcp/latest.md`, line 838): remove the signature, compute the canonical form, recompute and compare. §3.8 (line 553): `signature/algorithm` is the RSA-SHA256 URI for the basic profile (LCP-3.8-2, LCP-6.3-5). §3.4: `key_check` is the id encrypted with the User Key (LCP-3.4-11).
- Record 0017: what refuses a document and what only warns; limits. `lcp_protocol::license::parse_license` implements it; the "schema" result is its result (errors refuse, warnings are reported).
- Record 0019 (section 01): the path at the signing time moved into the certificate's validity, dates from the certificate, revocation of the provider certificate only and its outcomes.
- Record 0012 and the architecture proposal, Profile abstraction: the key check derives the licence key from the User Key with the licence's profile (`UserKeyDerivation`); a failed check says nothing more than that it failed.

## Files

Owns:
- `crates/lcp-license/src/verify.rs`: replace the one-line stub of section 02
- `crates/lcp-license/tests/verify.rs`: create
- `docs/crates/lcp-license-verification.md`: create
- `docs/crates/lcp-license.md`: modify, only the line under `## Verification` (step 3)

Must not touch:
- `crates/lcp-license/src/lib.rs`, `src/record.rs`, `src/issue.rs`, `Cargo.toml`, `tests/common/mod.rs`, `tests/issue.rs`: section 02.
- `crates/lcp-license/src/render.rs`, `tests/render.rs`, and `## Rendering` of `docs/crates/lcp-license.md`: section 03, in parallel. Sign test licences with `common::sign_record` and `common::sign_unsigned`, not `render_license`.
- `crates/lcp-crypto/**`: section 01. If `pki` lacks something, stop and report.

## Steps

1. Read on the tip: `crates/lcp-crypto/src/pki.rs` and `docs/decisions/0019-certificate-checks-in-verification.md` (section 01), `crates/lcp-crypto/src/signing.rs` (`verify_signature`, `SignatureError`), `crates/lcp-crypto/src/license_values.rs` (`verify_key_check`), `crates/lcp-crypto/src/profile.rs` (`Profiles::get`), `crates/lcp-protocol/src/license/{mod,parse}.rs`, `crates/lcp-license/tests/common/mod.rs`.
2. `src/verify.rs` (`//!` doc citing record 0010, What our tools verify, and records 0017, 0019):
   - `pub struct VerifyOptions<'a> { pub at: OffsetDateTime, pub certificates: Option<&'a CertificateCheck>, pub user_key: Option<&'a UserKey>, pub profiles: &'a Profiles, pub limits: Limits }`; `Debug` shows `at`, whether `certificates` and `user_key` are given, and the profile URIs.
   - The checks, each `#[derive(Debug, Clone, PartialEq, Eq)] #[non_exhaustive]`, each with `NotRun` (an earlier step failed) where it applies:
     - `DocumentCheck { Read { warnings: Violations }, Refused(ProtocolError) }`.
     - `SignatureCheck { Valid(CanonicalForm), Invalid, UnsupportedAlgorithm, CertificateUnusable(CertificateProblem), NoCanonicalForm, NotRun }` with `#[derive(Debug, Clone, Copy, PartialEq, Eq)] #[non_exhaustive] pub enum CertificateProblem { Unreadable, NotRsa, UnsupportedKeySize { bits: usize }, Other }`, mapped from `SignatureError::{CertificateUnreadable, NotRsa, UnsupportedKeySize { bits }}` and anything else (`SignatureError` derives neither `Clone` nor `PartialEq`).
     - `PathCheck { Valid, Invalid(PathError), NotChecked, NotRun }` (`NotChecked`: no `certificates` given).
     - `DateCheck { Valid, NotYetValid, Expired, CertificateUnreadable, InvertedValidity, NotRun }`.
     - `RevocationCheck { Checked(RevocationStatus), NotChecked, NotRun }` (`NotChecked`: no `certificates` or no CRL; `NotRun`: the path failed).
     - `RightsCheck { Unconstrained, Within, NotStarted, Ended, NotRun }`.
     - `KeyCheck { Valid, Invalid, UnknownProfile, NotChecked, NotRun }`.
   - `#[derive(Debug, Clone, PartialEq, Eq)] pub struct VerificationReport { pub document: DocumentCheck, pub signature: SignatureCheck, pub certificate_path: PathCheck, pub certificate_at_signing: DateCheck, pub certificate_at_issue: DateCheck, pub revocation: RevocationCheck, pub rights: RightsCheck, pub key_check: KeyCheck }` with `pub fn is_valid(&self) -> bool`, true only when every row passes, by the table of record 0019 (one exhaustive `match` per check, no wildcard over our own enums):

     | Field | Passes | Fails |
     |---|---|---|
     | `document` | `Read { .. }` | `Refused(_)` |
     | `signature` | `Valid(_)` | `Invalid`, `UnsupportedAlgorithm`, `CertificateUnusable(_)`, `NoCanonicalForm`, `NotRun` |
     | `certificate_path` | `Valid` | `Invalid(_)`, `NotChecked`, `NotRun` |
     | `certificate_at_signing`, `certificate_at_issue` | `Valid` | `NotYetValid`, `Expired`, `CertificateUnreadable`, `InvertedValidity`, `NotRun` |
     | `revocation` | `Checked(NotRevoked)`; `NotChecked` (only produced when no CRL was given) | `Checked(Revoked)`, `Checked(IssuerRevoked)`, `Checked(NotCovered)`, `Checked(ListExpired)`, `Checked(ListUnusable)`, `NotRun`; any future `RevocationStatus` fails |
     | `rights` | `Unconstrained`, `Within` | `NotStarted`, `Ended`, `NotRun` |
     | `key_check` | `Valid`; `NotChecked` (no User Key given) | `Invalid`, `UnknownProfile` (a User Key was given), `NotRun` |

     A verifier given no root never reports a licence valid. A licence signed under record 0010 step 2 fails `certificate_at_issue` (LCP-5.2.1-5) and so `is_valid`; the rustdoc says so. Rustdoc: the report holds no value of the licence.
   - `pub fn verify_license(input: &[u8], options: &VerifyOptions<'_>) -> VerificationReport`, in this order:
     1. `parse_license(input, options.limits)`: `Err(e)` → `document: Refused(e)` and every other check `NotRun`.
     2. Signature: `signature().algorithm() != RSA_SHA256_URI` → `UnsupportedAlgorithm`. Else, for each form of `CanonicalForm::ALL` in order: `document.canonical_bytes(form)` (`Err` → `NoCanonicalForm`, stop); `verify_signature(signature().certificate(), &bytes, signature().value())`: `Ok` → `Valid(form)`, stop; `Err(SignatureError::Invalid)` → try the next form; any other error → `CertificateUnusable(..)`, stop. Both forms invalid → `Invalid`.
     3. Times: `issued = document.issued()`, `signing = document.updated().unwrap_or(issued)`. `certificate_validity(signature().certificate())`: `Err(PkiError::InvertedValidity)` → both date checks `InvertedValidity`, path `Invalid(PathError::Unreadable)`; any other `Err` → both date checks `CertificateUnreadable`; else each date check `Valid` when `contains`, `NotYetValid` before `not_before`, `Expired` after `not_after`.
     4. Path (with `certificates`): `check.verify_path(certificate, validity.clamp(signing))` → `Valid` or `Invalid(e)`; with an unreadable certificate, `Invalid(PathError::Unreadable)`. Without `certificates` → `NotChecked`.
     5. Revocation: `NotChecked` without `certificates` or when `!has_crls()`; `NotRun` when the path is not `Valid`; else `check.check_revocation(certificate, validity.clamp(signing), options.at)` → `Checked(status)` (an `Err` here, which the path check rules out, also maps to `NotRun`).
     6. Rights at `options.at`: no `rights`, or neither `start` nor `end` → `Unconstrained`; `at < start` → `NotStarted`; `at > end` → `Ended`; else `Within` (both bounds inclusive; record 0019 has the date rule for certificates, the same holds here).
     7. Key check: without `user_key` → `NotChecked`; `options.profiles.get(encryption().profile())` none → `UnknownProfile`; `derive(user_key)` fails → `Invalid`; `verify_key_check(&key, document.id(), user_key().key_check())` → `Valid` or `Invalid`.
     These steps run whatever the signature result: a report names every failure at once.
3. `docs/crates/lcp-license-verification.md`: what is checked and in what order, each result and what it means, the times used, what is not checked (the publication's `hash` and `length`, the Status Document, algorithms against the profile), the pass/fail table of `is_valid` with the step 2 consequence, that the "schema" check of record 0010 is `lcp_protocol::license::parse_license` applying record 0017 (its errors refuse, its warnings are the schema breaches it keeps; no JSON Schema validator runs in production code), records 0010, 0017, 0019, and a link back to `lcp-license.md`. In the same commit, replace the line "Filled when built." under `## Verification` in `docs/crates/lcp-license.md` with one sentence and the link to the new page (that line only; section 03 edits `## Rendering` of the same file in parallel). No link into `.tasks/`.

## Tests

New, `crates/lcp-license/tests/verify.rs` (header of `docs/testing.md`). Licences are signed in the test with `common::sign_record` or, for hand-made cases, by building an `lcp_protocol::license::NewLicense` and `common::sign_unsigned`. `CertificateCheck::new` takes the chain's root DER.
- `valid_licence`: a sample licence with root, an empty CRL of that root and the User Key: every check passes, `signature` is `Valid(Specification)`, `is_valid()`; without CRLs and without User Key, still `is_valid()` (revocation and key check `NotChecked`).
- `no_root_is_never_valid`: a licence signed with a self-signed certificate (the root of `shared_chain()`, loaded as a credential with its own key: RSA, version 3, self-signed) verified with `certificates: None` → signature `Valid(_)`, path `NotChecked`, `!is_valid()`.
- `pass_fail_table`: for reports built by hand, each failing variant of the table above alone makes `is_valid()` false, and each passing one keeps it true.
- `wrong_signature` (AC4): `signature.value` with one bit flipped (rewritten with `serde_json` and Base64) → `Invalid`; a member value changed after signing → `Invalid`; `signature.algorithm` changed to another URI → `UnsupportedAlgorithm`; the certificate replaced by `ec_certificate_der()` → `CertificateUnusable(CertificateProblem::NotRsa)`; the other checks still run.
- `observed_server_form`: a hand-made licence with a `\t` and a `\n` in a clear `user.name`, which `NewLicense` would refuse. Steps: (1) `let mut tree = common::unsigned_json(&record.unsigned(default)?)`; (2) set `tree["user"]["name"]` to the string `"Tab\tand\nline"` and remove `"name"` from the array `tree["user"]["encrypted"]` (the sample encrypts the name; keep `"email"`); (3) `let bytes = serde_json::to_vec(&tree)`; read it with `lcp_protocol::json::parse(&bytes, Limits::DEFAULT)`; (4) `let signed = lcp_protocol::canonical::canonical_bytes(&value, CanonicalForm::ObservedServer)`, `credential.sign(&signed)`; (5) insert `tree["signature"] = {"algorithm": RSA_SHA256_URI, "certificate": common::base64_encode(credential.certificate_der()), "value": common::base64_encode(&signature)}` and `serde_json::to_vec(&tree)`. It verifies as `Valid(ObservedServer)`; the same tree signed in step 4 over `CanonicalForm::Specification` verifies as `Valid(Specification)`. (Our canonical forms were checked against the observed server in Phase 1; this test proves the fallback.)
- `outside_the_path` (AC4): signed by the provider of another `chain()` → `Invalid(BadSignature)`; an `extended_chain` with an intermediate and no intermediate given → `Invalid(UnknownIssuer)`, with it → `Valid`; no `certificates` → `NotChecked` and revocation `NotChecked`.
- `outside_its_dates` (AC4): with a `chain_with` provider valid 2030-01-01 to 2031-01-01 (loaded at 2030-06-01), records from `issue_sample` with `issued` and `updated` overwritten and signed with `sign_record`: issued 2029-06-01 and updated 2030-06-01 → at signing `Valid`, at issue `NotYetValid`, path `Valid`; issued 2030-06-01, updated 2031-06-01 → at signing `Expired`, at issue `Valid`, path `Valid` (the clamped time; record 0019).
- `revoked` (AC4): `crl(&root, &[&provider], ..)` → `Checked(Revoked)` and `!is_valid()`; with an `extended_chain` with an intermediate, a root CRL revoking the intermediate plus the intermediate's empty CRL → `Checked(IssuerRevoked)`; a stale list → `Checked(ListExpired)`; a list signed by another chain's root (same name, another key) → `Checked(ListUnusable)`; with a path failure → `NotRun`.
- `missing_member` (AC4): the sample with `provider`, then `encryption.user_key.key_check`, then `signature` removed → `Refused`, the violations name `LCP-3.3-3`, `LCP-3.4-11` and `LCP-3.8-1`, every other check `NotRun`; a licence with an extra member in `signature` is `Read` with a warning (record 0017).
- `wrong_user_key` (AC4): `UserKey::from_passphrase("another")` → `Invalid`; a licence whose profile URI is not registered → `UnknownProfile`; no user key → `NotChecked`.
- `rights_dates`: `at` before `start`, inside, after `end`, at both bounds, and a licence without rights → the five results.
- `hostile_input` (proptest, 128 cases, plus fixed cases): arbitrary bytes up to 4 KiB, the sample licence with random bytes overwritten, a licence holding a number `1.5` in an unknown member (`NoCanonicalForm`), a licence whose certificate has `notBefore` after `notAfter` (the fixed case of section 01's `validity` test; both date checks `InvertedValidity`, no panic), one nested beyond `Limits` depth, and one over `Limits` size: `verify_license` returns a report and never panics.
- `debug_redacts` (AC7): `Debug` of `VerifyOptions` and of the reports above holds no licence id, user value, Base64 of the keys or signature, and no byte of the User Key.

Run (affected only):
- `cargo test -p lcp-license`

## Docs

- `docs/crates/lcp-license-verification.md`: created.

## Flags

Public crate API change (`lcp_license::verify`). Protocol and cryptographic behaviour: settled by records 0010, 0017 and 0019; nothing new.

## Manual checks

None.

## Notes

- `LicenseDocument::canonical_bytes` already removes `signature`; do not remove it again.
- `Violations` paths hold member names from the input, cut and escaped by `JsonPointer`; that is allowed in the report, values are not.
- Treat every field of a foreign licence as hostile: no `unwrap`, no indexing, no assumption that the certificate parses.

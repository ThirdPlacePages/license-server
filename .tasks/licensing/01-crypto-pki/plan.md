# 01: Certificate checks in lcp-crypto, test chains and CRLs

After: -

## Goal

Add `lcp_crypto::pki`: read a certificate's validity, check the path from a provider certificate to roots the caller gives at a chosen time, and check revocation against CRLs the caller gives, each with its own typed result. Add to `lcp-test-support` chains with an intermediate or an extended key usage, and CRLs signed at test time. Write record 0019.

## Acceptance criteria

- AC4: "A licence with a wrong signature, a certificate outside the path or its dates, a revoked certificate, a missing required member or a wrong User Key is reported as such, each with a test." Here: the path, date and revocation results that `verify` (section 04) reports, each with a test at this level.
- AC7: "No key, User Key, licence id or personal data appears in `Debug` output or errors." Here: `PkiError`, `PathError`, `RevocationStatus` and `CertificateCheck` hold and print no certificate or CRL bytes.
- Every parser of outside input (certificates, CRLs, PEM) has tests with malformed and hostile input and a property test that it never panics (`AGENTS.md`, Definition of done).

## Specification

- LCP 1.0 Rev 5 §5.2.1 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lcp/latest.md`, line 662): the Provider Certificate is X.509 v3, issued and signed by the License Authority with the Root Certificate (LCP-5.2.1-1); valid at `issued` and not revoked (LCP-5.2.1-5, LCP-5.2.1-6).
- LCP §5.5.1 (line 828): check the Provider Certificate's signature with the root (LCP-5.5.1-1), check it was not revoked "as defined in X509" (LCP-5.5.1-3), check it was not expired when the licence was last updated (LCP-5.5.1-4).
- RFC 5280 §4.1.2.5: validity is `notBefore` to `notAfter`, inclusive. §6.1: path validation; trust anchor information carries no validity period. §5: CRL `thisUpdate`, `nextUpdate`.
- `docs/specifications/cryptography-analysis.md`, Public key infrastructure and AMB-CRY-5 (the two times), Test and production certificates (the CRL bundled in Thorium is issued by `CN=EDRLab CA`; the production chain is not public).
- Record 0010, What our tools verify: path to the root the operator supplies with `rustls-webpki`, certificate date at `updated` else `issued` and at `issued`, each reported separately, revocation when a CRL file is given. Record 0012, Backend: `rustls-webpki` with its `aws-lc-rs` feature for path and CRL checks, `x509-cert` for parsing.
- `docs/implementation/observed-lcp-server.md`, OBS-17: EDRLab's test provider certificate carries the extended key usage TLS Web Server Authentication and no CRL distribution point; its root is `CA:TRUE, pathlen:0`.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add to `[workspace.dependencies]`: `rustls-webpki = { version = "0.103.17", default-features = false, features = ["std", "aws-lc-rs"] }`, `rustls-pki-types = "1.16.0"`
- `Cargo.lock`: modify
- `crates/lcp-crypto/Cargo.toml`: modify, add `rustls-webpki.workspace = true` and `rustls-pki-types.workspace = true` to `[dependencies]` (`x509-cert` and `time` are already there from Phase 2)
- `crates/lcp-crypto/src/lib.rs`: modify, add `pub mod pki;`
- `crates/lcp-crypto/src/pki.rs`: create
- `crates/lcp-crypto/tests/pki.rs`: create
- `crates/lcp-test-support/Cargo.toml`: modify, `rcgen = { workspace = true, features = ["x509-parser"] }`, add `x509-cert.workspace = true`
- `crates/lcp-test-support/src/certs.rs`: modify, add the items of step 4 only
- `crates/lcp-test-support/tests/builders.rs`: modify, add the tests of this section
- `docs/crates/lcp-crypto.md`: modify, add `## Certificate checks`
- `docs/crates/lcp-test-support.md`: modify, the new helpers
- `docs/decisions/0019-certificate-checks-in-verification.md`: create
- `docs/implementation/risk-register.md`: modify, add one row to `## EDRLab and production` in its format (`| RISK-n | Risk | Likelihood | Impact | Mitigation | What would settle it |`): the production CRL's form (issuer, extensions, signature algorithm) is unverified, so `lcp verify` may report it `ListUnusable` or refuse it at load; mitigation: typed outcomes, record 0019; settled by a check against EDRLab's published list once the operator has production access

Must not touch:
- `crates/lcp-crypto/src/signing.rs` and the other modules of `lcp-crypto`: Phase 2; `pki` has its own error types.
- The existing items of `lcp_test_support::certs` (`TestChain`, `TestCertificate`, `ChainOptions`, `chain`, `chain_with`, `shared_chain`, `ec_certificate_der`): their callers in `lcp-crypto` and `lcp-publication` must keep compiling unchanged.
- `crates/lcp-license/**`: section 02.

## Steps

1. Read on the tip: `crates/lcp-crypto/src/signing.rs` (PEM handling with `x509_cert::der::pem::decode_vec`, the X.509 v3 and RSA checks, `Validity` to `OffsetDateTime` through `to_unix_duration()` and `OffsetDateTime::from_unix_timestamp`), `crates/lcp-crypto/src/lib.rs`, `crates/lcp-test-support/src/certs.rs` and `docs/crates/lcp-crypto.md`. Follow their patterns.
2. `crates/lcp-crypto/src/pki.rs`, `//!` doc citing LCP §5.2.1, §5.5.1, records 0010, 0012 and 0019:
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] pub struct Validity { pub not_before: OffsetDateTime, pub not_after: OffsetDateTime }` with `pub fn contains(&self, at: OffsetDateTime) -> bool` (inclusive, RFC 5280 §4.1.2.5) and `pub fn clamp(&self, at: OffsetDateTime) -> OffsetDateTime` (`at` moved into `[not_before, not_after]`), written as `at.max(self.not_before).min(self.not_after)`, never `Ord::clamp`, which panics when its bounds are inverted. A `Validity` is only built by `certificate_validity`, which guarantees `not_before <= not_after`; say so in its rustdoc.
   - `pub fn certificate_validity(certificate_der: &[u8]) -> Result<Validity, PkiError>`: `x509_cert::Certificate::from_der`, `tbs_certificate().validity()`; `CertificateUnreadable` on any failure, including a time before 1970 that `OffsetDateTime::from_unix_timestamp` cannot hold; `InvertedValidity` when `notBefore` is after `notAfter`.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] #[non_exhaustive] pub enum PkiError { CertificateUnreadable, InvertedValidity, NoRoot, RootUnreadable { index: usize }, IntermediateUnreadable { index: usize }, CrlUnreadable { index: usize }, DuplicateCrlIssuer { index: usize } }`. Messages name the input and its position, never bytes.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] #[non_exhaustive] pub enum PathError { Unreadable, NotVersion3, UnknownIssuer, BadSignature, UnsupportedAlgorithm, NotYetValid, Expired, CaAsEndEntity, InvalidChain, TimeOutOfRange, Rejected }`. Map `webpki::Error`, matching only variants that are not deprecated (`webpki` 0.103.17 deprecates `RequiredEkuNotFound`, `UnsupportedSignatureAlgorithm`, `UnsupportedSignatureAlgorithmForPublicKey` and their CRL twins; naming them fails Clippy with `-D warnings`): `BadDer`, `BadDerTime`, `TrailingData(_)` and other parse errors → `Unreadable`; `UnsupportedCertVersion` → `NotVersion3` (probed: the LCP §3.8 example certificate, version 1, fails `EndEntityCert::try_from` with it); `UnknownIssuer` → `UnknownIssuer`; `InvalidSignatureForPublicKey` → `BadSignature`; `UnsupportedSignatureAlgorithmContext(_)`, `UnsupportedSignatureAlgorithmForPublicKeyContext(_)`, `SignatureAlgorithmMismatch` → `UnsupportedAlgorithm`; `CertNotValidYet { .. }` → `NotYetValid`; `CertExpired { .. }` → `Expired`; `CaUsedAsEndEntity` → `CaAsEndEntity`; `EndEntityUsedAsCa`, `PathLenConstraintViolated`, `MaximumPathDepthExceeded`, `UnsupportedCriticalExtension`, `ExtensionValueInvalid`, `MalformedExtensions` → `InvalidChain`; anything else → `Rejected` (`webpki::Error` is `#[non_exhaustive]`). Write the match in a private `fn path_error(error: webpki::Error) -> PathError`.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] #[non_exhaustive] pub enum RevocationStatus { NotRevoked, Revoked, IssuerRevoked, NotCovered, ListExpired, ListUnusable }` (`IssuerRevoked`: an intermediate of the path is on a list the caller gave).
   - `pub struct CertificateCheck { anchors: Vec<rustls_pki_types::TrustAnchor<'static>>, intermediates: Vec<CertificateDer<'static>>, crls: Vec<Crl> }` where the private `Crl` holds the `webpki::CertRevocationList<'static>` (from `OwnedCertRevocationList`), its issuer as an `x509_cert::name::Name` and its `nextUpdate` as `Option<OffsetDateTime>` (both read with `x509_cert::crl::CertificateList`, which needs the type written out: `<x509_cert::crl::CertificateList>::from_der`). `Debug` prints the three counts only.
   - `pub fn new(roots: &[&[u8]], intermediates: &[&[u8]], crls: &[&[u8]]) -> Result<Self, PkiError>`: each certificate is PEM (label `CERTIFICATE`) or DER, as `signing::certificate_der` reads them (reuse it, mapping its error); each CRL is PEM (label `X509 CRL`) or DER. Roots through `webpki::anchor_from_trusted_cert(&der)?.to_owned()`; CRLs through `webpki::OwnedCertRevocationList::from_der` (probed: garbage gives `BadDer`) and `CertRevocationList::from`; any list `webpki` refuses at load (a malformed one, and the version, delta, indirect, issuing distribution point, reason, reason partitioning and CRL number errors, all raised while parsing in `crl/types.rs`) is `CrlUnreadable`. Two CRLs with the same issuer `Name` → `DuplicateCrlIssuer { index }` of the later one, so no list can hide another. No root gives `NoRoot`; a bad one its indexed variant. Rustdoc: the roots' own dates are not checked (RFC 5280 §6.1 trust anchors; `webpki` behaviour).
   - `pub fn has_crls(&self) -> bool`.
   - `pub fn verify_path(&self, end_entity_der: &[u8], at: OffsetDateTime) -> Result<(), PathError>`: `webpki::EndEntityCert::try_from(&CertificateDer::from(end_entity_der))`, then `verify_for_usage(SIGNATURE_ALGORITHMS, &self.anchors, &self.intermediates, unix_time(at)?, AnyExtendedKeyUsage, None, None)`. `const SIGNATURE_ALGORITHMS: &[&dyn SignatureVerificationAlgorithm]` lists every algorithm of `webpki::aws_lc_rs` except the ML-DSA ones: `RSA_PKCS1_2048_8192_SHA256`, `_SHA384`, `_SHA512` and their `_ABSENT_PARAMS` variants, `RSA_PKCS1_3072_8192_SHA384`, `RSA_PSS_2048_8192_SHA256_LEGACY_KEY`, `_SHA384_`, `_SHA512_`, `ECDSA_P256_SHA256` to `ECDSA_P521_SHA512` (nine), `ED25519`; used for certificates and CRLs alike. `unix_time` converts with `u64::try_from(at.unix_timestamp())` and `UnixTime::since_unix_epoch(Duration::from_secs(..))`; a negative time is `TimeOutOfRange`. `struct AnyExtendedKeyUsage; impl webpki::ExtendedKeyUsageValidator` iterates the purposes, returning the first error (a malformed extension) and otherwise `Ok(())`.
   - `pub fn check_revocation(&self, end_entity_der: &[u8], path_time: OffsetDateTime, now: OffsetDateTime) -> Result<RevocationStatus, PathError>`: with no CRL, `Ok(NotCovered)`. Otherwise two passes of the same `verify_for_usage` at `path_time`, both with `ExpirationPolicy::Ignore` (`CrlsRequired` cannot happen with a non-empty list; map it to `NotCovered`):
     1. The provider certificate: `RevocationOptionsBuilder::new(&crl_refs)?.with_depth(RevocationCheckDepth::EndEntity).with_status_policy(UnknownStatusPolicy::Deny)`. `CertRevoked` → `Revoked`; `UnknownRevocationStatus` → `NotCovered`; the errors `webpki` raises only when it uses a list (`crl/mod.rs`): `InvalidCrlSignatureForPublicKey`, `IssuerNotCrlSigner`, `UnsupportedCrlSignatureAlgorithmContext(_)`, `UnsupportedCrlSignatureAlgorithmForPublicKeyContext(_)` → `ListUnusable`; any other error → `Err(path_error(e))`. These four, with `CertRevoked`, are all the revocation errors that can occur after loading; do not map the load-time ones again.
     2. Only when pass 1 is `Ok`: every certificate of the path, `with_depth(RevocationCheckDepth::Chain).with_status_policy(UnknownStatusPolicy::Allow)`, so an intermediate on a list given is caught while an authority list the caller did not give does not fail. `CertRevoked` → `IssuerRevoked`; the four list errors → `ListUnusable`; other errors → `Err(path_error(e))`.
     3. Both `Ok` → `ListExpired` if the CRL whose issuer equals the end entity's issuer (`tbs_certificate().issuer()`) has a `nextUpdate` with `now >= next_update` (the comparison `webpki` itself uses, `crl/types.rs`), else `NotRevoked`.
     Rustdoc: why `ExpirationPolicy::Ignore` and a separate `nextUpdate` check (the path runs at a past time, the list's freshness is judged now; record 0019); a revoked entry wins over an expired list.
   No `unwrap`, indexing or panics; every `webpki` and `x509-cert` failure becomes a typed result.
3. `docs/decisions/0019-certificate-checks-in-verification.md`, in the form of record 0010 (Status Accepted, Date, Context naming the unsupervised run in which the product owner role was delegated, Decision, Consequences, Sources with the lcp-specs commit `812dd91d6b90087e657a5c94d04e6f16abd8873b`):
   - The path is checked at the licence's signing time (`updated`, else `issued`) moved into the provider certificate's own validity (`Validity::clamp`), so that the path result and the two date results of record 0010 are separate: a certificate outside its dates at the signing time is reported by the dates, not as a broken path.
   - The provider certificate's dates are read from the certificate (`certificate_validity`) and compared at the signing time and at `issued`, inclusive (RFC 5280 §4.1.2.5).
   - Any extended key usage is accepted, and none is required: LCP names none, and EDRLab's test provider certificate carries TLS Web Server Authentication (OBS-17).
   - Signatures on certificates and CRLs may use any algorithm `webpki`'s `aws-lc-rs` provider offers except ML-DSA (RSA PKCS#1 v1.5 with and without absent parameters, RSA-PSS, ECDSA, Ed25519): LCP fixes no algorithm for the PKI, and the production chain is not public. The licence's own signature stays RSA-SHA256 (LCP-6.3-5).
   - The caller gives one or more roots and any intermediates. Intermediates go beyond LCP-5.2.1-1, which has the Provider Certificate signed with the Root Certificate itself; they are accepted because the licence carries only the provider certificate (LCP-5.4-5) and the CRL bundled in Thorium is issued by an `EDRLab CA` that is not the root (cryptography analysis, Test and production certificates). The roots' own dates are not checked.
   - Revocation, against the CRLs the caller gives, at most one per issuer: LCP-5.5.1-3 says "as defined in X509", and RFC 5280 §6.1.3 (a)(3) checks the revocation of every certificate in the path. The provider certificate must be covered by a list given (`NotCovered` otherwise); the intermediates are checked against any list given, and a missing authority list is not a failure, because the operator may hold only the issuer's list. Outcomes: `Revoked`, `IssuerRevoked`, `NotCovered`, `ListUnusable` (a list whose signature or issuer does not verify), `ListExpired` (the provider's list has `nextUpdate` at or before the verification time, as `webpki` compares), `NotRevoked`; a revoked entry is reported whatever the list's dates. A list that does not parse is refused when loaded. Revocation is not checked when the path fails.
   - Not verified: the form of the production CRL (the one bundled in Thorium was only decoded with `openssl crl`, cryptography analysis); no test uses Thorium's or EDRLab's list.
   - What passes. A licence verifies only if every check passes; the table is the rule `lcp_license::verify::VerificationReport::is_valid` (section 04) implements:

     | Check | Passes | Fails |
     |---|---|---|
     | Document (record 0017) | read, with or without warnings | refused |
     | Signature | valid in either canonical form | invalid, unsupported algorithm, unusable certificate, no canonical form, not run |
     | Certificate path | valid | invalid, not checked (no root given), not run |
     | Certificate at the signing time | valid | not yet valid, expired, unreadable or inverted dates, not run |
     | Certificate at `issued` (LCP-5.2.1-5) | valid | not yet valid, expired, unreadable or inverted dates, not run |
     | Revocation | not revoked when lists are given; not checked when none is given | revoked, issuer revoked, not covered, list unusable, list expired, not run |
     | Rights at the verification time (LCP-7.5-1) | unconstrained, within | not started, ended, not run |
     | Key check | valid when a User Key is given; not checked when none is given | invalid, unknown profile, not run |

     A licence signed under step 2 of record 0010 (certificate valid at `updated` but not at `issued`) fails the check at `issued` and so is not valid: that is LCP-5.2.1-5, which record 0010 records as a conflict.
   - Consequences: verification needs the intermediates of a production chain from the operator; a stale CRL is visible; nothing is fetched from the network; a verifier given no root never says a licence is valid.
4. `crates/lcp-test-support/src/certs.rs`, added items (keep the existing ones as they are; factor shared code into private functions only where it changes no existing output):
   - `#[derive(Debug, Clone)] pub struct ExtendedChainOptions { pub validity: ChainOptions, pub intermediate: bool, pub server_auth: bool }` with `Default` (`ChainOptions::default()`, `false`, `false`); `ChainOptions` is `Debug, Clone, Copy` on the tip.
   - `pub struct ExtendedChain { pub root: TestCertificate, pub intermediate: Option<TestCertificate>, pub provider: TestCertificate }` and `pub fn extended_chain(options: &ExtendedChainOptions) -> ExtendedChain`: as `chain_with`, but the root is `IsCa::Ca(BasicConstraints::Constrained(1))` when `intermediate` is set; the intermediate has CN `lcp-test-support throwaway intermediate`, `Constrained(0)`, key usages `KeyCertSign`, `CrlSign`, validity now − 1 day to now + 5 years, signed by the root; the provider is signed by the intermediate when there is one, else by the root; with `server_auth`, the provider gets `extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth]` (the shape of OBS-17).
   - `#[derive(Debug, Clone, Copy)] pub struct CrlOptions { pub this_update: OffsetDateTime, pub next_update: OffsetDateTime }` with `Default` (now − 1 hour, now + 7 days).
   - `pub fn crl(issuer: &TestCertificate, revoked: &[&TestCertificate], options: &CrlOptions) -> Vec<u8>`: DER of a CRL signed by `issuer`: `rcgen::KeyPair::try_from(issuer.private_key_pkcs8_der.as_slice())`, `rcgen::Issuer::from_ca_cert_der(&issuer.certificate_der.as_slice().into(), key)` (needs the `x509-parser` feature), `CertificateRevocationListParams { this_update, next_update, crl_number: SerialNumber::from(1u64), issuing_distribution_point: None, revoked_certs, key_identifier_method: KeyIdMethod::Sha256 }.signed_by(&issuer)`; each revoked entry has the serial of the certificate, read with `x509_cert::Certificate::from_der(..).tbs_certificate().serial_number().as_bytes()` and `SerialNumber::from_slice`, `revocation_time: options.this_update`, `reason_code: Some(RevocationReason::KeyCompromise)`, `invalidity_date: None` (`RevokedCertParams` has exactly these four fields). All of this was probed on rcgen 0.14.12, including a root CRL revoking an intermediate, caught by the `Chain` pass only.
5. `docs/crates/lcp-crypto.md`, `## Certificate checks`: the three functions, what each result means, the two times, the inputs it takes (PEM or DER), what it does not do (no network, no root dates), records 0010, 0012 and 0019. `docs/crates/lcp-test-support.md`: the new helpers.

## Tests

New, `crates/lcp-crypto/tests/pki.rs` (header of `docs/testing.md`), with `lcp_test_support::certs`:
- `path_to_the_root`: `shared_chain()` provider against its root, now → `Ok`; with the root given as PEM and as DER; an `extended_chain` with an intermediate and `server_auth` → `Ok` with the intermediate given, `UnknownIssuer` without it.
- `path_refusals`: the provider of one `chain()` against the root of another (the same subject name, another key) → `BadSignature` (probed); with `ec_certificate_der()` as the only root → `UnknownIssuer`; the root as end entity → `CaAsEndEntity`; the LCP §3.8 example certificate (`crates/lcp-crypto/tests/fixtures/readium/lcp-3.8-example-certificate.b64`, Phase 2) → `NotVersion3`; garbage → `Unreadable`; a time before 1970 → `TimeOutOfRange`.
- `path_at_chosen_times`: a `chain_with` provider valid 2030-01-01 to 2031-01-01: at 2030-06-01 `Ok`, at 2029-12-31T23:59:59Z `NotYetValid`, at 2031-01-01T00:00:01Z `Expired`, at both bounds `Ok`.
- `validity`: `certificate_validity` gives the `chain_with` bounds to the second; `contains` is inclusive; `clamp` moves a time before, inside and after; garbage → `CertificateUnreadable`; a fixed test with inverted dates (a `chain_with` provider whose `provider_not_before` is after `provider_not_after`; if rcgen refuses to sign it, patch the DER validity of a generated certificate in the test) → `InvertedValidity`, and `verify_path` on it returns an error without panicking.
- `revocation`: with `crl(&root, &[&provider], ..)` → `Revoked`; an empty `crl(&root, &[], ..)` → `NotRevoked`; a list with `next_update` before `now` → `ListExpired`, one with `next_update == now` → `ListExpired`, and the same list revoking the provider → `Revoked`; with an intermediate chain, a CRL by the root revoking the intermediate plus an empty CRL by the intermediate → `IssuerRevoked`, and the intermediate's empty CRL alone → `NotRevoked` (no root list given is not a failure); a CRL signed by another chain's root (same name, another key) → `ListUnusable`; a CRL issued by an unrelated intermediate → `NotCovered`; with an intermediate chain, a CRL by the intermediate revoking the provider → `Revoked`; no CRL → `NotCovered`; a path failure → `Err`.
- `inputs`: `CertificateCheck::new` with no root → `NoRoot`; garbage root, intermediate and CRL → the indexed variants with the right index; a stale empty CRL of the root followed by a fresh one revoking the provider → `DuplicateCrlIssuer { index: 1 }` (so the stale list cannot hide the revocation); a CRL as PEM (`X509 CRL`) and as DER both load; `Debug` of a `CertificateCheck` holds no byte of the root certificate (compare with its hex).
- `parsers_never_panic` (proptest, 128 cases): `certificate_validity`, `CertificateCheck::new` (as root, intermediate and CRL) and `verify_path` over arbitrary bytes up to 2 KiB, and over the provider certificate and a CRL with random bytes overwritten.

New, `crates/lcp-test-support/tests/builders.rs`:
- `extended_chains`: with and without intermediate, `x509_cert` reads the issuer of the provider as the subject of the intermediate (or root); with `server_auth` the provider has the extended key usage extension.
- `crls`: `crl` output parses with `<x509_cert::crl::CertificateList>::from_der`, has the revoked serials and the given `next_update`.

Run (affected only):
- `cargo test -p lcp-crypto`
- `cargo test -p lcp-test-support`
- `cargo test -p lcp-publication --no-run` (it uses `lcp-test-support`; must still build)

## Docs

- `docs/crates/lcp-crypto.md`: `## Certificate checks`.
- `docs/crates/lcp-test-support.md`: the new helpers.
- `docs/decisions/0019-certificate-checks-in-verification.md`: created.

## Flags

Public crate API change (`lcp_crypto::pki`; added items of `lcp_test_support::certs`). New dependencies `rustls-webpki`, `rustls-pki-types` and, in the test helper only, `rcgen`'s `x509-parser` feature (reasons, licences and advisories in the plan's Dependencies table; give them in the commit message). Cryptographic design: record 0019 (path and revocation semantics), written here under the delegated product-owner role.

## Manual checks

None.

## Notes

- The crate is imported as `webpki`; `TrustAnchor`, `CertificateDer`, `UnixTime` and `SignatureVerificationAlgorithm` come from `rustls_pki_types`.
- `webpki::Error` variants carry times and context; never put them in our errors' messages.
- `x509_cert::name::Name` implements `PartialEq`; compare issuer names with it, not with `webpki`'s raw bytes.

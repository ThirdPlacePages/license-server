# 0019: Certificate checks in verification

- Status: Accepted
- Date: 2026-12-26

## Context

[Record 0010](0010-canonical-form-and-signing.md), What our tools verify, asks licence verification to check the certificate path to a root the operator supplies, the certificate date at the licence's signing time (`updated`, else `issued`) and at `issued`, each reported separately, and revocation when a CRL is given. It leaves open at which time the path is checked, which extended key usages and signature algorithms are accepted, whether intermediates are allowed, how lists are matched to certificates, what a missing or stale list means, and which results make a licence valid. LCP §5.2.1 and §5.5.1 name different times for the certificate's validity ([AMB-CRY-5](../specifications/cryptography-analysis.md#amb-cry-5-when-the-certificate-must-be-valid)), and the production chain is not public ([cryptography analysis, Test and production certificates](../specifications/cryptography-analysis.md#test-and-production-certificates)). Decided during an unsupervised run in which the product owner role was delegated.

Documents that bear on it:

- [Cryptography analysis](../specifications/cryptography-analysis.md#public-key-infrastructure): the public key infrastructure, AMB-CRY-5, the test and production certificates.
- [OBS-17](../implementation/observed-lcp-server.md#obs-17-provider-certificate-and-test-root): EDRLab's test provider certificate carries the extended key usage TLS Web Server Authentication and no CRL distribution point; its root is `CA:TRUE, pathlen:0`.
- [Record 0012](0012-cryptography-and-keys-at-rest.md), Backend: `rustls-webpki` with its `aws-lc-rs` feature for path and CRL checks, `x509-cert` for parsing.

## Decision

### Times

- The path is checked at the licence's signing time (`updated`, else `issued`) moved into the provider certificate's own validity (`Validity::clamp`), so that the path result and the two date results of record 0010 are separate: a certificate outside its dates at the signing time is reported by the dates, not as a broken path. Intermediates are still checked at that time.
- The provider certificate's dates are read from the certificate (`certificate_validity`) and compared at the signing time and at `issued`, inclusive (RFC 5280 §4.1.2.5).

### Path

- Any extended key usage is accepted, and none is required: LCP names none, and EDRLab's test provider certificate carries TLS Web Server Authentication (OBS-17). A malformed extended key usage extension is still refused.
- Signatures on certificates and CRLs may use any algorithm `webpki`'s `aws-lc-rs` provider offers except ML-DSA (RSA PKCS#1 v1.5 with and without absent parameters, RSA-PSS, ECDSA, Ed25519): LCP fixes no algorithm for the PKI, and the production chain is not public. The licence's own signature stays RSA-SHA256 (LCP-6.3-5).
- The caller gives one or more roots and any intermediates. Intermediates go beyond LCP-5.2.1-1, which has the Provider Certificate signed with the Root Certificate itself; they are accepted because the licence carries only the provider certificate (LCP-5.4-5) and the CRL bundled in Thorium is issued by an `EDRLab CA` that is not the root (cryptography analysis, Test and production certificates). The roots' own dates are not checked: a trust anchor carries no validity period (RFC 5280 §6.1).

### Revocation

- Revocation is checked against the CRLs the caller gives, at most one per issuer, so that no list can hide another: LCP-5.5.1-3 says "as defined in X509", and RFC 5280 §6.1.3 (a)(3) checks the revocation of every certificate in the path.
- The provider certificate must be covered by a list given (`NotCovered` otherwise). The intermediates are checked against any list given, and a missing authority list is not a failure, because the operator may hold only the issuer's list. An operator-supplied cross-certified twin of a revoked intermediate, not on any list, gives another valid path, which RFC 5280 accepts.
- Outcomes: `Revoked`, `IssuerRevoked`, `NotCovered`, `ListUnusable` (a list whose signature, algorithm or issuer's right to sign CRLs does not verify), `ListExpired` (the provider's list has `nextUpdate` at or before the verification time, as `webpki` compares), `NotRevoked`. A revoked entry is reported whatever the list's dates. Lists are used whatever their dates while the path is built at the signing time, and the provider's list is then judged fresh or not at the verification time.
- A list that does not parse, or that `webpki` does not support (not version 2, no `nextUpdate`, delta, indirect, an unsupported issuing distribution point or reason), is refused when loaded. Revocation is not checked when the path fails.
- Not verified: the form of the production CRL (the one bundled in Thorium was only decoded with `openssl crl`, cryptography analysis); no test uses Thorium's or EDRLab's list.

### What passes

A licence verifies only if every check passes; the table is the rule `lcp_license::verify::VerificationReport::is_valid` implements:

| Check | Passes | Fails |
|---|---|---|
| Document ([record 0017](0017-reading-and-canonicalising-documents.md)) | read, with or without warnings | refused |
| Signature | valid in either canonical form | invalid, unsupported algorithm, unusable certificate, no canonical form, not run |
| Certificate path | valid | invalid, not checked (no root given), not run |
| Certificate at the signing time | valid | not yet valid, expired, unreadable or inverted dates, not run |
| Certificate at `issued` (LCP-5.2.1-5) | valid | not yet valid, expired, unreadable or inverted dates, not run |
| Revocation | not revoked when lists are given; not checked when none is given | revoked, issuer revoked, not covered, list unusable, list expired, not run |
| Rights at the verification time (LCP-7.5-1) | unconstrained, within | not started, ended, not run |
| Key check | valid when a User Key is given; not checked when none is given | invalid, unknown profile, not run |

A licence signed under step 2 of record 0010 (certificate valid at `updated` but not at `issued`) fails the check at `issued` and so is not valid: that is LCP-5.2.1-5, which record 0010 records as a conflict.

## Consequences

- Verifying a licence under a production chain needs its intermediates from the operator.
- A stale CRL is visible as such, and a revocation on it is still reported.
- Nothing is fetched from the network; roots, intermediates and lists all come from the caller.
- A verifier given no root never says a licence is valid.
- If the production CRL uses a form `webpki` refuses, `lcp verify` refuses it at load or reports it `ListUnusable` ([risk register](../implementation/risk-register.md#edrlab-and-production)).

## Sources

All read on 2026-12-26: the documents linked above (this repository, MIT); [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §5.2.1, §5.4, §5.5.1, §6.3, Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; [RFC 5280](https://www.rfc-editor.org/rfc/rfc5280) §4.1.2.5, §5, §6.1, IETF Trust; `rustls-webpki` 0.103.17 source, `src/crl/mod.rs` and `src/crl/types.rs` (ISC).

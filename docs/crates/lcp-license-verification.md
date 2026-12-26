# Verifying licences

`lcp_license::verify::verify_license(input, options)` reads a License Document from any server and returns a `VerificationReport` with one result per check ([record 0010](../decisions/0010-canonical-form-and-signing.md), What our tools verify; [record 0019](../decisions/0019-certificate-checks-in-verification.md)). It is part of [`lcp-license`](lcp-license.md#verification).

## Options

| Field of `VerifyOptions` | What it is |
|---|---|
| `at` | the verification time: the rights and the CRLs' freshness are judged at it |
| `certificates` | the `lcp_crypto::pki::CertificateCheck` of the roots, intermediates and CRLs the caller trusts; without it the path is not checked and the licence is never valid |
| `user_key` | the User Key, for the key check; without it the key check is not run |
| `profiles` | the profiles whose User Key derivation the key check may use |
| `limits` | the bounds on the JSON read |

`Debug` of the options shows `at`, whether `certificates` and `user_key` are given, the profile URIs and the limits.

## Checks, in order

1. **Document.** `lcp_protocol::license::parse_license` reads the input under `limits` and applies [record 0017](../decisions/0017-reading-and-canonicalising-documents.md): its errors refuse the document (`Refused`), its warnings are the schema breaches it keeps (`Read { warnings }`). This is the schema check of record 0010 (LCP-7.2-3); no JSON Schema validator runs in production code. A refused document stops here: every other check is `NotRun`.
2. **Signature** (LCP §5.5.2). `signature/algorithm` other than RSA-SHA256 is `UnsupportedAlgorithm` (LCP-3.8-2, LCP-6.3-5). Otherwise the signature is checked over the canonical form of LCP §5.3 and, failing that, over the observed server's form (record 0010): `Valid(form)` names the form that verified, `Invalid` means neither did. A certificate that cannot verify is `CertificateUnusable` (`Unreadable`, `NotRsa`, `UnsupportedKeySize`, `Other`). A document holding a number that is not an integer has no canonical form: `NoCanonicalForm`.
3. **Certificate dates.** The licence's certificate's `notBefore` and `notAfter`, both inclusive (RFC 5280 §4.1.2.5), are compared at the signing time, `updated` else `issued` (`certificate_at_signing`, LCP-5.5.1-4), and at `issued` (`certificate_at_issue`, LCP-5.2.1-5): `Valid`, `NotYetValid`, `Expired`, `CertificateUnreadable` or `InvertedValidity`.
4. **Certificate path** (LCP-5.5.1-1). With `certificates`, the path from the licence's certificate to a root given, through the intermediates given, at the signing time moved into the certificate's validity (record 0019): `Valid`, or `Invalid` with the `PathError`; a certificate whose dates cannot be read is `Invalid(Unreadable)`. Without `certificates`: `NotChecked`.
5. **Revocation** (LCP-5.5.1-2, LCP-5.5.1-3). `NotChecked` without `certificates` or without a CRL in them; `NotRun` when the path is not `Valid`; else `Checked` with the `RevocationStatus` of record 0019: `NotRevoked`, `Revoked`, `IssuerRevoked`, `NotCovered`, `ListExpired`, `ListUnusable`. The path is built at the same time as in step 4 and the provider's list is judged fresh at `at`.
6. **Rights** (LCP-7.5-1), at `at`, both bounds inclusive: `Unconstrained` (no `rights`, or neither `start` nor `end`), `NotStarted`, `Ended` or `Within`.
7. **Key check** (LCP-3.4-11). Without `user_key`: `NotChecked`. The licence's `encryption/profile` not among `profiles`: `UnknownProfile`. Otherwise the profile derives the licence key from the User Key and checks that `key_check` opens to the licence id: `Valid` or `Invalid`, which says nothing more.

Steps 2 to 7 run whatever the others found, so a report names every failure at once, with one exception: revocation (step 5) is not run when the path (step 4) does not verify.

## What makes a licence valid

`VerificationReport::is_valid` is true only when every row passes (record 0019, What passes):

| Field | Passes | Fails |
|---|---|---|
| `document` | `Read` | `Refused` |
| `signature` | `Valid` | `Invalid`, `UnsupportedAlgorithm`, `CertificateUnusable`, `NoCanonicalForm`, `NotRun` |
| `certificate_path` | `Valid` | `Invalid`, `NotChecked`, `NotRun` |
| `certificate_at_signing`, `certificate_at_issue` | `Valid` | `NotYetValid`, `Expired`, `CertificateUnreadable`, `InvertedValidity`, `NotRun` |
| `revocation` | `Checked(NotRevoked)`; `NotChecked`, only reported when no CRL was given | any other `Checked` status, `NotRun` |
| `rights` | `Unconstrained`, `Within` | `NotStarted`, `Ended`, `NotRun` |
| `key_check` | `Valid`; `NotChecked`, when no User Key was given | `Invalid`, `UnknownProfile`, `NotRun` |

A verifier given no root never reports a licence valid. A licence signed under step 2 of record 0010, with a certificate valid at `updated` but not at `issued`, fails `certificate_at_issue` (LCP-5.2.1-5) and so is not valid.

## Not checked

- The publication's `hash` and `length`: verification reads the licence, not the publication.
- The Status Document.
- The licence's algorithms against its profile, beyond the signature algorithm.
- Anything on the network: roots, intermediates and CRLs come from the caller.

## Tests

`crates/lcp-license/tests/verify.rs` covers each result of each check, with licences signed by our code and throwaway certificates, and hostile input. The [interoperability script](../implementation/interoperability.md#licences) has `verify_license` check licences that EDRLab's `lcpserver` 2.1.0 signs with a throwaway chain, in the basic profile.

## What the report holds

The report and the options hold no key, licence id, user value, certificate or signature. Violation paths name members of the input, cut and escaped, never their values.

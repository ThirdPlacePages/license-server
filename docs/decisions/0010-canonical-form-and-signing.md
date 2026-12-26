# 0010: Canonical form, signing and verification

- Status: Accepted
- Date: 2026-12-25
- Amended: 2026-12-26 by [record 0025](0025-retired-signing-credentials.md) (retired credentials load after expiry)

## Context

The signature covers the canonical form of LCP §5.3 (LCP-5.3-1), which leaves non-integer numbers and string escaping unsettled and differs from what the observed server signs (AMB-CRY-2, AMB-CRY-3; OBS-13, OBS-14). LCP §5.2.1 and §5.5.1 name different times for the certificate's validity (AMB-CRY-5). The private key's format from EDRLab is unknown (ARCH-12), and the server signs on unauthenticated requests. Decided during an unsupervised run in which the product owner role was delegated. OD-4, OD-5, OD-27 and OD-29 take the recommended option; OD-28 departs from it.

Documents that bear on it:

- [Cryptography analysis](../specifications/cryptography-analysis.md#canonical-form): the rules compared with RFC 8785 and the observed server; [AMB-CRY-5](../specifications/cryptography-analysis.md#amb-cry-5-when-the-certificate-must-be-valid).
- [Architecture proposal](../architecture/architecture-proposal.md#private-key-certificate-and-revocation): credentials and rotation; [Producing a fresh licence](../architecture/architecture-proposal.md#producing-a-fresh-licence): the cache.
- [Open decisions](../implementation/open-decisions.md): OD-4, OD-5, OD-27, OD-28, OD-29.

## Decision

### Canonical form (OD-4, OD-5)

- We serialise the in-memory model, never text, by LCP §5.3: `signature` removed (LCP-5.3-2), members sorted by Unicode code point at every level, inside arrays too (LCP-5.3-3, AMB-CRY-1), array order kept (LCP-5.3-4), no whitespace between tokens (LCP-5.3-9), UTF-8 without normalisation.
- Every string we sign is refused at the input if it holds U+0000 to U+001F, U+2028 or U+2029 (AMB-CRY-3). With those characters absent, LCP §5.3 as worded, RFC 8785 and the observed server produce the same bytes. The admin API answers such input with `400` and names the field.
- No signed document of ours holds a non-integer number (AMB-CRY-2, LCP-5.3-6); every number LCP defines is an integer. Our verifier refuses a licence holding one as unverifiable.
- Member names we emit are ASCII (AMB-CRY-4).
- Our verifier parses the licence, refuses duplicate member names, invalid UTF-8 and lone surrogates (AMB-CRY-9), and checks the signature over the LCP §5.3 form and, failing that, over the observed server's form (short escapes, lower-case hex, escaped U+2028 and U+2029: OBS-14), so licences of either producer verify.

### Signing credential and certificate time (OD-28, AMB-CRY-5)

- Several credentials may be configured, each a provider certificate and its private key.
- For each licence rendered, the signer takes, in order:
  1. a credential whose certificate is valid at both `issued` and `updated` (`notBefore` ≤ time ≤ `notAfter`, RFC 5280 §4.1.2.5);
  2. if none is, a credential whose certificate is valid at `updated`, the time reading systems check (LCP-5.5.1-4), and logs a warning naming the licence's record version and the certificate fingerprint, never the licence id;
  3. if none is valid at `updated`, it refuses to sign, and the request fails with `503` on the reader side and a typed error on the admin side.
- A licence never updated has `updated` absent; its signing time is `issued`.
- A revoked certificate is removed from the settings by the operator; the signer never uses a certificate the operator has not configured (LCP-5.2.1-6).
- Conflict, recorded as decided: step 2 signs a licence whose certificate was not valid at `issued`. LCP-5.2.1-5 says that for a licence to be valid the certificate "must have been valid at the time the License Document was issued". The feature matrix notes that LCP-5.2.1-5 contradicts LCP-5.5.1-4. Step 2 therefore meets the reading-system check and breaks the issuer rule. It applies only after a rotation, to licences issued under a certificate that has since expired.

### Private key loading (OD-27, ARCH-12)

- The private key is an unencrypted PKCS#8 or PKCS#1 file, PEM or DER, at a path in the settings, outside the repository and the database.
- On Unix the server refuses to start if the file is readable or writable by group or others.
- At start and in `lcp key check`: the key matches the certificate, the certificate is X.509 v3 (LCP-5.2.1-1), the key is RSA of 2048 to 8192 bits, and the current time is inside its validity.
- Encrypted PKCS#8 and hardware or cloud key services are not built; they need a signer interface, added with the first need.

### Rendered-licence cache

- Rendered, signed licences are cached in memory, keyed by licence id, profile and record `version`, with a bounded number of entries (a setting) and least-recently-used eviction.
- A transition raises `version`, so a stale entry is never served. Rendering is deterministic for a state (fresh licences reuse the first issue's encrypted values, [record 0012](0012-cryptography-and-keys-at-rest.md); RSA PKCS#1 v1.5 is deterministic, LCP-5.4-3), so a cached and a fresh rendering are the same bytes.
- The cache is per instance and is what bounds the signatures an outsider can trigger on `GET /licenses/{id}`.

### What our tools verify (OD-29, ARCH-11)

`lcp verify` and the library's `verify_license` check, against a root certificate the operator supplies and at a time that defaults to now:

- the signature (LCP-5.5.2-1, LCP-5.5.2-2, LCP-5.5.2-3, LCP-5.5.2-4, LCP-5.5.2-5) and the schema (LCP-7.2-3);
- the certificate path to the root (LCP-5.5.1-1), with `rustls-webpki`, and the certificate date at the licence's `updated`, else `issued` (LCP-5.5.1-4), and at `issued` (LCP-5.2.1-5), each reported separately;
- the rights dates (LCP-7.5-1);
- revocation (LCP-5.5.1-2, LCP-5.5.1-3) when a CRL file is given;
- the key check, when a User Key file is given.

## Consequences

- Names or hints with tabs or line breaks are refused at issue; extension values cannot be decimals.
- Our licences verify under the LCP §5.3 reading and the observed server's.
- After a rotation, a loan issued under the old certificate can still be renewed or returned once that certificate expires, at the cost of the LCP-5.2.1-5 conflict above; whether the reading apps' library also checks `issued` is not established (cryptography analysis, AMB-CRY-5). A licence that no configured certificate covers at `updated` cannot be updated.
- File permissions protect the private key.
- Each instance signs a state at most once while it is cached; memory for the cache is bounded by its setting.
- The operator supplies the root and, for revocation, the CRL.

## Sources

All read on 2026-12-25: the three documents linked above and the [feature matrix](../implementation/feature-matrix.md) (this repository, MIT); [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §5.2.1, §5.3, §5.4, §5.5, Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; [RFC 5280](https://www.rfc-editor.org/rfc/rfc5280) §4.1.2.5, IETF Trust.

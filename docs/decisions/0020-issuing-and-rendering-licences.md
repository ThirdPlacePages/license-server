# 0020: Issuing and rendering licences

- Status: Accepted
- Date: 2026-12-26

## Context

Records [0010](0010-canonical-form-and-signing.md), [0011](0011-license-wire-format.md), [0012](0012-cryptography-and-keys-at-rest.md) and [0014](0014-status-lifecycle.md) settle signing, the wire format, the keys and the profiles. They leave open what issuing refuses, which links a licence carries and in what order, what the stored record holds, which credential is taken among several, and at which time rendering judges a certificate. Decided during an unsupervised run in which the product owner role was delegated.

Documents that bear on it:

- [Record 0002](0002-sales-and-lending.md): purchases and loans.
- [Architecture proposal](../architecture/architecture-proposal.md#resources-and-operations): the Issue request; [Tables](../architecture/architecture-proposal.md#tables): `licenses` and `license_material`.
- [OBS-3](../implementation/observed-lcp-server.md#obs-3-licence-members-order-and-dates) and [OBS-4](../implementation/observed-lcp-server.md#obs-4-links-of-the-licence): what the observed server accepts and which links it writes.

## Decision

### Issue checks

- Profiles (records 0012 and 0014, and the repository rule that an experimental profile is never issued to a legacy reader): at least one profile is registered; the default profile is registered and legacy, so an experimental profile is never the default; while `allow_test_profile` is off the basic profile is not issued at all, so issuing is refused when it is registered in any position. Values are made for the default profile first, then for every other registered one.
- Kind and rights (record 0002 and the architecture proposal): `end` is not before `start`; a loan has an `end`, a maximum end not before it and a renewal period of a positive whole number of seconds; a purchase has no `end`; `print`, `copy` and the publication's length are at most 2^63 − 1. Storage cannot keep a fraction of a second in a renewal period or a larger number. The rights are not compared with the current time, so a loan that has already ended is issued. An `end` before `start` is refused, although the observed server accepts and signs it (OBS-3).
- User values (record 0010): an `id`, `name` or `email` holding U+0000 to U+001F, U+2028 or U+2029 is refused whether the licence carries it in clear or encrypted.
- Any other value the License Document cannot carry, such as a string that must be a URI and is not, is refused at issue: the document of every profile is built before the record is returned.

### Identifier and templates

- A licence `id` is a random UUID version 4 (RFC 9562 §5.4), in lower case. LCP §3.3 asks only for a unique identifier.
- `{license_id}` is the only template expression in the hint and status URLs. It is replaced at issue, and the expanded URLs are kept in the record (record 0011: templates are expanded before signing). Any other brace is refused. A configured status URL without `{license_id}` is refused, since its licences would share one Status Document (LSD §4.2); a hint URL may be the same for every licence.

### Links

A licence has these links, in this order, which is the observed server's (OBS-4); LCP sets no order:

1. `publication`, with `type`, `title` when given, `length` and `hash` (LCP §3.5);
2. `status`, when a status URL is configured, typed with the Status Document media type (LSD §4.2);
3. `hint`, typed `text/html`.

### The record

- The record holds every value the licence carries, one set of encrypted values for each enabled profile, and the stored columns of the architecture proposal's `licenses` table. It never holds the User Key (record 0012) and has no transition logic.
- The certificate fingerprint is returned by rendering and kept by storage, not by the record.

### Rendering

- Rendering signs the canonical form of LCP §5.3 as worded; both forms of record 0010 give the same bytes for the strings we accept.
- Among several credentials, the first in the caller's order that meets a step of record 0010 is taken. When only step 2 applies, rendering says so to the caller, which logs the warning, since libraries emit no logs ([conventions](../conventions.md#logging)).
- Rendering applies record 0010 exactly and takes no current time: the credential is chosen by `issued` and `updated` only, because the rules it serves are about those times (LCP-5.5.1-4: the certificate was not expired when the licence was last updated; LCP-5.2.1-5: it was valid at `issued`).

## Consequences

- At issue the operator supplies the publication's URL, media type, title, length, SHA-256 and Content Key; the User Key; the user fields; the kind, the rights and, for a loan, the renewal limits; the hint and its URL; and the provider, status URL, default profile and `allow_test_profile` settings.
- A licence whose end is before its start cannot be issued.
- Changing the configured status URL does not change existing licences.
- A credential whose certificate has expired cannot be loaded at all, since loading checks the time of loading. So once the only certificate valid at a licence's `issued` expires, a licence never updated can no longer be rendered. How such licences are served again after a rotation (a cache of signed bytes, or an `updated` set at the next rendering) is left to Phase 5, which owns the cache of record 0010.

## Sources

All read on 2026-12-26: the documents linked above (this repository, MIT); [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3.3 to §3.7, §5.2.1, §5.3, §5.5.1, Revision 5, and [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §4.2, Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; [RFC 9562](https://www.rfc-editor.org/rfc/rfc9562) §5.4, IETF Trust.

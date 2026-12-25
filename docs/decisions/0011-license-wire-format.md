# 0011: License Document wire format

- Status: Accepted
- Date: 2026-12-25

## Context

LCP §3, its schema and its examples disagree on several members of the License Document, and the observed server and reading apps differ again (LCP analysis, Ambiguities). Decided during an unsupervised run in which the product owner role was delegated; each takes the recommended option of the open decisions.

Documents that bear on it:

- [LCP analysis](../specifications/lcp-analysis.md#ambiguities): AMB-LCP-1 to AMB-LCP-14 and what reading apps require.
- [Cryptography analysis](../specifications/cryptography-analysis.md#amb-cry-7-encoding-of-encrypted-user-fields): AMB-CRY-7.
- [Open decisions](../implementation/open-decisions.md): OD-6 to OD-10, OD-31 to OD-38.

## Decision

### Writing and reading members (OD-6 to OD-10)

- `length` of a link is written as a JSON integer (LCP-3.5-8). A string is reported as a schema violation by `lcp inspect` and `lcp verify` and is not converted (OD-6, AMB-LCP-2).
- `links` is written and read as an array only; a licence with a `links` object is refused (OD-7, AMB-LCP-3, LCP-schema-3).
- `user_key` and `signature` are written with no member beyond those LCP §3.4 and §3.8 define (LCP-schema-5, LCP-schema-6). On reading, extra members there produce a warning and are not used (LCP-7.2-1) (OD-8, AMB-LCP-5).
- Every date and time we write is `YYYY-MM-DDTHH:MM:SSZ`, UTC, no fraction, whatever offset or fraction the request used (OD-9, AMB-LCP-6, LCP-schema-2).
- Each link has one relation, written as one JSON string; on reading, a string or an array is accepted (OD-10, AMB-LCP-8, LCP-schema-10).

### Values (OD-31 to OD-35)

- A link `hash` is written as standard padded Base64 of the 32 SHA-256 bytes (LCP-3.5-9); on reading, Base64 or hex is accepted (OD-31, AMB-LCP-1).
- `print` and `copy` are never negative; an unlimited right is omitted (LCP-3.6-6, LCP-3.6-8, LCP-schema-7) (OD-32, AMB-LCP-4).
- Every URI template is expanded before signing, including the `hint` link; no link we write carries `templated` (LCP-schema-8, LCP-schema-9) (OD-33, AMB-LCP-7).
- An encrypted user field is standard padded Base64 of the 16-byte IV followed by the AES-256-CBC ciphertext of the field's UTF-8 value under the User Key, the same form as `content_key.encrypted_value` and `key_check` (LCP-3.7-10, OBS-6, OBS-8) (OD-34, AMB-LCP-9, AMB-CRY-7).
- `print` and `copy` are fixed when the licence is first issued and never change on a fresh licence (LCP-3.6-2, LCP-3.6-3) (OD-35, AMB-LCP-12).

### Delivery and content (OD-36 to OD-38)

- The licence and the protected publication are delivered separately. The `publication` link points at the stored protected file, without a licence inside, and its `length` and `hash` describe exactly those bytes, which never change for the life of the licence. No download with the licence embedded is offered (OD-36, AMB-LCP-13, LCP-3.5-12).
- The `user` object (LCP-3.7-1) carries:
  - `id`: the operator's opaque identifier of the User, in clear (LCP-3.7-2), which apps use to find stored keys;
  - `name` and `email` only when the operator supplies them (LCP-3.7-3, LCP-3.7-4), encrypted by default and listed in `encrypted` (LCP-3.7-5, LCP-3.7-8, LCP-3.7-9); the Issue request may ask for either to stay in clear ([record 0015](0015-api-access-and-privacy.md)) (OD-37).
- No provider extension: no links, rights or user fields of our own, and the API accepts none (LCP-3.5-16, LCP-3.6-12, LCP-3.7-6, LCP-3.7-7) (OD-38).

## Consequences

- Thorium, which compares `rel` as one string, finds our links; the Kotlin and Swift date parsers read our dates; Kotlin no longer blocks printing on a negative value (LCP analysis, Reading apps).
- A licence from another producer with a `links` object is refused; a string `length` is visible as a violation.
- Older app releases' handling of Base64 `hash` is not established.
- A wrong `print` or `copy` limit is corrected by issuing a new licence.
- Which encrypted user fields reading apps decrypt is not established; apps display `name` and `email` only if their library decrypts them.
- Adding extensions later breaks nothing already signed.

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT); [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3, Revision 5, and the [license schema](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/license.schema.json), lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

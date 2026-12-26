# 0017: Reading and canonicalising documents

- Status: Accepted
- Date: 2026-12-26

## Context

LCP §3 and §5.3 and LSD §2 and §3.1 say what License Documents, Status Documents and errors hold and how a License Document is canonicalised. Records [0010](0010-canonical-form-and-signing.md) (canonical form) and [0011](0011-license-wire-format.md) (wire format) settle part of what they leave open. Still open: how LCP §5.3 rule 5 escapes a control character that JSON also has a two-character escape for, which breaches make a foreign document unreadable, which dates are accepted, how large and deep an input may be, how a Problem Details body with faults is read, and what is guaranteed about the documents we serve. The product owner role was delegated and the choices below were confirmed at plan review.

Documents that bear on it:

- [LCP analysis](../specifications/lcp-analysis.md) and [LSD analysis](../specifications/lsd-analysis.md): ambiguities and hostile input.
- [Cryptography analysis](../specifications/cryptography-analysis.md#canonical-form): the canonical form rules.
- [Observation document](../implementation/observed-lcp-server.md): OBS-14, OBS-19, OBS-27.

## Decision

### Canonical forms

Both forms follow record [0010](0010-canonical-form-and-signing.md): no `signature` member, members sorted by Unicode code point at every level, array order kept, no whitespace, UTF-8 without normalisation. `"` and `\` are written `\"` and `\\`. The forms differ only in this:

| Form | U+0008, U+0009, U+000A, U+000C, U+000D | Other U+0000 to U+001F | U+2028, U+2029 |
|---|---|---|---|
| `Specification` (LCP §5.3 rule 5 read literally) | `\u00XX`, upper-case hex | `\u00XX`, upper-case hex | raw |
| `ObservedServer` (OBS-14) | `\b`, `\t`, `\n`, `\f`, `\r` | `\u00xx`, lower-case hex | `\u2028`, `\u2029` |

Every other character is written raw. A number that is not an integer has no canonical form and is refused: a fraction, an exponent, `-0`, or an integer beyond the `u64` and `i64` ranges.

There is no third form. OBS-14 names a second reading of rule 5: the two-character escapes where JSON has them, `\u00XX` with upper-case hex for the other control characters, U+2028 and U+2029 raw. Neither form produces it. A foreign licence signed that way therefore does not verify when its signed strings hold both:

- U+0008, U+0009, U+000A, U+000C or U+000D, and
- U+2028, U+2029, or one of U+000B, U+000E, U+000F, U+001A to U+001F.

With only one of the two groups, one of our forms produces the same bytes. No producer of that reading is known.

### Errors and warnings on reading

- An error refuses the document: structure, a wrong JSON type (but see `length` and `hash` below), a missing required member, key material that is not Base64, a bad date, a value outside an enumeration, a missing required link, an empty `rel` array, a `print` or `copy` that is not an integer and so has no canonical form (record [0010](0010-canonical-form-and-signing.md)).
- A warning keeps the document and is recorded on it:
  - a value that is not a URI or URI Template where one is expected;
  - a `length` that is not a non-negative integer, whatever its JSON type;
  - a negative `print` or `copy`, read as unconstrained (LCP-3.6-8);
  - a `hash` that is not a string holding 32 bytes in Base64 or hex;
  - extra members in `user_key` and `signature`;
  - identical links;
  - a templated `license` link (LSD-2.5-9; the observed server writes one, OBS-19);
  - `hint` or `publication` links that are all templates with no URI as their `href` (LCP-schema-8, LCP-schema-9).
- Unknown members are kept silently (LCP-7.2-1).

### Dates

A date is read as an RFC 3339 §5.6 `date-time` (LCP-schema-2, LSD-schema-2) with `T` or `t` between date and time; the space that RFC 3339 lets an application choose is refused. A second of `60` is refused, as date libraries disagree on leap seconds. Any offset and any fraction are accepted.

### Limits

- Input is at most 1 MiB and 32 levels of arrays and objects by default. A caller may change both, but the depth never exceeds 100.
- A leading byte-order mark is refused, which RFC 8259 §8.1 allows.
- At most 100 errors and 100 warnings are kept for a document; the rest are counted.

### Problem Details

A Problem Details body is read as RFC 9457 §3.1 says: a member of the wrong type is ignored, with a warning. Only an input that is not JSON within the rules above, or is not an object, is refused. RFC 9457 replaces the RFC 7807 that LSD §3.1 cites, and the observed server omits `status` (OBS-27).

### Schema validity

Every License Document and Status Document that our builders produce validates against the Readium JSON schemas. A parsed foreign document is served with the members and values it was read with, except that a number that is not an integer is written from its 64-bit float value, as its literal is not kept; where it was accepted with warnings it may fail the schema. Rewriting it would change what its signer signed.

## Consequences

- A licence with a non-integer number cannot be verified (record [0010](0010-canonical-form-and-signing.md)).
- A licence signed in the second reading of rule 5 with both groups of characters fails verification.
- We accept some foreign documents that the schemas refuse, and say so in warnings; only identical links that hold a number that is not an integer pass without one.
- We refuse some documents that the schemas accept: an empty `rel` array, a `print` or `copy` written as `1.0`, `1E2`, `-0` or beyond the `u64` range, and a date with a leap second.
- A document over the limits, or with a leap second in a date, is refused even if another reader accepts it.

## Sources

All read on 2026-12-26: records 0010 and 0011, the documents linked above (this repository, MIT); [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3, §5.3 and [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §2, §3.1, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259), [RFC 3339](https://www.rfc-editor.org/rfc/rfc3339) and [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457), IETF Trust.

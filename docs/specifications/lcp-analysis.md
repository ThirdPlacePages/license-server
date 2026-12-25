# LCP analysis: the License Document

What a License Document of LCP 1.0 Revision 5 holds, what reading systems do with it, and where the specification is unclear.

- Requirement IDs are those of the [feature matrix](../implementation/feature-matrix.md). `OBS-` IDs are those of the [observed server](../implementation/observed-lcp-server.md).
- User Key, canonical form, signature, certificates and encryption profiles (LCP §4 to §6) belong to the cryptography analysis. The protected publication (LCP §2) belongs to the publication analysis, the Status Document to the LSD analysis.
- Bracketed keys such as [KT-model] link to source files of three reading apps, listed under Sources: `KT` Kotlin toolkit, `SW` Swift toolkit, `TH` Thorium desktop.
- `Inference:` and `Open question:` mark what is not a cited fact.

## Overview

- The License Document `META-INF/license.lcpl` and `META-INF/encryption.xml` sit in the publication's container. `encryption.xml` names the protected resources and points to the Content Key inside the License Document (LCP §1.3, informative; LCP-2.2-8).
- The provider embeds the License Document, or delivers it alone with a link to the publication (LCP §1.3, informative).
- To read, a reading system verifies the signature, gets the User Key, decrypts the Content Key and then the resources (LCP §1.3, informative).

## The License Document

### File

| Property | Value | Requirement |
| --- | --- | --- |
| Format | JSON, encoded in UTF-8 | LCP-3.2-1, LCP-3.2-2 |
| File extension | `.lcpl` | LCP-3.2-3 |
| Media type | `application/vnd.readium.lcp.license.v1.0+json` | LCP-3.2-4 |
| Location in an EPUB | `META-INF/license.lcpl` | LCP-3.2-5 |
| Location in an LCP for PDF package | `license.lcpl` | PDF-4 |
| Validation schema | `license.schema.json`, which refers to `link.schema.json` | LCP-schema-1 |

### Top-level members

| Member | Type | Presence | Requirement |
| --- | --- | --- | --- |
| `id` | string, unique per license | required | LCP-3.3-1 |
| `issued` | date and time of first issue | required | LCP-3.3-2 |
| `provider` | URI identifying the provider | required | LCP-3.3-3 |
| `updated` | date and time of the last update | optional | LCP-3.3-4 |
| `encryption` | object | required | LCP-3.4-1 |
| `links` | array of Link Objects | required | LCP-3.5-1, LCP-schema-3 |
| `rights` | object | optional | LCP-3.6-1 |
| `user` | object | optional | LCP-3.7-1 |
| `signature` | object | required | LCP-3.8-1 |

The schema requires `id`, `issued`, `provider`, `encryption`, `links` and `signature`, and allows further members at the top level ([license schema][spec-schema]).

### `encryption`

| Member | Type and rule | Presence | Requirement |
| --- | --- | --- | --- |
| `profile` | URI of the Encryption Profile | required | LCP-3.4-2 |
| `content_key` | object | required | LCP-3.4-3 |
| `content_key.encrypted_value` | Base64: the Content Key encrypted with the User Key | required | LCP-3.4-5 |
| `content_key.algorithm` | XML Encryption URI, the profile's Content Key algorithm | required | LCP-3.4-6, LCP-3.4-7 |
| `user_key` | object | required | LCP-3.4-4 |
| `user_key.text_hint` | string shown to help the User remember the passphrase | required | LCP-3.4-8 |
| `user_key.algorithm` | XML Encryption URI, the profile's User Key hash | required | LCP-3.4-9, LCP-3.4-10 |
| `user_key.key_check` | Base64: the license `id` encrypted with the User Key and the `content_key` algorithm | required | LCP-3.4-11, LCP-3.4-12 |

The schema allows no further member in `user_key` (LCP-schema-5); it allows them in `encryption` and `content_key` ([license schema][spec-schema]).

### `links`

| Link member | Type | Presence | Requirement |
| --- | --- | --- | --- |
| `href` | URI or URI Template | required | LCP-3.5-2 |
| `rel` | registered relation, or a URI for an extension | required | LCP-3.5-3 |
| `title` | string | optional | LCP-3.5-4 |
| `type` | expected media type | highly recommended | LCP-3.5-5 |
| `templated` | boolean, default `false` | optional | LCP-3.5-6 |
| `profile` | URI | optional | LCP-3.5-7 |
| `length` | integer, octets | optional | LCP-3.5-8 |
| `hash` | SHA-256 of the resource, Base64 | optional | LCP-3.5-9 |

A templated `href` follows RFC 6570 (LCP-3.5-10).

| Relation | Meaning | Presence | Requirement |
| --- | --- | --- | --- |
| `hint` | where the User finds information about the passphrase | required | LCP-3.5-11 |
| `publication` | where the publication can be downloaded | required | LCP-3.5-12 |
| `self` | identifier of the link's context | optional | LCP-3.5-13 |
| `support` | website, email address or telephone number | optional | LCP-3.5-14 |
| `status` | the License Status Document | optional | LSD-4.2-1 |
| a URI | vendor extension; a plain string is not allowed | optional | LCP-3.5-15, LCP-3.5-16 |

The schema adds these rules:

- no two Link Objects are identical (LCP-schema-4);
- the `hint` and `publication` links have an `href` in `uri` format (LCP-schema-8, LCP-schema-9);
- `rel` is a string or an array of strings (LCP-schema-10);
- an `href` without `templated: true` has `uri` format, and a templated one `uri-template` format (LCP-schema-11);
- a link's `profile`, when present, has `uri` format (LCP-schema-12).

### `rights`

| Member | Type | Meaning when present | Requirement |
| --- | --- | --- | --- |
| `print` | integer | most pages printable over the lifetime of the license | LCP-3.6-2 |
| `copy` | integer | most characters copyable to the clipboard over the lifetime of the license | LCP-3.6-3 |
| `start` | date and time | the license begins | LCP-3.6-4 |
| `end` | date and time | the license ends | LCP-3.6-5 |
| a URI | any | implementor's own right | LCP-3.6-11, LCP-3.6-12 |

- An absent right is unconstrained (LCP-3.6-6). Without `start` and `end` the license is perpetual ([rights registry][spec-rights]).
- `print` and `copy` have no leading zeroes (LCP-3.6-7), which JSON already forbids ([RFC 4627][rfc4627] §2.4). A negative value means unconstrained (LCP-3.6-8), while the schema sets a minimum of 0 (LCP-schema-7).
- A printed page is the publication's own page, its `page-list` page, or 1024 characters (LCP-3.6-9). `copy` covers text copied to the clipboard only (LCP-3.6-10).

### `user`

| Member | Type | Presence | Requirement |
| --- | --- | --- | --- |
| `id` | string, unique at the provider | highly recommended | LCP-3.7-2 |
| `email` | string | optional | LCP-3.7-3 |
| `name` | string | optional | LCP-3.7-4 |
| `encrypted` | array naming every encrypted field | required when a field is encrypted | LCP-3.7-5 |
| a URI | implementor's own field | optional | LCP-3.7-6, LCP-3.7-7 |

- Any field except `encrypted` may be encrypted (LCP-3.7-8), and `encrypted` stays in plain text (LCP-3.7-9).
- An encrypted field uses the User Key and the algorithm of `content_key` (LCP-3.7-10). The schema does not require `encrypted` in any case ([license schema][spec-schema]).

### `signature`

| Member | Type | Requirement |
| --- | --- | --- |
| `algorithm` | XML Signature URI, the profile's signature algorithm | LCP-3.8-2, LCP-3.8-3 |
| `certificate` | Provider Certificate, DER in Base64 | LCP-3.8-4 |
| `value` | signature, Base64 | LCP-3.8-5 |

- All three are required and the schema allows no other member (LCP-schema-6).
- Calculation and encoding follow LCP §5 (LCP-3.8-6), covered by the cryptography analysis.
- The signature covers the License Document without the `signature` object (LCP-5.3-2). Inference: a member added inside `signature` is unsigned, so nothing may rely on it.

## Registries and vendor extensions

- Registered [link relations][spec-relations]: `hint`, `publication`, `self`, `status`, `support`. [Rights][spec-rights]: `print`, `copy` (default unlimited), `start`, `end` (default none). [User fields][spec-user]: `id`, `email`, `name`, `encrypted`. [Encryption profiles][spec-profiles]: basic (test only) and `profile-1.0`.
- Relations, rights and user fields can be extended, each extension named by a URI (LCP-3.5-16, LCP-3.6-12, LCP-3.7-7).
- Inference: an extension is signed like any other member (LCP-5.3-1, LCP-5.3-2), and a reading system that does not know it ignores it (LCP-7.2-1).

## Examples in §3 compared with the tables and schema

Examples are informative (LCP §1.4). Examples 3 to 6 replace whole objects with `"..."`, so they are fragments. Lengths and the certificate were checked with `python3` and `openssl`.

| Example | Disagreement | Ambiguity |
| --- | --- | --- |
| 2 (§3.4) | `key_check` decodes to 48 bytes, too few for an IV and the encrypted 36-character `id` | AMB-LCP-10 |
| 3 (§3.5) | `length` is a string | AMB-LCP-2 |
| 3 (§3.5) | `hash` is 64 hexadecimal characters | AMB-LCP-1 |
| 3 (§3.5) | `links` is an array, the prose says object | AMB-LCP-3 |
| 4 (§3.6) | none | |
| 5 (§3.7) | the encrypted `email` is 95 characters and not valid Base64 | AMB-LCP-9 (AMB-CRY-7) |
| 6 (§3.8) | the certificate is X.509 v1 signed with SHA-1 and was not yet valid at `issued` | AMB-LCP-11 |

## What a reading system does with our license

### Detection, validation and download (§7.1, §7.2)

- A publication is protected when `META-INF/license.lcpl` is present, or a `ds:RetrievalMethod` has the LCP `Type` (LCP §7.1). A missing License Document should be reported (LCP-7.1-1).
- KT and SW test for the file or for the `URI` `license.lcpl#/encryption/content_key`, not for `Type` ([KT-sniff], [SW-sniff]). Inference: we need the exact `URI` as well as the `Type` (LCP-2.2-8, LCP-2.2-9).
- Unknown name/value pairs are ignored (LCP-7.2-1). Plain Content Keys and decrypted user fields are not stored (LCP-7.2-2).
- Syntax and completeness are validated (LCP-7.2-3), then the signature (LCP-7.2-4). The informative [processing model][spec-model] has apps validate against the JSON schema and refuse an invalid license. Inference: our output must pass the schema, including its bans on extra members (LCP-schema-5, LCP-schema-6).
- The three apps check required members themselves ([KT-model], [SW-model], [TH-wellformed]); what their confidential LCP libraries check is not established.
- A license delivered alone makes the reading system download `links/publication/href` (LCP-7.2-5) and add the license at `META-INF/license.lcpl` (LCP-7.2-6). It should verify `hash`, if present (LCP-7.2-7), and report a failed download (LCP-7.2-8).

### Key prompts (§7.3)

- The prompt shows `text_hint` and the hint URL (LCP-7.3-1).
- The User Key should be stored securely and tried before prompting (LCP-7.3-2, LCP-7.3-3). The passphrase is not stored (LCP-7.3-6).
- A reading system may obtain the User Key in the background (LCP-7.3-4) and tie keys to providers and user IDs (LCP-7.3-5).
- The passphrase is hashed without any processing (LCP-4.2-5), and none of the three apps trims it first ([KT-passphrase], [SW-passphrase], [TH-service]). Inference: a passphrase we generate should be easy to type exactly, since a stray space or another Unicode normal form gives another key.
- KT and SW also try typed text that is 64 hexadecimal characters, in either case, unchanged as a User Key, besides its hash; TH only hashes it ([KT-passphrase], [SW-passphrase], [TH-service]).

### Signature and rights (§7.4, §7.5)

- Signature and Provider Certificate are validated (LCP-7.4-1), the revocation list is refreshed (LCP-7.4-2), and the Root Certificate should be updatable (LCP-7.4-3). The procedure is in the cryptography analysis.
- A deprecated root may still open a publication (LCP-7.4-4). An invalid signature or certificate never does (LCP-7.4-5). An unreachable network or revocation list does not block the User (LCP-7.4-6).
- All rights limits are respected (LCP-7.5-1). An expired publication may be deleted (LCP-7.5-2). Unencrypted resources are not stored (LCP-7.5-3).
- KT and SW compare `start` and `end` with the device clock before asking for the passphrase ([KT-validation], [SW-validation]). TH does so when importing a `.lcpl` file, before the download ([TH-import]).
- Their LCP library also reports a license outside its dates: error 11 in KT and TH, `licenseOutOfDate` in SW ([KT-client], [TH-service], [SW-client]). Inference: the library itself refuses such a license, including where the app does no check of its own.

## Reading a license we did not create

Any tool of ours that checks or imports someone else's license needs the following.

| Need | Source |
| --- | --- |
| Accept and ignore unknown members | LCP-7.2-1 |
| Keep them all, with their exact values, for the canonical form: a typed model that drops or rewrites a member breaks verification | LCP-5.3-1 |
| Keep number values exactly, and array order | LCP-5.3-4, LCP-5.3-5, LCP-5.3-6 |
| Report schema violations (extra members in `user_key` or `signature`) separately from signature failures | LCP-schema-5, LCP-schema-6 |
| Treat a negative `print` or `copy` as unconstrained | LCP-3.6-8 |
| Accept `rel` as string or array, templated links, and links with unknown relations | LCP-schema-10, LCP-3.5-10, LCP-3.5-15 |

- Inference: links and hint text are chosen by whoever made the file, so treat them as hostile input.
- Inference: reject duplicate member names. JSON names should be unique ([RFC 4627][rfc4627] §2.2), and parsers that keep different copies would verify one value and apply another.
- Inference: bound document size, nesting depth and array length before parsing. LCP §3.2 sets no limit.

## Reading apps

Read at the pinned commits. No app was run.

| Behaviour | Kotlin toolkit | Swift toolkit | Thorium |
| --- | --- | --- | --- |
| Members needed to parse | `provider`, `id`, `issued`, all of `encryption`, `links`, all of `signature` ([KT-model]) | the same ([SW-model]) | `id`, `provider`, `issued`, `encryption`, `links`, `signature` present ([TH-wellformed]) |
| Links needed | `hint` and `publication`; `publication` absolute ([KT-model]) | `publication` ([SW-model]), `http` or `https` to download ([SW-url]) | `publication` to download ([TH-import]) |
| `rel` | string or array ([KT-link]) | string or array ([SW-link]) | compared as one string ([TH-link]) |
| Profiles | basic, 1.0, 2.0 to 2.9; basic only with the test library ([KT-validation]) | those the library reports ([SW-validation]) | basic, 1.0, 2.0 to 2.9, with SHA-256 and AES-256-CBC URIs ([TH-lcp]) |
| Text given to the LCP library, so unknown members too | serialised again ([KT-passphrase], [KT-validation]) | original ([SW-passphrase]) | original ([TH-lcp]) |
| License written into the container | serialised again ([KT-zip]) | original bytes ([SW-container]) | original text ([TH-service]) |
| `hash` | 44 characters as Base64, 64 as lower-case hex, other lengths not checked ([KT-service]) | not checked ([SW-service]) | hex, Base64 or Base64url; a mismatch is refused ([TH-integrity], [TH-download]) |
| `length` | not checked ([KT-service]) | not checked ([SW-service]) | must equal the file size ([TH-download]) |
| Negative `print`, `copy` | nothing may be printed or copied ([KT-dao]) | unconstrained ([SW-rights]) | unconstrained in the main process ([TH-copy]); print button disabled ([TH-header]) |
| Print and copy counters | set when the `id` is first seen ([KT-repo], [KT-dao]) | the same ([SW-repo]) | current license value minus use so far ([TH-copy]) |
| Unreadable `start` or `end` | treated as absent ([KT-rights], [KT-date]) | treated as absent ([SW-rights], [SW-date]) | not established |
| Local license date for LSD | `updated`, else `issued` ([KT-model]) | the same ([SW-model]) | the same ([TH-lsd]) |

What the apps require beyond the specification, together:

- `links` as an array, one string per `rel`, and an absolute `http` or `https` URL for `publication`;
- when `length` or `hash` is present, a value that matches the served bytes exactly;
- no negative `print` or `copy`, a `profile` on their list, and dates their parsers read (SW: `YYYY-MM-DDTHH:MM:SS` then `Z` or an offset, with or without a fraction, [SW-date]);
- a `status` link typed `application/vnd.readium.license.status.v1.0+json` or untyped, for KT and SW ([KT-validation], [SW-validation], [SW-model]).

The apps also use `provider` (KT shows its host in the prompt, [KT-dialog]), `user.id` (to find stored keys, [KT-passphrase], [SW-passphrase]) and `id` (to key stored rights, [KT-dao], [SW-repo]). Inference: `id` must stay the same across fresh licenses of one loan or sale.

Open question: what e-reader hardware requires. No firmware was examined.

## Server support for key retrieval and profile upgrade

Both are optional notes (NOTE-KR-1, NOTE-KR-2, NOTE-PU-1, NOTE-PU-2). Neither is required.

### Automatic key retrieval

| What a provider would need | Source |
| --- | --- |
| The hashed passphrase of a User when a catalog entry is built. The observed server stores none (OBS-31) | NOTE-KR-1 |
| OPDS 1 entries with `lcp:hashed_passphrase`, or OPDS 2 links with the `lcp_hashed_passphrase` property | [key retrieval note][spec-kr] |
| User authentication: such an entry goes to authenticated users only. Authentication for OPDS and OAuth 2.0 are informative suggestions | [key retrieval note][spec-kr] |
| Or: a license link with relation `http://opds-spec.org/acquisition` and type `application/opds-publication+json`, and an authenticated route serving that publication | NOTE-KR-2 |

- TH reads `lcp_hashed_passphrase` from catalogs, as hex or Base64 ([TH-hash], [TH-opds]). The LCP code of KT and SW has no handling for it, and no code following such a license link was found in the three.
- Inference: storing or relaying User Keys adds a secret that opens every publication sharing that passphrase (LCP-4.4-1, LCP-4.4-2).

### Profile upgrade

| What a server would need | Source |
| --- | --- |
| One `license` link per supported profile in the Status Document, each with `profile`, the legacy one first | NOTE-PU-1 |
| A license URL per profile, with the same encrypted publication and Content Key | NOTE-PU-2 |
| The User Key for each profile, if a profile derives it differently | [profile upgrade note][spec-pu] |
| The certificate, private key and confidential material of each profile, supplied from outside the repository | [profile upgrade note][spec-pu] |

- KT, SW and TH take a `license` link by relation and type or order, not by `profile` ([KT-validation], [SW-validation], [TH-lsd]), although LSD asks for a choice by profile (LSD-3.2-3).
- The note's upgraded example gives a new `issued`, while `issued` is the date of first issue (LCP-3.3-2). Inference: keep `issued` and move `updated`.
- After a certificate rotation, signing with the new certificate while keeping an earlier `issued` breaks LCP-5.2.1-5. What a refreshed license then carries is for the product owner: options under AMB-CRY-5 in the [cryptography analysis](cryptography-analysis.md#amb-cry-5-when-the-certificate-must-be-valid).

## Observed licenses compared with the specification

| Observation | Observed | Verdict |
| --- | --- | --- |
| OBS-2 | license served as `application/json` | diverges from LCP-3.2-4 |
| OBS-3 | member order not alphabetical | no divergence: order matters only in the canonical form (LCP-5.3-3) |
| OBS-3 | `issued` in UTC with nanoseconds, `updated` to the second | both conform (LCP-schema-2) |
| OBS-3 | `rights` dates kept as sent; `end` before `start` signed | not forbidden by LCP §3.6. Inference: KT and SW can never open such a license, nor can any app whose library checks the dates (error 11) |
| OBS-4 | `hash` in lower-case hex | diverges from LCP-3.5-9, matches the §3.5 example; `lcpchecker` passed the schema all the same. Inference: expected, since draft-07 does not require a validator to check `contentEncoding` ([JSON Schema Validation][draft07] §8.2), so passing the schema does not show that `hash` is Base64 |
| OBS-4 | `publication`, `status` and `hint` links, hint template expanded, no `templated` | conforms (LCP-3.5-11, LCP-3.5-12, LCP-schema-8) |
| OBS-5 | `print: -1` omitted; `"rights":{}` without rights | conforms (LCP-3.6-6, LCP-schema-7) |
| OBS-6 | Base64 encrypted fields listed in `encrypted`; no extension fields | conforms (LCP-3.7-5, LCP-3.7-10) |
| OBS-7 | a 16-byte User Key accepted while the license declares AES-256 | breaks LCP-3.4-7 in substance. Inference: we should reject such input |
| OBS-29 | fresh license with the same `id`, `issued`, `provider`, new `updated`, `rights.end` and IVs | conforms (LCP-3.3-4) |

Signed and served escaping (OBS-14, OBS-15) and the certificate (OBS-17) are for the cryptography analysis. No `self` or `support` link and no link `profile` was observed (OBS-4).

## Ambiguities

### AMB-LCP-1: encoding of a link `hash`

- Specification: the table and schema say Base64 (LCP-3.5-9, [link schema][spec-link]); the example is hex (LCP §3.5). The question is still open in the repository, where the spec's editor names Base64 as the general choice ([issue 52][spec-52]).
- Observed server: hex (OBS-4).
- Reading apps: KT and TH accept both, hex in lower case for KT; SW does not check ([KT-service], [TH-integrity], [SW-service]). Older releases: not established.
- We should: write Base64 of the 32 digest bytes, as the normative table says; read both.
- PO decision: yes

### AMB-LCP-2: type of a link `length`

- Specification: integer (LCP-3.5-8, [link schema][spec-link]); the example has a string (LCP §3.5).
- Observed server: integer (OBS-4).
- Reading apps: TH ignores a non-number ([TH-service]); SW reads integers only ([SW-link]); KT converts ([KT-link]).
- We should: write an integer, and report a string as a schema violation.
- PO decision: yes

### AMB-LCP-3: `links` as object or array

- Specification: the prose says object (LCP-3.5-1); the schema and examples use an array (LCP-schema-3).
- Observed server: array (OBS-4).
- Reading apps: array ([KT-model], [SW-model], [TH-lcp]).
- We should: write and accept an array only.
- PO decision: yes

### AMB-LCP-4: negative `print` and `copy`

- Specification: negative means unconstrained (LCP-3.6-8); the schema forbids it (LCP-schema-7).
- Observed server: omits the member (OBS-5).
- Reading apps: KT blocks all printing and copying, SW lifts the limit, TH does both depending on the place ([KT-dao], [SW-rights], [TH-copy], [TH-header]).
- We should: never write a negative value; omit the member for unlimited.
- PO decision: yes

### AMB-LCP-5: extra members in `user_key` and `signature`

- Specification: reading systems ignore what they do not understand (LCP-7.2-1); the schema forbids extra members there (LCP-schema-5, LCP-schema-6).
- Observed server: writes none (OBS-3).
- Reading apps: their parsers read named members and ignore others ([KT-model], [SW-model]); the confidential libraries: not established.
- We should: write none; on reading, warn and do not rely on them.
- PO decision: yes

### AMB-LCP-6: date and time format

- Specification: ISO 8601 (LCP-3.3-2, LCP-3.6-4, LCP-3.6-5); the schema requires the narrower RFC 3339 `date-time` (LCP-schema-2).
- Observed server: RFC 3339, with nanoseconds or offsets (OBS-3).
- Reading apps: KT accepts instants, and date or date-time without zone ([KT-date]). SW uses fixed patterns ([SW-date]). Inference: from a run of those patterns with Foundation on macOS, `2027-01-08T10:00Z`, a lower-case `t` and `z`, and a space separator give no date, so an `end` written so is ignored.
- We should: write `YYYY-MM-DDTHH:MM:SSZ` in UTC without fraction, whatever offset the request used.
- PO decision: yes

### AMB-LCP-7: templated `hint` and `publication` links

- Specification: any `href` may be a template (LCP-3.5-2); the schema asks `uri` format for these two (LCP-schema-8, LCP-schema-9).
- Observed server: expands the hint template before signing (OBS-4).
- Reading apps: KT and SW expand templates when `templated` is true ([KT-link], [SW-link]); TH: not established.
- We should: expand every template before signing and write no `templated`.
- PO decision: yes

### AMB-LCP-8: `rel` as string or array

- Specification: the table says "list of" relation values (LCP-3.5-3); the schema allows a string or an array (LCP-schema-10); examples use strings (LCP §3.5).
- Observed server: string (OBS-4).
- Reading apps: KT and SW accept both, TH compares one string ([KT-link], [SW-link], [TH-link]).
- We should: write one string per link.
- PO decision: yes

### AMB-LCP-9: encoding of encrypted user fields

- The same question as AMB-CRY-7, which owns it: see the [cryptography analysis](cryptography-analysis.md#amb-cry-7-encoding-of-encrypted-user-fields).
- PO decision: yes (counted once, under AMB-CRY-7)

### AMB-LCP-10: length of the example `key_check`

- The example `key_check` of LCP §3.4 is too short to be an encrypted `id` (LCP-3.4-12). The [cryptography analysis](cryptography-analysis.md#the-541-signature-and-certificate-as-a-test-vector) owns the point; do not use the example as a test vector.
- PO decision: no

### AMB-LCP-11: the example certificate

- Example 6 of LCP §3.8 carries the certificate of §5.4.1. The [cryptography analysis](cryptography-analysis.md#the-541-signature-and-certificate-as-a-test-vector) owns why it is unusable (version, signature, validity at `issued`).
- PO decision: no

### AMB-LCP-12: do changed `print` and `copy` values apply

- Specification: maxima "over the lifetime of the license" (LCP-3.6-2, LCP-3.6-3); nothing says what an updated license changes.
- Observed server: a fresh license changes `rights.end`; changed `print` or `copy` was not observed (OBS-29).
- Reading apps: KT and SW keep the first values for that `id`; TH applies the new value to what is already used ([KT-repo], [SW-repo], [TH-copy]).
- We should: fix `print` and `copy` when a license is first issued.
- PO decision: yes

### AMB-LCP-13: which bytes `length` and `hash` describe

- Specification: the linked resource's length and SHA-256 (LCP-3.5-8, LCP-3.5-9). A publication that already holds this license cannot be hashed inside it, yet an embedded license still needs the link (LCP §1.3, LCP-3.5-12).
- Observed server: the stored encrypted file (OBS-4).
- Reading apps: TH checks both on download, and replaces the stored publication when a fresh license changes either ([TH-download], [TH-service]).
- We should: serve at `href` exactly the hashed bytes, without a license, and keep them unchanged for the life of the license. Inference: changing only the `hash` encoding would also make TH download again.
- PO decision: yes

### AMB-LCP-14: encoding of the hashed passphrase in OPDS

- Specification: the note's OPDS 1 text says hex and its sample is Base64; OPDS 2 says Base64 ([key retrieval note][spec-kr]; NOTE-KR-1).
- Observed server: no catalog was observed; it stores no User Key (OBS-31).
- Reading apps: TH accepts both ([TH-hash]); KT and SW: no handling.
- We should: if key retrieval is offered, write Base64 in OPDS 2 and settle OPDS 1 by testing with a client that reads it.
- PO decision: yes

## Decisions for the product owner

- AMB-LCP-1: Base64 `hash` (specification table; recommended) or hex (observed server).
- AMB-LCP-12: `print` and `copy` fixed for the life of a license (recommended), or changeable although KT and SW will not apply the change.
- AMB-LCP-13: deliver the license and an unlicensed publication separately (recommended), or also offer a download with the license embedded.
- AMB-LCP-14 and NOTE-KR-1, NOTE-KR-2: whether to offer automatic key retrieval at all. It needs User authentication and access to User Keys.
- Privacy: which user data goes into a license. Recommended: an opaque `user.id` in plain text, since KT and SW look up stored keys by it; `name` and `email` only when the provider supplies them, encrypted.
- Public API: whether a provider may add its own links, rights or user fields (not recommended for the first version).
- NOTE-PU-1, NOTE-PU-2: whether to build per-profile license links and routes before a second profile exists.
- Licence refresh after a certificate rotation, which bears on keeping `issued`: AMB-CRY-5 in the cryptography analysis lists the options and counts the decision.
- To confirm, as the evidence leaves one workable option (each entry's "We should"): AMB-LCP-2, AMB-LCP-3, AMB-LCP-4, AMB-LCP-5, AMB-LCP-6, AMB-LCP-7, AMB-LCP-8. AMB-LCP-9 is counted under AMB-CRY-7.

## Sources

All read on 2026-12-25.

- Readium `lcp-specs`, commit `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause: [LCP 1.0 Revision 5](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md); [license schema][spec-schema]; [link schema][spec-link]; registries [relations][spec-relations], [rights][spec-rights], [user][spec-user], [profiles][spec-profiles]; [key retrieval note][spec-kr] (Revision 3); [profile upgrade note][spec-pu] (Revision 1); [processing model][spec-model].
- [lcp-specs issue 52][spec-52], open, last comment 2021-12-31, licence not stated.
- [RFC 4627][rfc4627], July 2006, copyright The Internet Society, BCP 78.
- [JSON Schema Validation][draft07], draft-handrews-json-schema-validation-01 (draft-07), March 2018, copyright IETF Trust, BCP 78.
- [Readium Kotlin toolkit](https://github.com/readium/kotlin-toolkit/tree/89b96c20c447d0aec17db57a06456b7decffde4c), commit `89b96c20c447d0aec17db57a06456b7decffde4c`, BSD 3-Clause.
- [Readium Swift toolkit](https://github.com/readium/swift-toolkit/tree/56821b0e0454a9213635c789a1242953633e2559), commit `56821b0e0454a9213635c789a1242953633e2559`, BSD 3-Clause.
- [Thorium Reader](https://github.com/edrlab/thorium-reader/tree/d0cf2ac629d39dba23594579eeac6b1a736c9469), commit `d0cf2ac629d39dba23594579eeac6b1a736c9469`, BSD 3-Clause.

[spec-schema]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/license.schema.json
[spec-link]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/link.schema.json
[spec-relations]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/registries/relations.md
[spec-rights]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/registries/rights.md
[spec-user]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/registries/user.md
[spec-profiles]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/registries/profiles.md
[spec-kr]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-key-retrieval.md
[spec-pu]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md
[spec-model]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/_pages/processing-model.md
[spec-52]: https://github.com/readium/lcp-specs/issues/52
[rfc4627]: https://www.rfc-editor.org/rfc/rfc4627.txt
[draft07]: https://json-schema.org/draft-07/draft-handrews-json-schema-validation-01
[KT-client]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/LcpClient.kt
[SW-client]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/LCPClient.swift
[KT-model]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/model/LicenseDocument.kt
[KT-link]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/model/components/Link.kt
[KT-rights]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/model/components/lcp/Rights.kt
[KT-validation]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/LicenseValidation.kt
[KT-service]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/LicensesService.kt
[KT-repo]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/LicensesRepository.kt
[KT-dao]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/persistence/LcpDao.kt
[KT-passphrase]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/PassphrasesService.kt
[KT-dialog]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/auth/LcpDialogAuthentication.kt
[KT-zip]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/container/FileZipLicenseContainer.kt
[KT-date]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/shared/src/main/java/org/readium/r2/shared/extensions/String.kt
[KT-sniff]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/shared/src/main/java/org/readium/r2/shared/util/format/Sniffers.kt
[SW-model]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/Model/LicenseDocument.swift
[SW-link]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/Model/Components/Link.swift
[SW-rights]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/Model/Components/LCP/Rights.swift
[SW-validation]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/LicenseValidation.swift
[SW-service]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Services/LicensesService.swift
[SW-passphrase]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Services/PassphrasesService.swift
[SW-repo]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Repositories/Keychain/LCPKeychainLicenseRepository.swift
[SW-container]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/Container/ContainerLicenseContainer.swift
[SW-date]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Shared/Toolkit/Extensions/Date+ISO8601.swift
[SW-url]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Shared/Toolkit/URL/Absolute%20URL/HTTPURL.swift
[SW-sniff]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Shared/Toolkit/Format/Sniffers/EPUBFormatSniffer.swift
[TH-lcp]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/parser/epub/lcp.ts
[TH-link]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/parser/epub/lcp-link.ts
[TH-wellformed]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/common/lcp.ts
[TH-import]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/redux/sagas/api/publication/import/importLcplFromFs.ts
[TH-download]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/redux/sagas/downloader.ts
[TH-integrity]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/tools/fileIntegrity.ts
[TH-service]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/services/lcp.ts
[TH-lsd]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/services/lsd.ts
[TH-copy]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/redux/sagas/publication/clipboardCopy.ts
[TH-header]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/renderer/reader/components/ReaderHeader.tsx
[TH-hash]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/utils/lcp.ts
[TH-opds]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/converter/opds.ts

# lcp-protocol

`lcp-protocol` is the library for License Documents, Status Documents and Problem Details: strict parsing, validation, serialisation and the canonical form of LCP §5.3. It takes no HTTP framework, database or async runtime, emits no logs and uses no other crate of this workspace ([architecture proposal, Crates](../architecture/architecture-proposal.md#crates)).

## Modules

The modules are the API; the crate root re-exports nothing.

| Module | Main items |
|---|---|
| [`json`](#json) | `parse`, `Limits`, `MAX_DEPTH_CEILING`, `Value`, `Object`, `Array`, `Number`, `JsonType`, `JsonPointer`, `JsonError` |
| [`canonical`](#canonical) | `canonical_bytes`, `CanonicalForm`, `CanonicalError`, `is_signable` |
| [`violation`](#violation) | `ProtocolError`, `Violations`, `Violation`, `ViolationKind`, `MAX_VIOLATIONS` |
| [`link`](#link) | `Link`, `NewLink`, `LinkRelation` |
| [`status`](#status) | `parse_status`, `StatusDocument`, `Status`, `Updated`, `Event`, `EventType`, `STATUS_MEDIA_TYPE`, `NewStatusDocument`, `NewEvent` |
| [`license`](#license) | `parse_license`, `LicenseDocument`, `Encryption`, `ContentKey`, `UserKey`, `Rights`, `User`, `Signature`, `LICENSE_MEDIA_TYPE`, `NewLicense`, `NewEncryption`, `NewRights`, `NewUser`, `UserValue`, `NewSignature`, `UnsignedLicense` |
| [`problem`](#problem) | `parse_problem_details`, `ProblemDetails`, `ProblemType`, `LsdProblem`, `PROBLEM_MEDIA_TYPE` |
| [`timestamp`](#building-documents) | `Timestamp` |
| [`build_error`](#building-documents) | `BuildError`, `Field` |

### json

Strict, bounded parsing of bytes into our own value tree ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md)). `parse(input, limits)` returns a `Value` or a `JsonError`.

**How it is built.** An input longer than `Limits::max_bytes` (default 1 MiB) is refused first, then the whole input is checked to be UTF-8. `serde_json` then reads it: it refuses any breach of the RFC 8259 grammar, a byte-order mark and lone surrogate escapes (all as `Syntax`), and tells a truncated input apart. Data after the value is checked separately. Our visitor builds the tree and enforces what `serde_json` does not:

- Each array or object adds one level of depth. The limit is `Limits::max_depth` (default 32), never above `MAX_DEPTH_CEILING` (100), which is below `serde_json`'s own recursion limit.
- Member names are unique within an object. They are compared after escapes are decoded, so `"a"` and `"\u0061"` are one name.
- The path to a value is borrowed down the recursion, and a `JsonPointer` is built only for an error.

`serde_json::Value` is not used, as it keeps the last of duplicate members. `serde_json`'s `arbitrary_precision` feature must stay off: it hands numbers to a visitor as objects.

**Errors.** `TooLarge`, `TooDeep`, `InvalidUtf8` (with the byte offset), `Truncated`, `Syntax` and `TrailingData` (with line and column) and `DuplicateMember` (with a `JsonPointer`). No message holds a value from the input or `serde_json`'s own text.

**The tree.** `Object` keeps its members in document order. `Number` holds integers within the `u64` and `i64` ranges exactly. Anything else (a fraction, an exponent, `-0`, a larger integer) is only marked as not an integer: its literal is not kept. `Array` and `Object` have no public way to add to them, so no caller can build a tree deeper than the parser allows, and code that recurses over a tree is safe. A parsed value can take up to about 32 times its input in memory.

**Pointers.** A `JsonPointer` displays as RFC 6901 (`/links/0/length`, `~0` for `~`, `~1` for `/`). Member names come from the input, so characters outside U+0020 to U+007E display as `\u{XXXX}` and a name is cut after 64 characters, followed by `...`.

### canonical

The canonical form of LCP §5.3, the bytes a License Document's signature covers ([record 0010](../decisions/0010-canonical-form-and-signing.md), [record 0017](../decisions/0017-reading-and-canonicalising-documents.md)). `canonical_bytes(value, form)` returns them for a value tree. Removing the `signature` member (rule 1) is the caller's.

**Rules.** Members are ordered by name, by Unicode code point, at every level, inside arrays too. Arrays keep their order. Integers are written in decimal. Strings are UTF-8 without normalisation. There is no whitespace between tokens.

**The two forms** differ only in how strings, member names included, are escaped. Both write `"` and `\` as `\"` and `\\`, and every character not named here raw.

| `CanonicalForm` | Source | U+0008, U+0009, U+000A, U+000C, U+000D | Other U+0000 to U+001F | U+2028, U+2029 |
|---|---|---|---|---|
| `Specification` | LCP §5.3 rule 5, read literally | `\u00XX`, upper-case hex | `\u00XX`, upper-case hex | raw |
| `ObservedServer` | what the observed server signs ([OBS-14](../implementation/observed-lcp-server.md)) | `\b`, `\t`, `\n`, `\f`, `\r` | `\u00xx`, lower-case hex | `\u2028`, `\u2029` |

A string free of U+0000 to U+001F, U+2028 and U+2029 has the same bytes in both. `CanonicalForm::ALL` lists both for a verifier to try.

**The reading neither produces.** OBS-14 names a second reading of rule 5: the two-character escapes where JSON has them, upper-case hex for the other control characters, U+2028 and U+2029 raw. A License Document signed that way does not verify when its signed strings hold both:

- U+0008, U+0009, U+000A, U+000C or U+000D, and
- U+2028, U+2029, or one of U+000B, U+000E, U+000F, U+001A to U+001F.

With only one of the two groups, one of the forms gives the same bytes. No producer of that reading is known ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md)).

**Refusals.** A number that is not an integer (a fraction, an exponent, `-0`, or an integer beyond the `u64` and `i64` ranges) is `CanonicalError::UnsupportedNumber`, with the pointer of the first one in canonical order. No string is refused: a document we did not create may hold any character, and the two forms exist to verify it.

**Compact JSON.** `Value::to_json_bytes` is the same writer for serialising a document: it keeps member order, escapes as `ObservedServer` and cannot fail. A number that is not an integer is written from its `f64` value (`1E2` as `100.0`), so its text can differ from the input's. The output reads back to an equal tree, but it can be longer than the input it came from, so reading it back may need a larger `Limits::max_bytes`.

### violation

What is wrong with a License Document, a Status Document or a Problem Details body ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md)). Which breaches are errors and which are warnings is decided by that record.

- An **error** refuses the document. `ProtocolError::Invalid` holds the errors; `ProtocolError::Json` holds a `JsonError` for input that is not JSON within the limits.
- A **warning** keeps the document and is recorded on it.

Errors and warnings are collected while the document is read, so one reading reports all of them, not only the first. Each `Violation` has:

- `path`: a `JsonPointer` to the member at fault, or to where a missing one belongs;
- `kind`: a `ViolationKind`;
- `requirement`: the ID of the rule broken in the [feature matrix](../implementation/feature-matrix.md), such as `LCP-3.5-8` or `LSD-schema-2`.

No message holds a value from the input.

| `ViolationKind` | Severity | Meaning |
|---|---|---|
| `MissingMember` | error | A required member is absent. |
| `WrongType` | error | A member is not of the JSON type it takes, whether required or optional. |
| `RelNotStrings` | error | A link's `rel` is neither a string nor a non-empty array of strings. |
| `NotInteger` | error | A number is not an integer. |
| `OutOfRange` | warning | A number is outside the range of its member: a Problem Details `status`. |
| `NotRfc3339` | error | A date is not one the [dates of record 0017](../decisions/0017-reading-and-canonicalising-documents.md#dates) accept. |
| `NotBase64` | error | Key material is not standard padded Base64. |
| `UnknownValue` | error | A value is outside an enumeration. |
| `MissingLink` | error | No link has a required relation. |
| `NotUri`, `NotUriTemplate` | warning | A value is not an RFC 3986 URI with a scheme, or not an RFC 6570 URI Template, where one is expected. |
| `InvalidLength` | warning | A `length` is not a non-negative integer. |
| `InvalidHash` | warning | A `hash` is not 32 bytes in Base64 or hex. |
| `NegativeRight` | warning | A negative `print` or `copy`, read as unconstrained. |
| `ExtraMember` | warning | A member that is not allowed there, ignored. |
| `DuplicateLink` | warning | A link identical to an earlier one. |
| `TemplatedLink` | warning | A `license` link is templated, or every `hint` or every `publication` link is a template with no URI as its `href`. |

A [Problem Details](#problem) body is refused only for its root: there `MissingMember` and `WrongType` are warnings about its members.

**The cap.** `Violations` keeps the first `MAX_VIOLATIONS` (100) errors, and likewise the first 100 warnings; `omitted()` counts the rest.

### link

`Link` is the Link Object of LCP §3.5 and LSD §2.5, read from a `links` array. It gives `href`, `rel` (always at least one relation; `has_rel` looks for one), `title`, `media_type` (the `type` member), `templated` (false when absent), `profile`, `length` and `hash` (the 32 bytes of the SHA-256). `rel` is read as a string or an array of strings and `hash` as Base64 or hex ([record 0011](../decisions/0011-license-wire-format.md)). Unknown members, relations and extension URIs are accepted; unknown members stay in the value tree only.

Where a rule has two IDs, the first is the License Document's and the second the Status Document's. The `length` and `hash` warnings cite an LCP ID in both documents, as LSD §2.5 defines neither member.

| Member | Rule | Severity | Requirement |
|---|---|---|---|
| element | an object | error | LCP-3.5-1 / LSD-2.5-1 |
| `href` | required string | error | LCP-3.5-2 / LSD-2.5-2 |
| `rel` | required; a string, or a non-empty array of strings | error | LCP-3.5-3 / LSD-2.5-3 |
| `title` | optional string | error | LCP-3.5-4 / LSD-2.5-4 |
| `type` | optional string | error | LCP-3.5-5 / LSD-2.5-5 |
| `templated` | optional boolean | error | LCP-3.5-6 / LSD-2.5-6 |
| `profile` | optional string | error | LCP-3.5-7 / LSD-2.5-7 |
| `profile` | a URI | warning | LCP-schema-12 |
| `href` | a URI Template if `templated` is true, else a URI | warning | LCP-schema-11 |
| `length` | a non-negative integer, else read as absent; a string is not converted | warning | LCP-3.5-8 |
| `hash` | 32 bytes in Base64 or hex, else read as absent | warning | LCP-3.5-9 |
| the array | no two elements with the same canonical form; an element without one is not compared | warning | LCP-schema-4 / LSD-schema-3 |

A link with an error is left out of the links read; its document is refused. A link with only warnings is kept.

### Building documents

The builders write only what decision records [0010](../decisions/0010-canonical-form-and-signing.md) and [0011](../decisions/0011-license-wire-format.md) allow, and refuse the rest with a `BuildError` (module `build_error`). There is one for [License Documents](#license) and one for [Status Documents](#status).

| Rule | What happens otherwise |
|---|---|
| No string holds U+0000 to U+001F, U+2028 or U+2029. U+007F and every other character are allowed. | `ForbiddenCharacter` |
| A value the specification requires is not empty, and neither is a link's `type`. | `Empty` |
| A URI is an RFC 3986 URI with a scheme. A templated `href` is an RFC 6570 URI Template. | `NotUri`, `NotUriTemplate` |
| No link is templated where no template is allowed: none in a License Document, not the `license` link in a Status Document. The `register` and `return` links of a Status Document are templated. | `Templated`, `NotTemplated` |
| The required links are there, and no two links are identical. | `MissingLink`, `DuplicateLink` |
| Several `license` links of a Status Document each have a `profile` (LSD §3.2). | `MissingProfile` |
| Numbers are non-negative integers. | By type: `u64` |
| Dates are `YYYY-MM-DDTHH:MM:SSZ`, UTC, to the second. | By type: `Timestamp` |
| Member names are ASCII, and no member is beyond those of the document's own specification. | By type: there is no way to add one, except a link's `length` and `hash`, which a Status Document refuses with `MemberNotAllowed` |

`Timestamp` (module `timestamp`) is made with `from_datetime`, which converts any offset to UTC and drops the fraction. A year outside 0000 to 9999 in UTC is `DateOutOfRange`. `timestamp::parse_rfc3339` reads an RFC 3339 date-time as the document readers do (any offset and fraction; no separator but `T` or `t`, no second of `60`, [record 0017](../decisions/0017-reading-and-canonicalising-documents.md)), and is public so that `lcp-license` reads the `end` of a renewal the same way.

A `BuildError` about one value names it in a `Field`: the dotted path of the member, and the position for one in an array, displayed as `links[2].href`. `MissingLink` gives the `LinkRelation`, `DuplicateLink` the position of the later link. `NotReadable`, `ReadsBackWithWarnings` and `NoCanonicalForm` are defects of a builder: the crate's own reader refused what it wrote or warned about it, or a written link had no canonical form. No message holds a value given to a builder.

A link to write is a `NewLink`: one `LinkRelation`, an `href`, and optionally `media_type` (written as `type`), `title`, `profile`, `templated` (written only when true), and, in a License Document only, `length` and `hash` (32 bytes, written in Base64).

### status

The Status Document of LSD §2 ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md)). `parse_status(input, limits)` returns a `StatusDocument` or a `ProtocolError`. `STATUS_MEDIA_TYPE` is its media type (LSD-2.1-6).

`StatusDocument` gives `id`, `status` (a `Status`), `message`, `updated` (the `license` and `status` dates), `links` ([`Link`](#link)), `potential_rights_end`, `events` and `warnings`. An `Event` gives `event_type` (an `EventType`), `name`, `id` and `timestamp`, each optional because the schema requires none. `Status` and `EventType` are the closed lists of LSD §2.3 and §2.7. `as_json` gives the whole tree as read, unknown members included, such as the `device_name` and `device_id` that the observed server writes in events ([OBS-20](../implementation/observed-lcp-server.md)).

The input is parsed as [`json`](#json) does. A root that is not an object is refused (LSD-2.1-2). Otherwise every member is checked, and a refused document reports all its errors:

| Member | Rule | Severity | Requirement |
|---|---|---|---|
| `id` | required string | error | LSD-2.2-1 |
| `message` | required string | error | LSD-2.2-3 |
| `status` | required string | error | LSD-2.2-2 |
| `status` | one of `ready`, `active`, `revoked`, `returned`, `cancelled`, `expired` | error | LSD-2.3-1 |
| `updated` | required object | error | LSD-2.4-1 |
| `updated.license` | required RFC 3339 date | error | LSD-2.4-1; format LSD-schema-2 |
| `updated.status` | required RFC 3339 date | error | LSD-2.4-2; format LSD-schema-2 |
| `links` | required array of Link Objects, checked as [`link`](#link) says | as there | LSD-2.5-1 to LSD-2.5-7, LSD-schema-3 |
| `links` | at least one link with the relation `license` | error | LSD-2.5-8 |
| `links[i]` | a `license` link is not templated | warning | LSD-2.5-9 |
| `potential_rights` | optional object | error | LSD-2.6-1 |
| `potential_rights.end` | optional RFC 3339 date | error | LSD-2.6-2; format LSD-schema-2 |
| `events` | optional array of objects | error | LSD-2.7-1 |
| event `type` | optional string | error | LSD-2.7-3 |
| event `type` | one of `register`, `renew`, `return`, `revoke`, `cancel` | error | LSD-2.7-7 |
| event `name`, `id` | optional strings | error | LSD-2.7-4, LSD-2.7-5 |
| event `timestamp` | optional RFC 3339 date | error | LSD-2.7-6; format LSD-schema-2 |

A `license` link that is refused for another member is not also reported missing.

**Warnings.** Those of [`link`](#link), and the templated `license` link: the observed server marks its `license` link `templated: true` although its `href` holds no template ([OBS-19](../implementation/observed-lcp-server.md)).

**Against the schema.** Where the reader and the Readium status schema disagree:

| The schema | The reader | What |
|---|---|---|
| refuses | warns | an `href` that is not a URI or URI Template |
| refuses | warns | a `profile` that is not a URI |
| refuses | warns | a `hash` that is not Base64 |
| refuses | warns | a `length` that is a string or has a fractional part |
| refuses | warns | identical links |
| refuses | warns | `license` links none of which has a URI as its `href`, because it is a template |
| refuses | says nothing | links that differ only in how a number is written, such as `1` and `1.0`: a link holding a number that is not an integer has no canonical form and is not compared |
| accepts | refuses | an empty `rel` array |
| accepts | refuses | a date with a leap second |
| accepts | warns | a `length` that is negative, is written as `1.0`, `1E2` or `-0`, or is beyond the `u64` range |
| accepts | warns | a templated `license` link whose `href` is a URI |

**Building.** `NewStatusDocument { .. }.build()` checks every value, writes the document and reads it back with the reader above, so it returns a `StatusDocument` without warnings, under the rules of [Building documents](#building-documents). Every document it builds is valid against the Readium status schema. `to_json_bytes` writes a `StatusDocument`, built or read, as [compact JSON](#canonical).

The members are written in this order:

- `id`, `status`, `message`;
- `updated`, with `license` and `status`;
- `links`;
- `potential_rights`, with `end`, left out when `potential_rights_end` is `None`;
- `events`, left out when there is none, each with `type`, `name`, `id` and `timestamp`, `name` and `id` only when set.

What the builder adds to the common rules:

- `id` is not empty; `message` and the `name` and `id` of an event are checked like every string.
- At least one link has the relation `license` (LSD-2.5-8), and no `license` link is templated (LSD-2.5-9). With several, each has a `profile` (LSD §3.2).
- `register` and `return` links are templated (LSD §3.3, §3.4).
- No link has `length` or `hash`, which LSD §2.5 does not list.

The links of LSD §2.5 and §3, as the specification describes them:

| Relation | Required | Templated | `type` |
|---|---|---|---|
| `license` | yes | no | the License Document's |
| `register` (§3.3) | no | yes, `{?id,name}` | the Status Document's |
| `return` (§3.4) | no | yes, `{?id,name}` | the Status Document's |
| `renew`, programmatic (§3.5) | no | yes, `{?end,id,name}` | the Status Document's |
| `renew`, interactive (§3.5) | no | no | `text/html` |

The builder enforces that there is a `license` link and the Templated column of `license`, `register` and `return`; a `renew` link may be either. Which links a document offers, how it offers `renew`, and with which `type` each is written is the caller's, as it follows the state of the licence ([record 0014](../decisions/0014-status-lifecycle.md)).

### license

The License Document of LCP §3 ([record 0011](../decisions/0011-license-wire-format.md), [record 0017](../decisions/0017-reading-and-canonicalising-documents.md)). `parse_license(input, limits)` returns a `LicenseDocument` or a `ProtocolError`. `LICENSE_MEDIA_TYPE` is its media type (LCP-3.2-4). Reading verifies neither the signature nor the key check.

`LicenseDocument` gives `id`, `issued`, `updated`, `provider`, `encryption`, `links` ([`Link`](#link)), `rights`, `user`, `signature` and `warnings`.

- `Encryption` gives `profile`, a `ContentKey` (`encrypted_value`, `algorithm`) and a `UserKey` (`text_hint`, `algorithm`, `key_check`).
- `Rights` gives `print`, `copy`, `start` and `end`; `None` is unconstrained.
- `User` gives `id`, `email` and `name` as stored (ciphertext in Base64 when encrypted), `encrypted` and `is_encrypted(field)`.
- `Signature` gives `algorithm`, `certificate` (DER) and `value`.

Base64 members are given decoded.

The input is parsed as [`json`](#json) does. A root that is not an object is refused (LCP-schema-1). Otherwise every member is checked, and a refused document reports all its errors:

| Member | Rule | Severity | Requirement |
|---|---|---|---|
| `id` | required string | error | LCP-3.3-1 |
| `issued` | required RFC 3339 date | error | LCP-3.3-2; format LCP-schema-2 |
| `provider` | required string | error | LCP-3.3-3 |
| `provider` | a URI | warning | LCP-3.3-3 |
| `updated` | optional RFC 3339 date | error | LCP-3.3-4; format LCP-schema-2 |
| `encryption` | required object | error | LCP-3.4-1 |
| `encryption.profile` | required string | error | LCP-3.4-2 |
| `encryption.profile` | a URI | warning | LCP-3.4-2 |
| `encryption.content_key` | required object | error | LCP-3.4-3 |
| `content_key.encrypted_value` | required standard padded Base64 | error | LCP-3.4-5 |
| `content_key.algorithm` | required string | error | LCP-3.4-6 |
| `content_key.algorithm` | a URI | warning | LCP-3.4-6 |
| `encryption.user_key` | required object | error | LCP-3.4-4 |
| `user_key.text_hint` | required string | error | LCP-3.4-8 |
| `user_key.algorithm` | required string | error | LCP-3.4-9 |
| `user_key.algorithm` | a URI | warning | LCP-3.4-9 |
| `user_key.key_check` | required standard padded Base64 | error | LCP-3.4-11 |
| `user_key` | no other member | warning | LCP-schema-5 |
| `links` | required | error | LCP-3.5-1 |
| `links` | an array of Link Objects, checked as [`link`](#link) says | as there | LCP-schema-3, LCP-3.5-1 to LCP-3.5-9, LCP-schema-4 |
| `links` | a link with the relation `hint`, and one with `publication` | error | LCP-3.5-11, LCP-3.5-12 |
| `links` | not every `hint` link is a template with no URI as its `href`; likewise `publication` | warning | LCP-schema-8, LCP-schema-9 |
| `rights` | optional object | error | LCP-3.6-1 |
| `rights.print`, `rights.copy` | optional numbers | error | LCP-3.6-2, LCP-3.6-3 |
| `rights.print`, `rights.copy` | integers within the `u64` and `i64` ranges, without fraction, exponent or `-0`, else they have no canonical form | error | LCP-5.3-6 |
| `rights.print`, `rights.copy` | not negative, else read as unconstrained | warning | LCP-3.6-8 |
| `rights.start`, `rights.end` | optional RFC 3339 dates | error | LCP-3.6-4, LCP-3.6-5; format LCP-schema-2 |
| `user` | optional object | error | LCP-3.7-1 |
| `user.id`, `user.email`, `user.name` | optional strings | error | LCP-3.7-2, LCP-3.7-3, LCP-3.7-4 |
| `user.encrypted` | optional array of strings | error | LCP-3.7-5 |
| `signature` | required object | error | LCP-3.8-1 |
| `signature.algorithm` | required string | error | LCP-3.8-2 |
| `signature.algorithm` | a URI | warning | LCP-3.8-2 |
| `signature.certificate`, `signature.value` | required standard padded Base64 | error | LCP-3.8-4, LCP-3.8-5 |
| `signature` | no other member | warning | LCP-schema-6 |

A `hint` or `publication` link that is refused for another member is not also reported missing.

**Not checked.** The `content_key`, `user_key` and `signature` algorithms are not compared with the profile (LCP-3.4-7, LCP-3.4-10, LCP-3.8-3), which needs the profile registry of `lcp-crypto`. User fields are not checked for Base64.

**What is kept.** `as_json` gives the whole tree as read, members in their order. Unknown members at the top level and in `encryption`, `content_key`, `rights`, `user` and links produce no violation (LCP-7.2-1). Extra members in `user_key` and `signature` are warned about and not used. `to_json_bytes` writes the tree as [compact JSON](#canonical).

**The canonical form.** `canonical_bytes(form)` is the [canonical form](#canonical) of the tree without its top-level `signature` member (LCP-5.3-2), so it covers unknown members at every level, and a `signature` member deeper in the tree stays. It fails for a licence that holds a number that is not an integer, in an extension for instance.

**Against the schema.** Some breaches that the Readium license schema refuses are warnings here: a `provider`, `profile` or `algorithm` that is not a URI, an extra member in `user_key` or `signature`, a negative `print` or `copy`, `hint` or `publication` links none of which has a URI as its `href`, and in links an `href` or `profile` that is not a URI, a `hash` that is not Base64, a `length` that is a string or has a fractional part, and two identical links. Identical links that hold a number that is not an integer are not compared, so they are not reported.

The reader also refuses what that schema accepts: a `print` or `copy` written with a fraction or an exponent (`1.0`, `1E2`), as `-0` or beyond the `u64` range, which has no canonical form ([record 0010](../decisions/0010-canonical-form-and-signing.md)); an empty `rel` array; and a date with a leap second. It warns about a `length` the schema accepts: a negative one, one written as `1.0`, `1E2` or `-0`, or one beyond the `u64` range.

**Building.** `NewLicense::build` gives an `UnsignedLicense`, under the rules of [Building documents](#building-documents). The crate neither encrypts nor signs: the encrypted Content Key, the key check, encrypted user fields, the certificate and the signature are given as bytes.

1. `NewLicense { .. }.build()` checks every value and writes every member but `signature`.
2. `UnsignedLicense::canonical_bytes(form)` gives the bytes to sign (LCP §5.4). Both forms give the same bytes, as no string holds a character they escape differently.
3. The caller signs them.
4. `UnsignedLicense::with_signature(NewSignature { .. })` adds the signature and returns the `LicenseDocument`, read back by the reader above. It does not verify the signature.

What the builder adds to the common rules:

- `id`, the encrypted Content Key, the key check, encrypted user fields, the certificate and the signature value are not empty.
- `provider`, the profile and the three algorithms are URIs.
- `links` has a `hint` and a `publication` link, and none is templated (record 0011). LSD relations such as `status` are allowed (LSD §4).
- A right that is `None` is left out; `rights` is left out when all four are.
- A user field is a `UserValue`: `Clear`, or `Encrypted` with the IV followed by the ciphertext, written in Base64 and listed in `encrypted`. `user.id` is always in clear. `user` is left out when it has no field, and `encrypted` when no field is.
- No provider extension can be written.

### problem

Problem Details, the error body LSD §3.1 requires, read and written as [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457) says, which replaces the RFC 7807 that LSD cites. `PROBLEM_MEDIA_TYPE` is `application/problem+json`.

**The failure types of LSD §3.3 to §3.5** are `LsdProblem`. Each `type` is `http://readium.org/license-status-document/error/` followed by the name below, and the titles are those of the specification.

| `LsdProblem` | Name | Title | Default status | `allows_status` |
|---|---|---|---|---|
| `Registration` | `registration` | Your device could not be registered properly. | 400 | 400, 404 |
| `Return` | `return` | Your publication could not be returned properly. | 400 | 400, 404 |
| `ReturnAlready` | `return/already` | Your publication has already been returned before. | 403 | 403 |
| `ReturnExpired` | `return/expired` | Your publication has already expired. | 403 | 403 |
| `Renew` | `renew` | Your publication could not be renewed properly. | 400 | 400 to 499 |
| `RenewDate` | `renew/date` | Incorrect renewal period, your publication could not be renewed. | 403 | 403 |
| `Server` | `server` | An unexpected error has occurred. | 500 | 500 to 599 |

An unknown licence on an interaction is a 404 with that interaction's type ([record 0014](../decisions/0014-status-lifecycle.md)).

**Making one.**

- `ProblemDetails::lsd(problem)` has the type, the title and the default status.
- `ProblemDetails::about_blank(status)` has the type `about:blank` and, as RFC 9457 §4.2.1 asks, the reason phrase of the status as title. It knows 400, 401, 403, 404, 405, 409, 413, 414, 422, 429 and 503, and returns `None` for any other.
- `with_status(status)` replaces the status of an LSD problem; when the type does not allow that status, and for any other type, the error is the unchanged problem.
- `with_detail(detail)` sets `detail`, and refuses U+0000 to U+001F, U+2028 and U+2029 with `BuildError::ForbiddenCharacter`.

The members are written in the order `type`, `title`, `status`, `detail`. `with_status` and `with_detail` replace their member where it is, or append it, drop any warning about it, and keep every other member. The titles are in English ([record 0014](../decisions/0014-status-lifecycle.md)). Problem Details are not signed, so they have no canonical form.

**Reading.** `parse_problem_details(input, limits)` returns a `ProblemDetails` or a `ProtocolError`. It parses as [`json`](#json) does, and refuses only input that is not JSON within the limits, or whose root is not an object (LSD-3.1-1). A member of the wrong type is ignored, with a warning ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md#problem-details)):

| Member | Read as | Warning | Requirement |
|---|---|---|---|
| `type` | a `ProblemType`: `AboutBlank`, `Lsd` for one of the seven URIs, else `Other`; `AboutBlank` when there is no string | `MissingMember`, `WrongType` | LSD-3.1-2 |
| `title` | a string | `MissingMember`, `WrongType` | LSD-3.1-2 |
| `status` | an integer from 100 to 599 | `WrongType` for what is not a number, `OutOfRange` for any other number | LSD-3.1-1 |
| `detail` | a string | `WrongType` | LSD-3.1-1 |
| `instance` | no accessor, kept in the tree | `WrongType` when not a string | LSD-3.1-1 |

`type` and `instance` are not checked to be URI references. `ProblemDetails` gives `problem_type`, `title`, `status`, `detail`, `warnings` and, through `as_json`, the whole tree, extension members included. The observed server sends no `status`, and titles of its own ([OBS-27](../implementation/observed-lcp-server.md)).

## Debug output

A licence id is never logged in clear ([record 0015](../decisions/0015-api-access-and-privacy.md)), so `Debug` leaves out what could hold one, or personal data:

| Types | Left out |
|---|---|
| `LicenseDocument`, `NewLicense`, `UnsignedLicense` | the licence id, the user, the keys, the signature, the tree |
| `User`, `NewUser`, `UserValue` | the values of the user fields |
| `StatusDocument`, `NewStatusDocument` | the licence id, the message, the tree |
| `Event`, `NewEvent` | the device's `id` and `name` |
| `Link`, `NewLink` | `href` and `title` |
| `ProblemDetails` | `title`, `detail` and the tree |
| `Value`, `Object`, `Array` | everything but the type or the size |

`to_json_bytes` and the accessors give the values: a caller keeps them out of its logs.

## Dependencies

| Crate | Used for |
|---|---|
| `base64` | standard padded Base64 |
| `hex` | a link `hash` written in hex ([record 0011](../decisions/0011-license-wire-format.md)) |
| `iri-string` | the RFC 3986 URI and RFC 6570 URI Template checks; version 0.7.16 panics on some `%` signs in a template, so they are checked first |
| `serde` | the visitor traits of the JSON parser |
| `serde_json` | tokenising JSON input |
| `thiserror` | the error types |
| `time` | RFC 3339 dates; `OffsetDateTime` in the API |

For tests only: `jsonschema`, which checks documents against the Readium schemas offline, and `proptest`. None of the dependencies is an HTTP framework, a database or an async runtime, and `tests/dependencies.rs` pins the list of the normal ones.

## Not in this crate

These come with later phases:

- signing and verifying signatures;
- encryption, key derivation and encryption profiles;
- lifecycle rules: which transition is allowed, and which links a status offers;
- HTTP: routes, response headers and localisation.

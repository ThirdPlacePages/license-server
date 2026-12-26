# lcp-license

`lcp-license` is the library for LCP licences ([architecture proposal, Crates](../architecture/architecture-proposal.md#crates)): the record that storage keeps for each licence, issuing one, rendering and signing its License Document, verifying a licence from any server, and a licence's lifecycle and Status Document. It uses `lcp-crypto` and `lcp-protocol`. It takes no HTTP framework, database or async runtime, does no I/O and emits no logs, and the current time is an argument of whatever needs it. No key, licence id or personal data appears in its `Debug` output or errors.

## Modules

The modules are the API; the crate root re-exports nothing.

| Module | Main items |
|---|---|
| [`record`](#records) | `LicenseRecord`, `LicenseId`, `LicenseKind`, `LoanTerms`, `Rights`, `PublicationLink`, `UserRecord`, `FieldState`, `ProfileMaterial`, `StoredStatus`, `RecordError` |
| [`issue`](#issuing) | `issue`, `IssueRequest`, `UserRequest`, `UserField`, `IssueSettings`, `IssueError`, `LICENSE_ID_PLACEHOLDER` |
| [`render`](#rendering) | `render_license`, `choose_credential`, `RenderedLicense`, `CredentialChoice`, `RenderError` |
| [`verify`](#verification) | `verify_license`, `VerifyOptions`, `VerificationReport`, `DocumentCheck`, `SignatureCheck`, `CertificateProblem`, `PathCheck`, `DateCheck`, `RevocationCheck`, `RightsCheck`, `KeyCheck` |
| [`lifecycle`](#lifecycle) | `status_at`, `status_updated_at`, `license_updated`, `ended_at`, `offers`, `Offers`, `potential_end`, `repeated_issue`, `ClientValue`, `ClientValueError`, `Client`, `LicenseEvent`, `Device`, `Registrations`, `Policy`, `Interaction`, `Refusal`, `Transition` |
| [`transition`](#transitions) | `register`, `renew`, `return_license`, `revoke`, `cancel`, `RenewRequest` |
| [`interaction`](#interaction-values) | `parse_query`, `InteractionQuery`, `QueryRefusal`, `MAX_QUERY_BYTES` |
| [`status_document`](#status-document) | `render_status`, `status_url_template`, `status_message`, `StatusSettings`, `StatusError` |

**Errors.** `record` has `RecordError`, `issue` has `IssueError`, `render` has `RenderError`, `lifecycle` has `ClientValueError` and `Refusal`, `interaction` has `QueryRefusal` and `status_document` has `StatusError`, all `#[non_exhaustive]`. Their messages name the rule or the field and never hold a value given to them. `verify` has no error type: whatever it is given, it returns a report.

## Records

A `LicenseRecord` is everything storage keeps about one licence: every value the licence carries, already expanded and encrypted, and the columns of the architecture proposal's [`licenses` and `license_material` tables](../architecture/architecture-proposal.md#tables) ([record 0020](../decisions/0020-issuing-and-rendering-licences.md)). Its fields are public, so storage can build one from its rows.

| Group | Fields |
|---|---|
| Identity | `id`, `publication_id`, `reference` (the operator's order id), `provider` |
| Kind and dates | `kind` (`Purchase`, or `Loan` with its maximum end and renewal period), `issued`, `updated` (absent until the licence changes) |
| Rights | `rights`: `print`, `copy`, `start`, `end`, each absent when unconstrained |
| What the licence carries | `publication` (URL, media type, title, length, SHA-256), `hint_url` and `status_url` (expanded), `text_hint`, `user` (`id` in clear; `email` and `name` in clear with their value, or marked encrypted) |
| Encrypted values | `materials`, one `ProfileMaterial` per profile, the default first: the profile and algorithm URIs, `content_key`, `key_check` and the encrypted `email` and `name`, as bytes (IV ‖ ciphertext) before Base64 |
| Lifecycle | `status` (`Ready`, `Active`, `Returned`, `Cancelled`, `Revoked`; `expired` is derived, never stored, [record 0014](../decisions/0014-status-lifecycle.md)), `status_updated`, `version`, `ended_at` |

`LicenseId` is a random UUID version 4 in lower case (RFC 9562 §5.4). `LicenseId::parse` accepts exactly that writing: 36 characters of `0-9a-f` with hyphens at 8, 13, 18 and 23. `Display` writes the id; `Debug` does not, since whoever holds the id can read the licence and its status.

`LicenseRecord::unsigned(profile)` gives the License Document of the record in one profile, ready to sign, with the links `publication`, `status` (only when there is a status URL) and `hint`. It refuses a record that does not fit together:

- no material for the profile (`UnknownProfile`);
- a user field marked encrypted with no value in the material (`MissingEncryptedValue`);
- a value in the material for a field in clear or absent (`UnexpectedEncryptedValue`);
- a value the License Document cannot carry, such as a control character in a clear string or a URL that is not a URI (`Build`).

Not in the record: the User Key and the passphrase ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)), so a new encrypted value needs the User Key again; the Content Key in clear; signed bytes, which are rendered from the record; the certificate fingerprint, which storage keeps from rendering; devices and events; and the transitions between statuses.

## Issuing

`issue(request, content_key, user_key, profiles, settings, now)` returns the record to store.

| Input | What it holds |
|---|---|
| `IssueRequest` | the publication id and link, the kind, the rights, the user (`name` and `email` encrypted unless asked to stay in clear, [record 0011](../decisions/0011-license-wire-format.md)), the hint and its URL, the order id |
| `ContentKey`, `UserKey` | the publication's Content Key and the user's key |
| `Profiles` | the enabled profiles ([`lcp-crypto`](lcp-crypto.md#profiles-and-licence-values)) |
| `IssueSettings` | the provider, the status URL (with `{license_id}`), the default profile, `allow_test_profile` |
| `now` | the licence's `issued`, to the second |

The checks run in this order, and the first that fails is the error ([record 0020](../decisions/0020-issuing-and-rendering-licences.md)):

1. **Profiles.** Some profile is registered; the default is registered and legacy; the basic profile is registered only when `allow_test_profile` is on, as it is for test only ([record 0014](../decisions/0014-status-lifecycle.md)).
2. **Kind, rights and numbers.** `end` is not before `start`; a loan has an `end`, a maximum end not before it and a renewal period of a positive whole number of seconds; a purchase has no `end`. Then `print`, `copy` and the publication's length are at most `i64::MAX`, the most that storage keeps. The rights are not compared with `now`, so a loan that has already ended is issued.
3. **User values.** `id`, `email` and `name`, encrypted or not, hold no U+0000 to U+001F, U+2028 or U+2029 ([record 0010](../decisions/0010-canonical-form-and-signing.md)).
4. **Date.** `now` falls in the years 0000 to 9999.
5. **Templates.** `{license_id}` in the hint and status URLs is replaced by the new id; any brace left is refused. A status URL without `{license_id}` is refused, since its licences would share one Status Document (LSD §4.2); a hint URL may do without it.
6. **Values.** For the default profile and then every other one, the profile derives the licence key from the User Key, which encrypts `content_key`, `key_check` and the user fields to encrypt (record 0012).
7. **Documents.** The License Document of every profile is built, so that a value it cannot carry is refused at issue and not at rendering.

The record starts `Ready`, at version 1, with no `updated`.

**Tests.** An independent decryptor (RustCrypto `cbc` with its PKCS#7 check) opens every value; the profiles beside the basic one are test-only implementations of `UserKeyDerivation`; a signed record is checked against the Readium licence schema and its signature over a canonical form written without our code.

## Rendering

`render_license(record, profile, credentials)` turns a record into a signed License Document. `profile` is the URI of one of the record's materials, usually `record.default_profile()`; `credentials` are the provider's configured `SigningCredential`s ([`lcp-crypto`](lcp-crypto.md)).

It returns a `RenderedLicense`:

| Field | What it holds |
|---|---|
| `bytes` | the License Document to serve, with the media type `lcp_protocol::license::LICENSE_MEDIA_TYPE` |
| `document` | the same document, read |
| `certificate_sha256` | the SHA-256 of the signing certificate, which storage keeps ([record 0020](../decisions/0020-issuing-and-rendering-licences.md)) |
| `credential` | the step of the choice below that gave the certificate |

The signature is RSA-SHA256 over the canonical form of LCP §5.3, and the licence carries the signing certificate (LCP §5.4).

**Credential choice** ([record 0010](../decisions/0010-canonical-form-and-signing.md)). The signing time is `updated`, else `issued`, and a certificate is valid from `notBefore` to `notAfter`, both included. `choose_credential` takes, in order:

1. a credential valid at both `issued` and the signing time (`IssuedAndUpdated`);
2. else one valid at the signing time (`UpdatedOnly`). The caller then logs a warning with the record's `version` and the certificate fingerprint, never the licence id;
3. else none: `RenderError::NoValidCredential`.

Among several credentials that meet a step, the first in the caller's order is taken. No current time is taken: only `issued` and `updated` count (record 0020).

**Determinism.** A record, a profile and a credential always give the same bytes: the record holds every encrypted value, so none is made again ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)), and RSA PKCS#1 v1.5 signing is deterministic (LCP-5.4-3). After a change to the rights and `updated`, only `updated`, `rights` and `signature` differ.

**Errors.** `RenderError` is `#[non_exhaustive]`: no valid credential, or what refused the record, its canonical form, the signing or the signed document. Its messages hold no value of the record.

**Tests.** The rendered licence is checked against the Readium licence schema; its signature over a canonical form written without our code; `content_key`, `key_check` and the user fields with an independent decryptor. The [interoperability script](../implementation/interoperability.md#licences) checks rendered licences with OpenSSL and EDRLab's `lcpchecker`. None of this shows that a reading app opens one.

## Verification

`verify::verify_license` checks a licence from any server against the caller's roots, CRLs and User Key and reports each check apart; [Verifying licences](lcp-license-verification.md) describes the checks, their results and what makes a licence valid.

## Lifecycle

`lifecycle` holds what follows from a record at a given time, and the types that the transitions, the Status Document and storage share ([records 0014](../decisions/0014-status-lifecycle.md), [0015](../decisions/0015-api-access-and-privacy.md) and [0021](../decisions/0021-lifecycle-details.md)). Its functions take the current time as an argument where they need one.

| Function | What it gives |
|---|---|
| `status_at` | the status of LSD §2.3: the stored one, or `expired` for a `ready` or `active` licence from its `rights.end` on |
| `license_updated` | `updated.license`: `updated`, else `issued` |
| `status_updated_at` | `updated.status`: `status_updated`; once expired, the later of it and `rights.end` |
| `offers` | `Offers`: `register` in `ready` and `active`; on a loan in those, `return_license`, and `renew` while the end is before the maximum end |
| `potential_end` | `potential_rights.end`: the loan's maximum end while `renew` is offered |
| `ended_at` | when the licence ended, from which the retention period of device data runs: `ended_at` (else `status_updated`) once returned, revoked or cancelled, `rights.end` once expired, nothing while `ready` or `active` |
| `repeated_issue` | whether an Issue repeating a `reference` is for the same licence, which it is when publication and `user.id` match; the caller then answers with that licence and does not issue |

| Type | What it holds |
|---|---|
| `ClientValue` | the `id` or `name` of a client: not empty, at most 255 characters, no control character, U+2028 or U+2029 |
| `Client` | what a client sent in an interaction: `id` and `name`, each optional |
| `LicenseEvent` | an element of `events` (LSD §2.7): type, time and client; a provider's action has an empty client |
| `Device` | a registered device: `id`, `name` and when it first registered |
| `Registrations`, `Policy` | what a registration is decided on: how many devices are registered, whether this one is among them, and the cap |
| `Interaction` | register, renew or return: `problem` gives its LSD type and `not_found` the 404 for a licence that does not exist |
| `Refusal` | why an action was refused |
| `Transition` | what an accepted action does: the record to store, the event, the new device and whether anything changed |

A `Refusal` gives its HTTP status and its Problem Details body:

| Refusal | Status | Body |
|---|---|---|
| `Interaction(problem)` | 400 for `registration`, `return` and `renew`; 403 for `return/already`, `return/expired` and `renew/date`; 500 for `server` | the LSD type |
| `Conflict`: an action of the provider that the status forbids, or a `reference` that belongs to another licence | 409 | `about:blank` |

`Debug` of these types shows which client values are present, never a value, an id or a user.

**Tests.** Every stored status against an end ahead, now, past and absent; what each stage of a loan and of a purchase offers; the limits and forbidden characters of client values; and the codes and types of refusals, written from records 0014 and 0021.

## Transitions

`transition` has one function per action of [record 0014](../decisions/0014-status-lifecycle.md#transitions-od-44-to-od-51). Each takes the record and the current time, decides on the status at that time (`status_at`), leaves the record as it was and returns a `Transition`, or the `Refusal`. The caller reads the record, and for a registration the `Registrations`, while it holds the licence's lock, and writes what the transition says ([records 0015](../decisions/0015-api-access-and-privacy.md) and [0021](../decisions/0021-lifecycle-details.md)).

| Function | Inputs beside the record and the time |
|---|---|
| `register` | the device's `id` and `name`, `Registrations` (how many devices are registered, whether this one is), `Policy` (the cap) |
| `renew` | `RenewRequest`: the `end` asked for, the `Client`, and `beyond_maximum` for the provider |
| `return_license` | the `Client` |
| `revoke`, `cancel` | none |

| Status | `register` | `renew` | `return_license` | `revoke` | `cancel` |
|---|---|---|---|---|---|
| `ready` | `active` | loan: new end, stays `ready` | loan: `cancelled` | `cancelled` | `cancelled` |
| `active` | stays `active` | loan: new end | loan: `returned` | `revoked` | 409 |
| `expired` | `registration` | `renew` | `return/expired` | 409 | 409 |
| `returned`, `cancelled` | `registration` | `renew` | `return/already` | 409 | 409 |
| `revoked` | `registration` | `renew` | `return` | success, no change | 409 |

A purchase is refused `renew` and `return_license` with `renew` and `return`, whatever its status. A registration of a new device when `max_devices` are registered is refused with `registration`; a known device still registers.

| Accepted action | `status_updated`, `version` | `updated` | `rights.end` | `ended_at` | Event | New device |
|---|---|---|---|---|---|---|
| Register, new device | move | | | | `register`, with `id` and `name` | yes |
| Register, known device | move | | | | none | no |
| Renew | move | moves | the new end | | `renew`, with what the client sent | no |
| Return | move | moves | now | now | `return`, with what the client sent | no |
| Revoke, cancel | move | moves | now, on a purchase too | now | `revoke` or `cancel`, with no client | no |

`version` rises by one. A timestamp that moves becomes the later of now and one second after its previous value (for `updated`, after `issued` while it is absent), so that it grows also within one second or under a clock set back. The end, `ended_at` and the event's time are now. `rights.start` never changes.

`changed` is false only for the revocation of a `revoked` licence: there is nothing to write.

**Renewal.** Without `end`, the new end is the current end plus the loan's period; with `end`, it must be after both now and the current end, and at least one hour after the current end unless it reaches the maximum (`renew/date`). Either is capped at the maximum end, and a loan already at it is refused with `renew`. With `beyond_maximum` there is no cap, no least hour and no refusal at the maximum, the maximum is raised to a new end past it, and a period that leaves the year 9999 is refused with `renew`. A loan without an end, which `issue` never makes, is refused with `server`.

**Tests.** Every cell of the table for a loan in each stage, from record 0014; the fields each action changes; the device cap; the renewal rules up to and past the maximum; purchases; several changes within one second and under a clock set back; and `Debug` without ids or device values.

## Interaction values

`parse_query(interaction, query)` reads the query string of a register, renew or return request, where the link templates of LSD §3.3 to §3.5 put `id`, `name` and `end` ([records 0014](../decisions/0014-status-lifecycle.md) and [0021](../decisions/0021-lifecycle-details.md)). `query` is the text after `?` as received, not decoded, or `None`. It returns an `InteractionQuery`: the `Client` and, on a renewal, the `end` asked for.

| Part | How it is read |
|---|---|
| Pieces | split on `&`, empty ones skipped; each split at its first `=`, and one without has an empty value |
| Names and values | `+` is a space, then `%HH` is a byte; a `%` without two hexadecimal digits, or bytes that are not UTF-8, refuse the request, whatever the name |
| Names | compared once decoded: `id` and `name` on every interaction, `end` on renew only; every other name is ignored |
| Repeats | a name that is read, given twice, refuses the request, even when a value is empty |
| Empty values | the same as absent |
| `id`, `name` | a `ClientValue`: at most 255 characters, no control character, U+2028 or U+2029; a registration needs both |
| `end` | an RFC 3339 date-time with `Z`, `z` or an offset, the colon of which may be missing (`+0000`, as the Swift toolkit writes it). A space is read as `+`, a second of `60` is refused, a fraction is dropped and a year in UTC outside 0000 to 9999 is refused |

A `QueryRefusal` gives its HTTP status and its Problem Details body, and holds none of the input:

| Refusal | Status | Body |
|---|---|---|
| `TooLong`: the query string is over `MAX_QUERY_BYTES` (8 KiB), and none of it is read | 414 | `about:blank` |
| `Invalid(interaction)`: any other rule above | 400 | the LSD type `registration`, `renew` or `return` of the interaction |

Left to the HTTP layer: the 4 KiB limit on a request body, the 405 on a wrong method and the 404 of an unknown licence (`Interaction::not_found`).

**Tests.** The forms of each value and of `end`, every query row of the [LSD analysis, Hostile input](../specifications/lsd-analysis.md#hostile-input), the limits, the answer to each refusal, what `Debug` shows, and a property test that no input makes it panic.

## Status Document

`render_status(record, events, settings, now)` gives the Status Document of a record at `now` (LSD §2, [records 0014](../decisions/0014-status-lifecycle.md) and [0021](../decisions/0021-lifecycle-details.md)). The caller serves its `to_json_bytes()` with the media type `lcp_protocol::status::STATUS_MEDIA_TYPE`.

| Input | What it holds |
|---|---|
| `record` | the licence's `LicenseRecord` |
| `events` | the licence's stored events, oldest first |
| `StatusSettings` | made by `StatusSettings::new(base_url)` from the public base URL of the reader-facing routes, such as `https://lcp.example.org`, without the routes; a trailing `/` is ignored, and anything but an `http` or `https` URI with a host and without a query, a fragment or a brace is refused |
| `now` | the time at which the status is derived |

`status_url_template(settings)` gives `{base}/lsd/{license_id}`, the value for `IssueSettings::status_url`, so that a licence's `status` link and the links of its Status Document come from one base.

| Member | From |
|---|---|
| `id` | the licence id |
| `status` | `status_at` ([Lifecycle](#lifecycle)) |
| `message` | `status_message`: one English sentence for each status |
| `updated.license`, `updated.status` | `license_updated`, `status_updated_at` |
| `links` | below |
| `potential_rights.end` | `potential_end`: the loan's maximum end while `renew` is offered; otherwise `potential_rights` is absent |
| `events` | the events in the order given, each with `id` and `name` only where the client sent them; absent when there is none |

Links, in this order, each only when the status offers it:

| `rel` | `href` | `type` | `templated` |
|---|---|---|---|
| `license` | `{base}/licenses/{license_id}` | License Document | no |
| `register` | `{base}/lsd/{license_id}/register{?id,name}` | Status Document | yes |
| `renew` | `{base}/lsd/{license_id}/renew{?end,id,name}` | Status Document | yes |
| `return` | `{base}/lsd/{license_id}/return{?id,name}` | Status Document | yes |

What each licence offers:

| Licence | `license` | `register` | `renew` | `return` |
|---|---|---|---|---|
| Loan, `ready` or `active`, ending before its maximum end | yes | yes | yes | yes |
| Loan, `ready` or `active`, ending at or after its maximum end | yes | yes | no | yes |
| Purchase, `ready` or `active` | yes | yes | no | no |
| Any, `expired`, `returned`, `cancelled` or `revoked` | yes | no | no | no |

The one `license` link has no `profile`, as one profile is enabled (record 0014).

`StatusError` is `#[non_exhaustive]`: a refused base URL, or what refused the document. Its messages hold no value of the record, the events or the settings.

**Tests.** A loan and a purchase in every status are checked against the Readium status schema, and their links, members and events against values written from records 0014 and 0021.

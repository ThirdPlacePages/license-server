# lcp-license

`lcp-license` is the library for LCP licences ([architecture proposal, Crates](../architecture/architecture-proposal.md#crates)): the record that storage keeps for each licence, issuing one, rendering and signing its License Document, and verifying a licence from any server. It uses `lcp-crypto` and `lcp-protocol`. It takes no HTTP framework, database or async runtime, does no I/O and emits no logs, and the current time is an argument of whatever needs it. No key, licence id or personal data appears in its `Debug` output or errors.

## Modules

The modules are the API; the crate root re-exports nothing.

| Module | Main items |
|---|---|
| [`record`](#records) | `LicenseRecord`, `LicenseId`, `LicenseKind`, `LoanTerms`, `Rights`, `PublicationLink`, `UserRecord`, `FieldState`, `ProfileMaterial`, `StoredStatus`, `RecordError` |
| [`issue`](#issuing) | `issue`, `IssueRequest`, `UserRequest`, `UserField`, `IssueSettings`, `IssueError`, `LICENSE_ID_PLACEHOLDER` |
| [`render`](#rendering) | `render_license`, `choose_credential`, `RenderedLicense`, `CredentialChoice`, `RenderError` |
| [`verify`](#verification) | `verify_license`, `VerifyOptions`, `VerificationReport`, `DocumentCheck`, `SignatureCheck`, `CertificateProblem`, `PathCheck`, `DateCheck`, `RevocationCheck`, `RightsCheck`, `KeyCheck` |

**Errors.** `record` has `RecordError`, `issue` has `IssueError` and `render` has `RenderError`, all `#[non_exhaustive]`. Their messages name the rule or the field and never hold a value given to them. `verify` has no error type: whatever it is given, it returns a report.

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

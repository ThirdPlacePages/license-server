# lcp-license

`lcp-license` is the library for LCP licences ([architecture proposal, Crates](../architecture/architecture-proposal.md#crates)): the record that storage keeps for each licence, and issuing one. It uses `lcp-crypto` and `lcp-protocol`. It takes no HTTP framework, database or async runtime, does no I/O and emits no logs, and the current time is an argument of whatever needs it. No key, licence id or personal data appears in its `Debug` output or errors.

## Modules

The modules are the API; the crate root re-exports nothing.

| Module | Main items |
|---|---|
| [`record`](#records) | `LicenseRecord`, `LicenseId`, `LicenseKind`, `LoanTerms`, `Rights`, `PublicationLink`, `UserRecord`, `FieldState`, `ProfileMaterial`, `StoredStatus`, `RecordError` |
| [`issue`](#issuing) | `issue`, `IssueRequest`, `UserRequest`, `UserField`, `IssueSettings`, `IssueError`, `LICENSE_ID_PLACEHOLDER` |
| [`render`](#rendering) | see Rendering |
| [`verify`](#verification) | see Verification |

**Errors.** `record` has `RecordError` and `issue` has `IssueError`, both `#[non_exhaustive]`. Their messages name the rule or the field and never hold a value given to them.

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
| `IssueSettings` | the provider, the status URL, the default profile, `allow_test_profile` |
| `now` | the licence's `issued`, to the second |

The checks run in this order, and the first that fails is the error ([record 0020](../decisions/0020-issuing-and-rendering-licences.md)):

1. **Profiles.** Some profile is registered; the default is registered and legacy; the basic profile is registered only when `allow_test_profile` is on, as it is for test only ([record 0014](../decisions/0014-status-lifecycle.md)).
2. **Kind and rights.** `end` is not before `start`; a loan has an `end`, a maximum end not before it and a positive renewal period; a purchase has no `end`. The rights are not compared with `now`.
3. **User values.** `id`, `email` and `name`, encrypted or not, hold no U+0000 to U+001F, U+2028 or U+2029 ([record 0010](../decisions/0010-canonical-form-and-signing.md)).
4. **Date.** `now` falls in the years 0000 to 9999.
5. **Templates.** `{license_id}` in the hint and status URLs is replaced by the new id; any brace left is refused.
6. **Values.** For the default profile and then every other one, the profile derives the licence key from the User Key, which encrypts `content_key`, `key_check` and the user fields to encrypt (record 0012).
7. **Documents.** The License Document of every profile is built, so that a value it cannot carry is refused at issue and not at rendering.

The record starts `Ready`, at version 1, with no `updated`.

**Tests.** An independent decryptor (RustCrypto `cbc` with its PKCS#7 check) opens every value; the profiles beside the basic one are test-only implementations of `UserKeyDerivation`; a signed record is checked against the Readium licence schema and its signature over a canonical form written without our code.

## Rendering

Filled when built.

## Verification

Filled when built.

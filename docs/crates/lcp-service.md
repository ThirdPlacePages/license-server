# lcp-service

The use cases of the server, between the libraries and the two apps.

## Purpose and boundary

- `lcp-service` holds every use case. The HTTP API and the CLI parse their input, call one method and format the result; neither holds a rule of its own.
- It takes no HTTP framework and sees no SQL: it joins `lcp-store`, `lcp-publication` and `lcp-license`.
- It reads the operator's configuration and key files only in `config`, which both apps call ([record 0024](../decisions/0024-service-configuration.md)). Everything else takes typed values, so an application that embeds the service can build them itself.
- It emits no logs ([conventions](../conventions.md#logging)): what an operator must see is part of the value a call returns.
- It is asynchronous, on Tokio, as the store is. Publication processing, which blocks, runs off the async threads, a bounded number at a time ([record 0013](../decisions/0013-publication-protection.md)).

## Settings and configuration

- `settings` holds the typed values and their defaults: `ServiceSettings`, `ApiSettings` with its `RateLimit`, `LogSettings` and `Credentials`, the loaded signing credentials.
- `config::config_path` picks the configuration file, the argument else `LCP_CONFIG`. `config::load` reads it and the `LCP_` variables into a `Config`: the service and log settings, the `StoreOptions`, the storage directory, `KeyFiles` (the paths of the key files) and the warnings. `ApiSettings` is there when the file or a variable gives a `[server]` table. `load_from_str` does the same from a text. The variables are an argument, never read from the process.
- `config::load_sealing_keys` and `config::load_credentials` read the key files. `config::read_secret_file` is the permission check they use.
- A `ConfigError` names a setting, a variable, a line or a position, never a value or a path. `ConfigError::Credential` has the reason in its source.

Every setting and check is in [configuration](../operations/configuration.md).

## Admin tokens

`auth::AdminTokens` holds the SHA-256 of each token the settings list ([record 0015](../decisions/0015-api-access-and-privacy.md)). `verify` hashes what a client presents and compares it with every hash in constant time. `auth::new_token` makes a token of 32 random bytes, written as 64 hex digits, with its hash. Neither type shows a token or a hash in `Debug`.

## Service, start-up and errors

- `service::Service::open(ServiceParts)` starts the service from typed parts: settings, `StoreOptions`, the storage directory, the sealing keys, the credentials and the registered profiles. It reads no file of the configuration. In order it refuses: a default profile that is not registered (`UnknownDefaultProfile`) or not legacy or experimental (`DefaultProfileNotLegacy`); the basic profile registered with `allow_test_profile` off (`TestProfileNotAllowed`, whose message names `service.allow_test_profile`, [record 0014](../decisions/0014-status-lifecycle.md)); no active credential (`NoCredential`); a public base URL or a number of publications processed at once it cannot use (`InvalidSetting`); a storage directory that does not exist or cannot be used (`Storage`); and a database that cannot be opened or is not at the current schema (`Store`). It removes the incoming files a dead process left, those older than 24 hours.
- `config::open_service(config, profiles, now)` loads the sealing keys and the credentials of a `Config` and calls `Service::open`; its `OpenError` is the `ConfigError` or the `StartError`.
- `Service::readiness(now)` pings the database, probes the storage directory with a file it creates, syncs and removes, and gives each active credential's certificate fingerprint, `not_after` and whole days left, negative once expired. `Readiness::is_ready` is both checks passing and an active credential that has not expired. Retired credentials are not listed.
- `error::AdminError` is what an operator's call answers, which the API and the CLI map: `Invalid` (400, naming the field), `NotFound` (404), `Conflict` (409, with a `ConflictReason`), `PublicationTooLarge` (413), `PublicationRejected` (422), `Unavailable` (503: database, files or signing) and `Internal` (500). `error::ReaderError` is a reading app's answer: an HTTP status and its Problem Details, `about:blank` 404 for what does not exist (an interaction on an unknown licence has its own type), the LSD `server` type for 500 and 503, and the refusals' own types and statuses ([record 0014](../decisions/0014-status-lifecycle.md)). Every message is fixed text.

## Publications

Publications are protected when they are added, stored as files of the `lcp_store::files` store, and served at the URL the licence states ([record 0013](../decisions/0013-publication-protection.md), [record 0015](../decisions/0015-api-access-and-privacy.md)).

- `Service::add_publication(AddPublication)` reads the publication from a path of the caller's, which it never removes, or from an `IncomingPublication`, an upload, which it removes once read whatever the outcome. A file longer than `publication_limits.max_input_bytes` is `PublicationTooLarge`. The format comes from the first bytes (`publications::detect_format`): `%PDF-` is a PDF, `PK\x03\x04` an EPUB, anything else `PublicationRejected` "not an EPUB or a PDF". A cover on an EPUB is `Invalid { field: "cover" }`. A new Content Key encrypts it into an incoming file through `lcp_publication`; a hostile, over-limit or unreadable publication is `PublicationRejected` with the publication error's message, which holds no byte of the input. The output is synced, its size read and its SHA-256 computed from the file, and it is committed under a new key (`<hex>.epub` or `<hex>.lcpdf`). The row is then added with the Content Key, which the store seals; if the store refuses it (a reference taken, a string refused), the stored file is removed. The Content Key is never returned.
- A PDF's title is the request's, else the PDF's own, else the file name without its extension (`publication` when there is none); its cover is the request's image. An EPUB's title is its own, else the request's.
- `Service::incoming()` waits for one of `max_concurrent_publications` permits, then makes the file an upload is written to. The permit is held until the publication is stored or refused, so uploads being written count as protections running do. `add_publication` from a path takes a permit too. Protection and hashing run on a blocking thread.
- `publication(id)`, `publication_by_reference(reference)` and `list_publications(after, limit)` read records; an unknown one is `NotFound`, and a `limit` outside 1 to `MAX_PAGE` is `Invalid { field: "limit" }`. `withdraw_publication(id)` sets `withdrawn_at` once; the file and existing licences stay served.
- `Service::publication_delivery(id)` is what `/publications/{publication_id}` answers: `Redirect` to `{publication_redirect_base}/{file_key}` when that setting is set, else `File` with the stored file's path, media type and size. A withdrawn publication is still delivered. An id that is not a lower-case UUID is a 404 without a lookup, as is an unknown one.

## Licences

A licence is stored as a record and rendered into a freshly signed License Document each time it is served; nothing signed is stored ([record 0010](../decisions/0010-canonical-form-and-signing.md)).

- `Service::issue_license(IssueLicense)` issues a `Purchase` or a `Loan { max_end, renew_period }` for a stored publication and renders it. The `publication` link is `{public_base_url}/publications/{id}` with the stored file's media type, size as `length` and SHA-256 as `hash` ([record 0011](../decisions/0011-license-wire-format.md)); the `status` link is `{public_base_url}/lsd/{license_id}`. A repeated `reference` with the same publication and `user.id` gives the existing licence and its document with `created: false`; with another publication or user it is `Conflict { ReferenceConflict }`. A withdrawn publication is `Conflict { PublicationWithdrawn }`, an unknown one `NotFound { Publication }`, and a value `lcp_license::issue` refuses `Invalid` naming its field ([record 0015](../decisions/0015-api-access-and-privacy.md)).
- `license(id)` and `license_by_reference(reference)` give a `LicenseView`: the stored state (record, events, devices, recorded certificate fingerprint), the status now with `expired` derived, and `updated.status`. `list_licenses(filter, after, limit)` gives a page of `LicenseSummary`, each with its status now. An id that is not a lower-case UUID is `NotFound { License }` without a lookup, as is an unknown one.
- `license_document(id)` (the operator's) and `fresh_license(id)` (the reader's `GET /licenses/{id}`, LSD §3.2) render the licence in its default profile. The reader's errors are a 404 `about:blank` for a malformed or unknown id, a 503 with the LSD `server` type when the database is unavailable or no credential covers the licence, and a 500 otherwise.
- The signer is chosen as record 0010 says, among the active credentials first: one valid at `issued` and `updated`, else one valid at `updated` (`CredentialChoice::UpdatedOnly`, which the caller logs with the record version and the certificate fingerprint). Only when no active credential covers the licence are the retired ones tried, by the same choice ([record 0025](../decisions/0025-retired-signing-credentials.md)); `RenderedDocument::retired` says so. With none covering, the admin call is `Unavailable { what: "signing" }` and the reader's a 503. The record is never changed to make it signable.
- When the certificate that signed differs from the one recorded, `Store::record_certificate` keeps its fingerprint.
- Renderings are cached in memory, keyed by licence id, profile and record `version`, at most `rendered_cache_entries` of them, least recently used evicted. A transition raises `version`, so a stale entry is never served; `RenderedDocument::cached` says a document came from the cache. Rendering is deterministic, so two renders of one state that race cost a signature and give the same bytes.

## Lifecycle and maintenance

The Status Document and the interactions follow [record 0014](../decisions/0014-status-lifecycle.md) and [record 0021](../decisions/0021-lifecycle-details.md); purge and erasure follow [record 0023](../decisions/0023-purge-and-erasure.md).

- `status_document(id)` (`GET /lsd/{id}`, LSD §2) gives a `StatusView`: the Status Document as compact JSON, served with `STATUS_MEDIA_TYPE`, and its status with `expired` derived. `register(id, query)`, `renew(id, query)` and `return_license(id, query)` (LSD §3.3 to §3.5) take the query string as received, after `?` and undecoded, and answer with the Status Document after the transition.
- A reader's request is judged in this order, and a refusal at any step writes nothing: the licence id (one that is not a lower-case UUID is answered as an unknown one, without a lookup); the query string (`lcp_license::interaction::parse_query`: `id` and `name` required on register, at most 255 characters, no control character, U+2028 or U+2029, strict percent-decoding, `end` read on renew only, none of the three given twice, other parameters ignored); the store's transition, last. A registration counts devices against the `max_devices` setting.

| Request | Status | Type |
|---|---|---|
| the Status Document of an unknown licence or a malformed id | 404 | `about:blank` |
| an interaction on an unknown licence or a malformed id | 404 | the interaction's type: `registration`, `renew` or `return` |
| an interaction with a query over 8 KiB | 414 | `about:blank` |
| an interaction whose query breaks a rule | 400 | the interaction's type |
| register on a licence not `ready` or `active`, or a new device over the cap | 400 | `registration` |
| renew of a purchase, of a licence not `ready` or `active`, or of a loan at its maximum | 400 | `renew` |
| renew with an `end` not after the current end, or under an hour after it and before the maximum | 403 | `renew/date` |
| return of a purchase or of a revoked licence | 400 | `return` |
| return of a returned or cancelled licence | 403 | `return/already` |
| return of an expired licence | 403 | `return/expired` |
| the database unavailable or a lock not obtained in time | 503 | `server` |
| any other failure | 500 | `server` |

- A renewal's `end` beyond the maximum is capped at it, without error; a return of a loan no device has registered cancels it (LSD-3.4-10).
- The operator's calls: `license_status(id)` gives an `AdminStatus`, the Status Document as the reader gets it plus the stored devices; `admin_renew(id, end, beyond_maximum)`, `admin_return(id)`, `revoke(id)` and `cancel(id)` give the `LicenseView` after the transition. Revoke gives `revoked` from `active`, `cancelled` from `ready`, and leaves a revoked licence as it is; cancel works only from `ready`. With `beyond_maximum` a renewal may pass the loan's maximum, which then rises to the new end. Refusals map to `AdminError`: a status that forbids a revoke or cancel is `Conflict { StatusForbids }`, an LSD refusal other than `renew/date` is `Conflict { Status(type) }`, `renew/date` is `Invalid { field: "end" }`, and an unknown or malformed id `NotFound { License }`.
- `erase_user(user_id)` deletes the devices and events of every licence whose `user.id` is `user_id`, ended or running, clears `user.id`, `user.email` and `user.name`, and moves `updated`, so a client fetching the licence gets one with no user; the licences still open with the user's passphrase. It returns the store's `ErasureReport` (licences, devices, events, `wal_pending`), which holds no id. When a licence was cleared the cache of renderings is emptied, so no rendering naming the user stays in memory. An empty or over-long id, or one with a control character, is `Invalid { field: "user_id" }`.
- `purge()` deletes the devices and events of every licence that ended at least `device_retention` ago (30 days by default) and returns the store's `PurgeReport`.
- `rotate_keys()` seals again, under the current key-encryption key, every Content Key and licence material sealed under a retired one, in rounds of at most 500 of each, until none remains; a round that seals nothing while values remain is `Internal { what: "rotation made no progress" }`. The `RotationReport` gives the counts and `usage`, the values each key ID seals, as `Service::key_usage()` does. A retired key ID may be removed from the settings once it no longer appears in that usage, as nothing refers to it ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)); a value sealed under a key ID the settings do not hold fails the rotation with `Internal`.

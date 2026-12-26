# lcp-service

The use cases of the server, between the libraries and the two apps.

## Purpose and boundary

- `lcp-service` holds every use case. The HTTP API and the CLI parse their input, call one method and format the result; neither holds a rule of its own.
- It takes no HTTP framework and sees no SQL: it joins `lcp-store`, `lcp-publication` and `lcp-license`.
- It reads the operator's configuration and key files only in `config`, which both apps call ([record 0024](../decisions/0024-service-configuration.md)). Everything else takes typed values, so an application that embeds the service can build them itself.
- It emits no logs ([conventions](../conventions.md#logging)): what an operator must see is part of the value a call returns.
- It is asynchronous, on Tokio, as the store is. Publication processing, which blocks, runs off the async threads, a bounded number at a time ([record 0013](../decisions/0013-publication-protection.md)).

## Settings and configuration

- `settings` holds the typed values and their defaults: `ServiceSettings`, `ApiSettings`, `LogSettings` and `Credentials`, the loaded signing credentials.
- `config::config_path` and `config::load` read the file and the `LCP_` variables into a `Config`: the settings, the `StoreOptions`, the storage directory and `KeyFiles`, the paths of the key files. `ApiSettings` is there when the file or a variable gives a `[server]` table. `load_from_str` does the same from a text. The variables are an argument, never read from the process.
- `config::load_sealing_keys` and `config::load_credentials` read the key files. `config::read_secret_file` is the permission check they use.
- A `ConfigError` names a setting, a variable, a line or a position, never a value or a path. `ConfigError::Credential` has the reason in its source.

Every setting and check is in [configuration](../operations/configuration.md).

## Admin tokens

`auth::AdminTokens` holds the SHA-256 of each token the settings list ([record 0015](../decisions/0015-api-access-and-privacy.md)). `verify` hashes what a client presents and compares it with every hash in constant time. `auth::new_token` makes a token of 32 random bytes, written as 64 hex digits, with its hash. Neither type shows a token or a hash in `Debug`.

## Service, start-up and errors

- `service::Service::open(ServiceParts)` starts the service from typed parts: settings, `StoreOptions`, the storage directory, the sealing keys, the credentials and the registered profiles. It reads no file of the configuration. In order it refuses: a default profile that is not registered (`UnknownDefaultProfile`) or not legacy or experimental (`DefaultProfileNotLegacy`); the basic profile registered with `allow_test_profile` off (`TestProfileNotAllowed`, whose message names `service.allow_test_profile`, [record 0014](../decisions/0014-status-lifecycle.md)); no active credential (`NoCredential`); a public base URL or a number of publications processed at once it cannot use (`InvalidSetting`); a storage directory that is not one (`Storage`); and a database that is not at the current schema (`Store`). It removes the incoming files a dead process left, those older than 24 hours.
- `config::open_service(config, profiles, now)` loads the sealing keys and the credentials of a `Config` and calls `Service::open`; its `OpenError` is the `ConfigError` or the `StartError`.
- `Service::readiness(now)` pings the database, probes the storage directory with a file it creates, syncs and removes, and gives each active credential's certificate fingerprint, `not_after` and whole days left, negative once expired. `Readiness::is_ready` is both checks passing and an active credential with days left. Retired credentials are not listed.
- `error::AdminError` is what an operator's call answers, which the API and the CLI map: `Invalid` (400, naming the field), `NotFound` (404), `Conflict` (409, with a `ConflictReason`), `PublicationTooLarge` (413), `PublicationRejected` (422), `Unavailable` (503: database or files) and `Internal` (500). `error::ReaderError` is a reading app's answer: an HTTP status and its Problem Details, `about:blank` 404 for what does not exist, the LSD `server` type for 500 and 503, and the refusals' own types and statuses ([record 0014](../decisions/0014-status-lifecycle.md)). Every message is fixed text.

## Publications

Publications are protected when they are added, stored as files of the `lcp_store::files` store, and served at the URL the licence states ([record 0013](../decisions/0013-publication-protection.md), [record 0015](../decisions/0015-api-access-and-privacy.md)).

- `Service::add_publication(AddPublication)` reads the publication from a path of the caller's, which it never removes, or from an `IncomingPublication`, an upload, which it removes once read whatever the outcome. A file longer than `publication_limits.max_input_bytes` is `PublicationTooLarge`. The format comes from the first bytes (`publications::detect_format`): `%PDF-` is a PDF, `PK\x03\x04` an EPUB, anything else `PublicationRejected` "not an EPUB or a PDF". A cover on an EPUB is `Invalid { field: "cover" }`. A new Content Key encrypts it into an incoming file through `lcp_publication`; a hostile, over-limit or unreadable publication is `PublicationRejected` with the publication error's message, which holds no byte of the input. The output is synced, its size read and its SHA-256 computed from the file, and it is committed under a new key (`<hex>.epub` or `<hex>.lcpdf`). The row is then added with the Content Key, which the store seals; if the store refuses it (a reference taken, a string refused), the stored file is removed. The Content Key is never returned.
- A PDF's title is the request's, else the PDF's own, else the file name without its extension (`publication` when there is none); its cover is the request's image. An EPUB's title is its own, else the request's.
- `Service::incoming()` waits for one of `max_concurrent_publications` permits, then makes the file an upload is written to. The permit is held until the publication is stored or refused, so uploads being written count as protections running do. `add_publication` from a path takes a permit too. Protection and hashing run on a blocking thread.
- `publication(id)`, `publication_by_reference(reference)` and `list_publications(after, limit)` read records; an unknown one is `NotFound`, and a `limit` outside 1 to `MAX_PAGE` is `Invalid { field: "limit" }`. `withdraw_publication(id)` sets `withdrawn_at` once; the file and existing licences stay served.
- `Service::publication_delivery(id)` is what `/publications/{publication_id}` answers: `Redirect` to `{publication_redirect_base}/{file_key}` when that setting is set, else `File` with the stored file's path, media type and size. A withdrawn publication is still delivered. An id that is not a lower-case UUID is a 404 without a lookup, as is an unknown one.

## Licences

Filled when built.

## Lifecycle and maintenance

Filled when built.

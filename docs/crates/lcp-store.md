# lcp-store

`lcp-store` keeps publications, licences, their sealed material, devices and events in PostgreSQL or SQLite ([architecture proposal, Crates](../architecture/architecture-proposal.md)). It takes no decision of its own: it loads, locks, calls the pure function of `lcp-license` and writes. It depends on `lcp-crypto`, `lcp-license`, `lcp-protocol` and `sqlx`, and on no HTTP framework (`tests/dependencies.rs` checks the list).

It runs on `sqlx` 0.9 and needs a Tokio runtime. It emits no logs: `sqlx`'s statement logging is off on both engines, so no SQL text or bound value is logged. Modules are the API; nothing is re-exported at the root.

## Modules

| Module | Items |
|---|---|
| `store` | `Store` (`open`, `engine`, `close`), `Engine` |
| `options` | `StoreOptions` |
| `schema` | `migrate` |
| `keys` | `SealingKeys` |
| `error` | `StoreError`, `DatabaseFailure` |
| `publication` | `PublicationKind`, `NewPublication`, `PublicationRecord`; `Store::{add_publication, publication, publication_by_reference, publication_content_key, withdraw_publication}` |
| `license` | `Issued`; `Store::{issue_license, license, license_by_reference, record_certificate}` |
| `transition` | `LicenseState`; `Store::{license_state, register, renew, return_license, revoke, cancel}` |
| `privacy` | `PurgeReport`, `ErasureReport`; `Store::{purge_device_data, erase_user}` |
| `admin` | `Page`, `LicenseFilter`, `ResealReport`, `KeyUsage`, `MAX_PAGE`; `Store::{list_licenses, list_publications, reseal, key_usage, ping}` |
| `files` | `FileStore`, `IncomingFile`, `FileStoreError`, `new_file_key` |

## Engines and options

`StoreOptions::new(url)` picks the engine from the URL: `postgres://` or `postgresql://` for PostgreSQL, `sqlite:` for a SQLite file; anything else is `StoreError::UnsupportedUrl`. It has 10 connections (`max_connections`) and a lock timeout of 5 seconds (`lock_timeout`, [record 0014](../decisions/0014-status-lifecycle.md), Concurrency): how long a statement waits for a lock before it fails with `Database { kind: Timeout, .. }`. On PostgreSQL it is the session's `lock_timeout`, set at connect, which bounds the wait for a row lock; on SQLite it is the busy timeout, which bounds the wait for the write lock. Zero connections, or a lock timeout under 1 millisecond or over `i32::MAX` milliseconds, is `InvalidOptions`, before any connection. Its `Debug` shows the engine, never the URL, which may hold a password.

A SQLite database opens in WAL mode, with foreign keys on and `secure_delete` on, so deleted device and user data is overwritten in the file. TLS to PostgreSQL is not built: no `sqlx` TLS feature is enabled.

`Store` is shared by cloning: the clones use one pool and one set of sealing keys. Its `Debug` shows the engine and the key IDs.

## Sealing keys

`SealingKeys::new(current, retired)` holds the key-encryption keys of [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md), Keys at rest: new values are sealed under `current`, and a value sealed under a retired key opens with it. Two keys with one ID are `DuplicateKeyId`. A sealed value naming another key ID is `UnknownKeyId`; one that does not open under its key with its row's associated data is `SealedValueDoesNotOpen`. `Debug` shows the IDs only.

## Schema

One migration per engine, `migrations/postgres/0001_schema.sql` and `migrations/sqlite/0001_schema.sql`, creates every table. Times are Unix seconds (`BIGINT` in PostgreSQL, `INTEGER` in SQLite), ids and URIs `TEXT`, bytes `BYTEA` or `BLOB`. Every SQLite table is `STRICT`, and every primary-key column `NOT NULL`. Every PostgreSQL text column is `COLLATE "C"`, so text compares and sorts as bytes on both engines, whatever the database's locale ([record 0022](../decisions/0022-storage-at-rest.md), Text comparison).

| Table | Holds | Sealed | In clear |
|---|---|---|---|
| `publications` | one row per publication: `id`, the operator's `reference` (unique), `kind` (`epub`, `pdf`), `title`, `media_type`, `file_key`, `size`, `sha256`, `created_at`, `withdrawn_at` | the Content Key: `content_key_kek_id`, `content_key_nonce` (12 bytes), `content_key_sealed` | everything else |
| `licenses` | one row per licence: `id`, `publication_id`, `reference` (unique), `provider`, `kind` (`purchase`, `loan`), loan terms `max_end` and `renew_period` (both set exactly for a loan), `issued`, `updated`, rights `rights_print`, `rights_copy`, `rights_start`, `rights_end`, the publication link (`publication_href`, `_type`, `_title`, `_length`, `_sha256`), `hint_url`, `status_url`, `text_hint`, `user_id`, the user's `email` and `name` each with a state (`clear` with its value, `encrypted` without one, or neither), the stored `status` (`ready`, `active`, `returned`, `cancelled`, `revoked`), `status_updated`, `ended_at`, `version` (from 1), `certificate_sha256` | nothing | all; an encrypted user field's value is in `license_material` |
| `license_material` | per licence and profile, at `position`: `content_key_algorithm`, `user_key_algorithm` | the material (encrypted `content_key`, `key_check` and encrypted user fields): `kek_id`, `nonce`, `sealed` | the algorithms and profile |
| `devices` | per licence: `device_id`, `device_name`, `first_registered` | nothing | all |
| `events` | per licence, in `id` order: `event_type` (`register`, `renew`, `return`, `revoke`, `cancel`), `device_id`, `device_name`, `occurred_at` | nothing | all |

Indexes serve the lists by publication, user and status with paging by id, the purge by `ended_at`, the end of rights, and the counts and re-sealing by key ID.

No User Key is stored.

## Migrations

`schema::migrate(&options)` is the only call that changes the schema. It creates a missing SQLite file and applies the embedded migrations; on a database already at the current schema it changes nothing.

`Store::open(&options, keys)` never migrates or creates. It opens only a database whose applied migrations, read from `_sqlx_migrations`, are exactly the embedded ones: the same versions with the same checksums, each successful. Anything else, the table missing included, is `StoreError::SchemaNotCurrent`; down migrations are not counted. `migrate` on a database migrated by another build (a migration this build lacks, another checksum, or a failed migration) is `SchemaNotCurrent` too.

## Transactions

Every method that changes data is one transaction (record 0014, Concurrency).

| | PostgreSQL | SQLite |
|---|---|---|
| Write | `BEGIN ISOLATION LEVEL READ COMMITTED`, the licence or publication row locked with `SELECT … FOR UPDATE`, waiting up to `lock_timeout` | `BEGIN IMMEDIATE`, which takes the write lock, waiting up to the busy timeout |
| Read of more than one statement | `BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY`: one snapshot | a deferred `BEGIN`: its first read fixes one WAL snapshot |

Several licence rows (purge, erasure) are locked in ascending id order; a transition locks one licence row, and Issue and Withdraw one publication row before any licence row, so no two transactions wait on each other in a cycle (record 0023, Lock order). Every write that changes a licence's state ends with `UPDATE … WHERE id = $1 AND version = $2` and checks that one row changed, else `StoreError::ConcurrentUpdate`. A lock not obtained within the lock timeout fails the transaction with `Database { kind: Timeout, .. }`, which writes nothing. A refusal or a not-found answer drops its transaction, which rolls back, so a failing rollback cannot replace the answer. SQL is constant text; every value is bound.

## Errors

`StoreError` names the rule that failed. No error holds a licence id, a key, a user or device value, a URL or the database's message: a database failure is `Database { kind, code }`, with a coarse `DatabaseFailure` (`Connection`, `Timeout`, `UniqueViolation`, `Constraint`, `Decode`, `Migration`, `Other`) and the SQLSTATE or SQLite extended result code. `Timeout` is a pool that gave no connection in time, or a lock not obtained: SQLSTATE `55P03` (`lock_not_available`, which `lock_timeout` raises), SQLite `SQLITE_BUSY` (5, 261, 773) or `SQLITE_LOCKED` (6, 262). `is_unique_violation()` is true only for a unique or primary-key violation; any other constraint failure is `Constraint`. Admin strings the store takes are refused before any SQL when empty, holding a control character, U+2028 or U+2029 (`InvalidText`), or longer than their limit (`TooLong`).

## Publications

`publication` holds `PublicationKind` (`Epub`, `Pdf`), `NewPublication` and `PublicationRecord`, and five methods of `Store`. `add_publication(new, &content_key, now)` checks the admin strings (`reference` and `media_type` up to 255 characters, `title` and `file_key` up to 2048), makes the id, a random UUID version 4, and writes the row; a reference another publication has is `PublicationReferenceTaken`. `publication(id)` and `publication_by_reference(reference)` read a record, `None` when there is none. `publication_content_key(id)` opens the Content Key, for the service only. `withdraw_publication(id, now)` locks the publication row (`SELECT … FOR UPDATE` on PostgreSQL, `BEGIN IMMEDIATE` on SQLite), the lock Issue takes, and sets `withdrawn_at` once: withdrawing again keeps the first time (the `UPDATE` also requires `withdrawn_at IS NULL`); an unknown id is `PublicationNotFound`, and a row that cannot be read is `CorruptValue` and is not withdrawn. The Content Key is sealed under the current key-encryption key with AES-256-GCM, its associated data the bytes `lcp-store content-key v1`, a zero byte and the publication id, so a sealed key copied to another row does not open ([record 0022](../decisions/0022-storage-at-rest.md)). No record holds the Content Key, and the `Debug` of `NewPublication` and `PublicationRecord` shows neither the reference, the title nor the file key. A `title` with a line break or another control character is refused (`InvalidText`), not altered: an importer cleans titles before it adds them.

## Publication files

`files` keeps the protected publication files in one directory, the storage directory, with blocking `std::fs` calls that an async caller runs on a blocking thread. It holds no database and no key.

- A key is the name of a stored file: 1 to 128 characters of `a`–`z`, `0`–`9`, `.` and `-`, not starting with `.`. Anything else, a `/`, `..` or NUL among them, is `InvalidKey` before any file call. `new_file_key(extension)` draws one: 32 random lower-case hex digits, `.` and the extension (`epub`, `lcpdf`).
- `FileStore::open(root)` needs `root` to be a directory (`NotADirectory`) and creates `root/incoming/`, mode `0700` on Unix.
- `create_incoming()` makes an empty file `incoming/<random>.part`, mode `0600`, opened for reading and writing. An `IncomingFile` is removed when it drops unless it was committed.
- `IncomingFile::commit(store, key)` syncs the file, hard-links it to `root/<key>`, removes its incoming name and syncs the directory on Unix. A link never replaces an existing file, so committing onto a key that is taken is `Exists` and leaves the stored file as it was; `rename` is not used because it would replace it. A stored file never changes, so the `length` and `hash` of a licence's `publication` link describe it for as long as it exists ([record 0011](../decisions/0011-license-wire-format.md)).
- On a failure after the link, the stored name is removed again, so a failed commit stores nothing unless that removal fails too: the step's error is returned and the file stays stored. A failure before the commit leaves only the incoming file, which drops; a process that aborts leaves it in `incoming/`.
- A stored file whose database row is never written stays in the storage directory and nothing sweeps it: when the process stops between the commit and the insert, or when its removal after a refused insert fails.
- `remove_stale_incoming(older_than)` removes the `.part` files of `incoming/` last modified longer ago than `older_than` and returns how many. Several instances may share the directory, so a younger file is left alone. A file whose time cannot be read or that cannot be removed is skipped, and only an unreadable `incoming/` is an error; the service passes 24 hours at start-up.
- `path_of(key)`, `open_file(key)` and `remove(key)` reach a stored file; removing a key with no file is not an error. `probe()` commits an empty incoming file under a new `<random>.probe` key and removes it, for readiness: it fails where hard links cannot be made.
- `FileStoreError::Io` names the operation and keeps the operating system's error; no message holds a path.

## Licences

`license` holds `Issued` (`New`, which the admin API answers with `201`, and `Existing`, answered with `200`, [record 0015](../decisions/0015-api-access-and-privacy.md)) and four methods of `Store`. A licence is one `licenses` row, every field of `lcp_license::record::LicenseRecord` in its column (a loan's `renew_period` in whole seconds, `user.email` and `user.name` each as a state and, in clear only, a value), and one `license_material` row per profile, at `position` from 0: the default profile at 0, then the other profiles in the order of the profile set. Each profile's material is sealed under the current key-encryption key with AES-256-GCM: the plaintext is the byte `0x01`, then `content_key`, `key_check`, the encrypted `email` and the encrypted `name`, each as `0x00` (absent) or `0x01`, a four-byte big-endian length and the bytes; the associated data are `lcp-store license-material v1`, a zero byte, the licence id, a zero byte, the position in decimal digits, a zero byte and the profile URI ([record 0022](../decisions/0022-storage-at-rest.md), which gives every byte). A sealed value copied to another row, or two rows' positions swapped, does not open (`SealedValueDoesNotOpen`), and any other plaintext is `CorruptValue`. No User Key is stored.

`issue_license(request, &user_key, &profiles, &settings, now)` is one write transaction:

1. Before any SQL, `publication_id`, `reference` and `user.id` are checked as admin strings (up to 255 characters).
2. The publication row is locked as `withdraw_publication` locks it; an unknown id is `PublicationNotFound`.
3. With a `reference` that a licence already has, `lcp_license::lifecycle::repeated_issue` answers: the same publication and `user.id` give `Existing` with that licence, anything else `ReferenceConflict`. This comes before the withdrawal, so a retry after a withdrawal still gets the licence sold (record 0022).
4. A withdrawn publication is `PublicationWithdrawn`.
5. A `request.publication` whose `media_type`, `length` or `sha256` is not the publication row's `media_type`, `size` or `sha256` is `PublicationMismatch`; its `href` and `title` are the caller's.
6. The Content Key is opened and `lcp_license::issue::issue` makes the record at `now`; its refusals are `Issue(IssueError)`.
7. The licence and its material are written and committed: `New`.

Two Issues with one new `reference` for two publications do not share a lock on PostgreSQL: the unique index on `reference` settles them, and the loser, after its rollback, reads the winner's licence and answers as in step 3. A PostgreSQL test makes that path certain: it holds an uncommitted `reference` on another licence while an Issue with the same `reference` waits on the unique index. On SQLite `BEGIN IMMEDIATE` runs them one after the other. The caller builds `request.publication` from the `PublicationRecord`.

`license(id)` and `license_by_reference(reference)` read a record, `None` when there is none, each in one read transaction so the row and its material are one state. `record_certificate(id, sha256)` keeps the SHA-256 of the certificate that signed the licence, as `render_license` returns it, so a rotation or revocation of the certificate can find the licences it affects; it does not change `version`, and an unknown id is `LicenseNotFound`. A record read back is equal to the one issued and renders the same licence bytes. The `Debug` of `Issued` is that of the record, which shows no licence id, user value or key.

## Transitions

`transition` holds `LicenseState` and six methods of `Store`: `register(id, device_id, device_name, policy, now)`, `renew(id, &request, now)`, `return_license(id, client, now)`, `revoke(id, now)`, `cancel(id, now)` and `license_state(id)`. Each of the five transitions is one write transaction ([record 0014](../decisions/0014-status-lifecycle.md), Concurrency): it locks the licence row (`SELECT … FOR UPDATE` on PostgreSQL, `BEGIN IMMEDIATE` on SQLite); an unknown id is `LicenseNotFound`, which an interaction answers with `Interaction::not_found` and the admin API with 404. For a registration it then counts the licence's `devices` rows and looks for the registering `id`, so the device cap holds across instances ([record 0015](../decisions/0015-api-access-and-privacy.md)). It calls the function of `lcp_license::transition` of the same name with the record, that count and `now`; a refusal rolls back, writes nothing and is `Refused(Refusal)`, carrying the LSD problem type of an interaction or `Conflict` (409) for an action of the provider. Otherwise it writes the `licenses` row with the raised `version` (`UPDATE … WHERE id = $1 AND version = $2`), inserts the new device into `devices` and the event into `events`, reads the licence's events and devices and commits. A registration counts the devices and looks for the registering one in one statement, then writes `status`, `status_updated`, `version` and, for a new device, a `devices` row and a `register` event; a known device adds neither, but each repeated registration of it still moves `status_updated` and raises `version`. Renew, return, revoke and cancel write the `licenses` columns that change and one event; revoking a `revoked` licence writes nothing. The store decides nothing itself: `updated` and `status_updated` move strictly forward as `lcp_license::transition` sets them ([record 0021](../decisions/0021-lifecycle-details.md), Time).

`LicenseState` is the record, its events oldest first (the `events.id` order, which is the order of the transitions, since each event is inserted under the row lock), its devices by first registration, and the certificate fingerprint. `license_state(id)` reads it in one read transaction without a lock, `None` for an unknown id, for the Status Document, the admin status view and a freshly rendered licence. Its `Debug` shows the record's `Debug` and the number of events and devices, never a licence id, device or user value.

The concurrency tests force the overlap: each holds the licence row's lock (PostgreSQL) or the write lock (SQLite) past the store while it spawns the tasks and, on PostgreSQL, releases it only once every task waits on a lock, so removing the store's `FOR UPDATE` makes them fail. They show on both engines that concurrent transitions on one licence lose no update: ten registrations of distinct devices with a cap of three register exactly three; eight registrations of one device add one row and one event; eight renewals stop at the maximum end with four events; a return against renewals ends `returned` with the successful renewals' events before the `return` event; a revocation against registrations gives exactly one `cancel` or `revoke` event; a read during a return sees the state before it or after it, never a mix; a purge beside registrations and returns on an ended licence empties it once while each transition is refused; an erasure beside registrations and renewals of a running loan clears the user and loses none of them; and a lock held past the lock timeout fails the transition with `Timeout`.

## Purge and erasure

`privacy` holds `PurgeReport`, `ErasureReport` and two methods of `Store`, each one write transaction that selects the licence rows it changes in ascending id order (`SELECT … ORDER BY id FOR UPDATE` on PostgreSQL) and, on SQLite, ends with `PRAGMA wal_checkpoint(TRUNCATE)` after its commit, so that with `secure_delete` the deleted values leave the file and its WAL ([record 0015](../decisions/0015-api-access-and-privacy.md), Device data; [record 0023](../decisions/0023-purge-and-erasure.md)). The checkpoint never fails the call: when it fails, or cannot truncate the WAL because a reader holds an older snapshot, the deletion stays committed and the report's `wal_pending` is true; the next purge, erasure or checkpoint removes the values. `wal_pending` is always false on PostgreSQL, which keeps dead rows until vacuum, and deleted values in its WAL archives, replicas and backups until the operator's retention of each; the operator schedules both.

`purge_device_data(retention, now)` deletes every `devices` and `events` row of each licence that ended at least `retention` before `now`: one stored `returned`, `revoked` or `cancelled` whose `ended_at` (else `status_updated`) is not after `now − retention`, or one stored `ready` or `active` whose `rights_end` is not after it, which is `lcp_license::lifecycle::ended_at` in SQL. Only the licences that still have a device or an event are selected and locked, so a licence purged before is neither walked nor locked again. A negative `retention` or one with a fraction of a second is `ValueOutOfRange { field: "retention" }`; the service's default is 30 days. Licences, their material and user fields stay. On each licence that lost a row, `status_updated` moves strictly forward (the later of `now` and one second after the stored value) and `version` rises, under `WHERE id = $1 AND version = $2`. An expired licence's Status Document shows the later of its `rights_end` and the stored `status_updated` as `updated.status`, so a purge shows there; a purged licence's lists no `events`. `PurgeReport` counts the licences that lost a row and the devices and events deleted.

`erase_user(user_id, now)` checks `user_id` as an admin string, then, for each licence whose `user_id` it is, ended or running, deletes its devices and events, clears `user.id`, `user.email` and `user.name` (values in clear and encrypted ones), seals its material again without the encrypted user fields, moves `updated` and `status_updated` strictly forward and raises `version`, so the licence served afterwards carries no user and a later `updated.license`. LCP §3.7 makes `user` optional and the licence still opens with the passphrase, so a running loan or purchase keeps working; its device count starts again from zero. `reference` and `text_hint` stay: the operator puts no personal data in them. A licence without `user.id` is not found by erasure. `ErasureReport` counts the licences cleared, which are all the user's, and the devices and events deleted. Neither report holds an id.

## Lists, keys and readiness

`admin` holds `Page`, `LicenseFilter`, `ResealReport`, `KeyUsage`, `MAX_PAGE` (500) and five methods of `Store`. Every filter is a bound parameter of one constant statement per engine; no SQL is built from input.

Lists page by id, ascending (keyset paging): a `Page` gives `after`, the last id of the previous page or `None`, and `limit`, 1 to 500, else `ValueOutOfRange { field: "limit" }`. `list_licenses(filter, page, now)` lists the licences matching every filter set: `user_id`, `publication_id` (both checked as admin strings, as is `after`) and `status`, compared at `now` as `lcp_license::lifecycle::status_at` derives it: `expired` is a stored `ready` or `active` licence whose `rights_end` is not after `now`, and `ready` and `active` leave those out ([record 0014](../decisions/0014-status-lifecycle.md), [record 0021](../decisions/0021-lifecycle-details.md)). The ids and the records come from one read transaction. Each filter is written `$n IS NULL OR column = $n` in one statement, so SQLite does not use the `user_id`, `publication_id` or `status` indexes for it: it walks the licences in id order, a cost that grows with the table, not with the page. One statement per filter shape would use them; it is not built. `list_publications(page)` lists every publication, withdrawn ones included, without its Content Key, in one statement. `Debug` of a `Page` or a `LicenseFilter` shows which values are set, not the values.

`reseal(batch)` rotates the key-encryption key ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md), Keys at rest). In one write transaction it takes up to `batch` (1 to 500, else `ValueOutOfRange { field: "batch" }`) publications whose Content Key is under another key than the current one, locked in id order, and up to `batch` licences with material under another key, locked in ascending id order after them ([record 0023](../decisions/0023-purge-and-erasure.md), Lock order). Each value is opened with the key its row names, sealed again under the current key with the same associated data ([record 0022](../decisions/0022-storage-at-rest.md)), read back from the database and opened again before the commit; a licence's material rows are rewritten together, and no licence field or `version` changes, so the licence renders the same bytes. A value under a key the store does not hold stops the call with `UnknownKeyId` and nothing is written. `ResealReport` counts the publications and material rows sealed again and the values still under another key. Run it after the current key-encryption key is changed, with the old key still listed as retired: the operator command calls `reseal` until `remaining` is 0; a retired key ID may then be removed from the settings, since nothing refers to it. A row that does not open (a key the store does not hold, a value moved or altered, `SealedValueDoesNotOpen` or `CorruptValue`) stops every call at that row, with nothing of its batch written, until the operator restores the key or the row; `key_usage` shows which key IDs are still in use. `key_usage()` gives, for each key ID in order, how many publications and material rows it seals; key IDs are not secret.

`ping()` runs `SELECT 1` on the pool, for the readiness route; a closed store or an unreachable database is `Database { kind: Connection, .. }` or `Timeout`.

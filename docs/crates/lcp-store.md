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
| `publication`, `license`, `transition`, `privacy`, `admin` | filled by the sections below |

## Engines and options

`StoreOptions::new(url)` picks the engine from the URL: `postgres://` or `postgresql://` for PostgreSQL, `sqlite:` for a SQLite file; anything else is `StoreError::UnsupportedUrl`. It has 10 connections (`max_connections`) and a SQLite busy timeout of 5 seconds (`sqlite_busy_timeout`, [record 0014](../decisions/0014-status-lifecycle.md), Concurrency). Its `Debug` shows the engine, never the URL, which may hold a password.

A SQLite database opens in WAL mode, with foreign keys on and `secure_delete` on, so deleted device and user data is overwritten in the file. TLS to PostgreSQL is not built: no `sqlx` TLS feature is enabled.

`Store` is shared by cloning: the clones use one pool and one set of sealing keys. Its `Debug` shows the engine and the key IDs.

## Sealing keys

`SealingKeys::new(current, retired)` holds the key-encryption keys of [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md), Keys at rest: new values are sealed under `current`, and a value sealed under a retired key opens with it. Two keys with one ID are `DuplicateKeyId`. A sealed value naming another key ID is `UnknownKeyId`; one that does not open under its key with its row's associated data is `SealedValueDoesNotOpen`. `Debug` shows the IDs only.

## Schema

One migration per engine, `migrations/postgres/0001_schema.sql` and `migrations/sqlite/0001_schema.sql`, creates every table. Times are Unix seconds (`BIGINT` in PostgreSQL, `INTEGER` in SQLite), ids and URIs `TEXT`, bytes `BYTEA` or `BLOB`. Every SQLite table is `STRICT`, and every primary-key column `NOT NULL`.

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

`Store::open(&options, keys)` never migrates or creates. It opens only a database whose applied migrations, read from `_sqlx_migrations`, are exactly the embedded ones: the same versions with the same checksums, each successful. Anything else, the table missing included, is `StoreError::SchemaNotCurrent`.

## Transactions

Every method that changes data is one transaction (record 0014, Concurrency).

| | PostgreSQL | SQLite |
|---|---|---|
| Write | `BEGIN ISOLATION LEVEL READ COMMITTED`, the licence row locked with `SELECT … FOR UPDATE` | `BEGIN IMMEDIATE`, which takes the write lock, waiting up to the busy timeout |
| Read of more than one statement | `BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY`: one snapshot | a deferred `BEGIN`: its first read fixes one WAL snapshot |

Several licence rows are locked in ascending id order. Every write that changes a licence's state ends with `UPDATE … WHERE id = $1 AND version = $2` and checks that one row changed, else `StoreError::ConcurrentUpdate`. SQL is constant text; every value is bound.

## Errors

`StoreError` names the rule that failed. No error holds a licence id, a key, a user or device value, a URL or the database's message: a database failure is `Database { kind, code }`, with a coarse `DatabaseFailure` (`Connection`, `Timeout`, `UniqueViolation`, `Constraint`, `Decode`, `Migration`, `Other`) and the SQLSTATE or SQLite extended result code. `is_unique_violation()` is true only for a unique or primary-key violation; any other constraint failure is `Constraint`. Admin strings the store takes are refused before any SQL when empty, holding a control character, U+2028 or U+2029 (`InvalidText`), or longer than their limit (`TooLong`).

## Publications

`publication` holds `PublicationKind` (`Epub`, `Pdf`), `NewPublication` and `PublicationRecord`, and five methods of `Store`. `add_publication(new, &content_key, now)` checks the admin strings (`reference` and `media_type` up to 255 characters, `title` and `file_key` up to 2048), makes the id, a random UUID version 4, and writes the row; a reference another publication has is `PublicationReferenceTaken`. `publication(id)` and `publication_by_reference(reference)` read a record, `None` when there is none. `publication_content_key(id)` opens the Content Key, for the service only. `withdraw_publication(id, now)` locks the publication row (`SELECT … FOR UPDATE` on PostgreSQL, `BEGIN IMMEDIATE` on SQLite), the lock Issue takes, and sets `withdrawn_at` once: withdrawing again keeps the first time; an unknown id is `PublicationNotFound`. The Content Key is sealed under the current key-encryption key with AES-256-GCM, its associated data the bytes `lcp-store content-key v1`, a zero byte and the publication id, so a sealed key copied to another row does not open ([record 0022](../decisions/0022-storage-at-rest.md)). No record holds the Content Key, and the `Debug` of `NewPublication` and `PublicationRecord` shows neither the reference, the title nor the file key.

## Licences

Filled when built.

## Transitions

Filled when built.

## Purge and erasure

Filled when built.

## Lists, keys and readiness

Filled when built.

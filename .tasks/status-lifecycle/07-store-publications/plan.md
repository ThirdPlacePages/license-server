# 07: lcp-store: publications and the sealed Content Key

After: 03

## Goal

Fill `lcp_store::publication`: add a publication with its Content Key sealed under the key-encryption key, read it by id or reference, open its Content Key, and withdraw it under the row lock that Issue (08) also takes. Write record 0022, which fixes the sealed formats and associated data of the Content Key and of the licence material (08).

## Acceptance criteria

- AC6 (part): "The database holds no Content Key, User Key or encrypted licence value outside its sealed form, and a sealed value moved to another row does not open." Here: the Content Key.
- AC9: `NewPublication`, `PublicationRecord` and the errors show no key in `Debug` or messages.
- Proposal, Behaviour: "the Content Key and the licence's encrypted values are sealed at rest (record 0012)"; "a withdrawn publication issues no licence (record 0015)" (the withdrawal; the refusal is 08's).

## Specification

- Record 0012, Keys at rest: AES-256-GCM under the key-encryption key, a fresh 96-bit nonce per seal, the key ID stored beside the value; the publication id as associated data of its Content Key; the licence id and profile URI as associated data of the material; values under a retired key ID open with it.
- Record 0015, Admin API contract: Withdraw sets `withdrawn_at`, existing licences stay served; Issue and Withdraw both lock the publication row; repeating it changes nothing (architecture proposal, Resources and operations).
- Architecture proposal, Storage, Tables (`publications`) and Transaction boundaries (Withdraw).
- `lcp_crypto::seal` (`crates/lcp-crypto/src/seal.rs`): `KeyEncryptionKey::{seal, open}` take the associated data as bytes; the format is the caller's.
- No LSD or LCP behaviour.

## Files

Owns:
- `crates/lcp-store/src/publication.rs`: replace the one-line stub of 03
- `crates/lcp-store/tests/publications.rs`: create
- `docs/crates/lcp-store.md`: modify, the line under `## Publications` only
- `docs/decisions/0022-storage-at-rest.md`: create

Must not touch:
- `crates/lcp-store/{Cargo.toml,build.rs,migrations/**}`, `src/{lib,store,engine,options,schema,keys,error}.rs`, `tests/common/**`: section 03. A missing helper goes into `tests/publications.rs`.
- `src/license.rs`, `src/transition.rs`, `src/privacy.rs`, `src/admin.rs`: 08, 09, 10, 11.

## Steps

1. Read on the tip: `crates/lcp-store/src/{store,engine,keys,error}.rs`, `migrations/*/0001_schema.sql`, `tests/common/mod.rs`, `crates/lcp-crypto/src/{seal,secret,random}.rs`, record 0012 (Keys at rest), record 0015 (Admin API contract).
2. `docs/decisions/0022-storage-at-rest.md`, in the form of record 0014 (Context naming the unsupervised run in which the product owner role was delegated and what record 0012 leaves to the implementation; Sources with lcp-specs commit `812dd91d6b90087e657a5c94d04e6f16abd8873b` where LCP is cited). Decision:
   - **Associated data.** A Content Key: the ASCII bytes `lcp-store content-key v1`, a zero byte, then the publication id. Licence material: `lcp-store license-material v1`, a zero byte, the licence id, a zero byte, the profile URI. Neither an id nor a URI holds a zero byte, so the encoding is unambiguous; the label keeps a value of one kind from opening as the other.
   - **Plaintexts.** A Content Key: its 32 bytes. Licence material, version 1: the byte `0x01`, then `content_key`, `key_check`, the encrypted `email`, the encrypted `name`, each as `0x00` (absent) or `0x01`, a four-byte big-endian length and the bytes; `content_key` and `key_check` always present; nothing after. Any other plaintext is refused as corrupt.
   - **Keys.** New seals use the current key-encryption key; a value opens with the key its stored ID names, current or retired; an unknown ID is refused. Each value's nonce and key ID are columns beside it.
   - **In clear**, as record 0012 allows: the text hint, the hint and status URLs, `user.id` and any user field the operator asked to keep in clear, the profile and algorithm URIs, the publication link (href, type, title, length, hash), dates, rights, status, devices and events.
   - **Identifiers and times.** Publication ids are random UUIDs version 4 (RFC 9562 §5.4) from `lcp-crypto`'s generator; times are stored as whole Unix seconds, as they are written (record 0011).
   - **Schema.** A store opens only a database whose applied migrations are exactly its own; migrating is a separate, explicit call.
   - **Publication reference.** Unique; adding a second publication with the same reference is refused (`PublicationReferenceTaken`); what the admin API answers is Phase 5's.
   - **Withdraw.** Sets `withdrawn_at` once, under the publication row's lock; repeating it keeps the first time.
   - **Issue and withdrawal.** Issue locks the publication row, then answers a repeated `reference` (the existing licence, or a conflict) before it refuses a withdrawn publication: record 0015 makes a repeated Issue safe to retry after a lost response, and a retry that arrives after the withdrawal must still get the licence already sold. A new Issue for a withdrawn publication is refused (record 0015).
   - **Admin strings.** The store refuses, before any SQL, an empty value or one holding a control character (Unicode Cc), U+2028 or U+2029 (record 0010's rule for strings we sign, extended to every admin string the store keeps) in: a publication's `reference`, `media_type`, `title`, `file_key`; a licence's `reference`, `publication_id` and `user.id`; the user id given to erasure and to the licence list; and it refuses `reference`, `media_type`, ids and user ids over 255 characters and `title` and `file_key` over 2048. These are our limits (no specification sets one); a value refused is answered `InvalidText` or `TooLong` with the field's name.
   - **Reads.** A read of several statements runs in one read transaction (PostgreSQL `REPEATABLE READ READ ONLY`, SQLite a deferred `BEGIN`), so a licence, its material, events and devices come from one state.
   - Consequences: a dump without the key-encryption key opens no Content Key and no material; a value copied to another row or kind fails to open; rotating keys re-seals values (the command is a later task).
3. `src/publication.rs`, `//!` doc citing records 0012, 0015, 0022:
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq)] #[non_exhaustive] pub enum PublicationKind { Epub, Pdf }` with `pub fn as_str(self) -> &'static str` (`epub`, `pdf`; the `publications.kind` column). `#[derive(Clone, PartialEq, Eq)] pub struct NewPublication { pub reference: Option<String>, pub kind: PublicationKind, pub title: Option<String>, pub media_type: String, pub file_key: String, pub size: u64, pub sha256: [u8; 32] }`: rustdoc: `file_key` is where the protected file is kept, the caller's; `size` and `sha256` are the protected file's (the licence's `length` and `hash`, LCP-3.5-8, LCP-3.5-9). `Debug` shows `media_type` and `size`.
   - `#[derive(Clone, PartialEq, Eq)] pub struct PublicationRecord { pub id: String, pub reference: Option<String>, pub kind: PublicationKind, pub title: Option<String>, pub media_type: String, pub file_key: String, pub size: u64, pub sha256: [u8; 32], pub created_at: Timestamp, pub withdrawn_at: Option<Timestamp> }`; never the Content Key. `Debug` shows `id`, `kind`, `media_type`, `size`, `created_at`, `withdrawn_at`.
   - Private: `#[derive(sqlx::FromRow)] struct PublicationRow` with every column of `publications`; `fn to_record(row) -> Result<PublicationRecord, StoreError>` (`to_u64`, `time_from_i64`, `sha256` of 32 bytes else `CorruptValue { column: "publications.sha256" }`); `fn new_id() -> Result<String, StoreError>`: 16 bytes from `lcp_crypto::random::fill`, byte 6 `(b & 0x0f) | 0x40`, byte 8 `(b & 0x3f) | 0x80`, 8-4-4-4-12 lower-case hex (as `LicenseId::generate`; no indexing: use `split_at` or iterate); `pub(crate) fn content_key_ad(publication_id: &str) -> Vec<u8>`.
   - `impl Store`:
     - `pub async fn add_publication(&self, publication: NewPublication, content_key: &ContentKey, now: Timestamp) -> Result<PublicationRecord, StoreError>`: `check_text` on `reference` (`SHORT_TEXT`), `media_type` (`SHORT_TEXT`), `title` and `file_key` (`LONG_TEXT`); `new_id()`, `self.keys.seal(content_key.expose_secret(), &content_key_ad(&id))`, one `INSERT` with every column bound; a unique violation (`error::is_unique_violation`) → `PublicationReferenceTaken`.
     - `pub async fn publication(&self, id: &str) -> Result<Option<PublicationRecord>, StoreError>` and `pub async fn publication_by_reference(&self, reference: &str) -> Result<Option<PublicationRecord>, StoreError>` (through `on_pool!`; `check_text` on the argument).
     - `pub async fn publication_content_key(&self, id: &str) -> Result<ContentKey, StoreError>`: the row (`PublicationNotFound`), then `open_content_key`. Rustdoc: for the service only; the Content Key never leaves the server (record 0015).
     - `pub async fn withdraw_publication(&self, id: &str, now: Timestamp) -> Result<PublicationRecord, StoreError>`: `begin_write`, `lock_publication`, `PublicationNotFound` when absent; when `withdrawn_at` is `None`, `UPDATE publications SET withdrawn_at = $1 WHERE id = $2`; commit; the record after.
   - `pub(crate) async fn lock_publication(tx: &mut Tx, id: &str) -> Result<Option<PublicationRow>, StoreError>` (PostgreSQL text ends `FOR UPDATE`, chosen with `by_engine`; SQLite is already locked by `BEGIN IMMEDIATE`), `pub(crate) fn open_content_key(keys: &SealingKeys, row: &PublicationRow) -> Result<ContentKey, StoreError>` (a `SealedValue` from the three columns, `KeyId::new` of the stored ID else `CorruptValue`, nonce of 12 bytes else `CorruptValue`; `ContentKey::from_slice` on the opened bytes), and `pub(crate) fn is_withdrawn(row: &PublicationRow) -> bool`, all for 08. Make `PublicationRow` `pub(crate)` with `pub(crate)` fields.
4. `docs/crates/lcp-store.md`, `## Publications`: replace the line with the operations, what is sealed and how (record 0022), withdrawal and its lock, what is never returned.

## Tests

New, `crates/lcp-store/tests/publications.rs`, each on both engines (`on_both_engines!`):
- `add_and_read`: `add_publication` returns a record with a UUID v4 id (version nibble `4`, variant `8` to `b`), the values given and `created_at == now`; `publication(id)` and `publication_by_reference` return it; an unknown id and reference → `None`; `kind` round-trips for `Epub` and `Pdf`; `publication_content_key` gives the bytes of the key added.
- `reference_is_unique`: a second add with the same reference → `PublicationReferenceTaken`; without reference, two adds succeed.
- `admin_strings_refused`: a `reference` with `\n`, a `title` with U+2028, an empty `media_type`, a 256-character `reference` and a 2049-character `file_key` → `InvalidText` or `TooLong` naming the field, and no row added; `publication_by_reference` with a control character → `InvalidText`.
- `withdraw`: withdraw sets `withdrawn_at` to `now`; a second withdraw at a later time keeps the first; an unknown id → `PublicationNotFound`.
- `content_key_sealed_at_rest` (AC6): after adding a publication with a known Content Key, `database_contents()` holds none of `forms(content key)`, and does hold the publication's `file_key` text (the dump sees the rows).
- `moved_content_key_does_not_open` (AC6): two publications; through `raw()`, copy the first's `content_key_kek_id`, `content_key_nonce` and `content_key_sealed` into the second's row → `publication_content_key(second)` → `SealedValueDoesNotOpen`; the first still opens.
- `retired_key_opens`: a store opened with `SealingKeys::new(k2, vec![k1])` opens a key sealed by a store with `k1` current, and seals new ones under `k2` (the `content_key_kek_id` column); with `SealingKeys::new(k2, vec![])` the old one → `UnknownKeyId`.
- `concurrent_withdrawals`: eight `withdraw_publication` calls at once (tokio tasks over clones of the store) all succeed with the same `withdrawn_at`.
- `debug_redacts` (AC9): `Debug` of a `NewPublication` and of the record hold no `file_key`, reference or Content Key hex.

Run (affected only):
- `docker ps` first
- `cargo test -p lcp-store`

## Docs

- `docs/crates/lcp-store.md`: `## Publications`.
- `docs/decisions/0022-storage-at-rest.md`: created (sealing, identifiers, admin strings, the Issue order, reads).

## Flags

Public crate API change (`lcp_store::publication`). Cryptographic design: the associated data and plaintext formats of record 0022, within record 0012, written under the delegated product-owner role. Runs Docker.

## Manual checks

None.

## Notes

- `ContentKey` has no `Clone`; pass references. `expose_secret` gives the 32 bytes to seal; zeroise nothing yourself, `Zeroizing` does it on drop.
- SQLite needs no `FOR UPDATE`: `BEGIN IMMEDIATE` holds the database write lock for the whole transaction.

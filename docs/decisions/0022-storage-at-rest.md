# 0022: Storage at rest

- Status: Accepted
- Date: 2026-12-26

## Context

Record [0012](0012-cryptography-and-keys-at-rest.md), Keys at rest, seals each publication's Content Key and each licence's material under a key-encryption key with AES-256-GCM, binding them to the publication id or to the licence id and profile URI. It leaves to the implementation how those associated data and the sealed plaintexts are encoded, how a stored value names its key, what stays in clear, how ids and times are stored, and how the store treats the admin strings it keeps. Record [0015](0015-api-access-and-privacy.md) has Issue and Withdraw lock the publication row and makes a repeated Issue safe to retry, but does not order the repeated `reference` against the withdrawal. Decided during an unsupervised run in which the product owner role was delegated.

Documents that bear on it:

- [Record 0012](0012-cryptography-and-keys-at-rest.md), Keys at rest.
- [Record 0015](0015-api-access-and-privacy.md), Admin API contract: Withdraw and the repeated Issue.
- [Record 0010](0010-canonical-form-and-signing.md): the characters refused in what we sign.
- [Record 0011](0011-license-wire-format.md): dates to the second.
- [Architecture proposal](../architecture/architecture-proposal.md): Storage, Tables and Transaction boundaries.

## Decision

### Sealing

What a later tool needs to open a stored value without this code:

- **Algorithm.** AES-256-GCM under a 32-byte key-encryption key, with a fresh random 96-bit (12-byte) nonce per seal and the 128-bit (16-byte) tag appended to the ciphertext.
- **Columns.** A Content Key: `publications.content_key_kek_id` (the key ID), `content_key_nonce` (the 12-byte nonce) and `content_key_sealed` (ciphertext then tag: 48 bytes for the 32-byte key). Licence material, one row per licence and profile: `license_material.kek_id`, `nonce` and `sealed`, in the same layout, beside `profile` and `position`.
- **Key IDs.** 1 to 64 characters of `A-Z a-z 0-9 . _ -`, stored as text; they are not secret.
- **Associated data.** A Content Key: the ASCII bytes `lcp-store content-key v1`, a zero byte, then the UTF-8 bytes of `publications.id` as stored (a lower-case hyphenated UUID). Licence material: `lcp-store license-material v1`, a zero byte, the UTF-8 bytes of `licenses.id` as stored (a lower-case hyphenated UUID), a zero byte, `license_material.position` as ASCII decimal digits without leading zeros, a zero byte, then the UTF-8 bytes of `license_material.profile`. No id, position or URI holds a zero byte, so the encoding is unambiguous; the label keeps a value of one kind from opening as the other.
- **Position.** A licence's material rows have positions 0, 1, …: position 0 is the default profile, then come the other profiles in the order the server's profile set lists them. The position is in the associated data, so swapping two rows' positions, or their sealed values, makes them refuse to open instead of silently changing which profile is the default.
- **Plaintexts.** A Content Key: its 32 bytes. Licence material, version 1: the byte `0x01`, then `content_key`, `key_check`, the encrypted `email` and the encrypted `name`, each as `0x00` (absent) or `0x01`, a four-byte big-endian length and the bytes; `content_key` and `key_check` are always present; nothing follows. Any other plaintext is refused as corrupt.
- **Keys.** New seals use the current key-encryption key. A value opens with the key its stored ID names, current or retired; an unknown ID is refused.
- **In clear**, as record 0012 allows: the text hint, the hint and status URLs, `user.id` and any user field the operator asked to keep in clear, the profile and algorithm URIs, the publication link (href, type, title, length, hash), dates, rights, status, devices and events.

### Identifiers, times and schema

- Publication ids are random UUIDs version 4 ([RFC 9562](https://www.rfc-editor.org/rfc/rfc9562) §5.4) from `lcp-crypto`'s generator.
- Times are stored as whole Unix seconds, as they are written (record 0011).
- A store opens only a database whose applied migrations are exactly its own; migrating is a separate, explicit call.

### Publications

- **Reference.** A publication's `reference` is unique: adding a second publication with the same reference is refused (`PublicationReferenceTaken`). What the admin API answers is left to the API.
- **Withdraw.** Sets `withdrawn_at` once, under the publication row's lock; repeating it keeps the first time.
- **Issue and withdrawal.** Issue locks the publication row, then answers a repeated `reference` (the existing licence, or a conflict) before it refuses a withdrawn publication: record 0015 makes a repeated Issue safe to retry after a lost response, and a retry that arrives after the withdrawal must still get the licence already sold. A new Issue for a withdrawn publication is refused (record 0015).
- **Publication link.** A new Issue is refused (`PublicationMismatch`) when the request's publication link does not carry the publication row's media type, size as `length` and SHA-256 as `hash`: the licence carries and signs those values for the protected file (LCP §3.5), and the row holds that file's. The `href` and `title` are the caller's.

### Text comparison

Text keys compare as bytes on both engines: SQLite's default `BINARY` collation, and `COLLATE "C"` on every text column of the PostgreSQL schema, so an id, reference or user id matches only itself and ids sort in one order whatever the database's locale, which keeps paging and the lock order of record 0023 the same on both.

### Admin strings

The store refuses, before any SQL, an empty value or one holding a control character (Unicode Cc), U+2028 or U+2029 (record 0010's rule for strings we sign, extended to every admin string the store keeps) in: a publication's `reference`, `media_type`, `title` and `file_key`; a licence's `reference`, `publication_id` and `user.id`; and the user id given to erasure and to the licence list. It refuses `reference`, `media_type`, ids and user ids over 255 characters, and `title` and `file_key` over 2048. These limits are ours; no specification sets one. A refused value is answered `InvalidText` or `TooLong` with the field's name. An importer must know that a title with a line break is refused, not altered.

### Reads

A read of several statements runs in one read transaction (PostgreSQL `REPEATABLE READ READ ONLY`, SQLite a deferred `BEGIN`), so a licence, its material, events and devices come from one state.

## Consequences

- A dump of the database without the key-encryption key opens no Content Key and no licence material.
- A sealed value copied to another row, another position or a column of the other kind does not open.
- A tool with the key-encryption key and this record can open every stored value.
- Rotating keys re-seals the stored values, a batch at a time; the operator command that does it is the service's.
- An Issue retried after a withdrawal still returns the licence it sold.
- An operator reference, title or file key with a line break or control character is refused at the store, even when it arrives by a path that does not sign it.

## Sources

All read on 2026-12-26: the documents linked above (this repository, MIT); [RFC 9562](https://www.rfc-editor.org/rfc/rfc9562) §5.4; [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3.5 (`type`, `length`, `hash` of the publication link), lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

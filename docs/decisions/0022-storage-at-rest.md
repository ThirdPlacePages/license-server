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

- **Associated data.** A Content Key: the ASCII bytes `lcp-store content-key v1`, a zero byte, then the publication id. Licence material: `lcp-store license-material v1`, a zero byte, the licence id, a zero byte, the profile URI. Neither an id nor a URI holds a zero byte, so the encoding is unambiguous; the label keeps a value of one kind from opening as the other.
- **Plaintexts.** A Content Key: its 32 bytes. Licence material, version 1: the byte `0x01`, then `content_key`, `key_check`, the encrypted `email` and the encrypted `name`, each as `0x00` (absent) or `0x01`, a four-byte big-endian length and the bytes; `content_key` and `key_check` are always present; nothing follows. Any other plaintext is refused as corrupt.
- **Keys.** New seals use the current key-encryption key. A value opens with the key its stored ID names, current or retired; an unknown ID is refused. Each value's nonce and key ID are columns beside it.
- **In clear**, as record 0012 allows: the text hint, the hint and status URLs, `user.id` and any user field the operator asked to keep in clear, the profile and algorithm URIs, the publication link (href, type, title, length, hash), dates, rights, status, devices and events.

### Identifiers, times and schema

- Publication ids are random UUIDs version 4 ([RFC 9562](https://www.rfc-editor.org/rfc/rfc9562) §5.4) from `lcp-crypto`'s generator.
- Times are stored as whole Unix seconds, as they are written (record 0011).
- A store opens only a database whose applied migrations are exactly its own; migrating is a separate, explicit call.

### Publications

- **Reference.** A publication's `reference` is unique: adding a second publication with the same reference is refused (`PublicationReferenceTaken`). What the admin API answers is left to the API.
- **Withdraw.** Sets `withdrawn_at` once, under the publication row's lock; repeating it keeps the first time.
- **Issue and withdrawal.** Issue locks the publication row, then answers a repeated `reference` (the existing licence, or a conflict) before it refuses a withdrawn publication: record 0015 makes a repeated Issue safe to retry after a lost response, and a retry that arrives after the withdrawal must still get the licence already sold. A new Issue for a withdrawn publication is refused (record 0015).

### Admin strings

The store refuses, before any SQL, an empty value or one holding a control character (Unicode Cc), U+2028 or U+2029 (record 0010's rule for strings we sign, extended to every admin string the store keeps) in: a publication's `reference`, `media_type`, `title` and `file_key`; a licence's `reference`, `publication_id` and `user.id`; and the user id given to erasure and to the licence list. It refuses `reference`, `media_type`, ids and user ids over 255 characters, and `title` and `file_key` over 2048. These limits are ours; no specification sets one. A refused value is answered `InvalidText` or `TooLong` with the field's name.

### Reads

A read of several statements runs in one read transaction (PostgreSQL `REPEATABLE READ READ ONLY`, SQLite a deferred `BEGIN`), so a licence, its material, events and devices come from one state.

## Consequences

- A dump of the database without the key-encryption key opens no Content Key and no licence material.
- A sealed value copied to another row, or to a column of the other kind, does not open.
- Rotating keys re-seals values; the command that does it is a later change.
- An Issue retried after a withdrawal still returns the licence it sold.
- An operator reference, title or file key with a line break or control character is refused at the store, even when it arrives by a path that does not sign it.

## Sources

All read on 2026-12-26: the documents linked above (this repository, MIT); [RFC 9562](https://www.rfc-editor.org/rfc/rfc9562) §5.4; [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3.5 (`length`, `hash` of the publication link), lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

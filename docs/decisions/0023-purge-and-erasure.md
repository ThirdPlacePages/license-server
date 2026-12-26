# 0023: Purge and erasure

- Status: Accepted
- Date: 2026-12-26

## Context

Record [0015](0015-api-access-and-privacy.md), Device data, has device data deleted once a retention period has passed since the licence ended, and the architecture proposal makes the deletion of a user's data a service operation. They leave open which events go, what the Status Document and the licence say afterwards, what happens to a licence that has not ended, how deleted values leave the database files, and in what order transactions that lock several licences take their locks. Decided during an unsupervised run in which the product owner role was delegated to the agent; no decision here was taken by the product owner.

Documents that bear on it:

- [Record 0015](0015-api-access-and-privacy.md), Device data and Consequences.
- [Record 0021](0021-lifecycle-details.md), Time: when a licence ended, and timestamps that move strictly forward.
- [Record 0022](0022-storage-at-rest.md): the sealed material and the admin strings.
- [Record 0014](0014-status-lifecycle.md): `updated.status` of an expired licence (OD-52).
- [Architecture proposal, Personal data](../architecture/architecture-proposal.md#personal-data) and [LSD analysis, Personal data](../specifications/lsd-analysis.md#personal-data).

## Decision

### Purge

- The purge deletes every `devices` row and every `events` row of each licence that ended at least the period ago: its end plus the period is not after now. The end is that of record 0021: when the licence became `returned`, `revoked` or `cancelled` (its `ended_at`, else the last change of its status), or its `rights.end` when it is stored `ready` or `active` and that end has passed.
- All the licence's events go, not only those that carry a device: record 0015 has a revoked licence's Status Document list no events after the purge, and an event without a device still dates the reader's use.
- Only the licences that still have a device or an event are selected and locked, so each purge walks the licences it changes, not every licence that ever ended.
- The licences, their material and their user fields stay.
- On each licence that lost a row, `updated.status` moves strictly forward, to the later of now and one second after its stored value, and `version` rises, as the Status Document changed (LSD-2.4-2; record 0021, Time). An expired licence reports the later of this stored time and its `rights.end` as `updated.status` (record 0021, Time).
- The period is an argument of the store, in whole seconds and not negative; its default of 30 days is the service's setting.

### Erasure of a user

For every licence whose `user.id` is the given id, ended or running, in one transaction:

- its devices and events are deleted;
- `user.id`, `user.email` and `user.name` are cleared, values in clear and encrypted ones, and its material is sealed again without the encrypted fields;
- `updated` moves strictly forward, to the later of now and one second after `updated` else `issued`, so that a client sees a changed licence (LSD §3.2), and `updated.status` moves strictly forward and `version` rises (LSD-2.4-2; record 0021, Time).

A running licence is cleared too. LCP §3.7 makes `user` optional (LCP-3.7-1) and each of its fields optional or only recommended (LCP-3.7-2 to LCP-3.7-4), and the licence still opens: the User Key comes from the user's passphrase, not from these fields, and the material keeps the encrypted Content Key and key check. So a running loan or purchase keeps working after erasure, and the fresh licences served for it carry no user. Waiting for the licence to end would keep a purchaser's data for as long as the purchase lasts, which is for ever unless revoked.

The result counts the licences cleared, the devices and the events, and holds no id.

- **What stays.** `reference` and `text_hint` stay: they are the operator's strings, which the store neither parses nor can tell from personal data. The operator puts no personal data in them.
- **No `user.id`.** Erasure finds licences by `user.id` only. A licence issued without one has no user to erase by: its e-mail and name, if any, stay, and erasure cannot reach them.

### Timestamps

Wherever purge or erasure changes what a licence or its Status Document says, the timestamp it moves follows record 0021's strict rule: one second past the stored value at least, not merely the later of now and that value, so a client comparing timestamps sees the change even within the second of the last one or with the server clock behind.

### Storage

Purge and erasure delete rows. On SQLite `secure_delete` is on, so freed space is overwritten, and each operation ends, after its commit, with `PRAGMA wal_checkpoint(TRUNCATE)`, so the deleted values leave the WAL file too: tests show an erased user's id, e-mail and name and a purged or erased device's id and name gone from the database files. A checkpoint that fails, or that cannot truncate the WAL because a reader still holds an older snapshot, does not undo or fail the committed deletion: the result says so (`wal_pending`), and the next purge, erasure or checkpoint removes the values.

PostgreSQL keeps dead rows until they are vacuumed, which the operator schedules. Its write-ahead log, WAL archives, streaming replicas' files, base backups and dumps also keep the deleted values until the operator's own retention of each removes them; the store cannot reach them.

### Lock order

A transaction that locks several rows selects them in ascending id order, with `SELECT … ORDER BY id FOR UPDATE` on PostgreSQL, before it deletes or writes: purge and erasure lock licence rows; re-sealing locks its batch of publication rows, then its batch of licence rows. A transition locks one licence row; Issue and Withdraw lock one publication row, and no licence row is locked before it. Every transaction that locks publication rows locks them before any licence row, so no two transactions wait on each other in a cycle. On SQLite `BEGIN IMMEDIATE` serialises every write. On both engines a lock wait is bounded by the store's lock timeout (PostgreSQL `lock_timeout`, SQLite busy timeout), after which the transaction fails with a timeout and writes nothing.

## Consequences

- Erasing a user leaves the user's running loans and purchases readable, without user fields; the licence a client fetches afterwards names no user.
- The Status Document of a purged licence has no `events`.
- A purchase never ends unless revoked, so its device data stays until its user is erased.
- Erasing a user removes the devices of a running loan, so that loan can register up to the cap again.
- A client fetching a cleared licence gets one with no user and a later `updated`.
- A purged expired licence's Status Document shows the purge in `updated.status`, which is the later of the stored time and `rights.end`.
- On PostgreSQL the deleted values stay on disk until vacuum, and in WAL archives, replicas and backups until the operator's retention of each.
- On SQLite a reader that holds a long snapshot can leave deleted values in the WAL until the next checkpoint; the result reports it.
- Erasure empties the cache of renderings of the process that erases only. A rendering naming the user that another process holds, such as another instance or an `lcp` command, or that a render racing the erasure caches, stays in that process's memory until it is evicted or the process ends. It is never served, as the licence's raised `version` no longer matches it.

## Sources

All read on 2026-12-26: the documents linked above (this repository, MIT); [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §2.4, §2.7, §3.2, Revision 5, and [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3.7, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; [SQLite `wal_checkpoint`](https://www.sqlite.org/pragma.html#pragma_wal_checkpoint).

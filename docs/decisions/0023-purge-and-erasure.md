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
- The licences, their material and their user fields stay.
- On each licence that lost a row, `updated.status` moves strictly forward, to the later of now and one second after its stored value, and `version` rises, as the Status Document changed (LSD-2.4-2; record 0021, Time). An expired licence reports the later of this stored time and its `rights.end` as `updated.status` (record 0021, Time).
- The period is an argument of the store, in whole seconds and not negative; its default of 30 days is the service's setting.

### Erasure of a user

For every licence whose `user.id` is the given id, in one transaction:

- its devices and events are deleted;
- when the licence has ended at the time of the call (its status is neither `ready` nor `active`), `user.id`, `user.email` and `user.name` are cleared, values in clear and encrypted ones, its material is sealed again without the encrypted fields, and `updated` moves strictly forward, to the later of now and one second after `updated` else `issued`, so that a client sees a changed licence (LSD §3.2);
- every licence it changes, cleared or only stripped of devices and events, has `updated.status` moved strictly forward and `version` raised (LSD-2.4-2; record 0021, Time).

A licence that has not ended keeps its user fields, which the fresh licences served for it still need (record 0012). The result counts the licences, the cleared licences, the devices and the events, and holds no id.

### Timestamps

Wherever purge or erasure changes what a licence or its Status Document says, the timestamp it moves follows record 0021's strict rule: one second past the stored value at least, not merely the later of now and that value, so a client comparing timestamps sees the change even within the second of the last one or with the server clock behind.

### Storage

Purge and erasure delete rows. On SQLite `secure_delete` is on, so freed space is overwritten, and each operation ends with `PRAGMA wal_checkpoint(TRUNCATE)`, so the deleted values leave the WAL file too: a test shows an erased device id gone from the database files. PostgreSQL keeps dead rows until they are vacuumed, which the operator schedules.

### Lock order

A transaction that locks several licence rows (purge, erasure, and re-sealing) selects them in ascending id order, with `SELECT … ORDER BY id FOR UPDATE` on PostgreSQL, before it deletes or writes. A transition locks one licence row; Issue and Withdraw lock one publication row, and no licence row is locked before it. So no two transactions wait on each other in a cycle. On SQLite `BEGIN IMMEDIATE` serialises every write.

## Consequences

- An operator who must erase a user with a running loan revokes or returns it first; until then the licence keeps the user's fields.
- The Status Document of a purged licence has no `events`.
- A purchase never ends unless revoked, so its device data stays until its user is erased.
- Erasing a user removes the devices of a running loan, so that loan can register up to the cap again.
- A client fetching a cleared licence gets one with no user and a later `updated`.
- On PostgreSQL the deleted values stay on disk until vacuum.

## Sources

All read on 2026-12-26: the documents linked above (this repository, MIT); [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §2.4, §2.7, §3.2, Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

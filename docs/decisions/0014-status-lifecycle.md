# 0014: Status lifecycle and Status Document

- Status: Accepted
- Date: 2026-12-25

## Context

LSD §2 and §3 define statuses and interactions but leave open what ends `ready`, which timestamps move, how far a renewal goes, which failures answer which case, which links are offered, and how several profiles are offered (LSD analysis, Ambiguities and Transitions). The architecture review found that a stored `active` licence whose end has passed could pass a transition, and that SQLite serialises every transition. Decided during an unsupervised run in which the product owner role was delegated; each takes the recommended option of the open decisions.

Documents that bear on it:

- [LSD analysis](../specifications/lsd-analysis.md#ambiguities): AMB-LSD-1 to AMB-LSD-14, Failures, Concurrency, Clock and timestamps.
- [Architecture proposal](../architecture/architecture-proposal.md#transaction-boundaries): transactions and derived expiry; [Reader-facing side](../architecture/architecture-proposal.md#reader-facing-side).
- [Observation document](../implementation/observed-lcp-server.md#obs-25-return): OBS-25 and the other status observations.
- [Open decisions](../implementation/open-decisions.md): OD-41 to OD-54, OD-57, OD-58, OD-61, OD-69, OD-70.

## Decision

### Statuses and time

- A licence is issued `ready`, since every Status Document offers `register` while registration can succeed; it becomes `active` only by a registration (LSD-3.3-18). A licence issued with no `register` link offered would be issued `active` (LSD-2.3-4); the first version offers it always (OD-41, AMB-LSD-2).
- Expiry is derived, never stored: a `ready` or `active` licence whose `rights_end` has passed is `expired` (LSD-2.3-8).
- Every transition function of `lcp-license` takes the current time and acts on the derived status. Register, renew and return on a licence stored `active` whose end has passed are refused as on an `expired` one.
- `updated.license` is the licence's `updated`, else `issued`, written in the same form and to the second (LSD-2.4-1) (OD-42, AMB-LSD-3).
- `updated.status` is the time of the last stored change; once a licence has expired, it is its `rights_end` (LSD-2.4-2) (OD-52).

### Transitions (OD-44 to OD-51)

| From (derived) | Register | Renew | Return | Revoke (admin) | Cancel (admin) |
| --- | --- | --- | --- | --- | --- |
| `ready` | `active` | loan: new end, stays `ready` | `cancelled` (LSD-3.4-10) | `cancelled` | `cancelled` |
| `active` | stays `active`; a new device is added | loan: new end | loan: `returned`, end set to now (LSD-3.4-7) | `revoked` | `409` |
| `expired` | 400 `registration` | 400 `renew` | 403 `return/expired` | `409` | `409` |
| `returned` | 400 `registration` | 400 `renew` | 403 `return/already` | `409` | `409` |
| `cancelled` | 400 `registration` | 400 `renew` | 403 `return/already` | `409` | `409` |
| `revoked` | 400 `registration` | 400 `renew` | 400 `return` | no change, success | `409` |

- Renewal without `end` adds the renewal period to the current end, capped at the maximum end, never moving it earlier (LSD-3.5-1, LSD-3.5-11) (OD-44, AMB-LSD-5).
- Renewal with `end`: 403 `renew/date` when it is in the past or not after the current end; an `end` beyond the maximum is capped at the maximum, without error (LSD-3.5-19) (OD-45, AMB-LSD-6). The admin renew may exceed the maximum when the operator asks.
- An expired loan is never renewed; the User borrows again (OD-46, AMB-LSD-7).
- A purchase offers neither return nor renew; both are refused on it as when the link is absent, with 400 of the interaction's type (OD-47, AMB-LSD-8).
- Revoke gives `cancelled` from `ready` and `revoked` from `active` (LSD-2.3-5, LSD-2.3-7) (OD-48, AMB-LSD-9).
- Return of a never-registered loan cancels it (LSD-3.4-10) (OD-49).
- The codes above are AMB-LSD-10's mapping; an unknown licence on retrieval is 404 `about:blank`, and on an interaction 404 with that interaction's type (OD-50).
- Renew is allowed from `ready` and `active`, status unchanged; cancel only from `ready` (LSD-2.3-7); `revoked`, `returned`, `cancelled` and `expired` never change (OD-51).
- Each interaction that changes the licence writes one event, oldest first in `events` (LSD-2.7-2, AMB-LSD-14); a repeated registration of a known device adds none.

### Requests (OD-69, OD-70)

- Return and renew are accepted without `id` and without `name`, which LSD makes optional (LSD-3.4-5, LSD-3.4-6, LSD-3.5-7, LSD-3.5-8); the event carries only what was sent. Register still requires both (LSD-3.3-12, LSD-3.3-13) (OD-69).
- `id` and `name` are at most 255 characters once decoded; a longer one, a parameter given twice, or a control character or line break in either is refused with 400 of the interaction's type. A body over 4 KiB gets 413 and a query over 8 KiB gets 414. A refused request changes nothing (OD-70, AMB-LSD-12).

### Status Document content (OD-43, OD-53, OD-54, OD-61)

- `potential_rights.end` is the latest end a renewal can grant, the loan's maximum end; it is omitted when no renewal is possible: on a purchase, and on a loan whose status offers no `renew` (LSD-2.6-2) (OD-43, AMB-LSD-4).
- Links offered: `license` always (LSD-2.5-8); `register` in `ready` and `active`; `renew` and `return` on a loan in `ready` and `active`, `renew` only while the current end is before the maximum; typed with the Status Document media type (OD-53, AMB-LSD-11).
- Query values: `end` is accepted as a date-time with `Z` or an offset with or without a colon, and a space in it is read as `+`; an empty value of any parameter is treated as absent (LSD-3.5-9) (OD-54, AMB-LSD-12).
- `message`, Problem Details `title` and `detail` are in English only; the text is kept in one place per string so a language can be added (LSD-2.2-4, LSD-3.1-3) (OD-61).

### Profiles (OD-57, OD-58)

- The default legacy profile is a setting, by default the basic profile; every licence is issued in it, and the Issue request names no profile.
- The basic profile is for test only (LCP §6.1), so it is issued only when the setting `allow_test_profile`, off by default, is on. With it off, a server or command whose default profile is the basic profile refuses to start, saying which setting to change (OD-71).
- With one enabled profile, the Status Document has one `license` link, to `/licenses/{license_id}`.
- When a second profile is enabled, that link comes first with its `profile`, followed by one `license` link per further enabled profile for which the licence has material, each with its `profile` and the URL `/licenses/{license_id}?profile=<URI>` (LSD-3.2-3, NOTE-PU-1, NOTE-PU-2) (OD-57, AMB-LSD-1). The route and those links are built with the second profile (OD-58).
- An experimental profile is never the default and never the first link ([record 0015](0015-api-access-and-privacy.md)).

### Concurrency

- Each transition is one transaction that locks the licence row, computes the transition from the record and the current time, writes the row with `version + 1`, and inserts the event and the device.
- PostgreSQL locks with `SELECT … FOR UPDATE`. SQLite opens the transaction with `BEGIN IMMEDIATE` (through `sqlx`'s `Connection::begin_with`), runs in WAL mode, and waits on a busy timeout, default 5 seconds, a setting.

## Consequences

- A loan stays `ready` until a device registers; the operator can extend an unopened loan.
- Retries of a renewal without `end` each add a period, bounded by the maximum, which is visible to readers in `potential_rights.end`.
- A caller asking too long gets less, without an error.
- Apps show no button that must fail, and can tell "already returned" and "expired" from a fault.
- Kotlin's `end=` and Swift's `+0000` work.
- Anyone holding the licence can cancel an unopened loan by returning it.
- Inference: Swift drops an event without `id` or `name`, so a return or renewal sent without them does not show there (LSD analysis, Reading apps). An app that sends longer values than the limits is refused.
- Departs from the two SHOULD rows on languages until a language is added.
- On SQLite, transitions run one at a time.

## Sources

All read on 2026-12-25: the four documents linked above (this repository, MIT); [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §2, §3, Revision 5, and [LCP Profile Upgrade 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md), Revision 1, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

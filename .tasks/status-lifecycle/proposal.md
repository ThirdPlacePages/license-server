# Status lifecycle and storage (Phase 4)

## Problem

A licence can be issued and rendered but has no life after that: nothing registers a device, renews, returns or revokes it, renders its Status Document or keeps any of it ([`.tasks/drm/idea.md`](../drm/idea.md), Phase 4; record [0014](../../docs/decisions/0014-status-lifecycle.md)).

## Goal

`lcp-license` applies every lifecycle transition of record 0014 and renders the Status Document; `lcp-store` keeps publications, licences, devices and events in PostgreSQL or SQLite, one transaction per transition.

## Who and where

| Who | What changes for them |
|---|---|
| Embedding application | Can run the whole LSD lifecycle through a Rust API, with our storage or its own. |
| Agents on later tasks | Put HTTP and command lines over settled operations. |
| Operators, later | Loans survive restarts; device data is purged on time. |

Surfaces: crate API, database schema, docs.

## Behaviour

- Each transition of record 0014's table is a pure function of the record, the request and the current time: it gives the new record and the event, or the refusal with its LSD problem type.
- Interaction values (`id`, `name`, `end`) are checked by the library as record 0014, Requests, says.
- The Status Document is rendered from the record as record 0014, Status Document content, says, with the links the status offers.
- Each transition is one database transaction that locks the licence row; concurrent requests never lose an update (record 0014, Concurrency).
- Records hold no User Key; the Content Key and the licence's encrypted values are sealed at rest (record [0012](../../docs/decisions/0012-cryptography-and-keys-at-rest.md)).
- Device data is purged after the retention period and a user's data can be erased (record [0015](../../docs/decisions/0015-api-access-and-privacy.md)).
- A repeated operator `reference` returns the first licence; a withdrawn publication issues no licence (record 0015).
- Sensitive values never appear in errors, `Debug` output or logs.

## Protocol and compatibility

| Specification section | What it requires here | Verified against |
|---|---|---|
| LSD 1.0 §2 Status Document | Members, statuses, `updated`, `links`, `events`, `potential_rights`. | Readium LSD JSON Schema, every status. |
| LSD 1.0 §3 Interactions | Register, renew, return rules and problem types. | Readium error cases; observed server behaviour recorded in the research (OBS-20 to OBS-29) where record 0014 follows it. |

## Scope

In:

- `lcp-license`: transitions, interaction values, Status Document rendering, revoke and cancel
- `lcp-store`: schema, migrations for both engines, publications, licences, material, devices, events, purge, erasure, transactions
- Sealing of stored keys and licence material

Out:

- HTTP routes, rate limits, the trusted proxy, authentication: Phase 5.
- Publication files on disk, the service that joins cryptography, storage and rendering, the CLI: Phase 5.
- Second profile links and `?profile=` (OD-58): with the second profile.
- Trying the lifecycle in a reading app: needs a person.

## Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | Records 0012, 0014 and 0015 decide the transitions, content, concurrency, sealing and privacy rules. | Settled there. |
| D2 | `lcp-store` takes no decision of its own: it loads, locks, calls the pure function and writes. | One place for the rules. |
| D3 | SQLite and PostgreSQL run the same tests. | Record 0014, Concurrency; AGENTS.md, Definition of done. |

## Constraints

- Tests run against a real PostgreSQL (Testcontainers) and SQLite files, never a mock.
- Queries are parameterised; input never reaches SQL text.
- Clean room: record 0016. No `.go` file is opened.

## Acceptance criteria

- AC1 Every cell of record 0014's transition table has a test, including a loan whose end has passed while stored `active`.
- AC2 A Status Document in each status validates against the Readium schema and offers exactly the links of record 0014.
- AC3 A registration over the cap is refused; registering a known device again adds no event.
- AC4 Concurrent transitions on one licence, and two concurrent issues with one `reference`, leave consistent rows and events on both engines.
- AC5 After the store is reopened, a record renders the same licence bytes as before.
- AC6 The database holds no Content Key, User Key or encrypted licence value outside its sealed form, and a sealed value moved to another row does not open.
- AC7 Purge removes device data only of licences ended longer than the period, and erasure removes a user's data.
- AC8 Migrations run on an empty database of each engine, and a database not at the current schema is refused with a typed error.
- AC9 No licence id, user data or key appears in `Debug` output or errors.

## Open questions

None.

# Review: Status lifecycle and storage

Tip reviewed: b9533b8.

## 04-lifecycle-transitions

Verdict: approve with minor suggestions; no path extends a loan past its maximum, revives an ended licence, passes the device cap or moves a timestamp back.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 04.1 | Nit | `beyond_maximum` is a public bool on the `RenewRequest` that reader routes build (`transition.rs:22-30`): make the provider's renewal past the maximum its own function. | rejected: the one reader call site builds the request from a query that has no such field |
| 04.2 | Nit | No transition is tested at the instant `rights.end == now` (`tests/transition.rs`): add a boundary test. | fixed in c02a269 |
| 04.3 | Nit | `debug_redacts` does not check the sample user's id, email and name. | fixed in c02a269 |
| 04.4 | Nit | Unneeded `//` comments at `transition.rs:223, 231`. | fixed in c02a269 |
| 04.5 | Note for 10 | Erasing a user resets the device count of a running loan (record 0023): settle there. | decided by the delegated role: the reset is accepted and record 0023 says so |

## 01-lifecycle-model

Verdict: approve with minor suggestions; `status_updated_at` breaks record 0021's own rule that timestamps never move back.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 01.1 | Should fix | `status_updated_at` returns `rights.end` for an expired licence even when a later change is stored (`lifecycle.rs:43-48`): take the later of the two; record 0021 and 0023 say so. | fixed in c02a269 |
| 01.2 | Nit | `Refusal::Conflict`'s message names only the status, but it also answers a reused `reference`. | fixed in c02a269 |
| 01.3 | Nit | Line comments at `lifecycle.rs:273, 308` and `tests/lifecycle_common/mod.rs:20`. | fixed in c02a269 |
| 01.4 | Nit | What a repeated `reference` returns after erasure is undocumented and untested. | fixed in c02a269 |
| 01.5 | Nit | `LicenseKind::Purchase` rustdoc says it never has an end, but revoke and cancel give it one. | fixed in c02a269 |
| 01.6 | Nit | `Transition` can represent an event without a change. | rejected: only the pure functions build it, and their tests cover the no-op revoke |
| 01.7 | Nit | `ClientValue` accepts Unicode format characters such as U+202E. | rejected: record 0014 fixes the rule; no protocol issue |
| 01.8 | Nit | Record 0021's renew check 4 names a case check 2 already refused. | fixed in c02a269 |

## 05-interaction-values, 06-status-document

Verdict: approve with minor suggestions.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 06.1 | PO decision | Nothing bounds a loan's `renew` events: a client can renew by one second at a time up to the maximum, and every event is served. | decided by the delegated role: a reader's `end` under one hour after the current end is refused with `renew/date`, unless it reaches the maximum; in c02a269 |
| 06.2 | Should fix | `StatusSettings::base_url` is unchecked; a query or fragment publishes unusable links. | fixed in c02a269 |
| 06.3 | Nit | Nothing ties the licence's `status` URL to the Status Document's base. | rejected here: the service of Phase 5 builds both from one base |
| 05.4 | Nit | `QueryRefusal::Invalid` does not say which rule failed. | rejected: no consumer yet |
| 05.5 | Nit | A comment explains a fallback in `interaction.rs:56-58`. | fixed in c02a269 |
| 05.6 | Nit | An unencoded `&` in a name is neither tested nor noted in record 0021. | fixed in c02a269 |
| 05.7 | Nit | No test reads a rendered templated link back through `parse_query`. | fixed in c02a269 |
| 05.8 | Nit | The "Errors." paragraph of `docs/crates/lcp-license.md` names neither `QueryRefusal` nor `StatusError`. | fixed in c02a269 |

## 08-store-licences

Verdict: request changes; the unique-violation fallback is never exercised.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 08.1 | Should fix | No test reaches the unique-index path of a repeated `reference` (`license.rs:722-730`): add a deterministic PostgreSQL test. | fixed in a2c7c40 |
| 08.2 | Should fix | Issue signs `request.publication` without checking it against the locked publication row (`license.rs:763-794`). | fixed in a2c7c40 |
| 08.3 | Should fix | No test has more than one material: order and the profile in the associated data are unproven. | fixed in a2c7c40 |
| 08.4 | Nit | The material's `position` is not bound by its associated data, and the first material is the default profile. | fixed in a2c7c40 |
| 08.5 | Nit | Three stale `#[allow(dead_code)]` in `license.rs`. | fixed in a2c7c40 |
| 08.6 | Nit | `update_license` writes only some columns and does not check the version step. | rejected: its callers are in this crate, change only those columns, and tests read each change back |

## 09-store-transitions

Verdict: request changes; locking is correct on both engines, but lock waits and the concurrency tests need work.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 09.1 | Should fix | `now` is read before the lock is taken (`transition.rs:209-224`). | rejected: `now` is when the request arrived, the wait is bounded by 09.3, and a store clock would change every signature |
| 09.2 | Should fix | A lock timeout is `DatabaseFailure::Other`: map it to `Timeout`. | fixed in a2c7c40 |
| 09.3 | Should fix | PostgreSQL has no `lock_timeout`, so a row lock is waited for without limit. | fixed in a2c7c40 |
| 09.4 | Should fix | Nothing forces the concurrent tests to overlap. | fixed in a2c7c40 |
| 09.5 | Nit | A failing rollback replaces `LicenseNotFound` or `Refused`. | fixed in a2c7c40 |
| 09.6 | Nit | Stale `#[allow(dead_code)]` (same as 08.5). | fixed in a2c7c40 |
| 09.7 | Nit | Repeated known-device registrations each move `status_updated`; not documented. | fixed in a2c7c40 |
| 09.8 | Nit | Two queries under the lock where one would do. | fixed in a2c7c40 |

## 02-test-postgres, 03-store-foundation

Verdict: request changes (small); the two migrations agree column for column.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 03.1 | Should fix | PostgreSQL lock waits have no limit, and a lock timeout on either engine is `Other` (same as 09.2, 09.3). | fixed in a2c7c40 |
| 03.2 | Should fix | `#[allow(dead_code)]` on `mod engine` and on `SealingKeys::seal` and `open` are stale. | fixed in a2c7c40 |
| 03.3 | Should fix | The filters `docs/testing.md` gives for a run without Docker skip most Docker-free tests. | fixed in a2c7c40 |
| 03.4 | Nit | `max_connections: 0` hangs for 30 s and then reports a timeout. | fixed in a2c7c40 |
| 03.5 | Nit | A database migrated by another build reports `Database { Migration }` instead of `SchemaNotCurrent`. | fixed in a2c7c40 |
| 03.6 | Nit | The schema check would count down migrations. | fixed in a2c7c40 |
| 03.7 | Nit | PostgreSQL text keys take the database's collation; SQLite compares bytes. | fixed in a2c7c40 |
| 03.8 | Nit | The `user_name` state constraint is untested. | fixed in a2c7c40 |
| 02.9 | Nit | The image tag `17-alpine` floats. | rejected: the tests need PostgreSQL 17, not a patch release, and a pin would go stale |

## 07-store-publications

Verdict: approve with minor suggestions.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 07.1 | Should fix | Record 0022 omits what a later tool needs to open stored values: columns, tag, nonce length, key-ID grammar, exact id bytes in the associated data. | fixed in a2c7c40 |
| 07.2 | Should fix | The `CorruptValue` branches of `open_content_key` are untested. | fixed in a2c7c40 |
| 07.3 | Nit | `WITHDRAW` has no `withdrawn_at IS NULL` condition. | fixed in a2c7c40 |
| 07.4 | Nit | `withdraw_publication` commits before turning the row into a record. | fixed in a2c7c40 |
| 07.5 | Nit | The publication id generator duplicates `LicenseId::generate`. | rejected: the plan prescribes it, and sharing it needs a new public function in the crypto crate for ten lines |
| 07.6 | Nit | `lock_publication` accepts a read transaction, which on SQLite locks nothing. | rejected: its callers are in this crate and open a write transaction |
| 07.7 | Nit | A `title` with a line feed is refused, which an importer must know. | fixed in a2c7c40 |

## 10-store-privacy

Verdict: request changes.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 10.1 | Should fix | The result of `wal_checkpoint(TRUNCATE)` is discarded, so a busy reader leaves deleted values in the WAL unreported, and a checkpoint error loses the report of a committed deletion. | fixed in a2c7c40 |
| 10.2 | Should fix | Every purge rewalks every licence that ever ended, inside one write transaction. | fix by selecting only licences that still have rows; batching rejected: it would change the API for a first run only; in a2c7c40 |
| 10.3 | Should fix | The file-level tests prove only that a device id leaves the files. | fixed in a2c7c40 |
| 10.4 | Should fix | No test runs purge or erasure beside transitions. | fixed in a2c7c40 |
| 10.5 | PO decision | Erasure keeps `licenses.reference`. | decided by the delegated role: `reference` and `text_hint` stay, they are the operator's strings and record 0023 says to put no personal data in them; recorded in a2c7c40 |
| 10.6 | PO decision | A purchaser can only be erased by revoking the purchase. | decided by the delegated role: erasure clears `user.id`, e-mail and name on every licence of the user, running ones too, since LCP §3.7 makes `user` optional and the licence still opens; in a2c7c40 |
| 10.7 | Nit | A licence without `user.id` cannot be erased; undocumented. | fixed in a2c7c40 |
| 10.8 | Nit | The PostgreSQL storage note says nothing of WAL archives, replicas and backups. | fixed in a2c7c40 |
| 10.9 | Nit | Stale `#[allow(dead_code)]` (same as 08.5). | fixed in a2c7c40 |
| 10.10 | Nit | An expired licence's Status Document hides a purge in `updated.status`; unstated. | fixed in a2c7c40 |

## 11-store-admin

Verdict: approve with minor suggestions; re-sealing is correct and terminates.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 11.1 | Should fix | `list_publications` reads each row in its own statement. | fixed in a2c7c40 |
| 11.2 | Nit | The publication re-seal check never reads back what was stored. | fixed in a2c7c40 |
| 11.3 | Nit | `list_licenses` opens every sealed material, so one unknown key fails the page. | rejected: the admin views of Phase 5 show user fields, and a value that cannot be opened must be seen |
| 11.4 | Nit | SQLite does not use the filter indexes of the licence list. | fix by saying so in the docs; a statement per filter shape is not worth it yet; in a2c7c40 |
| 11.5 | Nit | Docs omit when to run `reseal` and what an unopenable row does. | fixed in a2c7c40 |
| 11.6 | Nit | Record 0023's lock order omits re-sealing's publication rows. | fixed in a2c7c40 |
| 11.7 | Nit | Status boundaries, two-profile re-sealing and withdraw/issue beside re-sealing are untested. | fixed in a2c7c40 |

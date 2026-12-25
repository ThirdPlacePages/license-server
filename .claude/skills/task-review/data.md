# Storage lens

Apply `principles.md` first, especially P5.

## Q. Queries
- **Q1** Parameterised only. SQL assembled from input is **Critical**.
- **Q2** A query or write on data that belongs to one party carries that party in its predicate. **Critical**.
- **Q3** No queries in loops, and lists are paged. **Medium**.

## W. Writes and concurrency
- **W1** A use case that writes more than once runs in one transaction, with no network call inside it. **High**.
- **W2** Lifecycle changes are conditional writes (`UPDATE ... WHERE status = <expected>`) or locked rows, so two of renew, return and revoke cannot both win. Uniqueness, such as one registration per device, is a constraint. **High**.
- **W3** A dropped future or a crash between steps leaves state that is consistent or recoverable.
- **W4** State that must survive a restart is stored, not held only in memory.

## M. Migrations and backends
- **M1** Migrations apply to an empty database and to the previous schema. Nothing is released, so no compatibility shims.
- **M2** PostgreSQL and SQLite behave the same where both are claimed: constraints, time zones and precision of timestamps, ordering, concurrency. **High**.
- **M3** A review runs no migration against a real database.

## T. Tests
- **T1** Repository and service tests use the real database engine. A scoping predicate has a test that shows it hides another party's row.
- **T2** A race is proven with concurrent calls on separate connections, asserting the durable end state.

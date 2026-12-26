# Plan: Status lifecycle and storage (Phase 4)

Proposal: [proposal.md](proposal.md)

## Approach

This task builds on `task/crypto-publication` (Phase 2) and `task/licensing` (Phase 3), which must both be merged into `main` before Execute starts (`progress.md`). The plan was written against the real code of `lcp-protocol` (on `main`) and of `lcp-crypto` on `task/crypto-publication/integration` (sections 01 to 06 and 09 landed: `seal::{KeyEncryptionKey, KeyId, SealedValue}`, `secret::{ContentKey, UserKey}`, `random::fill`, `error::CryptoError`), and against the API that `.tasks/licensing/plan.md` and its section plans fix for `lcp-license` (`record::{LicenseRecord, LicenseId, LicenseKind, LoanTerms, Rights, PublicationLink, UserRecord, FieldState, ProfileMaterial, StoredStatus, RecordError}`, `issue::{issue, IssueRequest, UserRequest, UserField, IssueSettings, IssueError}`, `render::{render_license, RenderedLicense}`, and its `tests/common/mod.rs` helpers such as `issue_sample`). Every section starts by reading, on the integration tip, `Cargo.toml`, `docs/conventions.md`, `docs/testing.md` and the real code of what it uses. If an item named here does not exist on the tip or has another signature, the section adapts when the change is mechanical (a renamed function, an extra argument) and stops and reports otherwise.

Two crates change. `lcp-license` gains four pure modules and no dependency: `lifecycle` (section 01: the derived status, when a licence ended, what a status offers, the values of an interaction, events, devices, refusals, the repeated-`reference` rule, record 0021), `transition` (04: register, renew, return, revoke and cancel, each a function of the record, the request and the current time that gives the new record and its event, or the refusal with its LSD problem type), `interaction` (05: the query string of an LSD request read into checked values) and `status_document` (06: the Status Document rendered from the record and its events through `lcp_protocol::status::NewStatusDocument`, and the status URL template). The current time is always an argument.

`lcp-store` is created (03, after 01 because `StoreError` wraps `lifecycle::Refusal`) over `sqlx` 0.9.1 with one `Store` type for PostgreSQL and SQLite: an engine enum over `PgPool` and `SqlitePool`, constant SQL (`sqlx` 0.9 accepts only `&'static str`), the same SQL text for both engines wherever it can be, and per-engine constants where it cannot (`FOR UPDATE`, typed `NULL` parameters). One migration per engine creates the whole schema with the indexes the lists, the purge and the key usage need; `Store::open` refuses a database whose applied migrations are not exactly the embedded ones. Sections 07 to 11 each add one `impl Store` module: publications with the sealed Content Key (07, record 0022), licences with sealed material and Issue with the repeated `reference` (08), the five transitions in one locking transaction each (09), purge and erasure with an end-to-end lifecycle test (10, record 0023), and lists, key rotation, key usage and a readiness ping (11). Phase 5 builds only on that API. The store loads, locks, calls the pure function of `lcp-license` and writes (proposal D2).

Tests run on SQLite files and on PostgreSQL 17 in a container started per test by `lcp_test_support::postgres` (section 02, feature `postgres`), bound to `127.0.0.1` and named `tpp-lcp-test-*`. Store tests are written once and run on both engines through a macro that makes a `sqlite::` and a `postgres::` test of each. The Status Document is checked against the Readium status schema already vendored at `crates/lcp-protocol/tests/fixtures/readium/schema/status.schema.json` (identical to `schema/status.schema.json` of the lcp-specs clone at `812dd91`, checked with `diff`), read by path as licensing E7 does.

### Public API (the contract Phase 5 builds on)

Modules are the API; no crate root re-exports anything. Public enums that may grow are `#[non_exhaustive]`; errors are `thiserror` enums whose messages name the rule and never hold a licence id, a key, a user value or a device value. Signatures are fixed in the section plans.

| Crate::module | Section | Items |
|---|---|---|
| `lcp_license::lifecycle` | 01 | `status_at`, `status_updated_at`, `license_updated`, `ended_at`, `offers`, `Offers`, `potential_end`, `repeated_issue`, `ClientValue`, `ClientValueError`, `Client`, `LicenseEvent`, `Device`, `Registrations`, `Policy`, `Interaction`, `Refusal`, `Transition` |
| `lcp_license::transition` | 04 | `register`, `renew`, `return_license`, `revoke`, `cancel`, `RenewRequest` |
| `lcp_license::interaction` | 05 | `parse_query`, `InteractionQuery`, `QueryRefusal`, `MAX_QUERY_BYTES` |
| `lcp_license::status_document` | 06 | `render_status`, `status_url_template`, `status_message`, `StatusSettings`, `StatusError` |
| `lcp_protocol::timestamp` | 05 | `parse_rfc3339` made public |
| `lcp_test_support::postgres` | 02 | `TestPostgres`, `start` (feature `postgres`) |
| `lcp_store::store` | 03 | `Store` (`open`, `engine`, `close`), `Engine` |
| `lcp_store::options`, `schema`, `keys`, `error` | 03 | `StoreOptions`, `migrate`, `SealingKeys`, `StoreError`, `DatabaseFailure` |
| `lcp_store::publication` | 07 | `PublicationKind`, `NewPublication`, `PublicationRecord`, `Store::{add_publication, publication, publication_by_reference, publication_content_key, withdraw_publication}` |
| `lcp_store::license` | 08 | `Issued`, `Store::{issue_license, license, license_by_reference, record_certificate}` |
| `lcp_store::transition` | 09 | `LicenseState`, `Store::{license_state, register, renew, return_license, revoke, cancel}` |
| `lcp_store::privacy` | 10 | `PurgeReport`, `ErasureReport`, `Store::{purge_device_data, erase_user}` |
| `lcp_store::admin` | 11 | `Page`, `LicenseFilter`, `ResealReport`, `KeyUsage`, `Store::{list_licenses, list_publications, reseal, key_usage, ping}` |

Not built here, left to Phase 5: TLS to the database, the service that joins storage, rendering and files, the operator commands and routes over the store, settings and their defaults (device cap, retention period, base URL).

### Dependencies

Versions, licences and advisories read from crates.io and the RustSec advisory database (commit `bc59f0e1a3b483937cc168f612e1fee83e0216ec`, 2026-12-24) on 2026-12-26; APIs probed with throwaway code on rustc 1.101.0 (SQLite file in WAL with `Pool::begin_with("BEGIN IMMEDIATE")`, PostgreSQL 17 in a testcontainers container with `SELECT … FOR UPDATE`, twenty concurrent locked updates each, `sqlx::migrate!` for both engines, `is_unique_violation` on both, the containers removed afterwards). `sqlx` is added by section 03, the three others by 02.

| Crate | Version, features | Licence | Kind | Why; advisories |
|---|---|---|---|---|
| `sqlx` | 0.9.1, `default-features = false`, `runtime-tokio`, `postgres`, `sqlite-bundled`, `migrate`, `macros` | MIT OR Apache-2.0 | normal, `lcp-store` (03) | Record 0014 and the architecture proposal (Third-party crates). RUSTSEC-2024-0363, patched from 0.8.1. Resolves `libsqlite3-sys` 0.40.0, past RUSTSEC-2026-0459 (patched from 0.39.0). No TLS feature: TLS to the database is Phase 5's. `migrate!` embeds the migrations; `macros` brings `derive(FromRow)`. |
| `tokio` | 1.55.0, `default-features = false` at the workspace; dev features per crate | MIT | dev, `lcp-test-support` (02) and `lcp-store` (03) | The runtime `sqlx` runs on, for tests. Seven advisories, all patched by 1.55.0 (RUSTSEC-2026-0384 from 1.54.1, RUSTSEC-2026-0386 from 1.53.3). |
| `testcontainers` | 0.29.2, `default-features = false`, `aws-lc-rs` | MIT OR Apache-2.0 | optional, `lcp-test-support` (feature `postgres`, 02) | PostgreSQL in tests (`AGENTS.md`). None. `with_host_config_modifier` binds the port to `127.0.0.1`. |
| `testcontainers-modules` | 0.16.0, `default-features = false`, `postgres` | MIT | optional, `lcp-test-support` (feature `postgres`, 02) | The PostgreSQL image definition and its ready condition. None. |

Reused: `lcp-crypto`, `lcp-license`, `lcp-protocol` (path rows; 03 adds the `lcp-license` and, if missing, `lcp-protocol` rows), `thiserror`, `time`, `hex`, `zeroize`; dev `jsonschema`, `serde_json`, `base64`, `proptest`. No section adds an HTTP framework.

## Engineering decisions

| # | Decision | Reason |
|---|---|---|
| E1 | The transitions live in `lcp-license` as free functions over `&LicenseRecord` that return a new record (`Transition`), never mutate in place, and take `now: Timestamp`. | Proposal Behaviour: a pure function of the record, the request and the time; the architecture proposal puts them in `lcp-license`. A `Timestamp` is UTC to the second, so no transition can fail on a date. |
| E2 | Section 01 declares `lifecycle`, `transition`, `interaction` and `status_document` in `crates/lcp-license/src/lib.rs`; the last three start as files holding a `//!` line only, replaced by 04, 05 and 06. | 04, 05 and 06 run in parallel on disjoint files (licensing E2). |
| E3 | Record 0021 is written whole by 01: the lifecycle details and the interaction-value and Status Document details that 04, 05 and 06 implement. | One record for one crate's protocol choices; the parallel sections share no doc. |
| E4 | Interaction values are parsed by our own strict reader (split on `&`, `+` as space, `%HH` only, UTF-8), not by `form_urlencoded`. | That crate decodes broken percent-encoding leniently, which LSD analysis, Hostile input, asks to refuse; forty lines, no new dependency. |
| E5 | `lcp-store` is one concrete `Store` over an engine enum (`PgPool`, `SqlitePool`) with a private macro that runs the same code on either connection; rows decode through `#[derive(sqlx::FromRow)]`, which is generic over the row type. No storage trait, no `Any` driver. | Architecture proposal: one type over both engines, no trait that would only serve mocking; `sqlx` 0.9 requires `&'static str` SQL, so text is constant. Probed. |
| E6 | Times are stored as `BIGINT` (PostgreSQL) or `INTEGER` (SQLite) Unix seconds, ids and URIs as `TEXT`, bytes as `BYTEA` or `BLOB`; every integer column is `BIGINT` in PostgreSQL so that both decode as `i64`. SQLite tables are `STRICT`. | Timestamps are whole seconds (record 0011); one representation for both engines with no `time`, `uuid` or `json` feature of `sqlx`. |
| E7 | One migration per engine (`0001_schema.sql`) creates every table; it is written by 03, with every table, column and index of the task (`publications.kind`, the list, purge and key-usage indexes), and no later section touches a migration. | `AGENTS.md`: one migration in flight; nothing is released. |
| E8 | `Store::open` refuses a database whose applied migrations (version and checksum, all successful) are not exactly the embedded ones; `lcp_store::schema::migrate` is the only call that changes the schema. | AC8. |
| E9 | SQLite opens with WAL, `busy_timeout` from `StoreOptions` (default 5 s), foreign keys on; every write transaction opens with `Pool::begin_with("BEGIN IMMEDIATE")` (the pooled form of `Connection::begin_with`, present in `sqlx` 0.9.1 without the `any` feature). PostgreSQL write transactions begin with `BEGIN ISOLATION LEVEL READ COMMITTED`, stated rather than left to the server default, and lock with `SELECT … FOR UPDATE`. Several licence rows are locked in ascending id order (record 0023). | Record 0014, Concurrency. |
| E10 | `StoreError` never wraps `sqlx::Error`: it keeps a coarse kind and the SQLSTATE or SQLite code only. | Probed: `sqlx`'s `Debug` of a PostgreSQL unique violation prints `detail: "Key (reference)=(…) already exists."`, which would leak an operator reference or a licence id (AC9). |
| E11 | Section 03 writes the whole `StoreError` enum (a unique violation told apart from other constraint failures), the store test helpers and the engine macro; later sections use them unchanged and put any missing helper in their own test file. `tests/common/licensing.rs` starts as a `//!` line and is filled by 08. | Disjoint files for every section after 03. |
| E12 | PostgreSQL tests start one container per test (`postgres:17-alpine`), named `tpp-lcp-test-<pid>-<n>-<nanos>`, its port bound to `127.0.0.1`, removed when the test's value drops. | A container shared by a test binary is never dropped, so it would outlive the run; per-test containers took about a second each when probed. |
| E13 | Every store write that changes a licence's state (status, dates, rights, user fields, `version`) ends with `UPDATE … WHERE id = $1 AND version = $2` and checks one row changed (`StoreError::ConcurrentUpdate` otherwise). | A second guard behind the row lock; it should never fire. `record_certificate` (08) and `reseal` (11) change no state, keep `version` and need no check: the fingerprint is metadata and re-sealed values open to the same bytes. |
| E14 | The publication id is a random UUID version 4 made by the store from `lcp_crypto::random::fill`, as `LicenseId::generate` makes the licence id (licensing E6). | No `uuid` dependency for ten lines. |
| E15 | Every admin string the store keeps or looks up (publication `reference`, `media_type`, `title`, `file_key`; licence `reference`, `publication_id`, `user.id`; the user id of erasure and lists) is refused before any SQL when empty, holding a control character, U+2028 or U+2029, or over 255 (2048 for `title`, `file_key`) characters, with `StoreError::InvalidText` or `TooLong` (record 0022). | Input reaches the store from the admin API and CLI; record 0010 already refuses those characters in what we sign. |
| E16 | `sqlx` statement logging is off on both engines (`ConnectOptions::disable_statement_logging`). | `docs/conventions.md`: libraries emit no logs; a logged statement would carry query text the operator did not ask for. |
| E17 | A read of more than one statement runs in one read transaction: PostgreSQL `BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY`, SQLite a deferred `BEGIN` (one WAL snapshot). | A licence, its material, events and devices read across a concurrent transition would otherwise mix two states. |
| E18 | Transitions, purge and erasure never move `updated` or `status_updated` back: each sets the later of now and the stored value (record 0021, Time; record 0023). | A server clock set back must not hide a change from a client that compares `updated.license` (LSD §3.2). |

## Sections

| # | Section | Area | After | Covers | Est. lines |
|---|---|---|---|---|---|
| 01 | [lifecycle-model](01-lifecycle-model/plan.md) | `lcp-license`, record 0021 | - | AC1, AC3, AC7, AC9 | 650 |
| 02 | [test-postgres](02-test-postgres/plan.md) | `lcp-test-support`, workspace | - | (test infrastructure for AC4 to AC8) | 200 |
| 03 | [store-foundation](03-store-foundation/plan.md) | `lcp-store`, workspace, docs | 01, 02 | AC8, AC9 | 850 |
| 04 | [lifecycle-transitions](04-lifecycle-transitions/plan.md) | `lcp-license` | 01 | AC1, AC3, AC9 | 750 |
| 05 | [interaction-values](05-interaction-values/plan.md) | `lcp-license`, `lcp-protocol` | 01 | AC9 | 500 |
| 06 | [status-document](06-status-document/plan.md) | `lcp-license` | 01 | AC2, AC9 | 550 |
| 07 | [store-publications](07-store-publications/plan.md) | `lcp-store`, record 0022 | 03 | AC6, AC9 | 650 |
| 08 | [store-licences](08-store-licences/plan.md) | `lcp-store` | 01, 07 | AC4, AC5, AC6, AC9 | 850 |
| 09 | [store-transitions](09-store-transitions/plan.md) | `lcp-store` | 04, 08 | AC1, AC3, AC4, AC9 | 800 |
| 10 | [store-privacy](10-store-privacy/plan.md) | `lcp-store`, record 0023, docs | 06, 09 | AC2, AC5, AC7, AC9 | 750 |
| 11 | [store-admin](11-store-admin/plan.md) | `lcp-store` | 10 | AC6, AC9 | 600 |

02 is small (one helper module and its test) but owns the workspace rows that 03 builds on, so the PostgreSQL helper lands, and is reviewed, on its own.

## Waves

- Wave 1: 01, 02
- Wave 2: 03 (after 01, 02), 04, 05, 06 (after 01)
- Wave 3: 07 (after 03)
- Wave 4: 08 (after 01, 07)
- Wave 5: 09 (after 04, 08)
- Wave 6: 10 (after 06, 09)
- Wave 7: 11 (after 10)

## Shared files

| File | Sections, in order | Rule |
|---|---|---|
| `Cargo.toml` (workspace) | 02, 03 | 02 adds the `tokio`, `testcontainers` and `testcontainers-modules` rows; 03 the `sqlx` row and the `lcp-license` path row (and `lcp-protocol` if missing). |
| `Cargo.lock` | 02, 03 | Regenerated by cargo; committed. Never `cargo update`. |
| `crates/lcp-license/src/lib.rs` | 01 | Declares `lifecycle`, `transition`, `interaction`, `status_document`; nobody else touches it. |
| `crates/lcp-license/src/transition.rs` | 01, 04 | 01 creates it with a `//!` line; 04 replaces it. |
| `crates/lcp-license/src/interaction.rs` | 01, 05 | 01 creates it with a `//!` line; 05 replaces it. |
| `crates/lcp-license/src/status_document.rs` | 01, 06 | 01 creates it with a `//!` line; 06 replaces it. |
| `crates/lcp-license/tests/lifecycle_common/mod.rs` | 01 | 04, 05 and 06 use it unchanged. |
| `docs/crates/lcp-license.md` | 01; then 04, 05 and 06 | 01 adds `## Lifecycle` (filled), `## Transitions`, `## Interaction values` and `## Status Document`, each of the last three reading "Filled when built."; 04, 05 and 06 each replace only the line under their heading (hunks apart, so the parallel commits cherry-pick cleanly). |
| `docs/decisions/0021-lifecycle-details.md` | 01 | 04, 05, 06 implement it and do not change it; a conflict found is reported. |
| `crates/lcp-store/Cargo.toml`, `src/lib.rs`, `src/error.rs`, `src/engine.rs`, `tests/common/mod.rs` | 03 | Nobody else touches them. |
| `crates/lcp-store/src/publication.rs`, `src/license.rs`, `src/transition.rs`, `src/privacy.rs`, `src/admin.rs` | 03, then 07, 08, 09, 10, 11 | 03 creates each with a `//!` line; the named section replaces it. |
| `crates/lcp-store/tests/common/licensing.rs` | 03, 08 | 03 creates it with a `//!` line; 08 fills it; 09 to 11 use it unchanged. |
| `docs/crates/lcp-store.md` | 03, 07, 08, 09, 10, 11 | 03 creates it with `## Publications`, `## Licences`, `## Transitions`, `## Purge and erasure`, `## Lists, keys and readiness` reading "Filled when built."; each section replaces its line; 10 reconciles the page; 11 fills its own heading. |
| `docs/testing.md` | 03 | `## Storage and containers` only. |
| `docs/crates/lcp-test-support.md` | 02 | The module table and `## PostgreSQL`. |
| `README.md` | 10 | State and the crate list: add `lcp-store`. |
| `.tasks/status-lifecycle/proposal.md` | none | Decisions rows were added with this plan. |

## Risks

- `task/licensing` may land an `lcp-license` API that differs from its plan (field names of `LicenseRecord`, `issue`'s signature): every section reads the tip first and stops on a change that is not mechanical.
- `sqlx` 0.9's `migrate!` and `FromRow` derive behaved as probed; a lint of the workspace (`missing_docs`, Clippy's deny list) could fire inside macro expansions. Where one misfires, `#[allow]` at the narrowest scope with the reason in the commit message (`AGENTS.md`).
- PostgreSQL tests need Docker. Without it they fail; per `AGENTS.md` the section runs `cargo test -p lcp-store sqlite::` and `cargo test -p lcp-store --no-run`, and names the PostgreSQL tests not run.
- Concurrency tests could be timing-dependent. They assert only invariants that hold in every interleaving (counts, final state, versions), never an order, and use the SQLite busy timeout of 5 s.
- Record 0021 departs from the observed server where LSD or record 0014 says otherwise (known-device registration updates `updated.status`, OBS-21; return of a `ready` loan cancels it, OBS-25). No reading app is tried; the compatibility matrix claims nothing new.

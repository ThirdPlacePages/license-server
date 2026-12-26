# 06: Concurrency tests over HTTP and the load run

After: 02-pdf-isolation-apps

## Goal

Show over the reader and admin routes, on both engines, that parallel register, renew, return and revoke requests keep the device limit, the loan limit and the status rules; and measure publication protection, licence issue and status requests against the release binary with an `#[ignore]`d load run and `.agents/scripts/load.sh`, recording the numbers in `docs/operations/performance.md`.

## Acceptance criteria

- AC4: "The concurrency tests hold the device limit, the loan limit and the status rules under parallel requests on both databases."
- Proposal, Behaviour: "Load tests measure publication protection, licence issue and status requests, and hold the invariants under concurrent register, renew and return on both databases."
- Proposal D10: the numbers are a measurement, not a guarantee; plan E14: what the load run finds broken is reported, not fixed here.

## Specification

- LSD §3.3 (register), §3.4 (return), §3.5 (renew), §2.4 (status values) and record 0014 (lifecycle, Concurrency: one locking transaction per transition), record 0021 (lifecycle details: the device cap, renewal up to `potential_rights.end`, which statuses allow which interaction, a known device registering again adds no event), record 0026 (the reader answers and their problem types). Read them on the tip; every expected status code and problem type in a test comes from them, quoted in a comment beside the assertion.

## Files

Owns:
- `crates/lcp-api/tests/concurrency.rs`: create
- `crates/lcp-api/tests/load.rs`: create
- `.agents/scripts/load.sh` (mode 755): create
- `docs/operations/performance.md`: create
- `docs/testing.md`: modify, the line under `## Concurrency and load` only

Must not touch:
- `crates/lcp-api/tests/common/{mod,process}.rs`: 02's. Helpers this section needs go into its own two files.
- `crates/**/src/**`: a defect found is reported with the failing test or the load output (plan E14).

## Steps

1. Read `crates/lcp-api/tests/common/{mod,process}.rs`, the reader and admin tests of `crates/lcp-api/tests/`, `crates/lcp-store/tests/concurrency.rs` (status-lifecycle 09: what the store already proves), records 0014, 0021, 0026, 0027, and `docs/operations/configuration.md` (rate limits, `max_devices`, `max_concurrent_publications`).
2. `tests/concurrency.rs` (header of `docs/testing.md`), each test through `on_both_engines!` on a multi-thread runtime (`#[tokio::test(flavor = "multi_thread", worker_threads = 8)]`, or the macro arm for that flavour), with `TestApi` settings: `max_devices = 3`, rate limits at their maximum, each request from its own peer address through `MockConnectInfo` (or the helper's equivalent), every request built and spawned (`tokio::spawn` of `router.clone().oneshot(req)`) before any is awaited (plan E9):
   - `device_limit_holds`: one loan; twelve `POST /lsd/{id}/register?id=dev-<n>&name=n` at once with twelve ids → exactly three `200`, nine refusals with the problem type record 0021 gives for the cap; `GET /lsd/{id}` lists exactly three `register` events and three devices.
   - `same_device_twice_registers_once`: ten registrations of `id=dev-1` at once → all answer as record 0021 says for a known device, and the Status Document has one `register` event.
   - `loan_limit_holds`: a loan whose `potential_rights.end` allows two renew periods; ten `PUT /lsd/{id}/renew` without `end` at once → the number of `200`s equals the number of `renew` events; the final `rights.end` of the fresh licence (`GET /licenses/{id}`) is at most `potential_rights.end` and equals what record 0021 gives after that many renewals; every refusal has the record's problem type.
   - `renew_beyond_maximum_refused`: ten renews at once each with `end` past `potential_rights.end` → none moves the end beyond it (refused or capped, as record 0021 says).
   - `return_wins_once`: ten returns, ten renews and five new registrations at once on an `active` loan → exactly one return `200`; no `renew` or `register` event comes after the `return` event in the Status Document's event order; afterwards a renew and a register are refused with the types for a returned licence; the status is `returned`.
   - `revoke_against_renews`: an admin revoke (`POST /admin/v1/licenses/{id}/revoke` or the route of record 0027) with ten renews at once → final status `revoked`; no `renew` event after the `revoke` event; the fresh licence's `updated` is not earlier than the revoke.
   - `parallel_issue_is_consistent`: fifty `POST /admin/v1/licenses` for one publication at once with distinct references → fifty `201`, fifty distinct ids, and `GET /admin/v1/licenses?publication=` lists fifty; the same reference twice at once → one created, the other per record 0027's repeated-reference rule.
3. `tests/load.rs`: `#[ignore = "run by .agents/scripts/load.sh"]` tests on the real release binary through `common::process::ServerProcess` (isolation on, its default), the engine from `LCP_LOAD_ENGINE` (`sqlite` or `postgres`; PostgreSQL from `lcp_test_support::postgres::start()`), scale from `LCP_LOAD_SCALE` (default 1), rate limits at their maximum in the configuration:
   - `protect`: upload 20 × scale EPUBs (`EpubBuilder` with enough chapters for about 5 MiB) and 20 × scale PDFs (`sample_pdf(50, None)`) at concurrency 1, 2 and 4 → per kind and concurrency: count, failures, latency p50, p95, p99, max, uploads per second.
   - `issue`: 500 × scale licences at concurrency 16.
   - `status`: 5 000 × scale `GET /lsd/{id}` over 100 licences at concurrency 32; then a mixed run of 1 000 × scale requests (60 % status, 20 % fresh licence, 10 % register, 10 % renew).
   - After each: every answer `2xx` or an expected refusal (counted apart); the server still answers `/health`; its standard error has no panic line. A `5xx`, a timeout (30 s) or a failed invariant fails the test with the evidence printed.
   - Results print as one Markdown table per test to standard output, with the engine, scale, `uname -sm`, CPU count, the commit (`git rev-parse --short HEAD` if available) and the date.
   Latency is measured around the whole request, connection included (the client uses `Connection: close`, plan E7); say so in the output.
4. `.agents/scripts/load.sh [--postgres] [--scale N] [--record]`: `cargo test --release -p lcp-api --test load -- --ignored --nocapture --test-threads 1` with the environment above; `--postgres` needs Docker (exit 2 "not run" without it); `--record` appends the tables under `## Results` of `docs/operations/performance.md`.
5. Run `load.sh` and `load.sh --postgres` at scale 1 with `--record`. Anything broken (plan E14) is reported with the output, the commit and the test; nothing is tuned.
6. `docs/operations/performance.md`: what is measured and how, how to run it, what the numbers mean (one machine, loopback, `Connection: close`, debug-free release build, isolation on: each PDF costs a process), what limits throughput by design (`max_concurrent_publications`, rate limits, the SQLite single writer), `## Results`. `docs/testing.md` `## Concurrency and load`: the concurrency tests run in `cargo test`; the load run is ignored and run by `load.sh`.

## Tests

New:
- `crates/lcp-api/tests/concurrency.rs`: the seven tests of step 2, on both engines (AC4).
- `crates/lcp-api/tests/load.rs`: three ignored tests, run by `load.sh` (step 5).

Run (affected only):
- `cargo fmt -p lcp-api`
- `cargo clippy -p lcp-api --all-targets -- -D warnings`
- `cargo test -p lcp-api --test concurrency` (run it five times in a row to catch an interleaving that fails rarely; report any failure)
- `.agents/scripts/load.sh --record` and `.agents/scripts/load.sh --postgres --record`

## Docs

- `docs/operations/performance.md`: created. `docs/testing.md`: as in step 6.

## Flags

PostgreSQL tests need Docker. No code change outside tests.

## Manual checks

None.

## Notes

- The load run itself runs on the host; only its PostgreSQL runs in the Docker VM, which other projects share (plan E6): keep scale 1 for the recorded run, and never run it beside `fuzz.sh`.
- SQLite serialises writers behind `BEGIN IMMEDIATE` and the 5 s busy timeout (status-lifecycle E9): fifty parallel issues on SQLite should pass; if one answers `503` (busy), that is a finding to report, not to hide by lowering the count.
- Do not assert an order between requests that ran at once; assert only counts, final state and the order of events in the stored record.

# 09: Fuzz run, triage and fixes

After: 04-fuzz-http

## Goal

Run every fuzz target for at least 15 minutes from the generated seeds, triage every artifact, fix each defect it shows in our code with a regression test, re-run the target until it runs its full time without a new artifact, and record the durations, executions and findings in `docs/implementation/fuzzing.md`.

## Acceptance criteria

- AC2: "Every parser of outside input has a fuzz target that ran without a finding left open, with the duration recorded."
- `docs/testing.md`, What every parser needs: malformed and hostile input never makes a parser panic.

## Specification

None. Each fix follows the specification section and record its parser already cites (for example record 0017 for the JSON reader, record 0018 for publications, record 0021 for interaction values); a fix that would change protocol behaviour (accepting or refusing a document a specification allows or forbids) is reported, not made.

## Files

Owns:
- `docs/implementation/fuzzing.md`: modify, `## Results` and `## Findings`
- For a finding only, the source file that holds the defect and a regression test beside the crate's existing tests, in: `crates/lcp-protocol/src/**`, `crates/lcp-license/src/{interaction,verify}.rs`, `crates/lcp-crypto/src/{pki,signing,hybrid}.rs`, `crates/lcp-publication/src/**`, `crates/lcp-api/src/{reader,middleware,problem}.rs`, `crates/lcp-api/src/admin/**`, and their `tests/` files named for the finding (`tests/fuzz_regressions.rs` in each crate, created on the first finding there)

Must not touch:
- `fuzz/Cargo.toml`, `fuzz/Cargo.lock`, the root `Cargo.toml`, `Cargo.lock`, any `Cargo.toml`: a fix that needs a dependency change stops and reports.
- Public signatures of any crate: a fix that needs one stops and reports.
- `crates/lcp-api/openapi.json`: a fix that changes the admin contract stops and reports.
- `crates/lcp-store/**`, `crates/lcp-service/**`, `crates/lcp-cli/**`, `crates/lcp-test-support/**`: 06, 07 and 08 run in the same wave; a finding there is reported.

## Steps

1. Read `docs/implementation/fuzzing.md`, `.agents/scripts/fuzz.sh`, every target under `fuzz/fuzz_targets/`, and the parsers they call.
2. `fuzz.sh setup`, `seeds`, `build`. Then `fuzz.sh run all --seconds 900 --parallel 4`, except `pdf_metadata`, run alone with `--fork` for 900 seconds. Keep the work directory (corpora grow across runs; `--work` pointing at a directory outside the repository that 09 keeps until it lands).
3. For every artifact: `fuzz.sh reproduce <target> <artifact>`; minimise it (`cargo fuzz tmin` through the script, or by hand); find the cause in the source. Classify:
   - a panic, overflow, out-of-bounds, unbounded allocation or hang in our code: a finding. Fix it in the owning file the smallest way that keeps the documented behaviour (a refusal with the existing typed error, a limit already in `Limits`); add a regression test with the minimised bytes inline (hex or a byte string) that fails before the fix and passes after; run that crate's affected tests.
   - inside a third-party crate (`lopdf`, `quick-xml`, `zip`, `x509-cert`, `serde_json`, `jsonschema`, `axum`…): a finding against the dependency. If our code can refuse the input before the call within a documented limit, do so as above; otherwise record it with the crate, version and the minimised input's SHA-256 (not the input) and what contains it, and give the risk-register line in the report (05 owns that file in this wave; 11 adds it).
   - `pdf_metadata` crashes (stack overflow, OOM or timeout inside `lopdf`): for each distinct crash kind, check through a scratch program or a test in `crates/lcp-publication/tests/fuzz_regressions.rs` that `pdf::protect_isolated` refuses the artifact with `LimitExceeded { kind: PdfParser }` or an `Unreadable` refusal and that the process goes on; record the kinds as "contained by record 0029". A `pdf_metadata` input that crashes the parent through isolation is a finding.
   - a `500` from an HTTP target: a finding in the route or the service (`lcp-service` or `lcp-store` code is reported, see Must not touch).
4. After every fix, rebuild that target and run it again for 900 seconds from its grown corpus. A target is done when one full run leaves no new artifact (for `pdf_metadata`: no crash outside the contained kinds).
5. A finding too large to fix here (more than about 150 changed lines, a file this section does not own, a public API or a protocol change) is recorded as open with its artifact path in the work directory and reported at once; the orchestrator schedules its fix before section 11 (plan Risks).
6. `docs/implementation/fuzzing.md`:
   - `## Results`: one row per target and run: date, toolchain, `fuzz.sh` command, seconds, executions (`stat::number_of_executed_units`), executions per second, final corpus size, artifacts, outcome.
   - `## Findings`: one row per finding: target, date, class, where (file and function), the regression test's name, the fix's commit (filled by the orchestrator when it lands), status `fixed`, `contained` (with the record) or `open` (with the reason and owner). No input bytes and no exploit recipe beyond the class.

## Tests

New: one regression test per finding fixed, in the owning crate's `tests/fuzz_regressions.rs` or the existing `#[cfg(test)]` module beside the fix.

Run (affected only):
- `.agents/scripts/fuzz.sh run …` as in steps 2 and 4
- For each fix: `cargo fmt -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo test -p <crate> --test fuzz_regressions` and the existing tests of the changed module (by name filter, `brief-rules.md`, Affected tests)
- After the last fix, `.agents/scripts/fuzz.sh build` (every target still builds)

## Docs

- `docs/implementation/fuzzing.md`: as in step 6.

## Flags

Runs Docker for about two hours of machine time. Possible changes to parser code (each with a regression test; plan E11: one commit per finding beyond the first).

## Manual checks

- (human: PO, optional) Report a third-party finding upstream; the record gives the crate and version. Nothing is sent by the agent.

## Notes

- The durations here are the run's; the record states them as they were, never rounded up.
- Do not commit corpora or artifacts (record 0016 and plan E5); only minimised inputs inside regression tests.

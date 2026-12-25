# Agent brief

Every implementation and fix agent gets a self-contained brief built from this list, adapted to the work: a section agent from `/task-execute`, a fix agent from `/task-review`, a step agent from `/fix-execute`, a fix agent from `/fix-review`.

* **Type and model.** `general-purpose`, `model: "sonnet"`. Use `run_in_background: true` when several run.
* **Where.** Task flow: the scratch worktree's path, and it works only there. Fix flow: the current checkout.
* **Read first.** `AGENTS.md`, then `.tasks/<task>/proposal.md` and the section plan (task flow) or `.tasks/fix-<name>/fix.md` (fix flow), plus any drift notes. A fix agent also gets the findings to fix, verbatim.
* **Do.** Carry out the steps, write the tests the plan names, and update the docs it names. Take protocol behaviour from the specification sections the plan cites; where they do not settle it, report.
* **Own.** Change only the files it owns. If it needs another file, it stops and reports.
* **Test.** Run only the plan's test commands; a section agent from `/task-execute` narrows them to its [affected tests](#affected-tests). Also run `cargo fmt` and `cargo clippy` on each crate it touched (`AGENTS.md`, Testing and merging). Run them in the foreground with Bash `timeout: 600000`, one crate per call, after the last code change. Save each run to a log in the working tree and read it there: `mkdir -p .test-logs; cargo test -p <crate> > .test-logs/<crate>-test.log 2>&1; echo "exit $?" >> .test-logs/<crate>-test.log`, and likewise `<crate>-clippy.log` (git ignores `*.log`). The workspace's tests belong to the checks before the merge.
* **Contract.** After an HTTP contract change, `.agents/scripts/regen-openapi.sh`.
* **Git.** No commits, merges or branch changes. Task flow: finish with `git add -A`. Fix flow: git is read-only (`git status`, `git diff`, `git log`, `git show`), and the orchestrating session stages.
* **Decide.** A product, protocol or cryptography decision the proposal, the plan or `fix.md` does not settle is reported, not chosen.
* **Report.** The files changed, tests added, each command with its result and its log, assumptions made, and anything left undone.

## Affected tests

A section agent runs the tests its change affects, not whole crates. The section plan's Run list says where to look, not what to run in full. Affected are:

* the tests it adds or changes;
* the existing tests that cover the code it changes: the `#[cfg(test)]` modules beside it and the files under the crate's `tests/`, found by searching for the types, endpoints and tables it touched;
* the guard tests its change can trip: the OpenAPI snapshot after a contract change, fixture and interoperability tests after a serialisation or cryptography change, and the crates that depend on a changed public API (`cargo check --workspace --all-targets`).

Run them one crate per call: `cargo test -p <crate> -- <filter> <filter>`, or `--test <target>` for one integration test file. A filter that matches nothing still exits 0, so take each filter from a name in the source and read the `running N tests` lines. A crate whose whole run takes seconds may run whole. The report names the tests run in each crate.

## Checking the logs

The orchestrating session checks a step's logs instead of re-running its commands. A log proves its run when it ends with `exit 0`, a test log shows the expected tests passing, and no changed file is newer than it: `find <the changed files> -newer .test-logs/<crate>-test.log` prints nothing. Re-run in the foreground only what has a missing or failing log, or one older than a change, your own fixes included.

---
name: task-execute
description: Stage 3 of the task workflow. Execute a merged plan with one Sonnet subagent per section, each in its own detached worktree, in parallel where the sections' After lists allow. Verify each section, land it as one commit on the task's single integration branch, pushing as it goes, then have the PO test the branch and land their changes before Review. Use once a plan PR is merged, to resume an execution, or when invoked as /task-execute <task>.
argument-hint: "<task>"
---

# Execute

Build every section of the plan as one commit on `task/<task>/integration`. Do no deep review here; that is `/task-review`. Finish with the complete, unreviewed change pushed on that branch, tested by the PO, with their changes landed. The task's PR is `/task-review`'s to open.

You have full permissions to run the test suite, creating and wiping testcontainer databases and containers as needed.

## 1. Start or resume

1. `git fetch origin`. If `.tasks/<task>/plan.md` is not on `origin/main`, the plan PR is not merged: stop and say so.
2. Read `AGENTS.md`, the proposal, `plan.md` and every section plan. If `plan.md` overrides any step of this skill, follow the plan.
3. If `origin/task/<task>/integration` exists, resume. Open its worktree (`.agents/scripts/new-worktree.sh task/<task>/integration`) and `git pull`; its `progress.md` is the truth. If its Stage is `PO test`, go to step 4. If it is `Review`, Execute is finished: say so and stop. Skip sections that are `landed` or `reviewed`. For each other section, check first whether its commit already landed (`git log --grep '^Section: <NN-name>$'` on the integration branch) and only the status is missing. Otherwise, if its scratch worktree exists (`../tpp_drm_worktrees/task-<task>-<NN-name>`), inspect it with `git status`, `git diff --stat` and `git log` before redoing anything, because a stopped agent leaves partial work.
4. Otherwise, from the main checkout, run `.agents/scripts/new-worktree.sh task/<task>/integration origin/main`. Set `progress.md` to Stage `Execute`, commit, and push with `git push -u origin task/<task>/integration`.

Edit `progress.md` only in the integration worktree, pulling first. Keep the remote current: commit it together with what it records and push at once, for a section landing, a section `blocked`, a Stage change, a PO decision or a checkpoint's result. A section being built needs no status commit, because its scratch worktree shows it.

## 2. Check for drift

`main` may have moved since the plan merged. Before dispatching a section, check it against the current code: paths, symbols, steps that are already done. Fold small drift into the brief and record it in `progress.md` under "Decisions during execution". If drift changes product behaviour, ask the PO with `AskUserQuestion` before the section starts.

## 3. Run the sections

A section is ready when every section it comes `After` has landed. Run ready sections in parallel, at most 6 agents at a time, and start each newly ready section as soon as its predecessors land.

For each section:

1. **Worktree.** From the main checkout, run `.agents/scripts/new-worktree.sh --detach task/<task>/<NN-name> task/<task>/integration`. The scratch worktree starts at the integration tip, so it holds every predecessor. Once the repo has a Cargo workspace, run `cargo fetch` in it before an agent starts.
2. **Dispatch.** Use the `Agent` tool (`general-purpose`, `model: "sonnet"`) with a brief built from [brief-rules.md](brief-rules.md): the worktree path, `.tasks/<task>/proposal.md` and `.tasks/<task>/<NN-name>/plan.md` (both present in the worktree), and any drift notes you add. Each section runs only its [affected tests](brief-rules.md#affected-tests), also where its plan lists whole crates.
3. **Verify.** Do not trust the report. In the worktree, read the whole diff against the section plan and check that only owned files changed. Check the agent's logs as [brief-rules.md](brief-rules.md#checking-the-logs) says, check that the tests it ran cover the diff, and run only what is missing or unproven. Make sure `git status` shows nothing unexpected (such as generated files). Fix small defects yourself, and send larger ones back with `SendMessage`. If an agent stalls, resume it once with `SendMessage`; after that, finish the section yourself.
4. **Commit.** In the scratch worktree, commit with the subject `<NN> <section title>: <summary>` and a trailer block that holds `Section: <NN-name>` followed by the session's attribution trailers.
5. **Land.** In the integration worktree, `git pull`, then `git cherry-pick <sha>`, without `-x`, so the trailer block stays last. Landing one section at a time keeps the history linear. Never rebase or force push.
   - Resolve conflicts with the Shared files table in `plan.md`. Never merge `Cargo.lock` or the OpenAPI snapshot by hand. For `Cargo.lock`, take the tip's (`git checkout --ours Cargo.lock`) and let `cargo check` update it. For the snapshot, after a conflict, or whenever the section or the tip changed the contract, run `.agents/scripts/regen-openapi.sh`. Commit what either changes after the pick as `<NN> land: <summary>` with the same trailer block.
   - When the pick is not onto the commit the scratch worktree was cut from, build the workspace in the foreground with Bash `timeout: 600000`: `cargo check --workspace --all-targets --all-features`. A failure is usually two parallel sections that clash in meaning rather than in text. Fix a small break yourself in a commit `<NN> land: <summary>`, and brief a Sonnet agent in a fresh scratch worktree for a larger one. Record each fix under "Decisions during execution". Re-run the section's affected tests when the pick needed conflict resolution.
6. **Record and push.** In `progress.md`, set the section `landed`, put its commit's short SHA under Commit, and note in Notes the tests run with their results and the flags: migration, contract change, public API change, new dependency, human steps. Commit, then push the landing and its record together with `git push origin task/<task>/integration`. Remove the scratch worktree with `.agents/scripts/rm-worktree.sh task/<task>/<NN-name>`.

If an agent reports a decision that is the PO's, ask them with `AskUserQuestion` straight away. Record the answer under "Decisions during execution", update the brief, and continue. A section waiting on the PO, or on a human step, is `blocked`, with the reason in Notes. Its dependents wait, and other sections carry on.

### Checkpoints

A section's filtered run misses the tests it did not know it affected. So run the whole tests of each crate the landed sections touched at least once every six landed sections, and after the last one, before the PO test. Run them yourself, one crate per call, while the next sections are built, in a scratch worktree at the integration tip (`.agents/scripts/new-worktree.sh --detach task/<task>/checkpoint task/<task>/integration`, removed afterwards with `.agents/scripts/rm-worktree.sh task/<task>/checkpoint`). Fix a failure as a landing break (step 5 above), with the `Section:` trailer of the section that caused it, and record the checkpoint's result under "Decisions during execution".

## 4. PO test

When every section is `landed`, set Stage `PO test` in `progress.md`, update `Updated:`, commit and push. Report:

* a table of sections with commit SHAs and test results, plus the drift found and the decisions made;
* the integration branch: its head SHA and its worktree (`../tpp_drm_worktrees/task-<task>-integration`) where the PO tests it, with the commands that try the change. Git will not check the branch out in the main checkout while that worktree holds it;
* the flags gathered from the Notes: migrations, contract changes, public API changes, new dependencies and human steps;
* that the branch is unreviewed, with the last checkpoint's result, and that the workspace-wide checks have not run.

Then ask the PO with `AskUserQuestion` to test the branch and answer: ready for Review, or the changes they want. Changes found now are reviewed once with the rest, and the PR's checks run on the final tip.

For each change the PO asks for:

1. If it is a new feature rather than an adjustment of this one, say so and ask whether to take it into this task or to `/task-propose`.
2. Record it under "Decisions during execution".
3. Make a small change yourself in the integration worktree. Brief a Sonnet agent in a scratch worktree for a larger one, as in step 3, and land it the same way.
4. Commit it with the subject `<NN> PO: <summary>` and the `Section: <NN-name>` trailer of the section whose files it changes most, so Review covers it in that section's chunk. Run its affected tests, then push it with its `progress.md` record.

Ask again after each round of changes, until the PO says the branch is ready for Review.

## 5. Finish

Set Stage `Review` in `progress.md`, update `Updated:`, commit and push. Report the changes landed from the PO's test, with their commits.

Leave the integration worktree in place for Review.

Next: `/task-review <task>`.

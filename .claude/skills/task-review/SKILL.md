---
name: task-review
description: Stage 4 of the task workflow. Review the sections' commits on the task's integration branch in chunks, with fresh read-only Opus agents in parallel, land the fixes as further commits on the same branch with Sonnet agents, open the task's PR to main, get its checks green on that tip, record the task in .tasks/completed.md, delete its folder, and merge the PR. Use once /task-execute has finished, to resume a review, or when invoked as /task-review <task>.
argument-hint: "<task>"
---

# Review

Review and fix every section on the integration branch, then open the task's PR and land it on `main`.

## 1. Start or resume

1. `git fetch origin`. Open the integration worktree (`.agents/scripts/new-worktree.sh task/<task>/integration` if it is not there), `git pull`, and read its `progress.md`. If `plan.md` overrides any step of this skill, follow the plan. If `.tasks/<task>/` is gone from the tip and `.tasks/completed.md` has the task's row, the final commit is in: go to step 5.3.
2. The Stage must be `Review` and every section `landed` or `reviewed`. If not, finish the task with `/task-execute <task>` first.
3. List each section's commits in landing order: `git log --reverse --format=%H --grep '^Section: <NN-name>$'`. Section order is the order of their first commits.
4. Cut the sections into chunks, in section order. A chunk is one section, or several sections of the same area whose commits together change about 1,000 lines or fewer (`git show --shortstat`). A larger section is a chunk on its own.

Resume from the statuses: `reviewed` sections are done. A chunk that `.tasks/<task>/review.md` already holds is not reviewed again: its outcomes show how far its fixes got.

## 2. Review the chunks

Reviews change nothing, so chunks are reviewed in parallel, at most 6 at a time, in one shared worktree: cut it at the tip with `.agents/scripts/new-worktree.sh --detach task/<task>/review task/<task>/integration`, and remove it with `.agents/scripts/rm-worktree.sh task/<task>/review` once every review has returned. Spawn one reviewer per chunk: `general-purpose`, `model: "opus"`, `run_in_background: true`. Give each the worktree, the tip SHA, and for each section of the chunk its commit SHAs and section plan path, then this brief.

> You are an adversarial reviewer of one chunk of a task of a Rust implementation of Readium LCP: one or more of its sections. Assume a competent author, and find every weakness, hidden assumption, unnecessary complexity and future problem, with evidence from the code and the specifications.
> You are read-only: no edits, no `git commit/checkout/merge/stash/reset`, no Forgejo writes. `git diff`, `git log`, `git show`, grep, reading files and reading specifications are fine. Other reviewers share your worktree, so you reason from the code and do not build or run tests. When a test would settle a point, name it (crate, test) in the finding.
> Read first: `AGENTS.md`; `.tasks/<task>/proposal.md`; the section plans; `.claude/skills/task-review/checklist.md` and the files it points to for the areas this diff touches.
> Scope: the chunk's commits, `git show <sha>` in order, section by section. Read every changed file, production and tests.
> Your worktree holds the branch tip. Check every finding against it: a later commit may already fix or change the code; then its status is `superseded by <sha>`, otherwise `live`.
> Output a verdict (approve, approve with minor suggestions, request changes, or redesign) with one sentence of reasoning, then numbered findings. Each finding gives: the section, severity (`Blocker`, `Should fix`, `Nit` or `PO decision`), `path:line` at the tip, the problem, why it matters, a fix sketch in the repo's house style (no comments in the sketch), and its status.

When a review returns, append its verdict and live findings to `.tasks/<task>/review.md` in the integration worktree, under the heading `## <NN-name>, <NN-name>` with the chunk's sections. Commit with the message `Review findings: <NN-name>, <NN-name>` and the session's attribution trailers, with no `Section:` trailer, and push. Recording first keeps the findings safe if the session stops, and lets the PO follow along.

## 3. Fix, chunk by chunk

Work through the chunks in section order. Chunks whose sections have no ordering between them can be fixed in parallel, each in its own scratch worktree, and landed one at a time.

1. **Triage** each live finding yourself:
   - fix every `Blocker` and `Should fix` unless you can show it is wrong; when you doubt one and it names a test, run that test in the integration worktree first;
   - fix a `Nit` when it is cheap;
   - reject a finding only with a one-line reason;
   - put a `PO decision` to the PO with `AskUserQuestion` and record the answer in `progress.md` under "Decisions during execution".
2. **Fix.** Make small fixes yourself in the integration worktree. Otherwise cut a scratch worktree (`.agents/scripts/new-worktree.sh --detach task/<task>/fix-<NN-name> task/<task>/integration`, named after the chunk's first section) and brief a Sonnet agent in it from [brief-rules.md](../task-execute/brief-rules.md), with the findings to fix, verbatim. When a fix turns into a redesign, have a fresh Opus reviewer check the fix diff before you go on.
3. **Verify.** Read the fix diff and check the agent's logs as [brief-rules.md](../task-execute/brief-rules.md#checking-the-logs) says, re-running only what they leave unproven; for a fix you made yourself, run its affected tests. Commit with the subject `<NN> review: <summary>` and a trailer block that holds a `Section: <NN-name>` line for each section the fix touches, followed by the session's attribution trailers.
4. **Land.** As `/task-execute` lands a section: cherry-pick onto the integration branch in the integration worktree, resolve conflicts, regenerate the OpenAPI snapshot when the contract changed, build and re-test as the pick requires, and remove the scratch worktree. A fix made directly in the integration worktree needs no pick.
5. **Record and push.** In `review.md`, give each finding of the chunk its outcome: fixed in `<sha>`, rejected because ..., or decided by the PO as .... In `progress.md`, set each section of the chunk to `reviewed`. Commit both, and push the fix and its record together.

## 4. PR and CI on the tip

While CI is missing, `AGENTS.md` Bootstrap says what stands in for the checks, here and in step 5.

1. In the integration worktree, pull, then merge `origin/main` into it. `main` takes a PR only when its branch is up to date, and the checks must run on what will land. Resolve any conflicts, then commit and push.
2. Open the PR, unless the branch already has one (below). Open it ready rather than draft: `fj pr create -B main -H task/<task>/integration -t "<task title>" -F <body file>`. The body has: the goal (from the proposal), each section with its commit list, the decisions made during execution, the flags (migrations, contract and public API changes, new dependencies), `Closes #n` for each issue a section plan names, and the manual checks gathered from every section plan, each with who runs it.
   - If `fj pr list -H task/<task>/integration -s open` already shows a PR, use that one. If its title starts with `WIP:`, apply the body (`fj pr edit <PR> -F <body file>`) and mark it ready (`fj pr ready <PR>`).
3. Wait for the checks of the pushed head to finish: `.agents/scripts/wait-ci.sh <PR>` with Bash `run_in_background: true`, because a run can outlast a foreground timeout. It exits 0 when green, 1 when red (listing the failed checks) and 2 when it times out. If the build server is down or the run never starts, stop and tell the PO. Do not merge without green checks.
4. On a failure, read the failed run's log (`fj run list --branch task/<task>/integration` gives the run number, `fj run view <run> --log-failed` its log) and check the Known flaky tests in `docs/testing.md` first: a listed test that fails and passes when the job is run again (`fj run rerun <run> --failed`, then `.agents/scripts/wait-ci.sh <PR>`) counts as a flake, and the run counts as green. Otherwise fix the cause, yourself or with a Sonnet agent briefed like a fix agent, run its affected tests locally, commit on the integration branch, push, and wait for the next run.
5. Record every run in the CI table of `progress.md` (date, commit, run, result).

## 5. Merge into main

1. If `origin/main` has moved since step 4.1, go back to step 4: a PR that is not up to date cannot merge.
2. **Record and delete.** In the integration worktree, append the task's row to `.tasks/completed.md` (create it with the header `| Date | Task | PR |` if it is missing), keeping the rows in date order, and run `git rm -r .tasks/<task>`.

   ```markdown
   | <today, YYYY-MM-DD> | <task> | <PR URL> |
   ```

   Commit with the message `Complete <task>` and the session's attribution trailers, and push. Wait for its checks to be green (`.agents/scripts/wait-ci.sh <PR>`) before the merge.
3. Merge the PR with a merge commit, never a squash, so the section commits stay on `main`: `fj pr merge <PR> --style merge`.
4. Report: the PR link, its merge commit, the `completed.md` row and the manual checks the PO should run.

Next: `/task-complete <task>`, to remove the task's worktrees and branches.

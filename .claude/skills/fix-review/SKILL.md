---
name: fix-review
description: Fix flow, step 2 of 2. Verify the staged change /fix-execute made on the current branch with fresh read-only Sonnet reviewers, fix the findings, run the affected tests, delete the fix record, then on the PO's yes commit it to a branch and open the PR.
argument-hint: "[fix name, when several records exist]"
disable-model-invocation: true
---

# Fix: review

Verify the change `/fix-execute` made, fix what the review finds, and hand it over as a PR whose checks are the gate, or as a staged change when the PO would rather commit it. Every agent uses `model: "sonnet"`.

## 1. Start or resume

1. Find `.tasks/fix-*/fix.md`. One record: use it. None: run `/fix-execute` first. Several: the argument names one, otherwise ask the PO.
2. Read `AGENTS.md` and `fix.md`. Stage `Review` is the start. If the Review table already holds rounds, resume after the last one. Any earlier Stage means Execute is unfinished: finish it with `/fix-execute`.
3. `git branch --show-current` must equal `Branch:`. If it differs, tell the PO and ask before going on.
4. Run `git add -A`. The scope of the review is `git diff <Base> -- . ':!.tasks/fix-<name>'`, which covers everything since `Base:`, committed or not, and any hand edits the PO made after `/fix-execute`. If the diff is empty, there is nothing to review: stop and say so.
5. Split the changed files into review areas: protocol and publication, cryptography, storage, apps (API, CLI, worker), docs and ops.

## 2. Review

Spawn fresh reviewers in parallel: one per area, at most 6, and a single one when the diff is small. Use `general-purpose`, `model: "sonnet"`, `run_in_background: true`. Give each its area's paths and this brief, and nothing about your reasoning.

> You are an adversarial reviewer of one change to a Rust implementation of Readium LCP, in the area `<area>`. Assume a competent author, and find every weakness, hidden assumption, unnecessary complexity and future problem, with evidence from the code and the specifications.
> You are read-only: no edits, no `git add/commit/checkout/merge/stash/reset`, no Forgejo. `git diff`, `git log`, `git show`, grep, reading files and reading specifications are fine. Other reviewers share this checkout, so you reason from the code and do not build or run tests. When a test would settle a point, name it (crate, test) in the finding.
> Read first: `AGENTS.md`; `.tasks/fix-<name>/fix.md`; `.claude/skills/task-review/checklist.md` and the files it points to for the areas this diff touches. Where the checklist says section, read this change; where it says proposal or plan, read `fix.md`.
> Scope: `git diff <Base> -- <area paths>`. Read every changed file, production and tests. The diff may hold hand edits by the PO; review them like the rest.
> Check each acceptance criterion in `fix.md`: is it met, and which test proves it?
> Output a verdict (approve, approve with minor suggestions, request changes, or redesign) with one sentence of reasoning, a table of acceptance criteria with met or not met and the proving test, then numbered findings. Each finding gives: severity (`Blocker`, `Should fix`, `Nit` or `PO decision`), `path:line`, the problem, why it matters, and a fix sketch in the repo's house style (no comments in the sketch).

Add a row to the Review table of `fix.md` for each round as its reviewers return.

## 3. Triage and fix

1. **Triage** each finding yourself:
   * fix every `Blocker` and `Should fix` unless you can show it is wrong; when you doubt one and it names a test, run that test first;
   * fix a `Nit` when it is cheap;
   * reject a finding only with a one-line reason;
   * put a `PO decision` to the PO with `AskUserQuestion`, and record the answer under Decisions.
2. **Fix.** Make small fixes yourself. Otherwise brief a Sonnet agent from [brief-rules.md](../task-execute/brief-rules.md) with the findings to fix, verbatim.
3. **Verify.** Run `git add -N .`, then read the unstaged `git diff -- . ':!.tasks/fix-<name>'`, which is exactly the fix. Check a fix agent's logs as [brief-rules.md](../task-execute/brief-rules.md#checking-the-logs) says; the gates in step 4 run every affected test again on the final state, so no separate re-run is needed here. Then `git add -A`.
4. **Re-review.** After a fixed `Blocker`, or a fix that grew into a redesign, spawn one fresh reviewer with the Review brief, scoped to the whole change again. A second round is the last: findings that survive it go to the PO in the report, not into another loop.

Done when every `Blocker` and `Should fix` has an outcome: fixed, rejected with a reason, or decided by the PO.

## 4. Gates

Run the local checks of `AGENTS.md` (Testing and merging, and Bootstrap while CI is missing) on the staged change, each in the foreground with Bash `timeout: 600000`: format, clippy and the plan's affected tests for each touched crate, and `.agents/scripts/regen-openapi.sh` after an HTTP contract change.

Whenever a gate changes files, `git add -A` and run the gates again. Record each run in the Gates table of `fix.md`. On a failure, fix the cause (yourself, or with a Sonnet agent briefed like a fix agent) and rerun every gate.

Done when every gate passes on the final staged state.

## 5. Finish

1. Delete `.tasks/fix-<name>/`, then `git add -A`.
2. Without an `origin` remote, leave the change staged and skip to the report. Otherwise ask the PO with `AskUserQuestion` whether to open the PR now. Give the diff summary, the gates run and the flags in the question, and name the branch the PR will target: `main`, or `<Branch>` when `Branch:` is not `main`.
3. On a yes: `git switch -c fix/<name>`, commit the staged change with a subject that says what the fix does and the session's attribution trailers, `git push -u origin fix/<name>` and open the PR to that target with the report below as its body (`fj pr create -B <target> -H fix/<name> -t "<subject>" -F <report file>`). The PR's checks run and are its gate; do not wait for them, and tell the PO that merging once they are green is theirs. On a no, leave the change staged and uncommitted on `<Branch>`: committing and pushing are the PO's.
4. Report:
   * the verdict, and a table of findings with their outcomes (fixed, rejected because ..., decided by the PO as ...), including any survivors of round 2;
   * the acceptance criteria and the tests that prove them;
   * the gates run, with results, and what was not run here;
   * the flags: migration, contract or public API change, new dependency, human steps;
   * the PR link, or that the change is staged and uncommitted on `<Branch>`.

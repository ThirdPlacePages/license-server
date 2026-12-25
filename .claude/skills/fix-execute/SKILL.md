---
name: fix-execute
description: Fix flow, step 1 of 2. Propose, plan and execute a fix in one run on the current branch with Sonnet agents, leaving the change staged and uncommitted. Takes free text, a #issue or a file path. Review it with /fix-review.
argument-hint: "<what to fix: text, #issue or path>"
disable-model-invocation: true
---

# Fix: execute

Take a fix from proposal to a working change in one run, on the current branch. Propose, plan and execute all happen inline: no PRs, no worktrees, no commits. Every agent uses `model: "sonnet"`. The PO reviews the staged change, then runs `/fix-review`, which ends with the PR.

A feature, or anything that needs several PRs, belongs to `/task-propose`.

## 1. Start or resume

1. If `.tasks/fix-*/fix.md` exists, resume. Read it, then `git status --short`, `git add -N .` and `git diff <Base> -- . ':!.tasks/fix-<name>'` for the partial work. Continue from its Stage and Progress. Stage `Review` means Execute is finished: say so and stop.
2. Otherwise `git status --short` must show nothing. Uncommitted changes would blur the review baseline: stop and tell the PO.
3. Take the proposal from the arguments: text as given, `#n` through `fj issue view n --comments`, a path by reading it. With no arguments, ask for it in plain text.
4. Name the fix `fix-<kebab>`, short and not already a folder under `.tasks/`. Create `.tasks/fix-<name>/fix.md` from [fix-template.md](fix-template.md) with `Base:` from `git rev-parse HEAD` and `Branch:` from `git branch --show-current`.

Edit `fix.md` as the work moves: the Stage, Decisions and Progress stay current, with `Updated:` bumped.

## 2. Propose

Read `AGENTS.md` and the `docs/` the fix touches. Send `Explore` agents (`model: "sonnet"`) for wide sweeps, and read the decisive files and specification sections yourself. Finding facts is your job; the PO decides only what you cannot look up.

Write the Proposal and Acceptance criteria into `fix.md`. State, don't narrate. Each criterion is numbered (`AC1`, ...) and testable on its own. Out of scope lists what a reader might expect and the fix leaves alone.

Put a decision to the PO with `AskUserQuestion` when it falls in the area `AGENTS.md` reserves (money, user permissions, privacy, security, cryptographic design, protocol compatibility, product behaviour, public API contracts, data ownership, licensing, long-term architecture), when it needs a migration, or when the proposal is ambiguous in a way the code and specifications cannot settle. Ask in one round: up to 4 questions per call, each standing alone, 2 to 4 exclusive options, your recommendation first with "(Recommended)". Record each answer under Decisions with By `PO`. Record the engineering decisions that shape the fix with By `agent`.

If the work turns out to be a feature (several PRs' worth, or a new surface), say so and ask whether to continue as a fix or switch to `/task-propose`. Stop until the PO answers.

Done when every acceptance criterion is testable, every reserved decision has an answer, and nothing is silently assumed. Set Stage `Plan`.

## 3. Plan

Map the code: every place the fix touches, the existing patterns to reuse, and the tests that cover those places today. Write the Plan into `fix.md`:

* Steps that each name real paths and real symbols, the files it owns, and the acceptance criteria it covers.
* The new tests, and the affected test commands: the crates that cover the owned files, never the whole workspace. New behaviour gets tests, against a real database wherever storage is involved.
* The docs that change, and the flags: migration, HTTP contract change, public crate API change, new dependency, cryptographic design, human steps (marked `(human: PO)`).

Use one agent for the whole fix unless it spans areas. Agents run one at a time, because one checkout shares one `target/`.

Done when every acceptance criterion is covered by a step, and every path, symbol and crate the plan names exists in the repo or is created by a step (checked with `ls` and grep). Set Stage `Execute`, every step `planned`.

## 4. Execute

For each step, in plan order:

1. Mark it `in progress`. Dispatch it with the `Agent` tool (`general-purpose`, `model: "sonnet"`) and a brief built from [brief-rules.md](../task-execute/brief-rules.md).
2. **Verify.** Do not trust the report. Run `git add -N .` so new files show up, then read the whole `git diff -- . ':!.tasks/fix-<name>'` (the unstaged diff is this step's change) against the step, and check that only owned files changed. Check the agent's logs as [brief-rules.md](../task-execute/brief-rules.md#checking-the-logs) says, and re-run only what they leave unproven. Make sure `git status` shows nothing unexpected, such as generated files or build output. Fix small defects yourself and send larger ones back with `SendMessage`. If an agent stalls, resume it once with `SendMessage`; after that, finish the step yourself.
3. Run `git add -A`, then mark the step `done`.

An agent that reports a decision gets the same treatment as in Propose: `AskUserQuestion` straight away, the answer under Decisions, the brief updated. A step waiting on the PO or a human step is `blocked`, with the reason in Notes; its dependents wait and the other steps carry on.

## 5. Finish

1. After an HTTP contract change, `.agents/scripts/regen-openapi.sh`. Then `git add -A`.
2. Set Stage `Review` in `fix.md`.
3. Report:
   * what changed, by area, and the acceptance criteria each part meets;
   * the tests run with their results;
   * the decisions made, with By;
   * the flags: migration, contract or public API change, new dependency, human steps;
   * that the change is staged and uncommitted, on `<Branch>`, reviewable with `git diff --cached`.

Next: `/fix-review`.

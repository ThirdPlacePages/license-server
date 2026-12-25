---
name: task-prepare
description: Stage 2 of the task workflow. Turn a merged proposal into instructions a Sonnet agent can execute: .tasks/<task>/plan.md, one <NN-section>/plan.md per PR-sized section, and progress.md, checked against the current code, reviewed by a fresh Sonnet agent, and opened as the plan PR. Use once a proposal PR is merged, or when invoked as /task-prepare <task>.
argument-hint: "<task>"
---

# Prepare

Write a plan precise enough that a Sonnet agent can complete each section from its section plan, the proposal and the repo alone.

## 1. Start

1. `git fetch origin`. If `.tasks/<task>/proposal.md` is not on `origin/main`, the proposal PR is not merged: stop and say so.
2. If `origin/task/<task>/plan` exists, resume from it (`.agents/scripts/new-worktree.sh task/<task>/plan`). Otherwise, from the main checkout, run `.agents/scripts/new-worktree.sh task/<task>/plan origin/main`. Do all writing in that worktree.
3. Read `AGENTS.md`, the proposal, and the `docs/` it touches.

## 2. Map the code

Find every place the change touches, the existing code whose patterns to reuse, and the tests that cover those places today. Send `Explore` agents (`model: "sonnet"`) for wide sweeps, and read the decisive files yourself. A plan names real paths and real symbols, or says which section creates them. A step that names something neither in the repo nor created by an earlier section is a defect.

Read the specification sections the proposal cites, so each section plan can quote what they require.

If the code or a specification raises a decision `AGENTS.md` reserves for the PO that the proposal did not settle, put it to them with `AskUserQuestion` (same rules as `/task-propose`). Add the answer to the proposal's Decisions table in this PR.

## 3. Cut the sections

A section is one subagent and one commit on the integration branch.

* Split by crate and layer (types, protocol and cryptography before the services that use them, services before the CLI and API) and by stage: a contract comes before its callers.
* Size each section to one area and roughly 300 to 800 changed lines, tests included: small enough to review in one sitting. Fold anything smaller into a neighbouring section of the same area, because every section costs a worktree, a build, an agent, a landing and a review.
* Each section names the sections it comes `After`: none, one or several. It starts once they have landed.
* Sections that can run in parallel own disjoint files. A file that several sections must touch (the root `Cargo.toml`, `Cargo.lock`, a crate's `lib.rs`, the OpenAPI snapshot, a shared doc) goes in the plan's Shared files table, with the order the sections touch it in.
* Sections that add a database migration come `After` one another.
* A section that changes the HTTP contract regenerates the OpenAPI snapshot and comes before the sections that use it.
* Every acceptance criterion is covered by at least one section, and every section serves at least one.
* Each section names its affected tests: the crates and tests that cover the files it owns. The workspace-wide checks run on the PR (`AGENTS.md`, Testing and merging), so no section names them.
* Name sections `NN-kebab-name`, numbered from `01`, each above the numbers of the sections it comes `After`.

Human-only work (account actions, certificates and agreements with EDRLab, DNS, trying a publication in a reading app) is a step marked `(human: PO)` and flagged as human steps.

## 4. Write

In the plan worktree:

* `.tasks/<task>/plan.md` from [plan-template.md](plan-template.md)
* `.tasks/<task>/<NN-name>/plan.md` for each section, from [section-template.md](section-template.md)
* `.tasks/<task>/progress.md` from [progress-template.md](progress-template.md): Stage `Prepare`, every section `planned`

## 5. Adversarial review

Spawn one fresh reviewer: `general-purpose`, `model: "sonnet"`, read-only. Give it the worktree path, the task folder and this brief, and nothing about your reasoning.

> You are reviewing the implementation plan for a task of a Rust implementation of Readium LCP, before it is executed. Be adversarial. You are read-only: no edits, no git state changes, no Forgejo writes.
> Read `AGENTS.md`, then `.tasks/<task>/proposal.md`, `plan.md`, every section plan and `progress.md`, and check them against the code and the cited specifications. Check:
> - Could a Sonnet agent given only one section plan, the proposal and the repo finish that section without guessing? Point at every step that needs a guess.
> - Do the paths, symbols, commands and crates named exist, or does an earlier section create them? Verify them.
> - Is every acceptance criterion covered? Does any section build something the proposal does not ask for?
> - Does every protocol behaviour cite a specification section that says what the plan claims? Does any step rely on memory, or on translating a reference implementation?
> - Are the `After` lists and the parallelism right? Look for hidden shared files, missing ordering, two migrations in parallel, and a caller before its contract.
> - Are the affected tests the right ones, and enough? Does new behaviour get new tests, against a real database wherever storage is involved, hostile input wherever something is parsed, and an independent reference wherever compatibility is claimed?
> - Is any section too large to review in one sitting, or too small to earn its own worktree, agent and review? Is there a simpler design, or existing code or a maintained crate that already does part of this?
> Output numbered findings. Each finding gives the section, the problem, the evidence (file:line, specification section or command output) and a fix.

## 6. Resolve and open the PR

1. Fix the plan. Put any decisions to the PO. Note rejected findings with a reason.
2. In the plan worktree, commit `.tasks/<task>/` (the plans, `progress.md`, and `proposal.md` if decisions were added) and push with `git push -u origin task/<task>/plan`.
3. Open a PR to `main` titled `Plan: <title>`: `fj pr create -B main -H task/<task>/plan -t "Plan: <title>" -F <body file>`. The body has the section table, the waves, and each review finding with its resolution.
4. Give the PO the link. The PO merges it. Never merge it yourself.

Next: `/task-execute <task>`, once the PR is merged.

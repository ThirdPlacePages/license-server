---
name: task-propose
description: Stage 1 of the task workflow. Interview the Product Owner about an idea in rounds of AskUserQuestion until every decision is settled, write .tasks/<task>/proposal.md, and open the proposal PR. Use when the user brings a new idea or feature to work on, or invokes /task-propose [idea]. Bug fixes and small changes go to /fix-execute.
argument-hint: "[idea, a path to an idea file, or the name of a task to resume]"
---

# Propose

Turn an idea into a proposal the PO accepts by merging a PR. Finding facts is your job. Making decisions is the PO's.

## 1. Start

1. `git fetch origin`. Work from `origin/main`.
2. Take the idea from the arguments. A path, or the name of a folder under `.tasks/` that holds `idea.md`, is read as the idea. If there is none, ask for it in plain text.
3. Choose a task name: short, kebab-case, not already a folder under `.tasks/`, a `task/<name>/*` branch on origin or a row in `.tasks/completed.md`. When the idea is a roadmap or too big for one plan, the task is its next unfinished slice: agree the slice with the PO and say what is left for later tasks.
4. If `origin/task/<task>/proposal` exists, resume: open its worktree (`.agents/scripts/new-worktree.sh task/<task>/proposal` checks out the existing branch), read `proposal.md` and the PR's comments, and carry on from its open questions.

## 2. Find the facts

Before the first round, learn what exists today: the crates, public APIs, endpoints, CLI commands, docs and decisions the idea touches, and what the specifications say and existing implementations and clients do about it (`AGENTS.md`, Protocol and cryptography). Send `Explore` agents (`model: "sonnet"`) for wide sweeps of the repo and `general-purpose` agents (`model: "sonnet"`) for the web, and read the decisive sources yourself. Do not block on them. Ask the questions that do not depend on a pending lookup, and hold back only the ones that do.

## 3. Interview

Critically think about the idea being proposed.

Map the idea as a design tree: each decision branches into the decisions that hang off it. The frontier is every open decision whose prerequisites are settled. Ask the whole frontier each round, then wait for the answers.

Each round goes through `AskUserQuestion`:

* Up to 4 questions per call. If the frontier is larger, make further calls in the same round, most fundamental first.
* One decision per question. Each question stands alone, because the PO may see only the dialog: name the thing it is about and say what you found when it matters.
* 2 to 4 mutually exclusive options. Your recommendation goes first, with "(Recommended)" at the end of its label. The PO can always answer "Other".
* Use `preview` to compare concrete alternatives: an API shape, a CLI session, a licence document. Use `multiSelect` only for choices that are not exclusive, such as which surfaces or which profiles.
* A question whose answer depends on another open question waits for a later round.

After each round, recompute the frontier. "Other" answers and notes often open new branches, so follow them.

The tree covers at least the following, where it applies:

* who it is for: an application embedding the crates, a CLI or server operator, the content provider's system that calls the server, a reading app, the person reading;
* behaviour flow by flow, including empty, error and denied states;
* surfaces: crate APIs, CLI, HTTP API, worker, ops;
* scope: what is explicitly out;
* compatibility: specification versions and sections, encryption profiles, the clients and servers it must work with, and how each is verified;
* cryptography and keys, security, privacy and personal data, data ownership and retention, public API contracts, migrations, licensing of new dependencies and test material;
* how we will know it works: the acceptance criteria.

The interview ends when the frontier is empty and nothing is silently assumed. Then summarise the decisions, scope and acceptance criteria in chat, and ask one closing question: write the proposal now, or keep going on a named branch. Write nothing until the PO confirms.

## 4. Write

From the main checkout, run `.agents/scripts/new-worktree.sh task/<task>/proposal origin/main`. In that worktree, write `.tasks/<task>/proposal.md` from [proposal-template.md](proposal-template.md):

* Statements, not narrative. Every decision has its reason.
* Acceptance criteria are numbered (`AC1`, `AC2`, ...) and each one is testable on its own.
* No implementation plan; that is Prepare. Include technical constraints only when the PO decided them.
* Open questions is "None." unless the PO chose to leave something open. In that case, say what it blocks.

## 5. Open the PR

1. In the proposal worktree, commit only `.tasks/<task>/proposal.md` and push it with `git push -u origin task/<task>/proposal`.
2. Open a PR to `main` titled `Proposal: <title>`: `fj pr create -B main -H task/<task>/proposal -t "Proposal: <title>" -F <body file>`. The body has a two-line summary and the number of acceptance criteria.
3. Give the PO the link. The PO merges it to accept. Never merge it yourself.

If the PO asks you to address PR comments, update the same branch.

Next: `/task-prepare <task>`, once the PR is merged.

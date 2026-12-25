# AGENTS.md

This repo is an independent Rust implementation of Readium LCP (License Content Protection) and LSD (License Status Document), compatible with existing LCP reading apps and publications: reusable crates, with a CLI, an HTTP API and a worker as thin apps on top.

Nothing is released yet: change our own APIs, schema and data freely, with no backwards compatibility. Compatibility with the LCP and LSD specifications and with existing clients is the product.

There is no remote git repo, so instead use branches and worktrees and merge to main into main instead of PR

## Protocol and cryptography

These bind every agent, in every flow.

* **Clean room.** Build from the published specifications. The Go servers ([readium-lcp-server](https://github.com/readium/readium-lcp-server), [lcp-server](https://github.com/edrlab/lcp-server)) are for observing behaviour and testing interoperability: clone them outside the repo, describe what they do in your own words, and write our own code. Never translate or copy theirs.
* **No invented behaviour.** Every protocol behaviour traces to a specification section. Look it up rather than answering from memory. Where the specification is unclear, research what existing clients expect, then put it to the PO.
* **Compatibility is proven.** Claim it only where a test proves it, naming the encryption profile and the client or server. A round trip through our own code proves neither compatibility nor security.
* **Cryptography** comes from maintained, reviewed crates; never write a primitive. Post-quantum profiles are experimental, disabled by default, and never issued to a legacy reader.
* **Secrets.** Private keys, passphrases, user keys, content keys and anything confidential from EDRLab stay out of the repo, logs, errors and reports. Tests use throwaway keys.

## Roles

The human Product Owner (PO) decides **what** the product does. The agent owns **how** it is built.

Make engineering decisions yourself. Never silently decide anything that materially affects money, user permissions, privacy, security, cryptographic design, protocol compatibility, product behaviour, public API contracts (crate, CLI or HTTP), data ownership, licensing or long-term architecture. Put it to the PO with `AskUserQuestion`, then record the answer in the task's `proposal.md` (before Execute) or `progress.md` (from Execute on), or in a fix's `fix.md`. Those are deleted, so a protocol, cryptography or architecture decision also gets a record in `docs/decisions/`.

## Workflow

A feature goes through five stages, each run by its skill. Do not improvise a stage. A bug fix or small change that the PO sends to `/fix-execute` follows the [Fix flow](#fix-flow) instead.

| Stage | Skill | Produces | Closed by |
|---|---|---|---|
| Propose | `/task-propose` | `proposal.md`, after an interview, in a PR | the PO merging the proposal PR |
| Prepare | `/task-prepare <task>` | `plan.md`, one `<NN-section>/plan.md` per section and `progress.md`, reviewed, in a PR | the PO merging the plan PR |
| Execute | `/task-execute <task>` | one commit per section on the integration branch, affected tests green, built, pushed, and the PO's changes from testing it | the PO saying the branch is ready for Review |
| Review | `/task-review <task>` | the sections' commits reviewed in chunks, the findings in `review.md`, the fixes landed as further commits on the integration branch, a PR to `main` with its checks green on the tip, the `.tasks/completed.md` row added and the task folder deleted, the PR merged into `main` | the agent merging into `main` |
| Complete | `/task-complete <task>` | the task's worktrees, branches and leftover PRs cleaned up | the agent |

A stage starts only when the one before it is closed. A new session finds out where a task stands from its `progress.md` before doing anything else.

### Task folder

```text
.tasks/
├── completed.md              one row per completed task: date, task, PR
├── ideas.md                  the PO's backlog of raw ideas
├── <idea>/idea.md            a longer idea or roadmap, input to /task-propose
├── <task>/                   kebab-case name, also used in branch names
│   ├── proposal.md           what and why
│   ├── plan.md               how: approach, sections, waves, shared files
│   ├── progress.md           where the task stands
│   ├── review.md             findings of Review and their outcomes
│   └── <NN-section>/plan.md  instructions for one section
└── fix-<name>/fix.md         proposal, plan and progress of one fix, uncommitted, deleted by /fix-review
```

A task's `plan.md` may override a stage skill's steps. Where it does, the plan wins.

An idea folder is not a task folder: it belongs to the PO, and no stage deletes it. A roadmap becomes several tasks, one slice at a time.

A task folder is deleted by the last commit of Review, before the merge into `main`, so nothing outside a task folder links into it. Anything that must outlive the task goes into `docs/`.

### Sections

* A section is one subagent and one commit on the integration branch, small enough to review in one sitting. Review adds fix commits to it. Every commit of a section carries the trailer `Section: <NN-name>`, which is how its commits are listed (`git log --grep '^Section: <NN-name>$'`).
* Each section lists the sections it comes `After`: none, one or several. It starts once they have landed.
* Sections that run in parallel own disjoint files. A file several sections touch is listed under Shared files in `plan.md`, with its order.
* At most one database migration is in flight: sections that add one come `After` one another.

### Branches

| Branch | Cut from | Merged into |
|---|---|---|
| `task/<task>/proposal` | `main` | `main`, by the PO |
| `task/<task>/plan` | `main` | `main`, by the PO |
| `task/<task>/integration` | `main`, once the plan is merged | `main`, at the end of Review |

From Execute on, the integration branch is the task's only branch. Its PR to `main`, opened in Review once the fixes have landed, is the task's only PR after the plan. A section is built in a detached worktree cut from the integration tip. The orchestrating session cherry-picks its commit onto the integration branch and pushes. Never rebase or force push.

The live `progress.md` and `review.md` are the ones on `task/<task>/integration`. Only the orchestrating session edits them, in the integration worktree.

### Agents

* The orchestrating session owns git and Forgejo: it commits, pushes, opens and merges PRs, and edits `progress.md`. Subagents never commit, push or call Forgejo.
* Implementation and fix agents are `general-purpose` with `model: "sonnet"`.
* Review agents use `model: "opus"`. Each one starts fresh and works read-only; it gets the artefact to review, not your reasoning.
* Fact-finding goes to agents with `model: "sonnet"`: `Explore` for this repo, `general-purpose` for specifications and reference implementations on the web. Never ask the PO for a fact you can look up.
* At most 6 subagents run at once.
* Parallel work happens in worktrees at `../tpp_drm_worktrees/<name with / replaced by ->`, made from the main checkout. `.agents/scripts/new-worktree.sh <branch> [base-ref]` makes the worktree of a task branch. `.agents/scripts/new-worktree.sh --detach <label> <ref>` makes the scratch worktree of a section or a review fix: it has no branch, never pushes, and `.agents/scripts/rm-worktree.sh <label>` removes it once its commit has landed. Never use the Agent tool's `isolation: "worktree"`, and never switch branches in the main checkout.
* Briefs are self-contained: the worktree, the files to read, the files it owns, the exact test commands, and the standing rules in `.claude/skills/task-execute/brief-rules.md`.

### Fix flow

A bug fix or small change takes two skills on the current branch, run by Sonnet agents only. The PO chooses the flow by the skill they call.

| Step | Skill | Produces | Closed by |
|---|---|---|---|
| Execute | `/fix-execute <text, #issue or path>` | `.tasks/fix-<name>/fix.md` (proposal, plan, progress), the change, affected tests green | the change staged and `fix.md` at Stage `Review` |
| Review | `/fix-review` | findings fixed, affected tests green, `fix.md` deleted, and when the PO agrees a branch and a PR | the report to the PO |

The PO reviews the staged change between the two steps. The Agents, Forgejo and Testing rules apply, except:

* No worktrees. No branches, commits, pushes, PRs or Forgejo writes until the last step of `/fix-review`, which asks the PO with `AskUserQuestion` whether to open the PR now. On a yes it commits the staged change to a new branch `fix/<name>`, pushes it and opens the PR, to `main` or, when the fix started on another branch, to that branch. The PR's checks are its gate, and merging it once they are green is the PO's. On a no the change stays staged and uncommitted on the current branch, and committing and pushing are the PO's.
* Every agent uses `model: "sonnet"`, reviewers included. Agents share the checkout and its `target/`, so implementers run one at a time.
* A decision `AGENTS.md` reserves for the PO goes to them with `AskUserQuestion`, and the answer is recorded in `fix.md`. A fix that grows into a feature is handed to `/task-propose`.
* A new session finds out where a fix stands from the Stage in `fix.md`.

### Other changes

Not every change must go through those two flows. It is acceptable to make changes without them. Don't force the flows onto the user.

## Testing and merging

* **Local: the crates you touched.** A section, a review fix, a fix-flow step or a direct change runs, for each crate it touches, `cargo fmt -p <crate>`, `cargo clippy -p <crate> --all-targets -- -D warnings` and the tests it affects with `cargo test -p <crate>`. After an HTTP contract change it also runs `.agents/scripts/regen-openapi.sh`; the change that adds the HTTP API adds that script, the committed OpenAPI snapshot and its drift test. The whole workspace is the PR's job.
* Check `docker ps` before a session's first test run. Without Docker, tests that need a container cannot run: run the others, build the rest with `cargo test -p <crate> --no-run`, and name every test that did not run in the report, in `progress.md` or `fix.md`, and in the PR.
* Run builds and tests in the foreground with the Bash `timeout: 600000`, one crate per call.
* **On a PR: the checks.** The workflows in `.forgejo/workflows/` run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings` and `cargo test --workspace --all-features` on every PR to `main`. Merge only a PR whose checks are all green on a head that is up to date with `main`; nobody pushes to `main`. Wait with `.agents/scripts/wait-ci.sh <PR>`, which exits 0 when they are all green. A test listed under Known flaky tests in `docs/testing.md` that fails and passes when its job is run again counts as green: re-run the job (`fj run rerun <run> --failed`) and record the flake.
* **The end** is a PR whose checks are green on its final tip: a task's integration branch in Review, once every section has landed and `origin/main` is merged in; the top PR of a stack; or a direct change. Nothing merges before that. The fix flow's PR ends the same way.

## Bootstrap

The change that adds CI deletes this section.

* Both flows need a first commit. The task flow also needs an `origin` remote on Forgejo with `main` pushed. When one is missing, tell the PO; creating it is theirs.
* While `.forgejo/workflows/` is missing, no check reports and `wait-ci.sh` only times out. The orchestrating session runs the three workspace commands of the checks itself on the final tip and records the result, which stands in for the checks. A change with no Cargo workspace to check counts as green.

## Code

* Write code that documents itself. Public items of library crates carry rustdoc; write no other comments unless absolutely necessary.
* Production paths do not panic: no `unwrap`, `expect`, `panic!` or unchecked indexing. Errors are typed and never silently discarded.
* Dependencies point inward. Domain, protocol and cryptography crates take no HTTP framework or database dependency, publication processing needs no running server, and the CLI and API hold no business logic of their own.
* Add an abstraction (trait, generic, configuration layer, feature flag) only for a concrete need.
* Before adding a dependency, check its maintenance, licence and security advisories, and say why in the PR.
* Make the smallest change that meets the acceptance criteria, matching the surrounding code.

## Definition of done

* New behaviour has tests, and the PR's checks are green.
* Tests that touch storage run against the real database engine (PostgreSQL through Testcontainers, SQLite on a file), never an in-memory fake or a mocked repository. Mock only pure logic with no I/O.
* Everything that parses outside input (publications, licences, requests) has tests with malformed and hostile input.
* Authorization, error handling, data consistency, concurrency and edge cases were considered.
* The CLI and API are usable where the change reaches them.
* Docs are updated in the same PR, describe the system as built, and never link into `.tasks/`.
* Clippy reports nothing. Where a lint misfires on correct code, `#[allow(...)]` it at the narrowest scope and say why in the PR.
* No unnecessary complexity was introduced.

## Priority order

When requirements conflict and no decision covers it, ask the PO rather than picking a business rule. Otherwise prioritise in this order:

1. Protocol correctness
2. Compatibility with existing LCP clients and publications
3. Cryptographic correctness
4. Security and data integrity
5. Testability
6. Performance
7. Developer experience

Security gives way to compatibility only where the specification or an existing client requires the weaker behaviour.

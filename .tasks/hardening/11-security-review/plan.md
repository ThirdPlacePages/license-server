# 11: Security review of the whole code base

After: 05-dependency-audit, 09-fuzz-run, 10-operations-docs

## Goal

Review the whole repository for security with fresh, read-only Opus agents, one per area, and fix every finding of high or critical severity, each fix checked by a second fresh reviewer. Record every finding, its severity and its outcome in `docs/implementation/security-review.md`, which says plainly that this was a review by agents, not an audit.

This section is run by the orchestrating session itself (plan E11): it dispatches the reviewers and the fix agents below and lands one commit per fix, each with the trailer `Section: 11-security-review`. It overrides `/task-execute` step 3 for this section only.

## Acceptance criteria

- AC8: "No finding of high or critical severity from the security review is open."
- Proposal D3: the review is recorded as a review by agents and is not called an audit. Proposal D9: the severity scale, and that medium and low findings may stay open with a reason.

## Specification

None new. Reviewers check the code against the records and specification analyses it cites (`docs/decisions/`, `docs/specifications/`), `AGENTS.md` (Protocol and cryptography, Code) and `docs/conventions.md`.

## Files

Owns:
- `docs/implementation/security-review.md`: create
- `docs/implementation/risk-register.md`: modify, rows for findings left open (medium or low) and accepted
- For each fix: the files the fix agent's brief names, with its regression test

Must not touch:
- `AGENTS.md`. Protocol behaviour, cryptographic design and public contracts: a fix that needs a change to one is put to the owner's delegate (the run) and recorded in `progress.md` as a decision before it is made.

## Steps

1. Severity (proposal D9), written at the top of `security-review.md`:
   - critical: remote, unauthenticated compromise of keys, licences, publications' content or the host; or a way to make the server issue or accept licences it must not.
   - high: an unauthenticated reader or an authenticated admin client gets data, rights or effects beyond its role; a secret reaches a log, an error or a file readable by others; a remote crash or a resource exhaustion that one request or a small number of requests cause past the documented limits; a cryptographic check that can be skipped.
   - medium: needs an unlikely position or configuration, or is bounded by a documented limit, or leaks metadata that is not personal.
   - low: hardening, defence in depth, documentation that could lead an operator to an unsafe setting.
2. Reviewers: six fresh agents, `general-purpose`, `model: "opus"`, read-only (no edits, no git state changes), started together (at most six at once: `AGENTS.md`). Each gets the worktree path of the integration tip, its area, the files to read, and this brief, and nothing of the plan's reasoning:
   > You are reviewing, for security, part of an independent Rust implementation of Readium LCP and LSD (a licence server for protected e-books). Be adversarial and concrete. You are read-only: no edits, no git state changes. Read `AGENTS.md`, `docs/conventions.md` and the records under `docs/decisions/` that your files cite. Then read every file of your area and look for: secrets (keys, User Keys, Content Keys, passphrases, tokens, database passwords) reaching logs, errors, files readable by others, command lines or the environment of a child process; authentication and authorisation gaps; input that can crash the process, exhaust memory, disk, file descriptors, processes or time beyond a documented limit; injection (SQL, paths, headers, terminal escapes); TOCTOU and races on files and rows; cryptographic misuse (unchecked signatures, reused nonces, non-constant-time comparisons of secrets, weak randomness); privacy (personal data kept, logged or returned beyond records 0015 and 0023); unsafe defaults; and anything that contradicts a record. For each finding give: an id `<area>-<n>`, a title, the severity on this scale: <the scale of step 1, verbatim>, the evidence (file:line and the code path from outside input to the effect), why it matters, and a fix. Say "no finding" for a check that passed when it is one the area is known for. Do not report style. Output numbered findings only.
   Areas:
   - A `crates/lcp-crypto/**`, `crates/lcp-license/src/{issue,render,verify}.rs` (keys, signing, sealing, verification, the experimental profile behind `experimental-pq`).
   - B `crates/lcp-protocol/**`, `crates/lcp-license/src/{interaction,lifecycle,transition,status_document}.rs` (parsing, canonical form, LSD rules).
   - C `crates/lcp-publication/**` (EPUB and PDF processing, ZIP, XML, the isolation of record 0029).
   - D `crates/lcp-store/**`, `crates/lcp-service/**` (storage, transactions, sealed values, files, configuration and key loading, tokens, backups).
   - E `crates/lcp-api/**`, `crates/lcp-cli/**` (HTTP surface, authentication, rate limits, proxies, logging, uploads, terminal output, command-line secrets, the PDF child's start).
   - F `.agents/scripts/**`, `fuzz/**`, `deny.toml`, `docs/operations/**`, `docs/testing.md` (containers and their bindings, files with keys, advice to operators).
3. Consolidate: merge duplicates across areas, keep the higher severity when reviewers differ and say why, and drop a finding only with a written reason (false positive with the code that disproves it). Write every finding into `security-review.md` as found, before any fix.
4. Fix every critical and high finding: one fix agent per finding (or per group of findings in the same file), `general-purpose`, `model: "sonnet"`, in a scratch worktree `task/hardening/11-fix-<id>` cut from the integration tip, with a brief built from `.claude/skills/task-execute/brief-rules.md`: the finding verbatim, the files it may change, the regression test to add (it fails before the fix), and the affected tests to run. Verify, commit (`11 security-review: fix <id>: <summary>`, trailer `Section: 11-security-review`), land on the integration branch one at a time. Then a fresh `opus` reviewer, read-only, gets the finding and the fix's diff and answers "closed" or what remains; a remaining problem goes back to a fix agent.
5. Medium and low findings: fix those whose fix is local and under about 50 lines the same way; record the others as open with the reason, the risk-register row and who would decide (the owner).
6. `security-review.md`: the date, the commit reviewed, the method (six areas, reviewers' model, read-only, fixes re-checked), the statement "This was a review by AI agents. It is not an audit by people and makes no claim an audit would" (proposal D3), the severity scale, and one row per finding: id, area, title, severity, status (`fixed` with commit, `open` with reason, `rejected` with reason), the regression test. No exploit recipe beyond what the fix's test shows.
7. Record in `progress.md` under Decisions during execution every finding whose fix touched protocol behaviour, cryptography or a public contract, with the decision taken under the delegated role.

## Tests

New: one regression test per fixed finding, named in the table.

Run (affected only): each fix agent runs its crate's fmt, clippy and affected tests (`brief-rules.md`); after the last fix the orchestrator runs the workspace checks of `AGENTS.md` and the two default-feature checks of `.agents/scripts/check.sh`, and `.agents/scripts/fuzz.sh build` and `.agents/scripts/audit.sh` when a fix touched a parser or a dependency.

## Docs

- `docs/implementation/security-review.md`: created; `docs/implementation/risk-register.md`: open findings.

## Flags

Run by the orchestrator (plan E11); several commits; possible changes anywhere in the code, each with a regression test.

## Manual checks

- (human: PO) An audit by people, if wanted, is outside this task (proposal, Out).

## Notes

- Reviewers get the code, not this plan's conclusions (`AGENTS.md`, Agents: an agent handed a hypothesis returns it confirmed).
- Findings in a third-party crate go to the dependency audit's exceptions (05's page) and the risk register, with what contains them.

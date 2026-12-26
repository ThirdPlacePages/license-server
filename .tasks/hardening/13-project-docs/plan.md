# 13: Project files: security policy, contributing, roadmap, status and decisions

After: 11-security-review, 12-interop-certification

## Goal

Write the project's root files for contributors and reporters, `SECURITY.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `IMPLEMENTATION_STATUS.md` and `DECISIONS.md` (an index of `docs/decisions/`), and bring `README.md` to the state after Phase 7.

## Acceptance criteria

- AC7: "The documented procedures and the files listed under Scope exist and describe the system as built." Here: "`SECURITY.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `IMPLEMENTATION_STATUS.md`, `DECISIONS.md` (an index of `docs/decisions/`)".
- Proposal, Constraints: "`SECURITY.md` names no personal address; the owner fills in the reporting contact." Proposal D11.
- Proposal D3: the security review is a review by agents, not an audit.

## Specification

None.

## Files

Owns:
- `SECURITY.md`, `CONTRIBUTING.md`, `ROADMAP.md`, `IMPLEMENTATION_STATUS.md`, `DECISIONS.md`: create
- `README.md`: modify

Must not touch:
- `AGENTS.md` (the owner's rules file), `DECISIONS_FOR_REVIEW.md` (the run's), `LICENSE`.
- `docs/**`: link to pages, never restate them at length; a page found wrong is reported.

## Steps

1. Read `AGENTS.md`, `README.md`, `docs/conventions.md`, `docs/testing.md`, every record title under `docs/decisions/`, `docs/implementation/{feature-matrix,risk-register,security-review,fuzzing,dependency-audit,interoperability,certification,compatibility-matrix}.md`, `docs/operations/README.md`, `.tasks/completed.md` and `.tasks/ideas.md` (the backlog, for the roadmap; read only), and `.tasks/drm/idea.md` (Phases and Initial scope boundaries).
2. `SECURITY.md`: supported versions (nothing released: the `main` branch only); how to report: a line `Report privately to: <reporting contact, to be filled in by the project owner>` and no address of anyone (proposal D11); what to include, what not to send (no keys or licences of real users); what is in scope (the crates, the CLI, the API, the scripts) and out (the operator's TLS, proxy and hosting: proposal, Out); what has been done (the review by agents, `docs/implementation/security-review.md`, stated as not an audit; fuzzing; the dependency audit) and the known limits (link the risk register; on macOS the PDF child has no memory limit, and on every system PDF isolation contains crashes and resource exhaustion but not code execution, since the child runs as the server's user and could read its key files and database, record 0029; the experimental profile is not for production, record 0028).
3. `CONTRIBUTING.md`, for people: the clean-room rule and what it forbids (record 0016; no copying from the Go servers; no EDRLab material in the repository; no `.go` file read to write ours), no invented protocol behaviour (every behaviour cites a specification section), compatibility claims only with a test, cryptography from maintained crates, how to build and run the checks (`.agents/scripts/check.sh`, the per-crate commands, Docker for PostgreSQL tests), the other scripts (`linux-test.sh`, `fuzz.sh`, `audit.sh`, `load.sh`, the interop scripts) and when to run them (`docs/testing.md`), code rules in short with a link to `docs/conventions.md`, decisions as records in `docs/decisions/`, the licence of contributions (MIT, `LICENSE`). Point to `AGENTS.md` for the agent workflow without restating it.
4. `ROADMAP.md`: done (Phases 0 to 7, one line each with the main records); next, from the idea's Initial scope boundaries and Phase 7 and from `.tasks/ideas.md` items still open, without promising dates: certification steps that need people (`certification.md`), reading-app trials, an audit by people, what is deferred (language bindings, GUI administration, multi-tenancy, production post-quantum). Mark each as the owner's to schedule.
5. `IMPLEMENTATION_STATUS.md`: one table per area (protocol, cryptography, publications, licences, status lifecycle, storage, service, API, CLI, experimental profile, operations): feature, state (built and tested, built with known limits, not built), evidence (the test or script, linking `interoperability.md` for proofs against other implementations), and the limits with links to the risk register. Derive the rows from `feature-matrix.md` and the code on the tip; claim compatibility only where `interoperability.md` shows it, with the profile and tool.
6. `DECISIONS.md`: a table of every record in `docs/decisions/` (number, title from its first line, status line, date, and the records it amends or is amended by), in number order, linking each file; a sentence that records are the source and this is an index. Check it lists every file: `ls docs/decisions/*.md | wc -l` equals the table's rows.
7. `README.md`: State (Phase 7 built: the crates, the CLI and the API; what is proven and against what, linking `interoperability.md`; no compatibility with a reading app claimed), the crate list (every crate of the workspace), Layout (add `fuzz/`, `docs/operations/`), Checks (the workspace checks and the other scripts), Documentation (links to the five new files, `docs/operations/README.md`, `docs/implementation/security-review.md`), Licence.
8. Check every link of the six files resolves to a file in the repository (a small shell loop over the Markdown link targets) and that none points into `.tasks/` (`AGENTS.md`: docs never link into `.tasks/`).

## Tests

New: none.

Run (affected only):
- The link check of step 8 and the count of step 6.

## Docs

- The six files of this section.

## Flags

Human step: the owner fills in the reporting contact of `SECURITY.md`.

## Manual checks

- (human: PO) Put the reporting contact into `SECURITY.md`.

## Notes

- `.tasks/ideas.md` is the owner's backlog: read it, do not edit it, and do not link to it.

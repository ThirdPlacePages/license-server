# 09: Decision pack

After: 08-compatibility-provenance

## Goal
Give the product owner the risks, the estimate, the questions for EDRLab and every open decision, and keep the decisions already made.

## Acceptance criteria
- AC7: A risk register, a revised implementation estimate, the questions for EDRLab and the decisions that need the product owner, each with options and a recommendation, are committed under `docs/`.
- AC8: Each protocol, cryptography or architecture decision in this proposal has a record in `docs/decisions/`.

## Specification
- LCP §5.5.1: a reading app validates the provider certificate against its embedded root.

## Files
Owns:
- `docs/implementation/risk-register.md`, `estimate.md`, `edrlab-questions.md`, `open-decisions.md`: create
- `docs/decisions/0001-*.md` to `0008-*.md`: create
- `docs/implementation/provenance.md`: modify, to add the sources of the documents above

Must not touch:
- every other file under `docs/`

## Steps
1. Read every document under `docs/`, the proposal and `.tasks/drm/idea.md` §5 and §10. Collect the items to place:

```bash
grep -rn 'PO decision: yes' docs
grep -rn -A20 '^## Decisions for the product owner' docs
grep -rn 'Open question:' docs
```

   Every hit of the first two goes into `open-decisions.md`, once. Every open question goes into `edrlab-questions.md` if only EDRLab can answer it, into `open-decisions.md` if it is a product choice, into `risk-register.md` if it is a risk, and otherwise stays where it is.
2. `risk-register.md`: table of ID, risk, likelihood, impact, mitigation, what would settle it. Cover at least: whether EDRLab supplies its library for Rust and our platforms and allows MIT code to link it; verification on iOS and Android; test certificate rotation; canonical form differences; advisories against chosen crates; and every risk the other documents raise.
3. `estimate.md`: for phases 1 to 7 of the idea, the expected tasks, sections, rough changed lines, human steps, dependencies and main uncertainty. State the basis. No dates or durations: there is no basis for them.
4. `edrlab-questions.md`: a self-contained draft the product owner can send, with no personal or project data beyond what the question needs. Do not send it.
5. `open-decisions.md`: the items of step 1 and these three: whether tests may use EDRLab's published test certificate and key, given that `AGENTS.md` requires throwaway keys and reading apps validate against their embedded root (LCP §5.5.1); whether files produced by the Go server may be committed as test fixtures; and whether agents writing production code may read the Go servers' source. Each entry: context with links, 2 to 4 options, a recommendation, the consequence, and the phase that needs the answer.
6. Decision records, one per file, each with Status (`Accepted`), Date (2026-12-25), Context, Decision and Consequences:

| File | Proposal decision |
|---|---|
| `0001-server-operator-first.md` | D2 |
| `0002-sales-and-lending.md` | D3 |
| `0003-epub-then-pdf.md` | D4 |
| `0004-mit-licence.md` | D5 |
| `0005-no-edrlab-material-in-repository.md` | D6 |
| `0006-post-quantum-room-only.md` | D7 |
| `0007-required-reading-apps.md` | D8 |
| `0008-own-admin-api.md` | D10 |

   D1, D9 and D11 concern only how this task was run and get no record.
7. A record states only what the proposal decided, and links to the documents that bear on it.
8. Add any source that only your documents use to the provenance table.

## Tests
New:
- None: documentation.

Run (affected only):
- `ls docs/decisions | wc -l` prints 8.
- The check in `../doc-rules.md`.

## Docs
- The files listed under Owns.

## Flags
None.

## Manual checks
None.

## Notes
- 400 to 600 lines in total.
- The decision records and the four documents need no `## Decisions for the product owner` section.

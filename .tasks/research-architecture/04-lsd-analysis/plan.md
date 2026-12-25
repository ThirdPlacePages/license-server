# 04: LSD analysis

After: 01-feature-matrix, 02-observed-server

## Goal
Explain the status document, every state and transition, and every interaction, for sales and for loans.

## Acceptance criteria
- AC2: `docs/specifications/` holds the LCP, LSD, cryptography and publication analyses. Every claim cites a specification section, a URL or an observation, and fact, inference and open question are told apart.
- A transition table lists, for every status and every trigger, the result and its source.
- Every `required` and `optional` LSD row of the matrix is discussed or cited.

## Specification
- LSD §2.1 to §2.7, §3.1 to §3.5, §4.
- `schema/status.schema.json`.
- `notes/lcp-profile-upgrade.md` (several `license` links).
- RFC 7807 (problem details), RFC 6570 (URI templates).
- Reading app sources (`../doc-rules.md`).

## Files
Owns:
- `docs/specifications/lsd-analysis.md`: create

Must not touch:
- `docs/implementation/`: owned by 01 and 02

## Steps
1. Describe the status document: members, types, links, `potential_rights`, events, media type and transport rules.
2. Build the transition table: statuses `ready`, `active`, `revoked`, `returned`, `cancelled`, `expired` (§2.3) against register, return, renew, revoke, cancel and expiry. Where the specification is silent, write `Open question:` with the observed behaviour. Do not invent a rule.
3. Describe each interaction: method, parameters, success response, status codes, failure types and localisation.
4. Say which statuses and interactions apply to a permanent purchase and which to a loan.
5. Describe the link with the License Document: the `status` relation, `updated` timestamps, fetching a fresh licence, several `license` links by profile (§3.2). The Profile Upgrade note says link order matters for legacy clients while LSD §3.2 says it does not: record it as an ambiguity.
6. Read the three reading apps' code for: when they fetch the status document, how they register and name a device, renew, return, fetch a fresh licence, choose among links, and what they do with each status and error.
7. Give the design inputs for later tasks: concurrent register, renew and return; the clock that decides expiry; device identifiers and names as personal data the product owner must decide about.
8. Compare with the observed behaviour (`OBS-` IDs) and record each divergence.

## Tests
New:
- None: documentation.

Run (affected only):
- The uncited requirements script of `../doc-rules.md`: document `docs/specifications/lsd-analysis.md`, prefix `LSD`.
- The check in `../doc-rules.md`.

## Docs
- `docs/specifications/lsd-analysis.md`: new, 300 to 450 lines.

## Flags
None.

## Manual checks
None.

## Notes
- Several table rows of §3 are very long lines in the source: read them whole.

# 03: LCP analysis

After: 01-feature-matrix, 02-observed-server

## Goal
Explain what a License Document is, what reading systems do with it, and where the specification is unclear.

## Acceptance criteria
- AC2: `docs/specifications/` holds the LCP, LSD, cryptography and publication analyses. Every claim cites a specification section, a URL or an observation, and fact, inference and open question are told apart.
- Every `required` and `optional` row of the matrix for LCP §3, §7 and the licence and link schemas is discussed or cited.

## Specification
- LCP §1.3 (overview), §3.1 to §3.8 (document, content conformance, `encryption`, `links`, `rights`, `user`, `signature`), §7.1 to §7.5 (reading system behaviour).
- `schema/license.schema.json`, `link.schema.json`; `registries/relations.md`, `rights.md`, `user.md`.
- `notes/lcp-key-retrieval.md`, `notes/lcp-profile-upgrade.md`.
- Reading app sources (`../doc-rules.md`).

## Files
Owns:
- `docs/specifications/lcp-analysis.md`: create

Must not touch:
- `docs/implementation/`: owned by 01 and 02

## Steps
1. Describe each object of the License Document: members, types, which are required, defaults, and media types and file locations. Cite matrix IDs.
2. Compare every example in §3 with the tables and the schema. Examples are informative (§1.4): record each disagreement as an ambiguity, including the encoding of a link's `hash` (§3.5 table and example).
3. Describe rights semantics, the registries and vendor extensions.
4. Describe what a reading system does with our licence (§7): detection, validation, publication download and integrity check, key prompts, rights.
5. State what parsing a licence we did not create requires: unknown members are ignored (§7.2) yet still covered by the signature (§5.3).
6. Read the three reading apps' code for: how a licence is parsed and validated, which members or values they require beyond the specification, how unknown members, `hash` and `length` are handled, and how rights are applied. Record it per ambiguity and in a short table.
7. Describe what a server would have to do to support key retrieval and profile upgrade, without recommending either as required.
8. Compare with the observed licences (`OBS-` IDs) and record each divergence.
9. Leave algorithms, key derivation, canonical form and certificates (§4 to §6) to the cryptography analysis: name it, do not repeat it.

## Tests
New:
- None: documentation.

Run (affected only):
- The uncited requirements script of `../doc-rules.md`: document `docs/specifications/lcp-analysis.md`, prefixes `LCP-3 LCP-7 LCP-schema`.
- The check in `../doc-rules.md`.

## Docs
- `docs/specifications/lcp-analysis.md`: new, 300 to 450 lines.

## Flags
None.

## Manual checks
None.

# Revised implementation estimate

The work expected for phases 1 to 7 of the roadmap, counted in tasks, sections and changed lines. It gives no dates or durations: there is no basis for them.

## Basis

- A task and a section are those of [`AGENTS.md`](../../AGENTS.md): a section is one subagent and one commit, small enough to review in one sitting.
- The scope is the [architecture proposal](../architecture/architecture-proposal.md): nine crates, five tables, the admin and reader routes and the CLI. The [feature matrix](feature-matrix.md) holds 183 required and 62 optional requirements.
- It assumes the decisions taken in the [open decisions](open-decisions.md#decisions-taken), which depart from the recommendation for OD-13 and OD-28. Another choice changes the figures, most of all for OD-3, OD-24 and OD-25.
- Inference: every number below is judgment from counting those pieces. No code exists, so no line figure is measured. A section is assumed to change 300 to 900 lines, tests included.

## Size by phase

| Phase | Tasks | Sections | Changed lines | Depends on |
| --- | --- | --- | --- | --- |
| 1 Workspace and foundations | 1 | 5 | 2,000 to 4,000 | Approved architecture; OD-1 to OD-10 |
| 2 Cryptography and publications | 2 (EPUB, PDF) | 10 | 5,000 to 8,000 | Phase 1 |
| 3 Licensing engine | 1 to 2 | 5 to 7 | 3,000 to 5,000 | Phases 1 and 2 |
| 4 Status documents, storage, reader routes | 2 | 9 to 11 | 5,000 to 8,000 | Phase 3 |
| 5 Admin API, CLI, operations | 2 to 3 | 8 to 10 | 4,000 to 7,000 | Phase 4 |
| 6 Post-quantum | 2 | 4 to 6 | 1,500 to 3,500 | Phases 3 and 5 |
| 7 Production hardening | 3 to 4 | 8 to 12 | 3,000 to 6,000 | All phases; EDRLab |
| All | 13 to 16 | 49 to 61 | 23,500 to 41,500 | |

## What the sections are

| Phase | Expected sections |
| --- | --- |
| 1 | Workspace, lints, errors, logging and licence file; License Document model and parsing with limits; Status Document and Problem Details; canonical form; schema checks |
| 2 | Basic profile and value format; certificates and signing; test support; ZIP reading and limits; package documents and clear set; encryption and `encryption.xml`; inspection and decryption; interoperability harness; PDF reading; `.lcpdf` package |
| 3 | Licence records and issue; credential checks and choice; User Key, user fields and rights; verification; profile registry and plug-in point; checks with `lcpchecker` |
| 4 | Status rendering; register and return; renew; revoke, cancel and expiry; schema and migrations; transactions and concurrency; use cases; reader routes with the OpenAPI snapshot; query parsing and problem types; rate limits |
| 5 | File store and upload; admin routes; authentication; offline commands; admin commands; configuration; health and readiness; purge; local setup |
| 6 | Library survey; profile and certificate design; signing; key establishment; migration tests |
| 7 | Security review; dependency audit; fuzzing; concurrency, performance and recovery; key rotation; operating and backup guides; production profile; certification samples |

## People and uncertainty

Every task also needs the owner to approve its proposal and plan and to try the branch (`AGENTS.md`, Workflow).

| Phase | Human steps | Main uncertainty |
| --- | --- | --- |
| 1 | Answer the Phase 1 decisions; name the copyright holder of the MIT licence | Whether the signed form chosen is the one reading apps compute |
| 2 | Send the [questions for EDRLab](edrlab-questions.md); supply the test certificate outside the repository (OD-11); open publications in Thorium | Whether apps open our packages; unobserved publication cases |
| 3 | Ask for the test-grade library (OD-39); build a test app and try it on a device | Certificate dates the reading library checks; the production library's interface |
| 4 | Set loan period, maximum and retention; register, renew and return in Thorium | Transitions LSD does not state; concurrency on two databases |
| 5 | Connect the operator's platform; provide TLS | What that platform needs for authentication and downloads |
| 6 | Review the cryptographic design | Libraries not surveyed; no reader accepts a new profile |
| 7 | Join EDRLab, sign the Terms of Use, pay the [fees](compatibility-matrix.md#fees), receive the certificate, key and library, buy e-readers, send the certification samples | The library, the terms and the certification outcome |

## Changes to the roadmap's order

- Storage moves from Phase 5 to Phase 4, whose acceptance asks for status that survives a restart and handles concurrent requests.
- The reader-facing routes move to Phase 4, whose acceptance asks that reading apps can interact. Phase 4 therefore adds the OpenAPI script, snapshot and drift test (`AGENTS.md`, Testing and merging).
- CI from Phase 1 is dropped: `AGENTS.md` has no remote and no CI, and the workspace checks run locally.
- No worker is built (OD-66).
- The roadmap's acceptance is narrowed. Phases 2, 3 and 4 ask that existing compatible readers open, accept and interact; they can show that only for Thorium, in the basic profile. iOS and Android wait for EDRLab's test-grade library (OD-39), and e-readers for production access in Phase 7 (OD-68), as [record 0016](../decisions/0016-clean-room-and-test-material.md) decides.
- Phase 2 asks that reading apps open a publication before Phase 3 issues licences. Inference: the observed server can license a publication of ours through its publication notice ([OBS-30](observed-lcp-server.md#obs-30-provider-endpoints-used)), outside the repository.
- PDF follows EPUB ([record 0003](../decisions/0003-epub-then-pdf.md)). The roadmap (§10) defers it if it would significantly delay the first release; the figures keep it in Phase 2.

## Decisions that move the estimate

| If | Effect |
| --- | --- |
| The crate set changes (OD-3) | One library and two apps drops most of the boundaries between crates and some Phase 1 work; the roadmap's fifteen adds six crates and their setup |
| The cryptographic backend changes (OD-13) | The cryptography sections of Phase 2 change, not their number |
| The library can only be called from Go (OD-24) | One more small program and section in Phase 7 |
| User Keys are stored (OD-25) | Encryption at rest and purge grow in Phases 4 and 5 |
| Key retrieval is offered (OD-63) | A task for reader authentication and catalog entries |
| Outside contact is delayed | Phases 2 to 5 go on with the basic profile; mobile claims and Phase 7 wait |

## Sources

All read on 2026-12-25.

| Source | Version | Licence |
| --- | --- | --- |
| [Architecture proposal](../architecture/architecture-proposal.md), [feature matrix](feature-matrix.md), [compatibility matrix](compatibility-matrix.md), [observation document](observed-lcp-server.md), [open decisions](open-decisions.md), [questions for EDRLab](edrlab-questions.md), [records 0003](../decisions/0003-epub-then-pdf.md) and [0016](../decisions/0016-clean-room-and-test-material.md) | This repository | MIT |
| `AGENTS.md` and the roadmap idea (§5, §10) | This repository | MIT |

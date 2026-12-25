# Research and architecture (Phase 0)

## Problem

No part of the product exists. The repository holds the workflow and the roadmap idea ([`.tasks/drm/idea.md`](../drm/idea.md)), with no Cargo workspace and no `docs/`. Before any code, the protocol requirements, the limits EDRLab puts on production use and the architecture need to be written down and approved.

Facts established while proposing, checked on 2026-12-25:

- LCP 1.0 and LSD 1.0 are both at Revision 5 ([LCP](https://readium.org/lcp-specs/releases/lcp/latest), [LSD](https://readium.org/lcp-specs/releases/lsd/latest)).
- The basic encryption profile is for test only (LCP 1.0 §6.1).
- EDRLab lets an organisation build its own licence server ([provider steps](https://edrlab.org/?p=9165)). Production licences need signed Terms of Use and a certificate, private key and software library that are confidential.
- A production operator must be an EDRLab member (from €500 a year, [dues](https://members.edrlab.org/join/)) and pay a yearly server fee (from €1,200, excluding VAT, [pricing](https://www.edrlab.org/projects/readium-lcp/pricing)).
- The Readium [Swift](https://github.com/readium/swift-toolkit/blob/develop/docs/Guides/Readium%20LCP.md) and [Kotlin](https://github.com/readium/kotlin-toolkit/blob/develop/docs/guides/lcp.md) toolkits need a private library from EDRLab for LCP support.
- Two Go servers exist: [lcp-server](https://github.com/edrlab/lcp-server) (version 2, described as ready for production) and [readium-lcp-server](https://github.com/readium/readium-lcp-server) (version 1, whose README advises existing users not to migrate in 2026).
- A search of crates.io and GitHub repositories found no Rust LCP server.

## Goal

The product owner has the protocol facts, the architecture and the list of open decisions needed to approve building an MIT-licensed LCP server in Rust.

## Who and where

| Who | What changes for them |
|---|---|
| Server operator (the product owner) | Approves the architecture and decisions before any code is written. |
| Agents on later tasks | Plan from a base that traces to the specifications. |
| Reading apps and readers | Nothing yet. |

Surfaces: docs.

## Behaviour

- The task produces documents and changes no product behaviour.
- Where a specification is unclear, the analysis records the ambiguity, what existing implementations and clients do, and whether it needs a product owner decision. Nothing is assumed.
- Where a fact cannot be established from public sources, it is recorded as an open question or a question for EDRLab.
- Observed Go server behaviour is labelled as observation, apart from what a specification requires.
- If neither Go server can be built and run, AC6 is not met and the task asks the product owner how to proceed.

## Protocol and compatibility

| Specification section | What it requires here | Verified against |
|---|---|---|
| LCP 1.0 Rev 5 §2 Publication | Analysed for EPUB protection. | Specification text; observed Go server output. |
| LCP 1.0 Rev 5 §3 License Document, §4 User Key | Analysed. | Specification text; observed Go server output. |
| LCP 1.0 Rev 5 §5 Signature and PKI | Analysed, including certificate validation (§5.5). | Specification text; observed Go server output. |
| LCP 1.0 Rev 5 §6 Encryption Profiles | Analysed: the basic profile (§6.3) and the public facts about production profiles. | Specification text and EDRLab's published pages. |
| LCP 1.0 Rev 5 §7 Reading System Behavior | Analysed for what reading apps expect of our output. | Specification text; toolkit documentation. |
| LSD 1.0 Rev 5 §2 Status Document, §3 Interactions | Analysed for sales and lending. | Specification text; observed Go server behaviour. |
| LCP for PDF 1.0 Rev 2 | Analysed for PDF protection. | [Specification note](https://readium.org/lcp-specs/notes/lcp-for-pdf.html). |
| Automatic Key Retrieval and Profile Upgrade notes | Listed in the feature matrix. | [Specification repository](https://github.com/readium/lcp-specs/tree/master/notes). |

This task claims compatibility with no reading app or server, because it implements nothing.

## Scope

In:

- LCP, LSD, cryptography and publication (EPUB and PDF) analyses
- Architecture proposal, including the cryptographic architecture
- Feature matrix, compatibility matrix and provenance document
- Observed behaviour of a Go server, run outside the repository
- Risk register, revised estimate, questions for EDRLab and decisions for the product owner
- Decision records in `docs/decisions/`

Out:

- Production code, Cargo workspace and CI: later phases of the idea (Phases 1 to 7 remain for later tasks).
- Audiobooks and Divina: the research covers EPUB and PDF only.
- A post-quantum survey of algorithms and libraries: it belongs to Phase 6.
- Contacting EDRLab: not yet; the questions are listed instead.
- Trying files in reading apps: this task has no manual testing step.
- Hosting licensing for other operators, and multi-tenancy: the product owner runs the server for their own use.
- Compatibility with a Go server's admin API: the product has its own.
- `ROADMAP.md`, `IMPLEMENTATION_STATUS.md`, `DECISIONS.md`, `SECURITY.md` and `CONTRIBUTING.md` from §9 of the idea: decisions go in `docs/decisions/` and progress follows `AGENTS.md`.

## Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | This task is Phase 0 of the idea: research and architecture, no production code. | The architecture is approved before any code is written. |
| D2 | The server operator comes first, and the product owner runs the server. | It fixes what the architecture puts first; CLI and library use the same core. |
| D3 | The architecture covers both permanent purchases and time-limited loans. | The operator needs both. |
| D4 | Publication formats are EPUB, then PDF. | They are the formats the idea names. |
| D5 | The project is licensed under MIT. | It is to be free and open source. |
| D6 | The repository holds nothing confidential from EDRLab. Whoever runs a production server, the product owner first, signs EDRLab's terms, pays its fees and supplies the confidential pieces from outside the repository. | The software stays free and open source while production use is certified. |
| D7 | Post-quantum: the architecture only leaves room for a new encryption profile. | The implementation is Phase 6. |
| D8 | Reading apps that must work: Thorium desktop, iOS and Android apps built on the Readium toolkits, and e-reader hardware. | Product owner requirement. |
| D9 | No contact with EDRLab in this task. | Research uses public sources for now. |
| D10 | The admin API is our own design. | Designed from the specifications and the operator's needs; reading apps are unaffected. |
| D11 | Behaviour is observed by running a Go server and checking it with `lcpchecker`, with no manual reading-app test. | Gives evidence beyond documents without the product owner's time. |

## Constraints

- Clean room: the Go servers are cloned outside the repository and described in our own words.
- No private keys (including EDRLab's published test key), passphrases, user keys, content keys or confidential EDRLab material enter the repository, the documents or reports.
- A reading app validates the provider certificate against its embedded root (LCP 1.0 §5.5.1), so interoperability tests are expected to need EDRLab's published test certificate and key (an inference, not yet tested), while `AGENTS.md` requires throwaway keys in tests. This task does not change that rule; the decision list puts it to the product owner.

## Acceptance criteria

- AC1 `docs/implementation/feature-matrix.md` lists every requirement of LCP 1.0 and LSD 1.0 with its specification section, each marked required, optional, existing-server behaviour, proposed extension or out of scope.
- AC2 `docs/specifications/` holds the LCP, LSD, cryptography and publication analyses. Every claim cites a specification section, a URL or an observation, and fact, inference and open question are told apart.
- AC3 `docs/architecture/architecture-proposal.md` shows the proposed crates and their dependencies, the cryptographic architecture, an outline of our own admin API covering sales and lending, and where EDRLab's confidential pieces and future encryption profiles plug in.
- AC4 `docs/implementation/compatibility-matrix.md` says, for Thorium desktop, Readium-based iOS apps, Readium-based Android apps and e-reader hardware, how compatibility will be verified, with which profile, and what is blocked on EDRLab.
- AC5 `docs/implementation/provenance.md` records each source used, its licence and how it was used.
- AC6 A Go server's behaviour is described in our own words under `docs/`, with how it was observed, including `lcpchecker` results for its licences and status documents. The repository holds no code or keys from the Go servers.
- AC7 A risk register, a revised implementation estimate, the questions for EDRLab and the decisions that need the product owner, each with options and a recommendation, are committed under `docs/`.
- AC8 Each protocol, cryptography or architecture decision in this proposal has a record in `docs/decisions/`.

## Open questions

None.

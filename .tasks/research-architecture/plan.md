# Plan: Research and architecture (Phase 0)

Proposal: [proposal.md](proposal.md)

## Approach
Nine documentation sections and no code. The feature matrix comes first and gives every requirement an ID. In parallel, EDRLab's Go server is run in containers and probed, so that wire formats rest on experiment as well as on the text. Four analyses build on both and on the reading apps' open-source code, then the architecture, then the compatibility matrix, provenance and the decision pack. [doc-rules.md](doc-rules.md) holds the rules every section shares.

## Engineering decisions
| # | Decision | Reason |
|---|---|---|
| E1 | The feature matrix is written first, later documents cite its IDs, and an ID is never renumbered or deleted. | One inventory, and keyword coverage and citations can be checked by script. |
| E2 | The observed server is EDRLab's lcp-server 2.1.0 with SQLite, built and run in Docker. If it cannot be run, the task asks the product owner before trying readium-lcp-server. | It is the forward line and ships `lcpchecker`; version 1 has no checker and needs different steps. |
| E3 | Only section 02 touches the server's clone, and no agent opens a `.go` file. | The clean room is easy to check. |
| E4 | Specifications are read at lcp-specs commit `812dd91`, and the matrix cites line numbers. | Coverage is reproducible. |
| E5 | The matrix has two tables: specification requirements (required, optional, out of scope) and server features and extensions (existing-server behaviour, proposed extension). | AC1 names five marks, and a specification requirement is never one of the last two. |
| E6 | The estimate is in tasks, sections and changed lines, without dates or durations. | There is no basis for durations. |
| E7 | Documents live in `docs/specifications`, `docs/architecture`, `docs/implementation` and `docs/decisions`. | The idea's layout and `AGENTS.md`. |
| E8 | The open-source code of Thorium and the Readium toolkits (BSD-3-Clause) is read for client behaviour, described in our words, nothing copied. | `AGENTS.md` asks what existing clients expect where the specification is unclear. The clean-room rule names the Go servers. |
| E9 | The differences between the two Go servers and the certification process are documented from public pages, in section 08. | Phase 0 of the idea (D1) asks for both. |

## Sections
| # | Section | Area | After | Covers |
|---|---|---|---|---|
| 01 | [feature-matrix](01-feature-matrix/plan.md) | docs/implementation | - | AC1 |
| 02 | [observed-server](02-observed-server/plan.md) | docs/implementation | - | AC6 |
| 03 | [lcp-analysis](03-lcp-analysis/plan.md) | docs/specifications | 01, 02 | AC2 |
| 04 | [lsd-analysis](04-lsd-analysis/plan.md) | docs/specifications | 01, 02 | AC2 |
| 05 | [cryptography-analysis](05-cryptography-analysis/plan.md) | docs/specifications | 01, 02 | AC2 |
| 06 | [publication-analysis](06-publication-analysis/plan.md) | docs/specifications | 01, 02 | AC2 |
| 07 | [architecture](07-architecture/plan.md) | docs/architecture | 03, 04, 05, 06 | AC3, AC1 |
| 08 | [compatibility-provenance](08-compatibility-provenance/plan.md) | docs/implementation | 07 | AC4, AC5 |
| 09 | [decision-pack](09-decision-pack/plan.md) | docs/implementation, docs/decisions | 08 | AC7, AC8 |

## Waves
- Wave 1: 01, 02
- Wave 2: 03, 04, 05, 06 (after 01 and 02)
- Wave 3: 07
- Wave 4: 08
- Wave 5: 09

## Shared files
| File | Sections, in order | Rule |
|---|---|---|
| `docs/implementation/feature-matrix.md` | 01, 07 | 07 adds the second table and applies the corrections that 03 to 06 report. |
| `docs/implementation/provenance.md` | 08, 09 | 09 only adds rows for its own sources. |

## Overrides of the stage skills

**Execute**

- Before wave 1, the orchestrating session creates the reference material, and checks `docker ps` without touching containers it did not start:

```bash
R=/Users/db/dev/tpp_drm_refs
mkdir -p $R/work $R/clients
git clone https://github.com/readium/lcp-specs $R/lcp-specs
git -C $R/lcp-specs checkout 812dd91d6b90087e657a5c94d04e6f16abd8873b
git clone --branch v2.1.0 --depth 1 https://github.com/edrlab/lcp-server $R/lcp-server
git clone --filter=blob:none https://github.com/readium/kotlin-toolkit $R/clients/kotlin-toolkit
git -C $R/clients/kotlin-toolkit checkout 89b96c20c447d0aec17db57a06456b7decffde4c
git clone --filter=blob:none https://github.com/readium/swift-toolkit $R/clients/swift-toolkit
git -C $R/clients/swift-toolkit checkout 56821b0e0454a9213635c789a1242953633e2559
git clone --filter=blob:none https://github.com/edrlab/thorium-reader $R/clients/thorium-reader
git -C $R/clients/thorium-reader checkout d0cf2ac629d39dba23594579eeac6b1a736c9469
```

- Every brief names [doc-rules.md](doc-rules.md) besides the proposal and the section plan. Section agents may write under `/Users/db/dev/tpp_drm_refs/work/`.
- There is no Cargo workspace: no `cargo fetch`, clippy or checkpoints. In place of a checkpoint, run the check in `doc-rules.md` on the integration tip after waves 2 and 5.
- A section's commands are verified by reading its logs, and by opening at least five of its citations against their sources.
- Record in `progress.md` whether each section reported opening a `.go` file, and put that list in the brief of 08.
- The brief of 07 lists the matrix corrections that 03 to 06 reported.
- In the PO test, the product owner reads the documents in the integration worktree, starting with `docs/architecture/architecture-proposal.md` and `docs/implementation/open-decisions.md`.

**Review**

- Reviewers may read `/Users/db/dev/tpp_drm_refs/lcp-specs`, `clients/` and `work/02-observed-server/`, but no `.go` file.

**Complete**

- Also delete `/Users/db/dev/tpp_drm_refs`.

## Risks
- The server does not build or run for this machine without its source: ask the product owner (AC6).
- Section 02 is the heaviest: it keeps rerunnable scripts so that a second agent can resume it.
- A requirement is listed but misread: the script only proves coverage, so Execute spot-checks citations and Review opens the sources.
- A document states something from memory: every claim needs a source, and Review checks them.
- Web pages change or disappear: each document records when it read them.

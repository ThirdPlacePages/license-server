# 0003: EPUB, then PDF

- Status: Accepted
- Date: 2026-12-25

## Context

Decided by the product owner on 2026-12-25: EPUB and PDF are the formats the roadmap names, and it puts EPUB first, with PDF as a separate workstream after it.

Documents that bear on it:

- [Publication analysis](../specifications/publication-analysis.md): EPUB protection and LCP for PDF.
- [Feature matrix](../implementation/feature-matrix.md#specification-requirements): the `PDF-` requirements.
- [Architecture proposal](../architecture/architecture-proposal.md#publication-processing): one crate for both formats.

## Decision

The publication formats are EPUB, then PDF.

## Consequences

- PDF protection follows LCP for PDF, a note beside LCP 1.0 (PDF-1).
- Audiobooks and Divina are not covered: the research and the architecture deal with EPUB and PDF only.

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT) and the roadmap idea (§5, Phase 2).

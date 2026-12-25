# 0003: EPUB, then PDF

- Status: Accepted
- Date: 2026-12-25

## Context

The roadmap names EPUB and PDF. The Phase 0 proposal (decision D4) sets their order.

Documents that bear on it:

- [Publication analysis](../specifications/publication-analysis.md): EPUB protection and LCP for PDF.
- [Feature matrix](../implementation/feature-matrix.md#specification-requirements): the `PDF-` requirements.
- [Architecture proposal](../architecture/architecture-proposal.md#publication-processing): one crate for both formats.

## Decision

The publication formats are EPUB, then PDF.

## Consequences

- PDF protection follows LCP for PDF, a note beside LCP 1.0 (PDF-1).
- Audiobooks and Divina are outside the scope of the research.

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT).

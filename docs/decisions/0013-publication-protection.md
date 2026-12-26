# 0013: Publication protection

- Status: Accepted
- Date: 2026-12-25
- Amended 2026-12-26 by a delegated decision of the unsupervised run: fonts obfuscated with Adobe's algorithm are kept like IDPF ones ([record 0018](0018-publication-processing-details.md), decision 3).

## Context

LCP §2 and LCP for PDF leave open how already-protected input, EPUB 2 covers, unlisted entries and PDF packages are handled, and how strict, large and costly an accepted publication may be (publication analysis, Ambiguities and Hostile input). The architecture review found that parse time cannot be bounded in-process. Decided during an unsupervised run in which the product owner role was delegated; each takes the recommended option of the open decisions.

Documents that bear on it:

- [Publication analysis](../specifications/publication-analysis.md#ambiguities): AMB-PUB-2 to AMB-PUB-7, Hostile input, Decisions.
- [Architecture proposal](../architecture/architecture-proposal.md#publication-processing): processing, limits, streaming.
- [Open decisions](../implementation/open-decisions.md): OD-15 to OD-23.

## Decision

### EPUB (OD-15 to OD-18)

- A font obfuscated with the IDPF algorithm (`http://www.idpf.org/2008/embedding`) or Adobe's (`http://ns.adobe.com/pdf/enc#RC`) keeps its `encryption.xml` entry and stays obfuscated, unencrypted by LCP. Any other existing `EncryptedData` algorithm, an LCP entry, a `META-INF/license.lcpl`, or another DRM's entries reject the input as already protected (OD-15, AMB-PUB-2).
- The cover an EPUB 2 package marks with its `meta` cover element stays in clear, as the `cover-image` resource does (LCP-2.1-6) (OD-16, AMB-PUB-3).
- An entry no package document lists is copied in clear, and nothing in `META-INF` is encrypted (LCP-2.1-1, LCP-2.1-3) (OD-17, AMB-PUB-4).
- Strictness: only dangerous or unreadable input is rejected, each case of the publication analysis's Hostile input table being a typed rejection with a test. Other OCF violations are accepted (OD-18).

### Size and processing limits (OD-19)

- `Limits` is an operator setting with defaults, for: input size; entry count; inflated bytes per entry and in total; inflation ratio; XML nesting depth. A publication over the input size is refused with `413`; one over another limit with `422`.
- Phase 2 sets the defaults; the operator can raise or lower each.
- Parse time is not a limit. Parsing runs on a blocking thread, which cannot be interrupted in-process, so a timeout would free the request but not the thread. Our own pipeline checks the limits above as it reads. Bounding the time and memory of third-party parsing (`lopdf`, `zip`, `quick-xml`) needs a separate process and is left to the production-hardening phase.
- The number of publications processed at once is bounded by a setting.

### PDF (OD-20 to OD-23)

- The PDF is encrypted whole and stored without Deflate, before or inside the package (PDF-8) (OD-20, AMB-PUB-6).
- Its `readingOrder` entry has `size` (PDF-10) and `encrypted` with `scheme`, `algorithm` and `originalLength`, and no `compression` and no `profile`, so one package serves licences of every profile (NOTE-PU-2). Omitting `profile` follows LCP for PDF and departs from the Readium encryption module, which requires it (OD-21, AMB-PUB-7).
- The cover is the operator's image when supplied, else none; no PDF renderer is added (OD-22).
- The title is the operator's, else the PDF's own metadata, else the file name without extension (OD-23).
- `numberOfPages` comes from the PDF's page tree count (PDF-5); a PDF whose count cannot be read, or that needs a password to open, is rejected.

## Consequences

- Obfuscated fonts, IDPF or Adobe, stay readable without a licence; EPUB 2 covers and unlisted entries are readable by anyone.
- Some non-conforming publisher files are accepted; every hostile case stays a rejection.
- A hostile PDF can hold a blocking thread for as long as its parse takes until process isolation is built; the concurrent-processing bound limits how many.
- PDF readers keep random access; downloads are larger than deflated ones.
- Some PDFs have no cover; a title may come from unchecked PDF metadata.

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT); [LCP for PDF 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-for-pdf.md), Revision 2, and [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §2, Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; [Readium encryption module](https://readium.org/webpub-manifest/modules/encryption.html), as served, BSD 3-Clause.

# 06: Publication analysis

After: 01-feature-matrix, 02-observed-server

## Goal
State exactly how an EPUB and a PDF are turned into protected publications, and what makes the input dangerous.

## Acceptance criteria
- AC2: `docs/specifications/` holds the LCP, LSD, cryptography and publication analyses. Every claim cites a specification section, a URL or an observation, and fact, inference and open question are told apart.
- For EPUB and PDF, the document says what is encrypted, what stays clear, and in what order resources are compressed and encrypted.
- Every `required` and `optional` row of the matrix for LCP §2 and LCP for PDF is discussed or cited.

## Specification
- LCP §2.1 (resources that must not be encrypted), §2.2 (`encryption.xml`, Deflate before encryption, `Compression` metadata, key reference), §7.1, §7.5.
- OCF 3.2: <https://www.w3.org/publishing/epub32/epub-ocf.html#sec-container-metainf-encryption.xml> and `#sec-enc-compression`, and its ZIP container rules.
- XML Encryption 1.1 §5.2.
- `notes/lcp-for-pdf.md`, `schema/lcpdf.schema.json`, <https://readium.org/webpub-manifest/packaging.html> and <https://readium.org/webpub-manifest/profiles/pdf.html>.
- Reading app sources (`../doc-rules.md`).

## Files
Owns:
- `docs/specifications/publication-analysis.md`: create

Must not touch:
- `docs/implementation/`: owned by 01 and 02

## Steps
1. EPUB: the clear and encrypted sets, the `encryption.xml` form with its namespaces, the key reference, compression rules for codec and other content types, the embedded licence's location and the container's ZIP rules.
2. Record as ambiguities at least: which media types count as codec types, and what happens to entries already in `encryption.xml`, such as obfuscated fonts.
3. PDF: package layout, manifest requirements, licence location, what stays clear.
4. Large files: what AES-CBC and the `OriginalLength` metadata mean for streaming and range requests, both producing and reading.
5. List the hostile-input cases our parsers must handle: archive paths, duplicate and symlink entries, decompression bombs, XML entity expansion and external entities, size and depth limits.
6. Read the three reading apps' code for how they find encrypted resources, read `Compression` and `OriginalLength`, and open an LCP PDF package.
7. Compare with the observed packages (`OBS-` IDs) and record each divergence.
8. Say which newer EPUB or OCF version changes anything relevant, given that LCP cites 3.2.

## Tests
New:
- None: documentation.

Run (affected only):
- The uncited requirements script of `../doc-rules.md`: document `docs/specifications/publication-analysis.md`, prefixes `LCP-2 PDF`.
- The check in `../doc-rules.md`.

## Docs
- `docs/specifications/publication-analysis.md`: new, 300 to 400 lines.

## Flags
None.

## Manual checks
None.

# 08: EPUB structure and the clear and encrypted sets

After: 06

## Goal

Read the structure of an EPUB from a `SafeArchive` (container, every package document, an existing `encryption.xml`, the licence entry) into a crate-private model shared by protection and inspection, and compute the protection plan: which entries stay clear, which are encrypted and which of those are deflated first, refusing already-protected and dangerous input.

## Acceptance criteria

- AC3: "A valid EPUB is protected: every resource LCP §2.1 excludes stays clear, Non-Codec resources are deflated first, `encryption.xml` lists exactly the encrypted ones, and decrypting yields the original bytes." Here: the clear set, the encrypted set and the Deflate decision.
- AC5: here, the rows of the Hostile input table on references in `full-path` and `href`, manifest items without an entry, an entry listed with both classes, already-protected input and obfuscation of a non-font; record 0013's already-protected refusal, and (delegated decision, 2026-12-26) items whose `href` differs from an entry name only in case or normalisation.

## Specification

- LCP 1.0 Rev 5 §2.1 (`releases/lcp/latest.md`, lines 201 to 231): never encrypted: `mimetype`, `META-INF/container.xml`, `encryption.xml`, `manifest.xml`, `metadata.xml`, `rights.xml`, `signatures.xml`, the package document of any rendition, `META-INF/license.lcpl`, navigation documents (`nav` property) and NCX documents (`application/x-dtbncx+xml`) of any package document, cover images (`cover-image`) (LCP-2.1-1 to LCP-2.1-6).
- LCP §2.2 (lines 233 onwards): Non-Codec resources should be deflated, Codec ones stored (LCP-2.2-2 to LCP-2.2-4).
- Record 0013, EPUB, as amended by this section (delegated decision, 2026-12-26): a font obfuscated with the IDPF algorithm (`http://www.idpf.org/2008/embedding`) or Adobe's (`http://ns.adobe.com/pdf/enc#RC`) keeps its entry and stays obfuscated, unencrypted (publication analysis, AMB-PUB-2); any other `EncryptedData` algorithm, an LCP entry, `META-INF/license.lcpl` or another DRM's entries reject the input as already protected; the EPUB 2 `meta` cover stays clear; unlisted entries are copied clear; nothing in `META-INF` is encrypted; only dangerous or unreadable input is rejected.
- Record 0018 (section 04), decisions 2, 3, 5, 6, 11: remote `href`s left alone, font media types and duplicate `EncryptedData`, the `mimetype` rule, nothing to encrypt refused, cover ids per rendition, ambiguous references refused, unlisted clear entries counted.
- `docs/specifications/publication-analysis.md`: Order of work, Clear and encrypted resources (any rendition's clear set wins), the Codec table of AMB-PUB-1 (unknown types Non-Codec), AMB-PUB-2 to AMB-PUB-4, AMB-PUB-8 (empty files stay clear), Hostile input rows "Manifest item whose entry is not in the ZIP" (keep the item, no `EncryptedData`; a missing package document is rejected) and "One entry listed with media types of both classes" (encrypt once, do not deflate if any item is Codec).
- Namespaces: OCF container `urn:oasis:names:tc:opendocument:xmlns:container`; OPF `http://www.idpf.org/2007/opf`; Dublin Core `http://purl.org/dc/elements/1.1/`; XML Encryption `http://www.w3.org/2001/04/xmlenc#`; XML Signature `http://www.w3.org/2000/09/xmldsig#`; compression `http://www.idpf.org/2016/encryption#compression` (publication analysis, `META-INF/encryption.xml`).

## Files

Owns:
- `crates/lcp-publication/src/epub/mod.rs`: modify, add `#[allow(dead_code, reason = "used by protect, decrypt and inspect; the last section of the task removes this")]` on each of `mod classify; mod media; mod structure;` (unconditional, plan decision E5)
- `docs/decisions/0013-publication-protection.md`: modify, amend the EPUB decision and its Consequences to keep fonts obfuscated with Adobe's algorithm like IDPF ones, with a dated line "Amended 2026-12-26 by a delegated decision of the unsupervised run" and a pointer to record 0018, decision 3
- `crates/lcp-publication/src/epub/structure/mod.rs`, `structure/tests.rs`, `src/epub/classify/mod.rs`, `classify/tests.rs`, `src/epub/media.rs`: create
- `docs/crates/lcp-publication.md`: modify, fill `### Reading the structure`

Must not touch:
- Files of sections 04 to 06 (`src/lib.rs`, `src/error.rs`, `src/zip_read/**`, `src/xml/**`, `src/path.rs`, `src/pipeline*`); if an error kind is missing, stop and report.
- `src/pdf/**`, `tests/**`, `Cargo.toml` files, `docs/crates/lcp-publication-pdf.md`, `docs/architecture/**`: section 07 runs in parallel.

## Steps

1. `src/epub/media.rs`: `pub(crate) fn normalise(media_type: &str) -> String` (trim, cut at `;`, ASCII lower case); `pub(crate) fn is_codec(normalised: &str) -> bool`: `audio/*`, `video/*`, `image/png`, `image/jpeg`, `image/gif`, `image/webp`, `image/avif`, `image/jxl`, `font/woff`, `font/woff2`, `application/font-woff`, `application/pdf`, `application/zip` (AMB-PUB-1); `pub(crate) fn is_font(normalised: &str) -> bool` per record 0018, decision 3; constants `NCX_MEDIA_TYPE`, `PACKAGE_MEDIA_TYPE` (`application/oebps-package+xml`), `IDPF_OBFUSCATION`, `ADOBE_OBFUSCATION` (`http://ns.adobe.com/pdf/enc#RC`), `pub(crate) fn is_obfuscation(algorithm: &str) -> bool` (either), `LCP_RETRIEVAL_URI` (`license.lcpl#/encryption/content_key`), `LCP_RETRIEVAL_TYPE` (`http://readium.org/2014/01/lcp#EncryptedContentKey`), `EPUB_MIMETYPE`, the namespaces above.
2. `src/epub/structure/mod.rs`:
   - `pub(crate) struct EpubStructure { pub mimetype_entry: Option<usize>, pub container_entry: usize, pub renditions: Vec<Rendition>, pub encryption: Option<EncryptionXml>, pub license_entry: Option<usize> }`.
   - `pub(crate) struct Rendition { pub package_path: String, pub package_entry: usize, pub title: Option<String>, pub items: Vec<ManifestItem>, pub cover_ids: Vec<String> }`; `pub(crate) struct ManifestItem { pub id: Option<String>, pub reference: path::Reference, pub entry: Option<usize>, pub media_type: String, pub properties: Vec<String> }` (`media_type` normalised).
   - `pub(crate) struct EncryptionXml { pub entry: usize, pub data: Vec<EncryptedDataEntry>, pub has_encrypted_key: bool, pub has_other_children: bool }`; `pub(crate) struct EncryptedDataEntry { pub algorithm: Option<String>, pub cipher_reference: String, pub entry: Option<usize>, pub retrieval_uri: Option<String>, pub retrieval_type: Option<String>, pub compression_method: Option<String>, pub original_length: Option<u64> }` (`cipher_reference` resolved from the root).
   - `pub(crate) fn read_structure<R: Read + Seek>(archive: &mut SafeArchive<R>, limits: &Limits) -> Result<EpubStructure, PublicationError>`:
     1. `mimetype` present and not exactly `application/epub+zip` → `Unreadable { InvalidMimetype }` (record 0018, decision 5); absent is accepted.
     2. `META-INF/container.xml` absent → `MissingContainer`; parse with `xml::parse(archive.read_document(i)?, ..)`; root other than the container `container` → `MalformedXml`; each `rootfiles/rootfile` whose `media-type` is absent or `application/oebps-package+xml`: `full-path` resolved with `path::resolve("", full_path, false, ..)`; a missing attribute is skipped; no package document found, or its entry absent → `MissingPackageDocument`.
     3. Each package document: root `package` in the OPF namespace (else `MalformedXml`); the first non-empty trimmed `metadata/dc:title`; `metadata/meta[@name = "cover"]/@content` into `cover_ids`; each `manifest/item` with an `href`: `path::resolve(path::directory_of(package_path), href, true, ..)`, its entry by `archive.find`; when that finds nothing but `archive.find_caseless` does, `Hostile { AmbiguousReference, entry }` with the index of the entry found (record 0018, decision 11); `media-type` normalised (absent is `""`), `properties` split on ASCII whitespace. Items without `href` are skipped (an OCF violation we accept, record 0013).
     4. `META-INF/encryption.xml`, if present: root `encryption` in the container namespace (else `MalformedXml`); each child `EncryptedData` (XML Encryption namespace): `EncryptionMethod/@Algorithm`, `KeyInfo/RetrievalMethod/@URI` and `@Type` (XML Signature namespace), `CipherData/CipherReference/@URI` resolved with `path::resolve("", uri, false, ..)` (absent → `MalformedXml`), `EncryptionProperties/EncryptionProperty/Compression/@Method` and `@OriginalLength` (compression namespace; an unparsable length is `None`); a child `EncryptedKey` sets `has_encrypted_key`; any other child element sets `has_other_children`.
     5. `META-INF/license.lcpl` present → `license_entry`.
     Errors carry the index of the entry being read.
3. `src/epub/classify/mod.rs`:
   - `pub(crate) enum Treatment { Rewrite, Directory, Clear, Encrypt { deflate: bool } }` (`Rewrite` for `mimetype` and `META-INF/encryption.xml`, which protection writes itself).
   - `pub(crate) struct ProtectionPlan { pub treatments: Vec<Treatment>, pub obfuscations: Vec<EncryptedDataEntry>, pub title: Option<String>, pub unlisted_clear: usize }` (`treatments` indexed by entry; `title` of the first rendition; `unlisted_clear` counts files kept clear only because no manifest lists them, `META-INF/` entries excluded).
   - `pub(crate) fn plan_protection(structure: &EpubStructure, entries: &[EntryInfo]) -> Result<ProtectionPlan, PublicationError>`, in this order:
     1. `license_entry` → `AlreadyProtected { License }`.
     2. `encryption`: `has_encrypted_key` → `AlreadyProtected { EncryptedKey }`; `has_other_children` → `AlreadyProtected { EncryptedData }`; two `EncryptedData` naming the same resolved `cipher_reference` → `Hostile { DuplicateEncryptedData, entry }`; any `EncryptedData` whose algorithm is not an obfuscation (`media::is_obfuscation`: LCP's, unknown, absent) → `AlreadyProtected { EncryptedData }`; an obfuscation entry (IDPF or Adobe) whose `entry` is listed by at least one manifest item and only with font media types is kept (`obfuscations`, and its entry clear); otherwise `Hostile { ObfuscatedNonFont, entry }`.
     3. Clear: directory entries (`Directory`); `mimetype` and `META-INF/encryption.xml` (`Rewrite`); every entry whose name starts with `META-INF/`; package documents; items with property `nav`, media type `application/x-dtbncx+xml` or property `cover-image`, and items whose `id` is in the `cover_ids` of their own rendition (ids are local to a package document); obfuscated fonts; entries of size 0; entries no `Local` manifest item references.
     4. Every other entry is `Encrypt { deflate }`, `deflate` true only when every manifest item listing it is Non-Codec.
     5. No `Encrypt` at all → `NothingToEncrypt`.
4. `docs/crates/lcp-publication.md`, `### Reading the structure`: what is read and from where, the clear-set rules with their LCP rows and records, the Codec table, and the refusals.

## Tests

New, unit, using `lcp_test_support::epub::EpubBuilder` through `SafeArchive::open` and `read_structure`, asserting exact errors and entry indexes:
- `structure/tests.rs` `reads_sample`: `epub3()` gives one rendition at `OEBPS/package.opf`, title `lcp-test-support sample`, every item with its entry (the percent-encoded `chapitre 3 é` resolved), no `encryption`, no licence.
- `structure/tests.rs` `reads_encryption_xml`: an `encryption.xml` holding the LCP §2.2 Example 1 element (with `CipherReference URI="OEBPS/images/figure.png"`) gives algorithm, retrieval URI and type, `Method` `0` and `OriginalLength` 450100.
- `structure/tests.rs` `refuses_unreadable`: no `container.xml` → `MissingContainer`; a container with only a `rootfile` of another media type, or naming an absent entry → `MissingPackageDocument`; `mimetype` `application/zip` → `InvalidMimetype`; a package document whose root is `html` → `MalformedXml`; `mimetype` removed is accepted.
- `structure/tests.rs` `refuses_hostile_references`: `full-path="../x.opf"` and an item `href="../../x.xhtml"` → `Hostile { Reference }`; `full-path` with `?a` and an `href` with `#f` → `ReferenceQueryOrFragment`; a `CipherReference` `URI="/etc/passwd"` → `Reference`; a `container.xml` declaring an entity → `XmlEntityDeclaration` with the container's entry index.
- `classify/tests.rs` `sample_sets`: for `epub3()`: clear are `mimetype` (`Rewrite`), `META-INF/container.xml`, `META-INF/com.apple.ibooks.display-options.xml`, `OEBPS/package.opf`, `nav.xhtml`, `toc.ncx`, `images/cover.png`, `text/empty.xhtml`; encrypted with Deflate: `css/style.css`, both chapters, `chapitre 3 é`, `fonts/font.otf`; encrypted without: `images/figure.png`, `audio/clip.mp3` (AC3).
- `classify/tests.rs` `epub2_cover_stays_clear`: `epub2()`: `images/cover.jpg` clear (record 0013, AMB-PUB-3).
- `classify/tests.rs` `renditions_and_classes`: a second rendition whose `nav` is a chapter of the first → clear; an entry listed as `application/xhtml+xml` by one rendition and `image/png` by the other → `Encrypt { deflate: false }`; a remote `href` and an item whose entry is absent produce no treatment and no error.
- `classify/tests.rs` `already_protected`: `license(..)` → `License`; an LCP `EncryptedData` and an unknown algorithm → `EncryptedData`; an `EncryptedKey` → `EncryptedKey`.
- `classify/tests.rs` `obfuscation`: an IDPF entry and, separately, an Adobe entry on `fonts/font.otf` → kept, clear, in `obfuscations`; either on a chapter, and on an unlisted entry → `ObfuscatedNonFont`; two entries (IDPF and LCP, or two IDPF) naming the font → `DuplicateEncryptedData`.
- `classify/tests.rs` `per_rendition_cover_and_counts`: rendition A's `<meta name="cover" content="c1">` and a chapter with id `c1` in rendition B: the chapter is encrypted; `unlisted_clear` for `epub3()` is 0 (its unlisted file is under `META-INF/`) and 1 with an extra unlisted `OEBPS/extra.txt`.
- `structure/tests.rs` `refuses_ambiguous_references`: an item `href="Text/Chapter1.xhtml"` while the entry is `OEBPS/text/chapter1.xhtml`, and an NFC `href` for an NFD entry name → `AmbiguousReference`.
- `classify/tests.rs` `nothing_to_encrypt`: an EPUB whose only items are the `nav` document and the cover → `NothingToEncrypt`.

Run (affected only):
- `cargo test -p lcp-publication -- epub::`

## Docs

- `docs/crates/lcp-publication.md`: `### Reading the structure`.
- `docs/decisions/0013-publication-protection.md`: amended (Adobe obfuscation kept).

## Flags

Amends decision record 0013 (delegated decision of 2026-12-26). Otherwise crate-private code; behaviour decided by records 0013 and 0018.

## Manual checks

None.

## Notes

- The model keeps every `href` that resolved, remote ones included, so section 11's inspection can report them; keep `ManifestItem.reference`.
- `Treatment` is indexed by entry index, the same index `EntryInfo.index` and the errors use.

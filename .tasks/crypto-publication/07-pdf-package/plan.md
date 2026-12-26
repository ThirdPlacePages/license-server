# 07: LCP for PDF packages

After: 06

## Goal

Implement `lcp_publication::pdf`: protect a PDF into an LCP for PDF package whose manifest validates against the specification's schema, decrypt a package back to the PDF, and inspect a package without a key; refuse password-protected, unreadable and hostile PDFs and packages with typed errors.

## Acceptance criteria

- AC4: "A valid PDF becomes an LCP for PDF package whose manifest validates against the specification's schema and whose document decrypts to the original bytes."
- AC5: here, the PDF row of the Hostile input table ("Hostile or password-protected PDF"), the ZIP and reference rows for packages read back, and a property test.
- Inspecting reports what is encrypted and how, without a key; decrypting needs the Content Key and yields the original bytes (proposal, Behaviour).

## Specification

- LCP for PDF 1.0 Rev 2 (`/Users/db/dev/tpp_drm_refs/lcp-specs/notes/lcp-for-pdf.md`, Requirements, lines 11 to 27): based on the PDF Profile of the Readium Web Publication Manifest and its packaging (PDF-1); `.lcpdf` and `application/pdf+lcp` (PDF-2, PDF-3); an embedded licence at `license.lcpl` (PDF-4); `metadata.numberOfPages` must be present (PDF-5); a cover should be in `resources` and must not be encrypted (PDF-6, PDF-7); the PDF in `readingOrder` must not be compressed (PDF-8); its `type` must be `application/pdf` (PDF-9); `size` should be set, the size before compression and encryption (PDF-10); `properties.encrypted` must be set with `scheme` `http://readium.org/2014/01/lcp` and `algorithm` (PDF-11 to PDF-13); the manifest validates against `schema/lcpdf.schema.json` (PDF-14), which includes the Readium publication schema (PDF-15, PDF-16).
- `docs/specifications/publication-analysis.md`, LCP for PDF (Layout, Manifest requirements, "The manifest we write") and AMB-PUB-6, AMB-PUB-7: the layout and the exact manifest; no `mimetype`, no `META-INF` (RPF §3, §5).
- Record 0013, PDF: encrypted whole and stored, without Deflate; `readingOrder` entry with `size` and `encrypted` holding `scheme`, `algorithm`, `originalLength`, no `compression`, no `profile`; cover only when the operator supplies one; title from the operator, else the PDF's metadata, else the file name without extension; `numberOfPages` from the page tree; a PDF whose count cannot be read, or that needs a password, is rejected.
- Record 0018, decisions 1, 2, 7, 8, 9, 10: `%PDF-` at offset 0, held in memory up to the input limit, panics caught, `manifest.json` read with `lcp-protocol`'s strict JSON reader, decryption writes the bare PDF, errors carry no input text.
- OBS-12 (`docs/implementation/observed-lcp-server.md`): what `lcpencrypt` writes (entry order `cover.jpg`, `publication.pdf`, `manifest.json`; `originalLength` without `size`; a `title` on the reading-order link); the reader must accept that shape.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `lcp-protocol = { path = "crates/lcp-protocol" }`
- `Cargo.lock`: modify
- `crates/lcp-publication/Cargo.toml`: modify, add `lopdf`, `lcp-protocol`, `serde_json` to `[dependencies]` and `jsonschema` to `[dev-dependencies]` (all `.workspace = true`)
- `crates/lcp-publication/src/pdf/mod.rs` (replaces the stub), `src/pdf/protect.rs`, `src/pdf/manifest.rs`, `src/pdf/package.rs`: create
- `crates/lcp-publication/tests/pdf.rs`, `tests/common/mod.rs`: create
- `crates/lcp-publication/tests/fixtures/readium/README.md`, `tests/fixtures/readium/lcp-specs/lcpdf.schema.json`, `tests/fixtures/readium/webpub-manifest/**/*.schema.json`: create (verbatim copies)
- `crates/lcp-publication/tests/fixtures/hand/opds-properties.schema.json`: create
- `docs/crates/lcp-publication-pdf.md`: create
- `docs/architecture/architecture-proposal.md`: modify, the `lcp-publication` row of the crate table ("Depends on (ours)": `lcp-crypto`, `lcp-protocol`) and the dependency graph (`publication --> protocol`), citing record 0018

Must not touch:
- `src/lib.rs`, `src/error.rs`, `src/limits.rs`, `src/protected.rs`, `src/zip_read/**`, `src/xml/**`, `src/path.rs`, `src/pipeline*`: sections 04, 05 and 06.
- `src/epub/**`, `docs/crates/lcp-publication.md`: section 08 runs in parallel.

## Steps

1. Fixtures: copy `/Users/db/dev/tpp_drm_refs/lcp-specs/schema/lcpdf.schema.json` (lcp-specs commit `812dd91d6b90087e657a5c94d04e6f16abd8873b`) and every `*.schema.json` under `schema/` of `https://github.com/readium/webpub-manifest` at commit `3e814eca50734d25a54034e909e561ac91855c8c` (23 files, `extensions/` included; clone it outside the repository), verbatim. `tests/fixtures/readium/README.md`: one row per file with its source, commit and the BSD 3-Clause notice of each repository (follow `crates/lcp-protocol/tests/fixtures/readium/README.md`). `link.schema.json` refers to `https://specs.opds.io/schema/properties.schema.json`; register in its place our own `tests/fixtures/hand/opds-properties.schema.json` = `{"$schema": "http://json-schema.org/draft-07/schema#", "type": "object"}` and say in the README why (OPDS link properties are not used by an LCP for PDF manifest; the validator runs offline).
2. `tests/common/mod.rs` (header of `docs/testing.md` plus `#![allow(dead_code)]`): `pub fn lcpdf_validator() -> jsonschema::Validator`: a `jsonschema::Registry::new()` with each webpub-manifest file added under `https://readium.org/webpub-manifest/schema/<path>` and the stub under the OPDS URL, `.prepare()?`, then `jsonschema::draft7::options().offline().should_validate_formats(true).with_registry(&registry).build(&lcpdf_schema)` (probed with these 23 files and the stub: the analysis's manifest is valid, a non-PDF `type`, a missing `title` and a string `originalLength` are not); `pub fn zip_entries(bytes: &[u8]) -> Vec<(String, u16 method, Vec<u8> raw)>` read with the `zip` crate's `by_index_raw` (the test's own view, not our reader); `pub fn cbc_decrypt(key: &[u8; 32], entry: &[u8]) -> Vec<u8>` with `cbc` + `Pkcs7` (plan decision E8).
3. `src/pdf/mod.rs`: rustdoc for the module (layout, manifest, records 0013 and 0018); constants `LCP_SCHEME`, `PDF_PROFILE`, `CONTEXT` (`https://readium.org/webpub-manifest/context.jsonld`), `BOOK_TYPE` (`http://schema.org/Book`), entry names `publication.pdf`, `manifest.json`, `license.lcpl`; `mod manifest; mod package; mod protect;` and `pub use` of the items below.
   - `pub struct PdfOptions<'a> { pub title: Option<&'a str>, pub file_name: &'a str, pub cover: Option<Cover<'a>> }`; `pub struct Cover<'a> { pub media_type: CoverType, pub bytes: &'a [u8] }`; `#[non_exhaustive] pub enum CoverType { Jpeg, Png, Webp, Avif }` with its media type and entry name (`cover.jpg`, `cover.png`, `cover.webp`, `cover.avif`).
   - `pub fn protect<R: Read + Seek, W: Write + Seek>(input: R, output: W, key: &ContentKey, options: &PdfOptions<'_>, limits: &Limits) -> Result<ProtectedPublication, PublicationError>`.
   - `pub fn decrypt<R: Read + Seek, W: Write>(input: R, key: &ContentKey, output: W, limits: &Limits) -> Result<u64, PublicationError>`.
   - `pub fn inspect<R: Read + Seek>(input: R, limits: &Limits) -> Result<PdfInspection, PublicationError>` with `#[non_exhaustive] pub struct PdfInspection { pub title: Option<String>, pub number_of_pages: Option<u32>, pub documents: Vec<PdfResource>, pub cover: Option<String>, pub has_license: bool }` and `#[non_exhaustive] pub struct PdfResource { pub href: String, pub media_type: Option<String>, pub size: Option<u64>, pub scheme: Option<String>, pub algorithm: Option<String>, pub original_length: Option<u64>, pub entry: Option<usize>, pub stored: bool }`.
4. `src/pdf/protect.rs`: length by `seek(End)` above `max_input_bytes` → `InputTooLarge`; read the whole input (`take(max_input_bytes + 1)`); not starting with `%PDF-` → `Unreadable { NotPdf }`; `std::panic::catch_unwind(|| lopdf::Document::load_metadata_mem(&bytes))`: a panic or `Err` → `PdfUnreadable`; `encrypted && page_count == 0` → `PdfPasswordProtected`; `page_count == 0` → `PdfPageCount`. Title: `options.title`, else the metadata title, else the file name after its last `/` or `\` without its last extension, each trimmed and used only if non-empty; none → `MissingTitle`. A cover larger than `max_entry_bytes` → `LimitExceeded { EntryBytes }`. Write with `pipeline::PackageWriter`: `publication.pdf` through `encrypt_entry(.., deflate: false, ..)` from the bytes in memory; the cover with `write_stored`; `manifest.json` last with `write_deflated`. Return `ProtectedPublication { format: Pdf, title, number_of_pages: Some(n), encrypted_resources: 1, clear_resources: cover as 0 or 1, unlisted_clear_resources: 0 }`.
5. `src/pdf/manifest.rs`: write with `serde_json::json!` exactly the manifest of the publication analysis (`@context`, `metadata` with `@type`, `title`, `numberOfPages`, `conformsTo`; one `readingOrder` link with `href` `publication.pdf`, `type`, `size`, `properties.encrypted` with `scheme`, `algorithm` `lcp_crypto::profile::AES256_CBC_URI`, `originalLength`; `resources` with the cover only when there is one), `serde_json::to_vec`. Read with `lcp_protocol::json::parse(bytes, lcp_protocol::json::Limits { max_bytes: limits.max_document_bytes as usize (saturating), max_depth: limits.max_xml_depth })`: any `JsonError` → `Unreadable { MalformedManifest }`; collect `metadata.title` (string), `metadata.numberOfPages` (`as_number()` then `Number::as_u64()`, then `u32::try_from`, else `None`), every `readingOrder` link (`href`, `type`, `size`, `properties.encrypted.{scheme, algorithm, originalLength}`), a `resources` link with `rel` `cover` (a string or an array holding `cover`). Members of the wrong JSON type are ignored for inspection and refused for decryption.
6. `src/pdf/package.rs`: `inspect` opens `zip_read::SafeArchive`, reads `manifest.json` with `read_document` (missing → `Unreadable { UnsupportedPackage }`), resolves each `href` with `path::resolve("", href, false, ..)` to an entry (absent → `entry: None`), and reports `license.lcpl` at the root. `decrypt`: exactly one `readingOrder` link of type `application/pdf` (else `UnsupportedPackage`); its `scheme` must be `LCP_SCHEME` and `algorithm` `AES256_CBC_URI` (else `UnsupportedEncryption`); its entry must exist (else `Decryption { MissingEntry }`); `pipeline::decrypt_entry(reader, key, inflate: false, output, limits, &mut total, ..)` with a running `total` starting at 0; the length must equal `originalLength`, else `size`, when present (else `Decryption { LengthMismatch }`).
7. `docs/crates/lcp-publication-pdf.md`: the package layout, the manifest field by field with its PDF-n row, title and cover rules (record 0013), what `inspect` and `decrypt` accept, the `lcpencrypt` shape they also read (OBS-12), and the hostile PDF behaviour (record 0018). `docs/architecture/architecture-proposal.md`: as in Files.

## Tests

New, `crates/lcp-publication/tests/pdf.rs` (header of `docs/testing.md`):
- `protects_sample_pdf`: `sample_pdf(2, Some("Sample"))`, a fresh `ContentKey`: entries are `publication.pdf` (method 0) then `manifest.json` (method 8), nothing else; the manifest equals the analysis's manifest for title `Sample`, 2 pages, `size` and `originalLength` the input length, and has no `resources`, `profile` or `compression`; it is valid under `lcpdf_validator()` (AC4); `publication.pdf` through `common::cbc_decrypt` equals the input; its length is `encrypted_resource_len(input)`.
- `protects_with_cover`: a PNG cover: `cover.png` stored, byte-identical, listed in `resources` with `rel` `cover` and type `image/png`; still schema-valid.
- `title_precedence`: options title wins over the PDF's; the PDF's over the file name; `file_name` `dir/My Book.pdf` gives `My Book`; no title anywhere and file name `.pdf` → `Unreadable { MissingTitle }`.
- `refuses_hostile_pdfs`: `b"%PDX"` → `NotPdf`; `%PDF-1.7` followed by garbage → `PdfUnreadable`; `password_protected_pdf()` → `PdfPasswordProtected`; `sample_pdf(0, None)` → `PdfPageCount`; input one byte over `max_input_bytes` → `InputTooLarge`; `empty_password_pdf()` is protected.
- `decrypts_package`: `decrypt` of the package gives the input bytes; another key → `Decryption { Padding }`.
- `reads_lcpencrypt_shape`: a package built in the test with the `zip` writer in the order of OBS-12 (`cover.jpg` deflated, `publication.pdf` stored and encrypted with `ResourceEncryptor`, `manifest.json` with `originalLength` only, an `author` and a reading-order `title`, written by hand from OBS-12): `inspect` reports title, pages, one document with `size: None` and `original_length`, the cover; `decrypt` gives the PDF.
- `refuses_hostile_packages`: a manifest with a duplicate `readingOrder` member → `MalformedManifest`; two PDF links → `UnsupportedPackage`; `scheme` other than LCP → `UnsupportedEncryption`; `href` `../x.pdf` → `Hostile { Reference }`; `href` with `#page=2` → `ReferenceQueryOrFragment`; a missing entry → `Decryption { MissingEntry }`; `originalLength` off by one → `LengthMismatch`; no `manifest.json` → `UnsupportedPackage`.
- `never_panics` (proptest, 64 cases): `sample_pdf(2, Some("T"))` with 1 to 16 random bytes overwritten through `protect`; our package with random bytes overwritten through `inspect` and `decrypt`: `Ok` or `Err`, never a panic escaping the library.

Run (affected only):
- `cargo test -p lcp-publication --test pdf`
- `cargo test -p lcp-publication` (the unit tests of sections 04 to 06 still pass)

## Docs

- `docs/crates/lcp-publication-pdf.md`: created.
- `docs/architecture/architecture-proposal.md`: the `lcp-publication` row and the graph.

## Flags

Public crate API change (`lcp_publication::pdf`). New dependencies of `lcp-publication`: `lopdf`, `serde_json`, `lcp-protocol`; dev `jsonschema`. Copied BSD-3-Clause schemas (README with notices).

## Manual checks

None.

## Notes

- `catch_unwind` does not silence the default panic hook, which writes the message to standard error; that is acceptable for a third-party panic and is said in the module rustdoc.
- `lopdf::Document::load_metadata_mem` looks for `%PDF-` anywhere in the buffer; our own offset-0 check comes first.
- Section 08 runs in parallel and edits `docs/crates/lcp-publication.md`; do not touch it. Section 05 already links `lcp-publication-pdf.md` from it.
- `tests/common/mod.rs` is reused, unchanged, by the EPUB integration tests of sections 10 and 11: keep its helpers format-neutral.

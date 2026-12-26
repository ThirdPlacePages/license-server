# 02: Test support: throwaway certificates and publications built in code

After: 01

## Goal

Create `lcp-test-support`, a test-only library that generates throwaway RSA certificate chains at test time and builds sample EPUBs, PDFs and hand-made hostile ZIP archives in code, so no key, certificate or publication file is committed.

## Acceptance criteria

- AC5: "Every hostile-input case of the publication analysis is a typed rejection with a test, and no input panics the library." Here: the builders that make those inputs (`RawZip`, `EpubBuilder` overrides, `password_protected_pdf`).
- AC7: "RSA signatures made by the library verify with OpenSSL and the reverse; a certificate that does not match its key, is not X.509 v3 or is outside its validity is refused." Here: the chains with chosen validity and the EC certificate the tests of section 09 need.
- AC8: here, rustdoc on every public item and `docs/crates/lcp-test-support.md`.
- Proposal D4: test certificates and keys are generated while the tests run.

## Specification

- LCP §5.2.1 (`releases/lcp/latest.md`, line 662): the Provider Certificate is X.509 v3, issued by the root (LCP-5.2.1-1). Shape of EDRLab's test pair, for reference only (OBS-17): root `CA:TRUE, pathlen:0`, Certificate Sign and CRL Sign; provider `CA:FALSE`, Digital Signature.
- OCF 3.2 §3.5, §4 and LCP §2.1: the sample EPUB contains every kind of entry that LCP §2.1 keeps clear (`mimetype`, `META-INF/container.xml`, a package document, a `nav` document, an NCX, a `cover-image`) and others that are encrypted; summarised in `docs/specifications/publication-analysis.md`, Clear and encrypted resources.
- APPNOTE 6.3.11 (https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT) §4.3.6 (layout), §4.3.7 (local file header), §4.3.12 (central directory header), §4.3.16 (end of central directory record), §4.4.4 (general purpose bits: 0 encryption, 3 data descriptor, 11 UTF-8), §4.5 (extra fields, header ID `0x000d` UNIX): the byte layout `RawZip` writes. Write it from the APPNOTE, not from another implementation.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `rcgen = { version = "0.14.12", default-features = false, features = ["aws_lc_rs", "pem"] }`, `pkcs8 = "0.11.0"`, `zip = { version = "=9.10.1", default-features = false, features = ["deflate-flate2"] }`, `flate2 = "1.1.11"`, `crc32fast = "1.5.6"`, `lopdf = { version = "0.48.0", default-features = false }` (section 05 adds the `lcp-test-support` path row when it first uses the crate)
- `Cargo.lock`: modify
- `crates/lcp-test-support/Cargo.toml`, `src/lib.rs`, `src/certs.rs`, `src/epub.rs`, `src/pdf.rs`, `src/raw_zip.rs`, `src/png.rs`: create
- `crates/lcp-test-support/tests/builders.rs`: create
- `docs/crates/lcp-test-support.md`: create
- `docs/testing.md`: modify, add the heading `## Test support`
- `docs/architecture/architecture-proposal.md`: modify, only the `lcp-test-support` row of the table under Crates: "Depends on (ours)" becomes "none", and one sentence below the table says why: it returns bytes, so `lcp-crypto` can take it as a dev-dependency without a dependency cycle. "Responsibility" keeps "database containers" as a later addition. (Record 0018, written by section 04, records the same.)

Must not touch:
- `crates/lcp-crypto/**`: sections 01, 03, 09. `crates/lcp-protocol/**`.

## Steps

1. `crates/lcp-test-support/Cargo.toml`: `name = "lcp-test-support"`, `description = "Test helpers for the LCP workspace: throwaway certificate chains generated at test time and publications built in code."`, workspace package keys, `publish = false`; `[dependencies]` `rcgen`, `pkcs8`, `zip`, `flate2`, `crc32fast`, `lopdf`, `time`, all `.workspace = true`; `[lints] workspace = true`. It depends on no crate of ours.
2. `src/lib.rs`: `//!` doc (test helper only, never a dependency of production code; keys are generated at test time and never written to the repository; record 0016), then `#![allow(clippy::expect_used, reason = "a fixture that cannot be built is a failed test")]`, then `pub mod certs; pub mod epub; pub mod pdf; pub mod png; pub mod raw_zip;`. No other lint is relaxed; use no `unwrap`, `panic!` or indexing.
3. `src/certs.rs`:
   - `pub struct TestCertificate { pub certificate_der: Vec<u8>, pub certificate_pem: String, pub private_key_pkcs8_der: Vec<u8>, pub private_key_pkcs8_pem: String, pub private_key_pkcs1_der: Vec<u8>, pub private_key_pkcs1_pem: String }` with a `Debug` that prints no key bytes.
   - `pub struct TestChain { pub root: TestCertificate, pub provider: TestCertificate }`.
   - `pub struct ChainOptions { pub provider_not_before: time::OffsetDateTime, pub provider_not_after: time::OffsetDateTime }`, `Default`: now − 1 day, now + 365 days. Keys are always RSA 2048 (`rcgen::RsaKeySize::_2048`); no other size has a caller.
   - `pub fn chain_with(options: &ChainOptions) -> TestChain`: root key `rcgen::KeyPair::generate_rsa_for(&rcgen::PKCS_RSA_SHA256, rcgen::RsaKeySize::_2048)`; root `CertificateParams::new(Vec::<String>::new())` with CN `lcp-test-support throwaway root`, `is_ca = IsCa::Ca(BasicConstraints::Constrained(0))`, key usages `KeyCertSign`, `CrlSign`, `DigitalSignature`, validity now − 1 day to now + 10 years, `self_signed`; provider with CN `lcp-test-support throwaway provider`, `is_ca = IsCa::ExplicitNoCa`, key usage `DigitalSignature`, the options' validity, `signed_by(&provider_key, &rcgen::Issuer::from_params(&root_params, &root_key))`. PKCS#8 from `KeyPair::serialize_der` / `serialize_pem`; PKCS#1 from `pkcs8::PrivateKeyInfoRef::from_der(&pkcs8)?.private_key.as_bytes()` (an octet string) and PEM label `RSA PRIVATE KEY` through `pkcs8::der::pem::encode_string(.., LineEnding::LF, ..)`. All of this was probed on rcgen 0.14.12.
   - `pub fn chain() -> TestChain` (`ChainOptions::default()`) and `pub fn shared_chain() -> &'static TestChain` (a `std::sync::OnceLock`, for tests that only need some valid chain: RSA generation takes tens of milliseconds).
   - `pub fn ec_certificate_der() -> Vec<u8>`: a self-signed `PKCS_ECDSA_P256_SHA256` certificate, for "not RSA" tests.
4. `src/png.rs`: `pub const PNG_1X1: &[u8]`: a valid 1×1 PNG written byte by byte from the PNG specification (signature, IHDR, IDAT of a zlib stream made with `flate2::write::ZlibEncoder`, IEND, CRCs with `crc32fast`), built by `pub fn png_1x1() -> Vec<u8>` instead of a constant if that is simpler; and `pub fn jpeg_stub() -> Vec<u8>` returning bytes that start with the JPEG SOI marker (the pipeline never decodes images).
5. `src/epub.rs`:
   - `pub enum Method { Stored, Deflated }`; `pub const PACKAGE_PATH: &str = "OEBPS/package.opf"`.
   - `pub struct EpubBuilder` holding an ordered list of entries `(path, bytes, Method, listed item: Option<Item { id, href, media_type, properties }>)`, the mimetype bytes (`Option`), and optional verbatim overrides for `META-INF/container.xml`, the package document and `META-INF/encryption.xml`.
   - `pub fn epub3() -> Self`, the sample (paths under `OEBPS/` relative to the package document): `mimetype` (`application/epub+zip`, stored), `META-INF/container.xml`, `OEBPS/package.opf` (version 3.0, `dc:identifier` `urn:uuid:` of a fixed value, `dc:title` `lcp-test-support sample`, `dc:language` `en`, `meta property="dcterms:modified"`), `nav.xhtml` (`nav`), `toc.ncx` (`application/x-dtbncx+xml`), `images/cover.png` (`cover-image`, `png_1x1`), `images/figure.png`, `css/style.css`, `text/chapter1.xhtml`, `text/chapter2.xhtml` (same bytes as chapter 1), `text/chapitre 3 é.xhtml` (href written `text/chapitre%203%20%C3%A9.xhtml`), `text/empty.xhtml` (listed, zero bytes), `fonts/font.otf` (`font/otf`, arbitrary bytes), `audio/clip.mp3` (`audio/mpeg`, arbitrary bytes), and the unlisted `META-INF/com.apple.ibooks.display-options.xml`. XHTML, CSS, NCX and XML deflated; PNG, MP3 and the font stored. The spine lists the chapters.
   - `pub fn epub2() -> Self`: version 2.0, `<meta name="cover" content="cover"/>`, item `cover` `images/cover.jpg` (`image/jpeg`, `jpeg_stub`), an NCX, no `nav`, two chapters.
   - Builders, each `fn(self, ..) -> Self`: `item(path_in_zip, href, media_type, properties: Option<&str>, bytes)` (listed in the first package document), `entry(path, bytes, Method)` (unlisted, added or replaced), `remove(path)`, `mimetype(Option<&[u8]>)`, `container_xml(&str)`, `package_document(&str)` (replaces the generated OPF verbatim), `second_rendition(package_path, opf_xml)` (adds a `rootfile` to the generated `container.xml` and the entry), `encryption_xml(&str)`, `license(bytes)` (adds `META-INF/license.lcpl`).
   - `pub fn build(&self) -> Vec<u8>` with `zip::ZipWriter::new(Cursor::new(Vec::new()))`: `mimetype` first and stored when present, then entries in order with their method; `pub fn entries(&self) -> Vec<(String, Vec<u8>)>`: every entry written, in order, uncompressed.
6. `src/pdf.rs`: `pub fn sample_pdf(pages: u32, title: Option<&str>) -> Vec<u8>` with `lopdf::Document::with_version("1.7")`: a Pages tree with `Count`, each page with a `MediaBox`, a Helvetica `Font` resource and a content stream writing `Page n` (so MuPDF in `lcpencrypt` can render a cover), a Catalog, an Info dictionary with `Title` when given, a trailer `ID`, `save_to`. `pub fn password_protected_pdf() -> Vec<u8>`: the sample, then `lopdf::encryption::EncryptionState::try_from(EncryptionVersion::V2 { document: &doc, owner_password: "owner", user_password: "user", key_length: 128, permissions: Permissions::all() })` and `doc.encrypt(&state)` (probed: `load_metadata_mem` then reports `encrypted: true`, `page_count: 0`). `pub fn empty_password_pdf() -> Vec<u8>`: the same with `user_password: ""` (probed: opens, `page_count` readable).
7. `src/raw_zip.rs`, written from the APPNOTE sections above:
   - `pub struct RawEntry { pub name: Vec<u8>, pub data: Vec<u8>, pub method: u16, pub flags: u16, pub version_needed: u16, pub version_made_by: u16, pub external_attributes: u32, pub local_extra: Vec<u8>, pub central_extra: Vec<u8>, pub crc32: Option<u32>, pub compressed_size: Option<u32>, pub uncompressed_size: Option<u32>, pub local_name: Option<Vec<u8>>, pub data_descriptor: Vec<u8> }`: `data` is written as given, then `data_descriptor` verbatim (set flag bit 3 yourself; helper `pub fn descriptor(crc32: u32, compressed: u32, uncompressed: u32, with_signature: bool) -> Vec<u8>` per APPNOTE §4.3.9) (already compressed for method 8: helper `pub fn deflate(bytes: &[u8]) -> Vec<u8>` with `flate2::write::DeflateEncoder`); `None` sizes and CRC are computed from `data`; `Some` overrides write false values; `local_name` writes a different name in the local header only. Constructors `RawEntry::stored(name, data)` and `RawEntry::deflated(name, plain)`.
   - `pub struct RawZip { pub entries: Vec<RawEntry>, pub prefix: Vec<u8>, pub comment: Vec<u8>, pub suffix: Vec<u8>, pub between_entries_and_directory: Vec<u8>, pub between_directory_and_end: Vec<u8>, pub disk_number: u16, pub total_entries_override: Option<u16>, pub directory_size_override: Option<u32>, pub extra_central_records: Vec<(usize, Vec<u8>)> }` where `extra_central_records` adds a second central-directory record pointing at the local header of entry `i` with another name (an overlap). `pub fn build(&self) -> Vec<u8>`: prefix, local headers and data, `between_entries_and_directory`, central directory, `between_directory_and_end`, end of central directory record with the counts and size (or their overrides, to forge them), offset (relative to the file start, prefix included) and comment, then the suffix. No ZIP64. `pub fn build_with_layout(&self) -> (Vec<u8>, RawLayout)` also returns `pub struct RawLayout { pub local_headers: Vec<std::ops::Range<usize>>, pub central_directory: std::ops::Range<usize>, pub end_record: std::ops::Range<usize> }`, so property tests can overwrite header bytes only.
   - `pub fn unix_mode(mode: u32) -> u32` (`mode << 16`, to put in `external_attributes`, with `version_made_by = 0x031E`).
8. `tests/builders.rs` (header of `docs/testing.md`):
   - `sample_epub_opens`: `EpubBuilder::epub3().build()` opens with `zip::ZipArchive`, `mimetype` is entry 0, stored, with no extra field (check the local header bytes 28..30 are zero); `entries()` names match the archive; chapters 1 and 2 have equal bytes; `validate_header_consistency()` is `Ok`.
   - `raw_zip_benign_opens`: a `RawZip` of two entries opens with `zip::ZipArchive::new` and reads back both entries with their CRCs; `prefix`, a name mismatch through `local_name`, and an `extra_central_records` overlap each make `validate_header_consistency()` or `ZipArchive::with_config(Config { archive_offset: ArchiveOffset::Known(0) }, ..)` fail (pins the `zip` behaviour section 05 relies on).
   - `chain_shape`: `chain()` gives DER starting with `0x30`, PEM labels `CERTIFICATE`, `PRIVATE KEY` and `RSA PRIVATE KEY`; two calls give different keys; `chain_with` sets the provider's validity.
   - `pdfs`: `lopdf::Document::load_metadata_mem` on `sample_pdf(3, Some("T"))` gives 3 pages and title `T`; on `password_protected_pdf()` gives `encrypted` and 0 pages; on `empty_password_pdf()` gives `encrypted` and its page count.
9. Docs:
   - `docs/crates/lcp-test-support.md`: purpose (record 0016: keys generated at test time; no Go output committed), each module and what it builds, and that it depends on no crate of ours.
   - `docs/testing.md`, `## Test support`: use `lcp-test-support` for certificates and publications; never commit a key, a certificate with its key, or a publication made by a Go tool; `shared_chain()` for speed.

## Tests

New:
- `crates/lcp-test-support/tests/builders.rs`: as in step 8.

Run (affected only):
- `cargo test -p lcp-test-support`

## Docs

- `docs/crates/lcp-test-support.md`: created.
- `docs/testing.md`: `## Test support`.
- `docs/architecture/architecture-proposal.md`: the `lcp-test-support` row.

## Flags

New crate (test helper, `publish = false`). New dependencies: `rcgen`, `pkcs8`, `zip` (pinned exactly), `flate2`, `crc32fast`, `lopdf` (reasons, licences and advisories in the plan's Dependencies table; give them in the commit message). The crate-level `allow(clippy::expect_used)`: give its reason in the commit message.

## Manual checks

None.

## Notes

- `rcgen` with `aws_lc_rs` builds `aws-lc-sys`, already in the build since section 01.
- `RawZip` is the only way to build archives the `zip` writer refuses to write; keep it byte-level and small. A false CRC or size is what `crc32` and the size overrides are for.
- The sample EPUB is also the input `lcpencrypt` encrypts in section 12: keep it a valid EPUB 3 (container, OPF with `dc:identifier`, `dc:title`, `dc:language`, `dcterms:modified`, a spine).

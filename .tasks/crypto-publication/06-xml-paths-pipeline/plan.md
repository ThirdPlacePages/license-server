# 06: Safe XML reader, reference resolution and the encryption pipeline

After: 05

## Goal

Fill three crate-private layers of `lcp-publication` that the EPUB and PDF sections share: a bounded XML reader that refuses entities, XInclude and unexpected encodings; the resolution of `full-path`, `href` and `CipherReference` values inside the container; and the pipeline that writes clear, deflated and encrypted entries and decrypts them back, in bounded memory.

## Acceptance criteria

- AC5: "Every hostile-input case of the publication analysis is a typed rejection with a test, and no input panics the library." Here: the XML rows (external entities, entity expansion, deep nesting and huge documents or attribute lists, unexpected encoding) and the reference rows (leaving the root, absolute URL, query or fragment) of the Hostile input table, plus property tests.
- Protecting works "without buffering whole resources larger than a fixed block in memory where the format allows" (proposal, Behaviour): the pipeline streams.
- AC3 (in part): Non-Codec resources are deflated before encryption, raw Deflate, and stored in the ZIP.

## Specification

- `docs/specifications/publication-analysis.md`, Hostile input: XML external entities ("never resolve; reject external entity declarations and XInclude; a `DOCTYPE` alone is allowed", XML 1.0 §4.2.2, EPUB 3.3 §3.9); entity expansion ("reject a `DOCTYPE` whose internal subset declares entities", XML §4.1); deep nesting, huge documents or attribute lists ("limit depth, size and counts"); unexpected encoding ("accept UTF-8 and UTF-16 only", EPUB 3.3 §3.9); references that leave the root after percent-decoding or are absolute URLs; queries and fragments (EPUB 3.3 §4.2.6.3.1.3, §5.6.2). Record 0018, decision 2, settles remote `href`s.
- OCF 3.2 §3.3 (in the analysis, Clear and encrypted resources): an `href` is a URL relative to the package document, resolved and percent-decoded before it is matched with a ZIP entry name; paths in `META-INF` files are relative to the container root; `CipherReference/@URI` is a percent-encoded relative URL from the root (a literal `%` is `%25`; XML Encryption §3.3.1).
- Compression before encryption (the analysis): resource bytes, then raw Deflate (RFC 1951, no zlib header) for Non-Codec, then padding, then AES-CBC with the IV in front, then a stored ZIP entry (LCP-2.2-2, LCP-2.2-3, OCF §3.5.2.2); `OriginalLength` is the size before compression, from the bytes actually read.
- APPNOTE §4.4.4 bit 11 for non-ASCII names, sizes in the local header when the output can seek (the analysis, Container rules); ZIP64 when needed (APPNOTE §4.3.9.2).

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `quick-xml = "0.43.0"`, `percent-encoding = "2.3.2"`
- `Cargo.lock`: modify
- `crates/lcp-publication/Cargo.toml`: modify, add `quick-xml`, `percent-encoding` to `[dependencies]`; `aes.workspace = true` and `cbc = { workspace = true, features = ["block-padding", "alloc"] }` to `[dev-dependencies]` (independent decryption, plan decision E8)
- `crates/lcp-publication/src/xml/mod.rs` (replaces the stub), `src/xml/tests.rs`: create
- `crates/lcp-publication/src/path.rs` (replaces the stub)
- `crates/lcp-publication/src/pipeline.rs` (replaces the stub), `src/pipeline/tests.rs` if long (then make it `src/pipeline/mod.rs`, deleting `src/pipeline.rs`)
- `docs/crates/lcp-publication.md`: modify, fill `## XML documents` and `## References`

Must not touch:
- `crates/lcp-publication/src/lib.rs`, `src/error.rs`, `src/limits.rs`, `src/protected.rs`: section 04; `src/zip_read/**`: section 05. Every error kind exists; if one is missing, stop and report.
- `src/epub/**`, `src/pdf/**`, `src/inspect.rs`: sections 07 to 12.

## Steps

1. `src/xml/mod.rs`: a small owned tree, built iteratively (no recursion while parsing):
   - `pub(crate) struct Element { pub namespace: Option<String>, pub name: String, pub attributes: Vec<Attribute>, pub children: Vec<Node> }`, `pub(crate) struct Attribute { pub namespace: Option<String>, pub name: String, pub value: String }`, `pub(crate) enum Node { Element(Element), Text(String) }`. Names are local names; namespaces are resolved URIs.
   - Accessors: `attribute(&self, name) -> Option<&str>` (no namespace), `attribute_ns(&self, namespace, name)`, `children(&self, namespace, name) -> impl Iterator<Item = &Element>`, `child(&self, namespace, name) -> Option<&Element>`, `text(&self) -> String` (direct text children joined).
   - `pub(crate) fn parse(bytes: &[u8], limits: &Limits, entry: Option<usize>) -> Result<Element, PublicationError>`, returning the root element:
     1. Longer than `max_document_bytes` → `LimitExceeded { DocumentBytes }`.
     2. Encoding: a UTF-8 byte-order mark is skipped; `FF FE` or `FE FF` is UTF-16 LE or BE, transcoded to a `String` with `char::decode_utf16` (odd length or a lone surrogate → `Hostile { XmlEncoding }`); otherwise the bytes must be UTF-8 (`std::str::from_utf8`) without NUL. The XML declaration's `encoding`, if present, must name the encoding found (`UTF-8` for UTF-8, `UTF-16`, `UTF-16LE` or `UTF-16BE` for UTF-16, case-insensitive); anything else → `XmlEncoding`.
     3. `quick_xml::NsReader::from_str(&text)` with `config_mut().enable_all_checks(true)`; read with `read_resolved_event()` (quick-xml 0.43 events deref to `str`; probed).
     4. `DocType` whose text contains `<!ENTITY` → `XmlEntityDeclaration` (internal general and parameter entities, external entity declarations); a `DOCTYPE` with a public or system identifier and no entity declaration is allowed and never fetched.
     5. `Start` / `Empty`: depth above `min(max_xml_depth, MAX_XML_DEPTH_CEILING)` → `LimitExceeded { XmlDepth }`; more than `max_xml_attributes` attributes → `LimitExceeded { XmlAttributes }`; an element in the namespace `http://www.w3.org/2001/XInclude` → `XmlInclude`; attribute namespaces resolved through the reader's resolver; `xmlns` declarations are not kept as attributes. Every element and every text node counts towards `max_xml_nodes` (`LimitExceeded { XmlNodes }`), which bounds the tree's memory (record 0018, decision 1; the analysis's "limit depth, size and counts").
     6. Character and entity references in text and attribute values: `&lt; &gt; &amp; &apos; &quot;` and numeric character references only (`GeneralRef` events and the unescaping of attribute values); any other name → `XmlUndeclaredEntity`.
     7. `CData` is text; comments and processing instructions are skipped; a second root element, text outside the root, an unclosed element, or any `quick_xml` error → `Unreadable { MalformedXml }`.
   - Every error carries `entry`.
2. `src/path.rs` (record 0018, decision 2):
   - `pub(crate) enum Reference { Local(String), Remote }`.
   - `pub(crate) fn directory_of(path: &str) -> &str` (`"OEBPS/package.opf"` → `"OEBPS/"`, `"a.opf"` → `""`).
   - `pub(crate) fn resolve(base_dir: &str, reference: &str, allow_remote: bool, entry: Option<usize>) -> Result<Reference, PublicationError>`: a scheme (`ALPHA *( ALPHA / DIGIT / "+" / "-" / "." ) ":"`, RFC 3986 §3.1) → `Remote` if `allow_remote`, else `Hostile { Reference }`; a leading `/` (absolute-path and network-path references) → `Reference`; `?` or `#` → `ReferenceQueryOrFragment`; a `%` not followed by two hex digits → `Reference`; percent-decode (`percent_encoding::percent_decode_str`), decoded bytes must be UTF-8 without NUL or backslash; join with `base_dir`, split on `/`, drop `.` segments, pop on `..` (popping past the root → `Reference`), an empty segment or empty result → `Reference`.
   - `pub(crate) fn encode(path: &str) -> String`: percent-encodes every byte except ASCII letters, digits, `-._~`, `!$&'()*+,;=`, `@` and `/` (so `%` → `%25`, space → `%20`, `:` → `%3A`, non-ASCII as UTF-8 octets), with a `percent_encoding::AsciiSet` built from `NON_ALPHANUMERIC.remove(..)`.
3. `src/pipeline.rs`:
   - `pub(crate) struct PackageWriter<W: Write + Seek> { zip: zip::ZipWriter<W> }`, `new(output: W)` with `zip::ZipWriter::new(output).set_auto_large_file()` (read its rustdoc: if it does not make a streamed stored entry ZIP64-safe, set `large_file(true)` on entries whose declared size is at least `0xFFFF_0000`).
   - `write_stored(&mut self, name: &str, bytes: &[u8], modified: Option<zip::DateTime>)`, `write_deflated(&mut self, name, bytes, modified)`, `add_directory(&mut self, name, modified)`: `SimpleFileOptions::default()` with the method and `last_modified_time`, no extra field (probed: the writer adds none and sets bit 11 for non-ASCII names).
   - `copy_entry<R: Read + Seek>(&mut self, archive: &mut SafeArchive<R>, entry: &EntryInfo)`: same name and method; bytes streamed from `archive.reader(entry.index)` with `std::io::copy`.
   - `start_entry(&mut self, name: &str, deflated: bool, modified: Option<zip::DateTime>) -> Result<&mut dyn Write, PublicationError>`: starts an entry and returns the writer for its content, which ends when the next entry starts or at `finish` (section 11 streams decrypted resources through it).
   - `encrypt_entry(&mut self, name: &str, source: &mut dyn Read, key: &ContentKey, deflate: bool, modified: Option<zip::DateTime>) -> Result<u64, PublicationError>`: a stored entry; `source` → counting reader (the `OriginalLength`) → `flate2::write::DeflateEncoder` (raw Deflate, `Compression::default()`) when `deflate` → `lcp_crypto::resource::ResourceEncryptor` → the zip entry; `finish` both in order; returns the bytes read from `source`.
   - `finish(self) -> Result<W, PublicationError>`.
   - `pub(crate) fn decrypt_entry(source: &mut dyn Read, key: &ContentKey, inflate: bool, sink: &mut dyn Write, limits: &Limits, total: &mut u64, entry: Option<usize>) -> Result<u64, PublicationError>`: `ResourceDecryptor` → `flate2::read::DeflateDecoder` when `inflate` → sink, counting; above `max_entry_bytes` (`EntryBytes`), above `max_ratio ×` the encrypted size once past `RATIO_FLOOR_BYTES` (`Ratio`), or with `*total` (the caller's running count over the whole publication) above `max_total_bytes` (`TotalBytes`) → `LimitExceeded`; padding errors → `Decryption { Padding }` (through `PublicationError::from_io`); a corrupt Deflate stream → `Decryption { Inflate }`. After the Deflate stream ends, read the `ResourceDecryptor` to its end: any plaintext left after the stream → `Decryption { Inflate }` (this also runs the pad check on the last block).
   - `zip` writer errors: `ZipError::Io(e)` becomes `Io(e)`; any other `ZipError` becomes `Io(std::io::Error::other("the ZIP writer refused the entry"))`, a fixed message, so no `zip` text (which can embed entry names) is kept (record 0018, decision 10).
4. `docs/crates/lcp-publication.md`: fill `## XML documents` (encodings, entity and XInclude rules, limits) and `## References` (the resolution rules, remote `href`s left alone, the encoding of `CipherReference`), citing record 0018 and the analysis.

## Tests

New, `src/xml/tests.rs` (unit), each asserting the exact error:
- `parses_container_and_namespaces`: a `container.xml` and a package document with prefixed and default namespaces give the expected names, namespaces, attributes and text; `&amp;`, `&#233;` and `&#xE9;` are decoded; CDATA is text.
- `refuses_entities`: an internal `<!ENTITY a "x">`, a parameter entity `<!ENTITY % p "x">`, an external `<!ENTITY x SYSTEM "file:///etc/passwd">`, and a billion-laughs subset → `XmlEntityDeclaration`; `&undeclared;` in text and in an attribute → `XmlUndeclaredEntity`.
- `allows_plain_doctype`: `<!DOCTYPE html>` and an XHTML 1.1 `DOCTYPE` with public and system identifiers parse.
- `refuses_xinclude`: an `xi:include` element → `XmlInclude`.
- `enforces_xml_limits`: depth 33 under the default limit → `XmlDepth`; 65 attributes → `XmlAttributes`; 100 001 empty elements under a root → `XmlNodes`; a document one byte over `max_document_bytes` → `DocumentBytes`; a depth limit of 1000 is capped at 256.
- `encodings`: UTF-8 with and without BOM, UTF-16 LE and BE with BOM and `encoding="UTF-16"` parse to the same tree; `encoding="ISO-8859-1"`, UTF-16 without BOM, invalid UTF-8, an odd-length UTF-16 body and a lone surrogate → `XmlEncoding`.
- `refuses_malformed`: mismatched end tag, two roots, unclosed root, text before the root, empty input → `MalformedXml`.
- `never_panics` (proptest, 256 cases): arbitrary strings up to 2 KiB, and a valid package document with random bytes overwritten.

New, `src/path.rs` unit tests:
- `resolves_relative_references`: (`OEBPS/`, `text/c.xhtml`) → `OEBPS/text/c.xhtml`; `../images/a.png` from `OEBPS/text/` → `OEBPS/images/a.png`; `chapitre%203%20%C3%A9.xhtml` → decoded; `%2e%2e/x` from `OEBPS/` → `x`; `./a` → `OEBPS/a`.
- `refuses_hostile_references`: `../../x` from `OEBPS/`, `%2e%2e/%2e%2e/x`, `/etc/passwd`, `//host/x`, `a%5Cb`, `a%00b`, `a%zz`, `a//b`, `` (empty) → `Reference`; `a.xhtml?x=1`, `a.xhtml#f` → `ReferenceQueryOrFragment`; `http://example.org/a.mp3` → `Remote` when allowed, `Reference` when not; `C:/x` is a scheme `c`, so `Remote` or `Reference` accordingly.
- `encodes_references`: `OEBPS/text/chapitre 3 é.xhtml` → `OEBPS/text/chapitre%203%20%C3%A9.xhtml`; `100%.xhtml` → `100%25.xhtml`; `a:b` → `a%3Ab`; every encoded output resolves back to its input.

New, pipeline unit tests:
- `encrypts_streamed`: `encrypt_entry` with `deflate` true and false over the bytes of a 300 KiB generated resource: the output entry is stored; its bytes, split at 16 and decrypted with `cbc::Decryptor::<aes::Aes256>::decrypt_padded_vec::<Pkcs7>` and, when deflated, inflated with `flate2::read::DeflateDecoder`, equal the input; the returned length is the input length.
- `copies_clear_entries`: `copy_entry` keeps the name, method and bytes of a stored and a deflated entry of the sample EPUB; `write_stored("mimetype", ..)` as the first entry has no extra field (local header bytes 28..30 zero) and method 0; bytes written through `start_entry` with `deflated` true and false read back with their method.
- `decrypts_back`: `decrypt_entry` of an `encrypt_entry` output gives the input; a wrong `ContentKey` gives `Decryption { Padding }` or `Decryption { Inflate }`, never a panic; a 2 MiB deflated run of zeros, encrypted, under `max_ratio: 10` → `LimitExceeded { Ratio }`; two decrypted entries sharing one `total` over `max_total_bytes` → `TotalBytes`; an encrypted resource whose plaintext is a Deflate stream followed by 10 more bytes → `Decryption { Inflate }`.
- `encrypt_streams`: the output is a test writer over `Rc<RefCell<Cursor<Vec<u8>>>>` implementing `Write + Seek`; the source (4 MiB, `deflate: false`) reads that shared buffer's length each time it is read; when it has served 1 MiB, the output already holds at least 1 MiB − 64 KiB (buffering is bounded).

Run (affected only):
- `cargo test -p lcp-publication`

## Docs

- `docs/crates/lcp-publication.md`: `## XML documents`, `## References`.

## Flags

New dependencies: `quick-xml`, `percent-encoding` (reasons and advisories in the plan's Dependencies table; give them in the commit message). No public API change.

## Manual checks

None.

## Notes

- quick-xml 0.43 moved to `str`-based events (`BytesStart` and friends deref to `str`; `Event::GeneralRef` carries entity references). Read the 0.43 rustdoc for the attribute-unescaping and namespace-resolution calls before writing step 1.
- The tree keeps documents of at most 16 MiB by default; never keep a borrowed `quick_xml` event beyond its loop iteration.

# Review: Legacy cryptography and publication protection

## 08-epub-structure, 10-epub-protect, 11-epub-decrypt-inspect

Verdict: request changes (no blocker; four small "should fix" gaps).

| # | Sev | Where (crates/lcp-publication/src) | Finding | Outcome |
|---|---|---|---|---|
| E1 | Should | epub/structure/mod.rs:224 | Only the first `manifest` (and `metadata`) is read: a second manifest's resources ship clear; a second metadata's cover meta is lost. | fixed in 16f1df8 |
| E2 | Should | epub/structure/mod.rs:333, decrypt.rs:229 | A malformed `OriginalLength` is read as absent, so decrypt skips the length check. | fixed in 16f1df8 |
| E3 | Should | epub/protect.rs:93, pipeline | Protect can write a Deflate ratio over max_ratio (stored input) or an encryption.xml over max_document_bytes that decrypt refuses. | fixed in 16f1df8 |
| E4 | Should | epub/protect.rs:129 | A near-name of META-INF/license.lcpl is copied clear and later collides with the embedded licence. | fixed in 16f1df8 |
| E5 | Nit | epub/classify/mod.rs:76 | `meta name=cover` keeps any item clear whatever its media type (an XHTML page too). | fixed in 16f1df8 |
| E6 | PO | epub/media.rs:63 | Font media types miss x-font-woff, woff2 variants, octet-stream; such obfuscated books are refused as Hostile. | delegated: more font media types and octet-stream font files, fixed in 16f1df8 |
| E7 | PO | epub/structure/mod.rs:120 | A mimetype with a trailing newline is refused. | delegated: trailing whitespace in mimetype accepted, fixed in 16f1df8 |
| E8 | Nit | epub/encryption_xml.rs:72 | `+` is not percent-encoded in CipherReference. | rejected: as X6 |
| E9 | Nit | epub/decrypt.rs:207 | Decrypt silently skips LCP entries naming mimetype/encryption.xml/license.lcpl, and drops EncryptedKey or other children. | fixed in 16f1df8 |
| E10 | Nit | epub/inspect.rs:121 | Inspect drops EncryptedData naming no entry. | fixed in 16f1df8 |
| E11 | Nit | epub/encryption_xml.rs:38 | Dropping Compression etc. of obfuscation entries is undocumented and untested. | fixed in 16f1df8 |
| E12 | Nit | epub/inspect.rs:7 | Inspect borrows `read`/`Scheme` from decrypt; duplicate check written twice. | rejected: structural preference; the shared reader stays in decrypt |

## 01-crypto-values, 03-crypto-resources-profiles, 09-crypto-signing

Verdict: approve with minor suggestions.

| # | Sev | Where (crates/lcp-crypto) | Finding | Outcome |
|---|---|---|---|---|
| C1 | Should | Cargo.toml (aes) | aes is built without `zeroize`: AES key schedules (Content and licence keys) stay in freed memory. | fixed in b477ab0 |
| C2 | Should | src/seal.rs:127 | Associated data encoding is left to callers, with no domain separation or framing. | rejected: lcp-store record 0022 (Phase 4) labels and versions the associated data; its ids are fixed-length UUIDs |
| C3 | Should | src/resource.rs:233 | ResourceDecryptor is never tested with short or interrupted reads, the paths production uses. | fixed in b477ab0 |
| C4 | Nit | src/value.rs:28 | `encrypted_value_len` can overflow. | fixed in b477ab0 |
| C5 | Nit | src/resource.rs:134 | After a failed write the encryptor is unusable; undocumented. | fixed in b477ab0 |
| C6 | Nit | src/profile.rs:41 | `legacy` and `experimental` can both be true; `spec()` is re-read after validation. | fixed in b477ab0 (the stored spec; the two booleans stay, register rejects both true) |
| C7 | Nit | src/seal.rs:107 | Pointless copy in `from_slice`. | fixed in b477ab0 |
| C8 | Nit | src/signing.rs:115 | Certificate parsed twice; a catch-all error mapping. | fixed in b477ab0 |
| C9 | Nit | padding.rs, resource.rs, value.rs | Comments on private items and in tests. | fixed in b477ab0 |

## 04-publication-crate, 06-xml-paths-pipeline

Verdict: request changes.

| # | Sev | Where (crates/lcp-publication/src) | Finding | Outcome |
|---|---|---|---|---|
| X1 | Blocker | xml/mod.rs:166 | Every element and prefixed attribute copies its inherited namespace URI: a 1.4 MiB document can allocate about 100 GiB. | fixed in 16f1df8 |
| X2 | Should | xml/mod.rs:375 | Whitespace text nodes count toward max_xml_nodes: an indented encryption.xml is refused past about 5 300 resources. | fixed in 16f1df8 |
| X3 | PO | xml/mod.rs:258 | An internal DTD subset with ATTLIST defaults passes; a DTD-aware reader would apply them. | delegated: ATTLIST subsets are refused too, fixed in 16f1df8 |
| X4 | Nit | xml/mod.rs:124 | Characters outside XML Char are accepted in literal text. | fixed in 16f1df8 |
| X5 | Nit | xml/mod.rs:300 | Two attributes with one expanded name are accepted. | fixed in 16f1df8 |
| X6 | Nit | path.rs:21 | Sub-delimiters such as `+` and `;` are left unescaped in CipherReference. | rejected: escaping sub-delimiters breaks reading apps that compare the URI string with the manifest href (Kotlin ResourceAdapter) |
| X7 | Nit | path.rs:79 | Tab, CR, LF or edge spaces in a href are kept; a WHATWG parser strips them and reads another entry. | fixed in 16f1df8 |
| X8 | Nit | pipeline/mod.rs:133 | Clear entries are re-deflated; record 0018 decision 5 says their bytes are kept. | fixed in 16f1df8 |
| X9 | PO | limits.rs:17 | No time limit on parsing, which the publication analysis asks for PDFs; 0018 does not waive it. | rejected: record 0013 already accepts that parsing is not time-bounded until process isolation |
| X10 | Nit | limits.rs:20 | Zero limits refuse everything and are undocumented. | fixed in 16f1df8 |

## 07-pdf-package, 12-interop-detection, 02-test-support

Verdict: request changes.

| # | Sev | Where | Finding | Outcome |
|---|---|---|---|---|
| P1 | Should | crates/lcp-publication/tests/interop.rs:135 | The lcpencrypt EPUB check compares only the entries our own inspect lists, so it cannot catch our misreading. | fixed in c949ec4 |
| P2 | Should | crates/lcp-publication/src/inspect.rs:43, pdf/package.rs:70 | Any ZIP with manifest.json is reported as LCP for PDF; readingOrder types are not checked. | fixed in c949ec4 |
| P3 | PO | crates/lcp-publication/src/pdf/protect.rs:167 | A hostile PDF can overflow lopdf's stack (abort) or take much memory; the analysis promises limits. | delegated: known limit recorded in c949ec4 (record 0018, docs); process isolation is Phase 7 work |
| P4 | Nit | pdf/protect.rs:98 | A huge PDF title gives a manifest over max_document_bytes that we then refuse. | fixed in c949ec4 |
| P5 | Nit | tests/pdf.rs:155 | Negative schema cases never reach the encryption properties schema. | fixed in c949ec4 |
| P6 | Nit | lcp-test-support/src/pdf.rs:29 | Encrypted PDF fixtures are RC4 only, not AES-128 or AES-256. | fixed in c949ec4 |
| P7 | Nit | pdf/package.rs:208 | A dead Remote branch reads as if remote hrefs were tolerated. | fixed in c949ec4 |
| P8 | Nit | pdf/protect.rs, lcp-test-support | Line comments. | fixed in c949ec4 |
| P9 | Nit | docs/crates/lcp-publication-pdf.md | numberOfPages is the root /Count as stated; say so. | fixed in c949ec4 |
| P10 | Nit | .agents/scripts/interop-lcpencrypt.sh | Images not pinned by digest; Go version not recorded. | fixed in c949ec4 |
| P11 | Nit | tests/interop.rs | The empty-file claim rests on an INFO line, not a check. | fixed in c949ec4 |

## 05-zip-reader

Verdict: request changes.

| # | Sev | Where (crates/lcp-publication/src/zip_read/mod.rs) | Finding | Outcome |
|---|---|---|---|---|
| Z1 | Should | :548, :702, :895 | ZIP64 parsing has no test. | fixed in 28d6e61 |
| Z2 | Should | :808 | Links stored in 7-Zip's host-0 form pass. | fixed in 28d6e61 |
| Z3 | PO | :671, :162 | Long names multiply memory (name clones, NFD keys); no limit on name length. | fixed in 28d6e61: names moved once; 255-byte segments refused (delegated, record 0018) |
| Z4 | PO | :980 | OCF 3.4 forbidden characters and trailing dot or space are not refused. | delegated: forbidden characters not enforced, since nothing is extracted to disk; documented |
| Z5 | Nit | :175 | Directory entries may hold data; a name may be both file and directory. | fixed in 28d6e61 |
| Z6 | Nit | :357 | Bytes after the end of a Deflate stream are accepted and copied through. | fixed in 28d6e61 |
| Z7 | Nit | :575 | A ZIP64 end record shorter than 44 bytes is parsed. | fixed in 28d6e61 |
| Z8 | Nit | :809 | LinkEntry also covers FIFOs and devices; undocumented. | fixed in 28d6e61 |
| Z9 | Nit | :812 | Extra field 0x000d is refused even without link data. | fixed in 28d6e61 |
| Z10 | Nit | :328 | A leftover caller error can be misattributed. | fixed in 28d6e61 |
| Z11 | Nit | :683 | Dead check. | fixed in 28d6e61 |
| Z12 | Nit | docs/crates/lcp-publication.md | The doc claims more OCF rules than are enforced. | fixed in 28d6e61 |
| Z13 | Nit | :401 | The zip crate does little as a second layer. | rejected: the plan asks for zip as a second layer |

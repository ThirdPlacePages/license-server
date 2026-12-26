# Review: Legacy cryptography and publication protection

## 08-epub-structure, 10-epub-protect, 11-epub-decrypt-inspect

Verdict: request changes (no blocker; four small "should fix" gaps).

| # | Sev | Where (crates/lcp-publication/src) | Finding | Outcome |
|---|---|---|---|---|
| E1 | Should | epub/structure/mod.rs:224 | Only the first `manifest` (and `metadata`) is read: a second manifest's resources ship clear; a second metadata's cover meta is lost. | |
| E2 | Should | epub/structure/mod.rs:333, decrypt.rs:229 | A malformed `OriginalLength` is read as absent, so decrypt skips the length check. | |
| E3 | Should | epub/protect.rs:93, pipeline | Protect can write a Deflate ratio over max_ratio (stored input) or an encryption.xml over max_document_bytes that decrypt refuses. | |
| E4 | Should | epub/protect.rs:129 | A near-name of META-INF/license.lcpl is copied clear and later collides with the embedded licence. | |
| E5 | Nit | epub/classify/mod.rs:76 | `meta name=cover` keeps any item clear whatever its media type (an XHTML page too). | |
| E6 | PO | epub/media.rs:63 | Font media types miss x-font-woff, woff2 variants, octet-stream; such obfuscated books are refused as Hostile. | |
| E7 | PO | epub/structure/mod.rs:120 | A mimetype with a trailing newline is refused. | |
| E8 | Nit | epub/encryption_xml.rs:72 | `+` is not percent-encoded in CipherReference. | |
| E9 | Nit | epub/decrypt.rs:207 | Decrypt silently skips LCP entries naming mimetype/encryption.xml/license.lcpl, and drops EncryptedKey or other children. | |
| E10 | Nit | epub/inspect.rs:121 | Inspect drops EncryptedData naming no entry. | |
| E11 | Nit | epub/encryption_xml.rs:38 | Dropping Compression etc. of obfuscation entries is undocumented and untested. | |
| E12 | Nit | epub/inspect.rs:7 | Inspect borrows `read`/`Scheme` from decrypt; duplicate check written twice. | |

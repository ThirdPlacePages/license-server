# 0018: Publication processing details

- Status: Accepted
- Date: 2026-12-26
- Amended 2026-12-26 after the code review, by delegated decisions of the unsupervised run: what counts as an XML node (decision 1), internal DTD subsets (decision 1), references (decision 2), font media types (decision 3), the output layout and `mimetype` (decision 5), decryption's refusals (decision 8) and the EPUB 2 cover (decision 11).

## Context

Record [0013](0013-publication-protection.md) settles what is encrypted and kept clear, and that dangerous or unreadable input is refused within limits, but leaves the limit defaults to Phase 2 and does not cover how references are resolved, which resources are fonts, what the output holds, how a PDF is held and opened, how names are compared and what errors say. Each of these affects publication compatibility or hostile-input behaviour. Decided by the planning run with the product owner role delegated, on 2026-12-26, including the two points on obfuscated fonts (decision 3) and matching (decision 11).

Documents that bear on it:

- [Publication analysis](../specifications/publication-analysis.md#hostile-input): Hostile input and Ambiguities.
- [Architecture proposal](../architecture/architecture-proposal.md#publication-processing): processing, limits, streaming.
- Record [0013](0013-publication-protection.md): publication protection.
- Record [0017](0017-reading-and-canonicalising-documents.md): the strict JSON reader.

## Decision

### 1. Limit defaults

| Limit | Default |
|---|---|
| Input size | 1 GiB |
| Entries, checked from the end record before any central-directory record is parsed | 10 000 |
| Inflated bytes per entry | 1 GiB |
| Total bytes, inflated from the input or written by decryption | 4 GiB |
| Inflation ratio, checked past 1 MiB inflated | 200:1 |
| XML nesting depth, capped at 256 whatever is set | 32 |
| XML or JSON document read whole (container, package documents, `encryption.xml`, `manifest.json`) | 16 MiB |
| Attributes per XML element | 64 |
| Elements and text nodes per XML document | 100 000 |

The last three are added to record 0013's list of limits. Whitespace that only separates elements is not a text node: it is neither kept nor counted.

An XML document whose internal DTD subset declares attribute lists is refused, like one that declares entities: a reader that applies the DTD would see attribute defaults that ours does not.

Every limit must be positive. Protection refuses an output that decryption would refuse under the same limits for its inflation ratio, its `encryption.xml` or its number of entries.

### 2. References

- A manifest `href` with a URI scheme is a remote resource: it is left alone and never fetched.
- `full-path`, `CipherReference` and a PDF manifest `href` must be local.
- A reference is first trimmed of leading and trailing ASCII whitespace, as WHATWG URL parsing does, and rejected if it then holds a tab, CR or LF, which such a parser removes.
- A reference is rejected if it is absolute-path (`/`) or network-path (`//`), holds a backslash or NUL after percent-decoding, has an invalid percent escape, leaves the container root after percent-decoding and dot-segment removal, or has a query or fragment (publication analysis, Hostile input, rows 2 and 4).

### 3. Obfuscated fonts

Delegated decision, 2026-12-26.

- A font obfuscated with the IDPF algorithm (`http://www.idpf.org/2008/embedding`) or Adobe's (`http://ns.adobe.com/pdf/enc#RC`) keeps its entry and stays obfuscated, unencrypted by LCP, as the publication analysis (AMB-PUB-2) recommended. The three reading apps deobfuscate both, as read in their source. Record 0013 is amended to say so.
- A resource is a font when a manifest lists it, and every manifest item listing it has one of these media types: `font/*`, `application/font-sfnt`, `application/font-woff`, `application/vnd.ms-opentype` (EPUB 3.3 core media types), or `application/x-font-ttf`, `application/x-font-otf`, `application/x-font-truetype`, `application/x-font-opentype` (common in EPUB 2).
- Delegated decision of the unsupervised run, 2026-12-26: `application/x-font-woff`, `application/font-woff2`, `application/x-font-woff2` and `application/x-otf` are font media types too, and an item declared `application/octet-stream` whose entry name ends in `.ttf`, `.otf`, `.woff` or `.woff2`, ASCII case aside, is a font when an obfuscation entry names it. Books declaring these are otherwise refused.
- An obfuscation entry naming anything else, or an entry no manifest lists, is rejected.
- Two `EncryptedData` entries naming the same resource are rejected.

### 4. Output `encryption.xml`

Each obfuscation entry is kept as an `EncryptedData` holding only its `EncryptionMethod` `Algorithm` and its `CipherData/CipherReference` `URI`, percent-encoded again from the resolved path. After them comes one LCP `EncryptedData` per encrypted resource, in the form of the [publication analysis](../specifications/publication-analysis.md#meta-infencryptionxml).

### 5. Output layout of a protected EPUB

- `mimetype` first, stored, with no extra field, always `application/epub+zip`.
- Then the other entries in central-directory order: clear ones with their original ZIP method and content, which is checked as it is read and, when deflated, deflated again; encrypted ones stored. Directory entries are kept.
- `META-INF/encryption.xml` last, deflated.
- Delegated decision of the unsupervised run, 2026-12-26: an input `mimetype` may end in ASCII whitespace, such as a newline; one that otherwise differs from `application/epub+zip` is refused as unreadable. A missing one is accepted and written. The output's is exact.

### 6. Nothing to encrypt

A publication with nothing to encrypt is refused (`NothingToEncrypt`): its protected form would carry no protection.

### 7. PDF

- The input must start with `%PDF-`.
- It is held in memory, up to the input limit, for `lopdf`.
- A PDF that `lopdf` reports as encrypted with a page count of 0 needs a password and is refused. One that opens with an empty password is accepted.
- A panic inside a third-party parser is caught and reported as unreadable input.
- The stack and memory of the PDF parser are not bounded in-process until process isolation is built. A stack overflow in `lopdf` aborts the process, and a chain of streams whose `/Length` refers to the next one causes it (probed on 2026-12-26 with `lopdf` 0.48.0). Delegated decision of the unsupervised run, 2026-12-26: a known limit, as record 0013 already leaves the time and memory of third-party parsing to that phase.

### 8. Decryption output

Decryption, for verification, writes an EPUB without LCP (`META-INF/license.lcpl` dropped, LCP entries removed from `encryption.xml`, the file removed when nothing is left) or the bare PDF. It refuses as unsupported an EPUB it would have to alter silently: an LCP entry naming `mimetype`, `META-INF/encryption.xml` or `META-INF/license.lcpl`, one whose `OriginalLength` is not an unsigned integer, or an `encryption.xml` with a child other than `EncryptedData`.

### 9. Crate dependencies

`lcp-publication` depends on `lcp-protocol` to read `manifest.json` with the strict JSON reader of record 0017, which refuses duplicate members. `lcp-test-support` depends on no crate of ours and returns bytes, so `lcp-crypto` takes it as a dev-dependency without a cycle.

### 10. Errors

Errors name the kind and the entry index, never an entry name or a reference from the input. A third-party error value that carries input text is not kept as a source: `zip` errors embed entry names, so an I/O error is kept only when the caller's reader or writer raised it, or when it is ours with a fixed message.

### 11. Matching

Delegated decision, 2026-12-26.

- EPUB 2 cover ids are matched within their own package document, and keep an item clear only when its media type starts with `image/`.
- A manifest item whose `href` names no entry, while an entry equal to it after canonical normalisation and full case folding exists, is rejected (`AmbiguousReference`): that entry would otherwise ship clear. So is an entry equal in that way to `mimetype`, `META-INF/encryption.xml` or `META-INF/license.lcpl` when the exact name is absent, since protection and licensing add those names.
- Entries copied clear because no manifest lists them are counted in `ProtectedPublication::unlisted_clear_resources`.

### 12. ZIP names

An entry name is the UTF-8 of the stored name bytes. An Info-ZIP Unicode Path (`0x7075`) or Unicode Comment (`0x6375`) extra field is rejected, since some readers apply it and others do not.

Delegated decision of the unsupervised run, 2026-12-26: an entry name with a segment, a file or directory name, longer than 255 bytes is rejected (`EntryName`), the file name limit of OCF §3.4 (EPUB 3.3 §4.2.3).

## Consequences

- Protecting a PDF takes memory the size of the PDF.
- A hostile PDF can abort the process that protects it.
- Deflated XHTML that compresses beyond 200:1, past 1 MiB inflated, is refused.
- Obfuscated fonts stay readable without a licence.
- Remote resources stay remote.
- A publication whose `href`s differ from their entry names only in case or normalisation is refused.

## Sources

All read on 2026-12-26: the publication analysis and records 0013 and 0017 (this repository, MIT); [OCF 3.2](https://www.w3.org/publishing/epub32/epub-ocf.html), W3C; [EPUB 3.3](https://www.w3.org/TR/2026/REC-epub-33-20260113/) §3.2 and §4.2.3, W3C; [APPNOTE](https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT) 6.3.11 §4.6.8 and §4.6.9, PKWARE.

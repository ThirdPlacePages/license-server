# lcp-publication

`lcp-publication` is the library that protects EPUB and PDF publications under LCP, inspects protected ones and decrypts them for verification, with checks against hostile input ([architecture proposal, Publication processing](../architecture/architecture-proposal.md#publication-processing)). It is synchronous: it reads `Read + Seek` and writes `Write + Seek`, so it works on files, in the CLI and in the API alike. It takes no HTTP framework, database or async runtime, emits no logs, never extracts an entry to disk and never fetches a URL. What has been checked against OpenSSL and EDRLab's `lcpencrypt` is in [interoperability](../implementation/interoperability.md).

## Modules

The modules are the API; the crate root re-exports nothing.

| Module | Main items |
|---|---|
| [`epub`](#epub) | `protect`, `decrypt`, `inspect`, `DecryptedEpub`, `EpubInspection`, `EntryInspection`, `EntryState`, `EncryptedResource`, `ZipMethod` |
| [`pdf`](lcp-publication-pdf.md) | `protect`, `decrypt`, `inspect`, `PdfOptions`, `Cover`, `CoverType`, `PdfInspection`, `PdfResource` |
| [`inspect`](#detecting-the-format) | `inspect`, `Inspection` |
| [`error`](#errors) | `PublicationError`, `LimitKind`, `Hostile`, `Unreadable`, `Protection`, `DecryptionFailure` |
| [`limits`](#limits) | `Limits`, `RATIO_FLOOR_BYTES`, `MAX_XML_DEPTH_CEILING` |
| `protected` | `ProtectedPublication`, `PublicationFormat` |

`PublicationFormat` gives the media type and file extension of a protected publication: `application/epub+zip` and `epub`, or `application/pdf+lcp` and `lcpdf` (PDF-2, PDF-3). `ProtectedPublication` is what protecting returns: the format, title, page count and the numbers of encrypted, clear and unlisted clear resources. The size and hash of the output, for the licence's `publication` link (LCP-3.5-8, LCP-3.5-9), are the caller's to compute from the file.

## Limits

`Limits` is a set of operator settings, each of which can be raised or lowered ([record 0013](../decisions/0013-publication-protection.md)). Every limit must be positive: zero refuses publications that any positive value would accept, down to all of them. The defaults are those of [record 0018](../decisions/0018-publication-processing-details.md). Parse time is not limited.

| Field | Default | Bounds | Error |
|---|---|---|---|
| `max_input_bytes` | 1 GiB | the length of the input | `InputTooLarge` |
| `max_entries` | 10 000 | the entries of the archive | `LimitExceeded`, `Entries` |
| `max_entry_bytes` | 1 GiB | the inflated size of one entry | `LimitExceeded`, `EntryBytes` |
| `max_total_bytes` | 4 GiB | what is inflated from the input, and what decryption writes | `LimitExceeded`, `TotalBytes` |
| `max_ratio` | 200 | inflated bytes per compressed byte, past `RATIO_FLOOR_BYTES` (1 MiB) | `LimitExceeded`, `Ratio` |
| `max_document_bytes` | 16 MiB | an XML or JSON document read whole | `LimitExceeded`, `DocumentBytes` |
| `max_xml_depth` | 32 | XML nesting, never more than `MAX_XML_DEPTH_CEILING` (256) | `LimitExceeded`, `XmlDepth` |
| `max_xml_attributes` | 64 | the attributes of one element | `LimitExceeded`, `XmlAttributes` |
| `max_xml_nodes` | 100 000 | the elements and text nodes of one document, whitespace that only separates elements not being one | `LimitExceeded`, `XmlNodes` |

## Errors

`PublicationError` is one `#[non_exhaustive]` enum:

| Variant | When |
|---|---|
| `InputTooLarge` | the input is over `max_input_bytes` |
| `LimitExceeded` with a `LimitKind` | another limit is passed |
| `Hostile` with a `Hostile` kind | the input is dangerous to whoever reads it |
| `Unreadable` with an `Unreadable` kind | the input cannot be read as a publication |
| `AlreadyProtected` with a `Protection` | the input is already protected |
| `NothingToEncrypt` | no resource would be encrypted |
| `Decryption` with a `DecryptionFailure` | a protected publication cannot be decrypted |
| `Crypto` | a cryptographic operation failed |
| `Io` | the publication could not be read or written |

`Hostile`, `Unreadable` and `Decryption` also carry the index of the entry at fault in the central directory, or none for the archive as a whole.

Messages name the kind and that index (`entry 3`, or `the archive`). No message and no source holds an entry name, a reference or any other byte of the input: `zip` errors, which embed entry names, are never kept, and `Io` holds only an error of the caller's reader or writer, or one with a fixed message ([record 0018](../decisions/0018-publication-processing-details.md), decision 10).

A service answers `413` for `InputTooLarge` and `422` when the input is refused for any other reason, a limit included ([record 0013](../decisions/0013-publication-protection.md)). `Crypto` and `Io` are not refusals of the input.

## ZIP checks

Every archive is opened by the crate-private `zip_read::SafeArchive`, which applies the ZIP rows of the [publication analysis's Hostile input table](../specifications/publication-analysis.md#hostile-input): what the headers show is refused before any entry is read, and false sizes, CRCs and bombs as entries are read. Of the analysis's [Container (ZIP) rules](../specifications/publication-analysis.md#container-zip-rules) it does not enforce the place or form of the `mimetype` entry (reading an EPUB checks only the content of one that is there), that ZIP64 is version 1 and used only when needed, or the characters OCF §3.4 forbids in a file name and the full stop it forbids at its end: other OCF violations are accepted ([record 0013](../decisions/0013-publication-protection.md)). We read the end records, the central directory and the local headers ourselves, from the raw bytes; the `zip` crate then opens the archive as a second reader, and must see the same entries. An entry's name is the UTF-8 of the name bytes stored in the central directory ([record 0018](../decisions/0018-publication-processing-details.md), decision 12). The checks, in order, each with the error it gives (`Hostile` kinds unless named otherwise; the entry index is that of the central directory, or none for the archive):

1. The input is no longer than `max_input_bytes` (`InputTooLarge`).
2. The end records (APPNOTE §4.3.14 to §4.3.16), searched back from the end over at most 22 + 65 535 bytes:
   - one end of central directory record whose comment ends exactly at the end of the file: none found is `Unreadable`, `NotZip`; bytes after it are `DataOutsideEntries`, as is a second end record or ZIP64 end record inside its comment;
   - when a ZIP64 end locator sits right before it, the ZIP64 end record it points to (a malformed one, or one whose record size is under 44, is `NotZip`), whose values the end record repeats or leaves saturated (`InconsistentHeaders`);
   - both disk numbers 0 and the entries on this disk equal to the total, in every record (`SplitArchive`);
   - no more entries than `max_entries` (`LimitExceeded`, `Entries`), checked before any central directory header is read ([record 0018](../decisions/0018-publication-processing-details.md), decision 1);
   - a directory no larger than the input or than `max_entries` headers of the longest kind (`DataOutsideEntries`), large enough for its entries (`InconsistentHeaders`);
   - the directory, the ZIP64 end record, its locator and the end record contiguous (`DataOutsideEntries`).
3. Each central directory header in turn, from the directory offset, and the local header it points to (APPNOTE §4.3.7, §4.3.12; sizes and offsets from the ZIP64 extra field when saturated, §4.5.3); a header that is cut short or lacks its signature, or an extra field area that does not parse, is `Unreadable`, `NotZip`:
   - no Info-ZIP Unicode Path (`0x7075`) or Unicode Comment (`0x6375`) extra field, central or local (`AlternateEntryName`, decision 12);
   - a name that is UTF-8, whatever general purpose bit 11 says (`EntryNameNotUtf8`; APPNOTE Appendix D);
   - a name with no leading `/`, backslash, NUL or drive letter, no `.`, `..` or empty segment except the trailing `/` of a directory, and no segment over 255 bytes (`EntryName`; APPNOTE §4.4.17, OCF §3.4);
   - no encryption flag (bits 0, 6 and 13) in either header (`ZipEncryption`), methods stored or Deflate (`CompressionMethod`), versions needed 10, 20 or 45 in both headers (`VersionNeeded`; OCF §4.2);
   - no Unix file type other than a regular file or a directory in the high two bytes of the external attributes, whatever host made the entry, so no link, FIFO, socket or device; and no UNIX extra field `0x000d` longer than its 12 fixed bytes, which would hold a link target or device numbers (`LinkEntry`; APPNOTE §4.4.15, §4.5.7);
   - a declared size no larger than `max_entry_bytes` (`LimitExceeded`, `EntryBytes`); a disk number start of 0 (`SplitArchive`);
   - the same name and method in both headers (`InconsistentHeaders`), and equal sizes for a stored entry (`SizeMismatch`);
   - a directory entry of size 0, holding no more than the two bytes of an empty Deflate stream (`DataOutsideEntries`).
   The headers fill the directory exactly (`DataOutsideEntries`).
4. Coverage: by offset, the first entry starts at 0 and each entry, made of its local header, its data and, with flag bit 3, its data descriptor, ends where the next one starts, the last one where the directory starts. A gap is `DataOutsideEntries`, an overlap `InconsistentHeaders`. A data descriptor (APPNOTE §4.3.9) may have its signature or not, has 8-byte sizes when the local header holds a ZIP64 extra field, and must repeat the CRC-32 and sizes of the central directory (`InconsistentHeaders`). Such a descriptor is accepted on every entry, as Go's `archive/zip` writes one.
5. Names unique, exactly and after canonical normalisation and full case folding, `NFD(fold(NFD(name)))`, and no name both a file and a directory, whether the directory is an entry or the parent of one (`DuplicateEntryName`; EPUB 3.3 §4.2.3).
6. `zip` opens the archive at offset 0 (any failure is `DataOutsideEntries` when the input does not start with a local header, else `NotZip`), finds no duplicate name (`DuplicateEntryName`), finds every local header consistent with the central directory, no overlap and no unlisted local header (`InconsistentHeaders`), and sees the same offsets, sizes and CRC-32 for each entry (`InconsistentHeaders`).

Entries are read through `SafeArchive::reader`, which inflates them itself, never through `zip`'s decompression or extraction. It counts the real bytes produced ([record 0013](../decisions/0013-publication-protection.md)), whatever the headers say:

| Refused when | Error |
|---|---|
| an entry passes `max_entry_bytes` | `LimitExceeded`, `EntryBytes` |
| all the bytes read from the archive pass `max_total_bytes` | `LimitExceeded`, `TotalBytes` |
| past `RATIO_FLOOR_BYTES`, an entry passes `max_ratio` times its compressed size | `LimitExceeded`, `Ratio` |
| an entry gives more bytes than declared or fewer at its end, or its data goes on after its Deflate stream | `Hostile`, `SizeMismatch` |
| the CRC-32 at its end differs from the declared one | `Hostile`, `CrcMismatch` |
| the Deflate stream is corrupt | `Unreadable`, `NotZip` |

No header value sizes an allocation. A document read whole (`read_document`) is also refused past `max_document_bytes`, by declared size and by bytes read (`LimitExceeded`, `DocumentBytes`). An error of the caller's reader is passed on as `Io` holding that same error; no `zip` or `flate2` error is kept ([record 0018](../decisions/0018-publication-processing-details.md), decision 10).

## XML documents

Every XML document the crate reads (`container.xml`, package documents, `encryption.xml`) goes through the crate-private `xml::parse`, which reads it whole into a small owned tree of elements, attributes and text, built without recursion. It applies the XML rows of the [publication analysis's Hostile input table](../specifications/publication-analysis.md#hostile-input) and the limits of [record 0018](../decisions/0018-publication-processing-details.md), decision 1. In order, each with its error (`Hostile` kinds unless named otherwise):

1. The document is no larger than `max_document_bytes` (`LimitExceeded`, `DocumentBytes`).
2. Encoding (EPUB 3.3 §3.9): UTF-8, with or without a byte-order mark, or UTF-16 little- or big-endian with its byte-order mark. Anything else, invalid UTF-8, an odd-length or unpaired-surrogate UTF-16 body, or a NUL is `XmlEncoding`, as is an XML declaration whose `encoding` names another encoding than the one found (`UTF-8`; `UTF-16`, `UTF-16LE` or `UTF-16BE`; case ignored).
3. A character outside the XML 1.0 `Char` production, anywhere in the decoded document, is `Unreadable`, `MalformedXml` (XML 1.0 §2.2). A `DOCTYPE` whose internal subset declares an entity, general or parameter, internal or external, or an attribute list, whose defaults a reader that applies the DTD would see and this one does not, is `XmlEntityDeclaration` (XML 1.0 §3.3, §4.1, §4.2.2). A `DOCTYPE` without either, with or without public and system identifiers, is allowed and never fetched.
4. An element in the XInclude namespace `http://www.w3.org/2001/XInclude` is `XmlInclude`.
5. Only the five predefined entities (`&lt;`, `&gt;`, `&amp;`, `&apos;`, `&quot;`) and character references are replaced, in text and in attribute values; any other entity reference is `XmlUndeclaredEntity`. A character reference to a character XML does not allow is `Unreadable`, `MalformedXml`.
6. Nesting deeper than `max_xml_depth` (never more than 256) is `LimitExceeded`, `XmlDepth`; more than `max_xml_attributes` attributes on one element, namespace declarations included, `XmlAttributes`; more than `max_xml_nodes` elements and text nodes in all, `XmlNodes`. Together with the document size they bound the memory of the tree.
7. Anything not well-formed (a mismatched or missing end tag, two root elements or none, text outside the root, two attributes with the same name or the same namespace and local name, an undeclared namespace prefix, an XML declaration that is not first) is `Unreadable`, `MalformedXml`.

Names are local names with their namespace URI resolved; namespace declarations are not kept as attributes, and their values are normalised and their references replaced like any attribute value. Each URI is stored once and shared by every name in that namespace, so the tree takes memory in proportion to the document. Whitespace that only separates elements is neither kept nor counted; an element with no child element keeps it, as does a text that holds a reference or a CDATA section. CDATA sections are text, comments and processing instructions are skipped. Errors carry the index of the document's entry.

## References

References inside the container are resolved by the crate-private `path::resolve`, after OCF 3.2 §3.3 and [record 0018](../decisions/0018-publication-processing-details.md), decision 2. A manifest `href` is resolved against the directory of its package document; `full-path` and `CipherReference/@URI` against the container root. In order:

Leading and trailing ASCII whitespace is first trimmed, as WHATWG URL parsing does; a tab, CR or LF left in the reference is `Hostile`, `Reference`, since such a parser removes it and would name another entry.

1. A reference with a URI scheme (RFC 3986 §3.1, so `C:/x` too) is remote: a manifest `href` with one is left alone and never fetched; anywhere else it is `Hostile`, `Reference`.
2. A reference that starts with `/` (absolute-path or network-path) is `Reference`.
3. A query or a fragment (`?` or `#`) is `ReferenceQueryOrFragment` (EPUB 3.3 §4.2.6.3.1.3, §5.6.2).
4. A `%` not followed by two hexadecimal digits is `Reference`. The reference is then percent-decoded, and must be UTF-8 with no NUL and no backslash (`Reference`).
5. It is joined to its base directory and split on `/`: `.` segments are dropped and `..` removes the segment before it. Going above the root, an empty segment, ending on `.` or `..`, or an empty result is `Reference`.

What is left is the entry name to look for. `CipherReference/@URI` is written from an entry name by `path::encode`, as a percent-encoded relative URL from the root (XML Encryption §3.3.1): every byte but ASCII letters and digits, `-._~`, `!$&'()*+,;=`, `@` and `/` is escaped, so `%` becomes `%25`, a space `%20`, `:` `%3A`, and other characters their UTF-8 octets. The sub-delimiters and `@` stay literal because reading apps compare the URI string with the manifest `href`, which usually writes them so. Every encoded name resolves back to itself.

## Writing and decrypting entries

The crate-private `pipeline::PackageWriter` writes the output ZIP to a seekable writer, so sizes go into the local headers and no data descriptor is written; names that are not ASCII get general purpose bit 11 (APPNOTE §4.4.4), and an entry gets no extra field unless ZIP64 needs one. A clear entry is copied with its name, method and modification time, its content streamed through the checks of `SafeArchive::reader`; a deflated entry is inflated there and deflated again, so its content is kept and its compressed bytes may differ. The writer cannot add ZIP64 fields once an entry is started, so each entry is sized up front: a copy by its declared sizes, an encrypted entry by the source length its caller gives, and an entry written through `start_entry` (decrypted content) by the most bytes its caller will write. An entry that could reach 4 GiB, allowing for the IV, the padding and a Deflate margin of 1/64 plus 1 KiB, gets ZIP64 fields (APPNOTE §4.3.9.2). An encrypted entry is stored: the resource's bytes, then raw Deflate (RFC 1951, no zlib header) when it is compressed, then AES-256-CBC under the Content Key with a fresh IV in front (LCP-2.2-2, LCP-2.2-3), streamed through fixed buffers. Its `OriginalLength` is the number of bytes read from the source. Decryption reverses the chain into a writer within `max_entry_bytes`, `max_total_bytes` and `max_ratio` (against the whole size of the encrypted ZIP entry as stored, for EPUB), counting what it writes. A bad ciphertext length or pad is `Decryption`, `Padding`; a corrupt Deflate stream, or plaintext left after its end, `Decryption`, `Inflate`. A `zip` writer error is kept only when it is an I/O error; any other becomes a fixed message.

## EPUB

### Reading the structure

The crate-private `epub::structure::read_structure` reads an EPUB from a `SafeArchive` into a model that protection and inspection share, following the [publication analysis's Order of work](../specifications/publication-analysis.md#order-of-work). Every document goes through `xml::parse` and every reference through `path::resolve`; an error carries the index of the entry being read. In order:

1. `mimetype`: when present it must be `application/epub+zip`, trailing ASCII whitespace aside (`Unreadable`, `InvalidMimetype`); a missing one is accepted ([record 0018](../decisions/0018-publication-processing-details.md), decision 5).
2. `META-INF/container.xml`: missing is `Unreadable`, `MissingContainer`; a root other than `container` in the OCF container namespace is `MalformedXml`. Each `rootfiles/rootfile` whose `media-type` is absent or `application/oebps-package+xml` gives a package document, its `full-path` resolved from the root and local only. A `rootfile` without `full-path` is skipped. None found, or one whose entry is not in the archive, is `MissingPackageDocument`.
3. Each package document: a root other than `package` in the OPF namespace is `MalformedXml`. From every `metadata`: the first non-empty `dc:title`, and the ids that `meta name="cover"` names (EPUB 2), local to that package document. From every `manifest`: each `item` with an `href`, resolved against the package document's directory. A remote `href` is kept and never fetched; a local one that names no entry is kept without an entry, unless an entry equal to it after canonical normalisation and full case folding exists, which is `Hostile`, `AmbiguousReference` at that entry ([record 0018](../decisions/0018-publication-processing-details.md), decision 11). Media types are normalised: parameters cut, spaces trimmed, ASCII lower case. An `item` without `href` is skipped ([record 0013](../decisions/0013-publication-protection.md), strictness).
4. `META-INF/encryption.xml`, when present: a root other than `encryption` in the container namespace is `MalformedXml`. For each `EncryptedData` (XML Encryption): its `Algorithm`, `KeyInfo/RetrievalMethod` `URI` and `Type`, `CipherReference/@URI` resolved from the root and local only (missing is `MalformedXml`), and the `Compression` `Method` and `OriginalLength`, noting an `OriginalLength` that is not an unsigned integer. An `EncryptedKey` child, or any other child element, is noted.
5. `META-INF/license.lcpl`, when present.

`epub::classify::plan_protection` then gives each entry a treatment: written anew (`mimetype`, `META-INF/encryption.xml`), kept as a directory, copied clear, or encrypted, deflated first or not. First it refuses, in order:

| Refused when | Error |
|---|---|
| `META-INF/license.lcpl` is present | `AlreadyProtected`, `License` |
| `encryption.xml` has an `EncryptedKey` | `AlreadyProtected`, `EncryptedKey` |
| it has a child other than `EncryptedData` and `EncryptedKey` | `AlreadyProtected`, `EncryptedData` |
| two `EncryptedData` name the same resolved path | `Hostile`, `DuplicateEncryptedData`, at `encryption.xml` |
| an `EncryptedData` has an algorithm other than font obfuscation (LCP's, another DRM's, none) | `AlreadyProtected`, `EncryptedData` |
| an obfuscation entry names a resource that no manifest lists, or that some item lists as other than a font | `Hostile`, `ObfuscatedNonFont`, at the resource, or at `encryption.xml` when it is not in the archive |

Font obfuscation is IDPF's (`http://www.idpf.org/2008/embedding`) or Adobe's (`http://ns.adobe.com/pdf/enc#RC`); such a font keeps its entry and stays obfuscated, unencrypted. Font media types are `font/*`, `application/font-sfnt`, `application/font-woff`, `application/font-woff2`, `application/vnd.ms-opentype`, `application/x-font-ttf`, `application/x-font-otf`, `application/x-font-truetype`, `application/x-font-opentype`, `application/x-font-woff`, `application/x-font-woff2` and `application/x-otf`. An item of media type `application/octet-stream` is a font too, for an obfuscation entry only, when its entry name ends in `.ttf`, `.otf`, `.woff` or `.woff2`, ASCII case aside ([record 0018](../decisions/0018-publication-processing-details.md), decision 3).

Kept clear, a rendition's clear set winning over any other's ([publication analysis](../specifications/publication-analysis.md#clear-and-encrypted-resources)):

| Clear | Basis |
|---|---|
| everything under `META-INF/`, `container.xml` and `encryption.xml` included | LCP-2.1-1, LCP-2.1-3; [record 0013](../decisions/0013-publication-protection.md) (AMB-PUB-4) |
| the package document of every rendition | LCP-2.1-2 |
| items with the `nav` property, of media type `application/x-dtbncx+xml`, or with the `cover-image` property, in any package document | LCP-2.1-4 to LCP-2.1-6 |
| items of an `image/` media type whose `id` the EPUB 2 `meta` cover of their own package document names | [record 0013](../decisions/0013-publication-protection.md) (AMB-PUB-3); [record 0018](../decisions/0018-publication-processing-details.md), decision 11 |
| obfuscated fonts | [record 0013](../decisions/0013-publication-protection.md) (AMB-PUB-2) |
| empty entries | publication analysis, AMB-PUB-8 |
| entries no manifest item lists, counted as unlisted clear unless under `META-INF/` | [record 0013](../decisions/0013-publication-protection.md) (AMB-PUB-4); [record 0018](../decisions/0018-publication-processing-details.md), decision 11 |

`mimetype` and `META-INF/encryption.xml` are written by protection itself. Every other entry is encrypted, once however many items list it, and deflated first only when every item listing it is Non-Codec (LCP-2.2-2 to LCP-2.2-4; publication analysis, Hostile input). A manifest item whose entry is not in the archive, or that is remote, gives no treatment. Codec media types (AMB-PUB-1), any other being Non-Codec:

| Codec |
|---|
| `audio/*`, `video/*` |
| `image/png`, `image/jpeg`, `image/gif`, `image/webp`, `image/avif`, `image/jxl` |
| `font/woff`, `font/woff2`, `application/font-woff` |
| `application/pdf`, `application/zip` |

An EPUB with nothing to encrypt is refused (`NothingToEncrypt`, [record 0018](../decisions/0018-publication-processing-details.md), decision 6). The plan also carries the obfuscation entries kept, the title of the first rendition and the number of unlisted clear files.

### Protecting

`epub::protect(input, output, key, limits)` turns an EPUB into an LCP-protected EPUB, encrypting under the caller's Content Key, and returns a `ProtectedPublication`: the title of the first rendition, the number of resources encrypted, the number of files kept clear (directories and the two files written anew not counted) and how many of those are clear only because no manifest lists them. The key is used and neither stored nor logged. `input` and `output` must not be the same file, and after an error what was written to `output` is to be discarded. Every refusal of the input is that of the ZIP checks, of [reading the structure](#reading-the-structure), of the plan that follows it or of the limits on the output.

Protection refuses, with `LimitExceeded`, an output that decryption would refuse under the same limits for one of these:

| Refused when | Kind | Checked |
|---|---|---|
| the output would hold more than `max_entries` entries, `mimetype` and `encryption.xml` included | `Entries` | before anything is written |
| a resource deflated before encryption is over `max_ratio`, past `RATIO_FLOOR_BYTES`, against its encrypted size | `Ratio` | after the resource |
| `META-INF/encryption.xml` is over `max_document_bytes` or an XML limit | `DocumentBytes`, `XmlNodes` and the like | once it is built |

The order of work is that of the [publication analysis](../specifications/publication-analysis.md#order-of-work): open and check the archive, read the structure, decide what happens to each entry, then write the output in one pass, each resource streamed through fixed buffers. The layout is that of [record 0018](../decisions/0018-publication-processing-details.md), decision 5:

| In the output | What it holds |
|---|---|
| `mimetype`, first | `application/epub+zip`, stored, with no extra field, whether or not the input had one; with the input's modification time |
| then every other entry, in the input's central directory order | a clear file with its ZIP method, modification time and content, checked as it is read and deflated again when it was deflated; a directory entry; or an encrypted resource, stored |
| `META-INF/encryption.xml`, last | written anew, deflated |

An input with no `mimetype`, `META-INF/encryption.xml` or `META-INF/license.lcpl` but an entry equal to that name after canonical normalisation and full case folding is refused (`Hostile`, `AmbiguousReference`, at that entry), since the publication would hold both names once written and licensed.

What is clear and what is encrypted is [record 0013](../decisions/0013-publication-protection.md)'s, as listed under [Reading the structure](#reading-the-structure). An encrypted resource is the input's bytes, then raw Deflate when it is Non-Codec, then AES-256-CBC with a fresh IV in front (LCP-2.2-2 to LCP-2.2-4; see [Writing and decrypting entries](#writing-and-decrypting-entries)). The declared size of the input entry decides whether it gets ZIP64 fields. No licence is ever written.

`encryption.xml` has the [publication analysis's form](../specifications/publication-analysis.md#meta-infencryptionxml): the root `encryption` in the OCF container namespace, with the prefixes `enc` and `ds`. It holds, in order:

1. for each obfuscated font, an `enc:EncryptedData` with only the input's `enc:EncryptionMethod` `Algorithm` and `enc:CipherReference`; anything else it held, such as `Id` or `Compression`, is dropped (record 0018, decision 4);
2. for each encrypted resource, in the output's order, an `enc:EncryptedData` with the `aes256-cbc` `enc:EncryptionMethod`, the `ds:RetrievalMethod` to `license.lcpl#/encryption/content_key` of type `http://readium.org/2014/01/lcp#EncryptedContentKey` (LCP-2.2-7 to LCP-2.2-9), the `enc:CipherReference`, and a `comp:Compression` with `Method` `8` (Deflate) or `0` (none) and `OriginalLength` (LCP-2.2-5, LCP-2.2-6).

A `CipherReference/@URI` is the entry name as a percent-encoded path from the root ([References](#references)). `OriginalLength` is written for every encrypted resource and is the number of bytes read from the input entry, which must match its declared size and CRC-32. The elements are written with no whitespace between them.

### Decrypting and inspecting

`epub::decrypt` and `epub::inspect` read a protected EPUB from any producer, ours or another's, through the [ZIP checks](#zip-checks) and [reading the structure](#reading-the-structure), so the hostile-input checks are those of protecting. Both refuse two `EncryptedData` naming the same resolved path (`Hostile`, `DuplicateEncryptedData`, at `encryption.xml`; [record 0018](../decisions/0018-publication-processing-details.md), decision 3). Neither runs the plan of protection, so a publication is not refused for being protected. Each `EncryptedData` is one of:

| `EncryptedData` | Recognised by |
|---|---|
| font obfuscation | IDPF's or Adobe's `Algorithm` |
| LCP | otherwise, the `RetrievalMethod` `URI` `license.lcpl#/encryption/content_key` (LCP-2.2-8); its `Type` is not read, as the Kotlin and Swift toolkits do not read it |
| anything else | neither |

XML is read by namespace, whatever the prefixes, so the shape of the [observed server](../implementation/observed-lcp-server.md) is read like ours: every element redeclaring its namespace as the default, empty elements with end tags, `encryption.xml` deflated (OBS-11), and pad bytes that are not PKCS#7, of which only the last is used (OBS-8, OBS-10; [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)). The committed tests build that shape by hand; the [interoperability script](../implementation/interoperability.md) decrypts an EPUB that `lcpencrypt` 2.1.0 itself made.

#### Decrypting

`epub::decrypt(input, key, output, limits)` decrypts an EPUB with its Content Key and returns `DecryptedEpub`, the number of resources decrypted. It is a verification tool: it checks no licence and no signature, and what it writes is the publication in clear, to be handled as such. `input` and `output` must not be the same file. CBC does not authenticate, so after an error what was written is to be discarded.

Beside the refusals above, and before anything is written, it refuses:

| Refused when | Error |
|---|---|
| `encryption.xml` has an `EncryptedKey` or another child than `EncryptedData` | `Unreadable`, `UnsupportedEncryption` |
| an `EncryptedData` that is not a font obfuscation is not LCP, its algorithm is not `aes256-cbc`, or its `Compression` `Method` is neither absent, `0` nor `8` | `Unreadable`, `UnsupportedEncryption` |
| an LCP `EncryptedData` names `mimetype`, `META-INF/encryption.xml` or `META-INF/license.lcpl`, or has an `OriginalLength` that is not an unsigned integer | `Unreadable`, `UnsupportedEncryption` |
| an LCP resource is not in the archive | `Decryption`, `MissingEntry` |
| there is no `mimetype` but an entry equal to it after canonical normalisation and full case folding | `Hostile`, `AmbiguousReference` |

The output:

| In the output | What it holds |
|---|---|
| `mimetype`, first | `application/epub+zip`, stored |
| then every other entry, in the input's central directory order | an LCP resource decrypted, deflated in the ZIP when it was deflated before encryption, else stored; a directory entry; or any other file copied with its ZIP method and content |
| `META-INF/encryption.xml`, last | only the font obfuscations, which stay obfuscated, written as [protection](#protecting) writes them; left out when there are none |

`META-INF/license.lcpl` is left out ([record 0018](../decisions/0018-publication-processing-details.md), decision 8).

Each resource follows step 6 of the [cryptography analysis](../specifications/cryptography-analysis.md#decryption-by-a-consumer): split off the IV, decrypt, strip the pad, inflate when `Method` is `8`, and compare the length with `OriginalLength` when given (`Decryption`, `LengthMismatch`). A wrong key or damaged data is `Decryption`, `Padding` or `Inflate`. `max_entry_bytes` bounds each resource, `max_total_bytes` all of them together and `max_ratio` each against the size of its encrypted ZIP entry as stored (see [Writing and decrypting entries](#writing-and-decrypting-entries)).

#### Inspecting

`epub::inspect(input, limits)` needs no key, decrypts nothing and checks nothing against the content. It returns `EpubInspection`:

| Member | What it holds |
|---|---|
| `title` | the title of the first rendition |
| `renditions` | the path of each rendition's package document |
| `entries` | every entry in central directory order: index, path, ZIP method, declared size, compressed size and state |
| `has_license` | whether `META-INF/license.lcpl` is there |
| `lcp_protected` | whether any `EncryptedData` is LCP |
| `remote_resources` | the manifest items, over all renditions, with a remote `href` |
| `invalid_original_lengths` | the `EncryptedData` whose `OriginalLength` is not an unsigned integer, which their entries report as absent |
| `unmatched_encrypted_data` | the `EncryptedData` that name no entry of the archive, which no entry reports |

An entry's state is `Clear`, `Directory`, `Obfuscated` with its algorithm, or `Encrypted` with the algorithm, whether it is LCP, and the `Compression` `Method` and `OriginalLength`, all as `encryption.xml` declares them. An algorithm this crate does not decrypt is reported, not refused. Paths come from the input: whoever prints them must escape them.

## LCP for PDF

`pdf::protect`, `pdf::inspect` and `pdf::decrypt` turn a PDF into an LCP for PDF package, report what a package holds and give back its PDF: see [lcp-publication-pdf.md](lcp-publication-pdf.md).

## Detecting the format

`inspect::inspect(input, limits)` tells an EPUB from an LCP for PDF package and inspects it, without a key. The input passes the [ZIP checks](#zip-checks) first, and then:

| The archive holds | Result |
|---|---|
| `META-INF/container.xml` | `Inspection::Epub`, holding what [`epub::inspect`](#inspecting) returns |
| else `manifest.json` at its root, its `readingOrder` not empty and every link of type `application/pdf` | `Inspection::Pdf`, holding what [`pdf::inspect`](lcp-publication-pdf.md#reading-a-package) returns |
| else `manifest.json` at its root with any other `readingOrder`, such as an audiobook's | `Unreadable`, `UnsupportedPackage` |
| neither | `Unreadable`, `UnsupportedPackage` |

An input that is not a ZIP, a bare PDF included, is `Unreadable`, `NotZip`. `Inspection` is `#[non_exhaustive]`. The format does not say that a publication is protected: the report does, with `lcp_protected` for an EPUB and the `scheme` of each document for a PDF. Errors are otherwise those of the format's `inspect`. The input is read from its start twice, once to detect and once to inspect.

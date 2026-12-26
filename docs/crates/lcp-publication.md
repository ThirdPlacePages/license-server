# lcp-publication

`lcp-publication` is the library that protects EPUB and PDF publications under LCP, inspects protected ones and decrypts them for verification, with checks against hostile input ([architecture proposal, Publication processing](../architecture/architecture-proposal.md#publication-processing)). It is synchronous: it reads `Read + Seek` and writes `Write + Seek`, so it works on files, in the CLI and in the API alike. It takes no HTTP framework, database or async runtime, emits no logs, never extracts an entry to disk and never fetches a URL.

## Modules

The modules are the API; the crate root re-exports nothing. The `epub`, `pdf` and `inspect` modules are declared and empty.

| Module | Main items |
|---|---|
| [`error`](#errors) | `PublicationError`, `LimitKind`, `Hostile`, `Unreadable`, `Protection`, `DecryptionFailure` |
| [`limits`](#limits) | `Limits`, `RATIO_FLOOR_BYTES`, `MAX_XML_DEPTH_CEILING` |
| `protected` | `ProtectedPublication`, `PublicationFormat` |

`PublicationFormat` gives the media type and file extension of a protected publication: `application/epub+zip` and `epub`, or `application/pdf+lcp` and `lcpdf` (PDF-2, PDF-3). `ProtectedPublication` is what protecting returns: the format, title, page count and the numbers of encrypted, clear and unlisted clear resources. The size and hash of the output, for the licence's `publication` link (LCP-3.5-8, LCP-3.5-9), are the caller's to compute from the file.

## Limits

`Limits` is a set of operator settings, each of which can be raised or lowered ([record 0013](../decisions/0013-publication-protection.md)). The defaults are those of [record 0018](../decisions/0018-publication-processing-details.md). Parse time is not limited.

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
| `max_xml_nodes` | 100 000 | the elements and text nodes of one document | `LimitExceeded`, `XmlNodes` |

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

Every archive is opened by the crate-private `zip_read::SafeArchive`, which refuses it before any entry is read unless it passes every ZIP row of the [publication analysis's Hostile input table](../specifications/publication-analysis.md#hostile-input) and its [Container (ZIP) rules](../specifications/publication-analysis.md#container-zip-rules). We read the end records, the central directory and the local headers ourselves, from the raw bytes; the `zip` crate then opens the archive as a second reader, and must see the same entries. An entry's name is the UTF-8 of the name bytes stored in the central directory ([record 0018](../decisions/0018-publication-processing-details.md), decision 12). The checks, in order, each with the error it gives (`Hostile` kinds unless named otherwise; the entry index is that of the central directory, or none for the archive):

1. The input is no longer than `max_input_bytes` (`InputTooLarge`).
2. The end records (APPNOTE §4.3.14 to §4.3.16), searched back from the end over at most 22 + 65 535 bytes:
   - one end of central directory record whose comment ends exactly at the end of the file: none found is `Unreadable`, `NotZip`; bytes after it are `DataOutsideEntries`, as is a second end record or ZIP64 end record inside its comment;
   - when a ZIP64 end locator sits right before it, the ZIP64 end record it points to (a malformed one is `NotZip`), whose values the end record repeats or leaves saturated (`InconsistentHeaders`);
   - both disk numbers 0 and the entries on this disk equal to the total, in every record (`SplitArchive`);
   - no more entries than `max_entries` (`LimitExceeded`, `Entries`), checked before any central directory header is read ([record 0018](../decisions/0018-publication-processing-details.md), decision 1);
   - a directory no larger than the input or than `max_entries` headers of the longest kind (`DataOutsideEntries`), large enough for its entries (`InconsistentHeaders`);
   - the directory, the ZIP64 end record, its locator and the end record contiguous (`DataOutsideEntries`).
3. Each central directory header in turn, from the directory offset, and the local header it points to (APPNOTE §4.3.7, §4.3.12; sizes and offsets from the ZIP64 extra field when saturated, §4.5.3); a header that is cut short or lacks its signature, or an extra field area that does not parse, is `Unreadable`, `NotZip`:
   - no Info-ZIP Unicode Path (`0x7075`) or Unicode Comment (`0x6375`) extra field, central or local (`AlternateEntryName`, decision 12);
   - a name that is UTF-8, whatever general purpose bit 11 says (`EntryNameNotUtf8`; APPNOTE Appendix D);
   - a name with no leading `/`, backslash, NUL or drive letter, and no `.`, `..` or empty segment except the trailing `/` of a directory (`EntryName`; APPNOTE §4.4.17, OCF §3.4);
   - no encryption flag (bits 0, 6 and 13) in either header (`ZipEncryption`), methods stored or Deflate (`CompressionMethod`), versions needed 10, 20 or 45 in both headers (`VersionNeeded`; OCF §4.2);
   - no Unix file type other than a regular file or a directory in the external attributes of a UNIX or OS X host, and no UNIX extra field `0x000d` (`LinkEntry`; APPNOTE §4.4.15, §4.5.7);
   - a declared size no larger than `max_entry_bytes` (`LimitExceeded`, `EntryBytes`); a disk number start of 0 (`SplitArchive`);
   - the same name and method in both headers (`InconsistentHeaders`), and equal sizes for a stored entry (`SizeMismatch`).
   The headers fill the directory exactly (`DataOutsideEntries`).
4. Coverage: by offset, the first entry starts at 0 and each entry, made of its local header, its data and, with flag bit 3, its data descriptor, ends where the next one starts, the last one where the directory starts. A gap is `DataOutsideEntries`, an overlap `InconsistentHeaders`. A data descriptor (APPNOTE §4.3.9) may have its signature or not, has 8-byte sizes when the local header holds a ZIP64 extra field, and must repeat the CRC-32 and sizes of the central directory (`InconsistentHeaders`). Such a descriptor is accepted on every entry, as Go's `archive/zip` writes one.
5. Names unique, exactly and after canonical normalisation and full case folding, `NFD(fold(NFD(name)))` (`DuplicateEntryName`; EPUB 3.3 §4.2.3).
6. `zip` opens the archive at offset 0 (any failure is `DataOutsideEntries` when the input does not start with a local header, else `NotZip`), finds no duplicate name (`DuplicateEntryName`), finds every local header consistent with the central directory, no overlap and no unlisted local header (`InconsistentHeaders`), and sees the same offsets, sizes and CRC-32 for each entry (`InconsistentHeaders`).

Entries are read through `SafeArchive::reader`, which inflates them itself, never through `zip`'s decompression or extraction. It counts the real bytes produced ([record 0013](../decisions/0013-publication-protection.md)), whatever the headers say:

| Refused when | Error |
|---|---|
| an entry passes `max_entry_bytes` | `LimitExceeded`, `EntryBytes` |
| all the bytes read from the archive pass `max_total_bytes` | `LimitExceeded`, `TotalBytes` |
| past `RATIO_FLOOR_BYTES`, an entry passes `max_ratio` times its compressed size | `LimitExceeded`, `Ratio` |
| an entry gives more bytes than declared, or fewer at its end | `Hostile`, `SizeMismatch` |
| the CRC-32 at its end differs from the declared one | `Hostile`, `CrcMismatch` |
| the Deflate stream is corrupt | `Unreadable`, `NotZip` |

No header value sizes an allocation. A document read whole (`read_document`) is also refused past `max_document_bytes`, by declared size and by bytes read (`LimitExceeded`, `DocumentBytes`). An error of the caller's reader is passed on as `Io` holding that same error; no `zip` or `flate2` error is kept ([record 0018](../decisions/0018-publication-processing-details.md), decision 10).

## XML documents

Filled when built.

## References

Filled when built.

## EPUB

### Reading the structure

Filled when built.

### Protecting

Filled when built.

### Decrypting and inspecting

Filled when built.

## LCP for PDF

Filled when built, in [lcp-publication-pdf.md](lcp-publication-pdf.md).

## Detecting the format

Filled when built.

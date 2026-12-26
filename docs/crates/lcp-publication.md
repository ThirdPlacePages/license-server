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

Filled when built.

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

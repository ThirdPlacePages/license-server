# lcp-publication: LCP for PDF

The `pdf` module of [`lcp-publication`](lcp-publication.md) protects a PDF into an LCP for PDF package, inspects a package and decrypts its PDF. It follows [LCP for PDF 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-for-pdf.md), Revision 2, the [publication analysis](../specifications/publication-analysis.md#lcp-for-pdf) (rows PDF-1 to PDF-16) and records [0013](../decisions/0013-publication-protection.md) and [0018](../decisions/0018-publication-processing-details.md).

No reading app is claimed to open these packages: that needs a licence and a test with the app. [`inspect::inspect`](lcp-publication.md#detecting-the-format) tells such a package from an EPUB.

| Function | Reads | Writes | Key |
|---|---|---|---|
| `protect` | the PDF, `Read + Seek` | the package, `Write + Seek` | Content Key |
| `inspect` | the package, `Read + Seek` | nothing; returns `PdfInspection` | none |
| `decrypt` | the package, `Read + Seek` | the bare PDF, `Write`; returns its length | Content Key |

## Package layout

A ZIP with no `mimetype` and no `META-INF`, its entries in this order. Its media type is `application/pdf+lcp` and its extension `lcpdf` (PDF-2, PDF-3), as `PublicationFormat::Pdf` gives them.

| Entry | ZIP method | Content |
|---|---|---|
| `publication.pdf` | stored | the input PDF, encrypted whole and not deflated: IV, then AES-256-CBC under the Content Key (PDF-8, record 0013) |
| `cover.jpg`, `cover.png`, `cover.webp` or `cover.avif` | stored | the caller's cover, in clear (PDF-6, PDF-7); only when one is given |
| `manifest.json` | deflated | the manifest, in clear |

A licence is added at delivery as `license.lcpl` at the root (PDF-4); `protect` writes none.

## Manifest

The members `protect` writes, and nothing else. It validates against the specification's `lcpdf.schema.json` (PDF-14), which a test checks.

| Member | Value | Row |
|---|---|---|
| `@context` | `https://readium.org/webpub-manifest/context.jsonld` | PDF-1 |
| `metadata.@type` | `http://schema.org/Book` | |
| `metadata.title` | see below | PDF-15 |
| `metadata.numberOfPages` | the page count of the input | PDF-5 |
| `metadata.conformsTo` | `https://readium.org/webpub-manifest/profiles/pdf` | PDF-1 |
| `readingOrder[0].href` | `publication.pdf` | PDF-1 |
| `readingOrder[0].type` | `application/pdf` | PDF-9, PDF-16 |
| `readingOrder[0].size` | the length of the input | PDF-10 |
| `…properties.encrypted.scheme` | `http://readium.org/2014/01/lcp` | PDF-11, PDF-12 |
| `…properties.encrypted.algorithm` | `http://www.w3.org/2001/04/xmlenc#aes256-cbc` | PDF-13 |
| `…properties.encrypted.originalLength` | the length of the input | record 0013 |
| `resources[0]` | the cover: `href`, `type` and `rel` `cover`; no `resources` without one | PDF-6 |

`numberOfPages` is the `/Count` of the root of the page tree as the PDF states it, not checked against its pages; `lopdf` counts them only when the root states none.

There is no `compression` and no `profile`, so one package serves licences of every profile (record 0013).

## Title and cover

The title is the first of these that is not empty once trimmed: `PdfOptions::title`; the title in the PDF's own metadata; `PdfOptions::file_name` without its directories (after its last `/` or `\`) and without its last extension. With none, the PDF is refused (`MissingTitle`).

The cover is the image the caller gives, or none: no page is rendered. Its bytes are copied as they are, without a check that they are an image of the stated type. A cover over `max_entry_bytes` is refused.

## Input PDF

| Refused | Error |
|---|---|
| longer than `max_input_bytes` | `InputTooLarge` |
| not starting with `%PDF-` at offset 0 | `Unreadable`, `NotPdf` |
| `lopdf` fails or panics | `Unreadable`, `PdfUnreadable` |
| encrypted and needing a password to open | `Unreadable`, `PdfPasswordProtected` |
| no page, or no readable page count | `Unreadable`, `PdfPageCount` |
| a title, from any source, that makes the manifest longer than `max_document_bytes` | `LimitExceeded`, `DocumentBytes` |

A PDF encrypted with an empty user password is accepted and protected as it is. The PDF is held in memory while it is protected. Parse time is not limited (record 0013). A panic in `lopdf` is caught, which needs the default unwinding panic strategy; the default panic hook still writes its message to standard error.

**Known limit.** The stack and memory of the PDF parser are not bounded in-process until process isolation is built ([record 0018](../decisions/0018-publication-processing-details.md), decision 7). A stack overflow inside `lopdf` aborts the whole process, which nothing can catch. A chain of streams, each with a `/Length` that refers to the next, makes `lopdf` 0.48.0 recurse once for each: in a probe on 2026-12-26 (release build, arm64 macOS), 1 500 of them, a file of 118 KB, aborted on a 2 MiB thread stack, and 10 000 on an 8 MiB one.

## Reading a package

`inspect` and `decrypt` open the package through the [ZIP checks](lcp-publication.md#zip-checks). `manifest.json` must be at the root (`Unreadable`, `UnsupportedPackage`). It is read with the strict JSON reader of `lcp-protocol` ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md)): duplicate members, anything but an object, or nesting deeper than `max_xml_depth` (never more than 100) is `Unreadable`, `MalformedManifest`. A manifest over `max_document_bytes` is `LimitExceeded`, `DocumentBytes`.

`inspect` refuses as `Unreadable`, `UnsupportedPackage` a package whose `readingOrder` is empty or holds a link whose `type` is not `application/pdf` (PDF-16), so another Readium package, such as an audiobook, is not reported as LCP for PDF.

An `href` of `readingOrder`, and `inspect` also that of the cover, must be a local [reference](lcp-publication.md#references) from the root: anything else is `Hostile`, `Reference` or `ReferenceQueryOrFragment`.

`inspect` reports `metadata.title` when it is a string, `metadata.numberOfPages`, every `readingOrder` link that has an `href` (with its `type`, `size`, `scheme`, `algorithm`, `originalLength`, the entry it names and whether that entry is stored), the `href` of the first resource whose `rel` is or holds `cover`, and whether there is a `license.lcpl`. A member of another JSON type is ignored. It does not require the package to be encrypted.

`decrypt` writes the bare PDF (record 0018) and requires:

| Requirement | Otherwise |
|---|---|
| `readingOrder`, and the members read from its links, have their JSON types; the PDF link has an `href` | `Unreadable`, `MalformedManifest` |
| exactly one `readingOrder` link of type `application/pdf` | `Unreadable`, `UnsupportedPackage` |
| its `scheme` is LCP's and its `algorithm` AES-256-CBC | `Unreadable`, `UnsupportedEncryption` |
| its `encrypted.compression` is absent or `none`, as the PDF is not inflated (PDF-8) | `Unreadable`, `UnsupportedEncryption` |
| the entry it names exists | `Decryption`, `MissingEntry` |
| the padding is valid | `Decryption`, `Padding` |
| the result is as long as `originalLength`, else `size`, when the manifest has one | `Decryption`, `LengthMismatch` |

`encrypted.profile` is not read, and `inspect` does not report or check `compression`. CBC does not authenticate, so what was written before an error is to be discarded, and a wrong key can pass the padding check by chance: the length check then catches it in most cases.

Packages from EDRLab's `lcpencrypt` differ from ours: the cover comes first and is deflated, `readingOrder` has `originalLength` and no `size`, and there are members such as `author` and a link `title` ([observed server, OBS-12](../implementation/observed-lcp-server.md)). `inspect` and `decrypt` accept that shape; the committed test builds it by hand, and the [interoperability script](../implementation/interoperability.md) decrypts a package that `lcpencrypt` 2.1.0 itself made.

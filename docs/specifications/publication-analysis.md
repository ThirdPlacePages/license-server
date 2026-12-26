# Publication analysis

How an EPUB and a PDF become LCP protected publications, and what makes the input dangerous. Requirement IDs are those of the [feature matrix](../implementation/feature-matrix.md). `OBS-<n>` are findings on the [observed server](../implementation/observed-lcp-server.md). Nothing here claims compatibility with a reading app: app behaviour is read from source code, not tested.

An unmarked statement is a fact with its citation. `Inference:` and `Open question:` mark the rest. `We:` starts what our software should do.

| Short name | Document |
| --- | --- |
| LCP, LCP-PDF | Readium LCP 1.0 Revision 5; LCP for PDF 1.0 Revision 2 |
| OCF | EPUB Open Container Format 3.2, which LCP §2 cites |
| EPUB33, EPUB34 | EPUB 3.3 Recommendation; EPUB 3.4 Candidate Recommendation Draft of 18 December 2026 |
| XMLENC, XML | XML Encryption 1.1; XML 1.0 (Fifth Edition) |
| APPNOTE | PKWARE .ZIP File Format Specification 6.3.11 |
| RPF, PDFP, RWPM-ENC | Readium Packaging Format; PDF Profile; Encryption Module of the Readium Web Publication Manifest |

## EPUB protection

### Order of work

LCP §1.3 (informative) lists the provider's steps: generate a Content Key for the publication, store it, encrypt each protected resource after compression if applicable, replace the originals, and add `encryption.xml`. We:

1. Check the container and every XML document read from it (see Hostile input).
2. Read `META-INF/container.xml`, every package document it lists and any existing `META-INF/encryption.xml`.
3. Build the clear set. The other resources in the package document manifests are the encrypted set.
4. For each encrypted resource: Deflate it if Non-Codec, pad it, encrypt it with the publication's Content Key and a fresh IV, and store it in the ZIP without ZIP compression.
5. Write `META-INF/encryption.xml` and the container. The protected publication is reused by every licence.

### Clear and encrypted resources

| Entry kept clear | Basis | Matrix ID |
| --- | --- | --- |
| `mimetype`; `container.xml`, `encryption.xml`, `manifest.xml`, `metadata.xml`, `rights.xml`, `signatures.xml` in `META-INF` | LCP §2.1, inherited from OCF §3.5.2.2 | LCP-2.1-1 |
| The package document of every rendition (rootfile) | LCP §2.1 | LCP-2.1-2 |
| `META-INF/license.lcpl` | LCP §2.1 | LCP-2.1-3 |
| Navigation documents (`nav` property) named by any package document | LCP §2.1 | LCP-2.1-4 |
| NCX documents (media type `application/x-dtbncx+xml`) | LCP §2.1 | LCP-2.1-5 |
| Cover images (`cover-image` property) | LCP §2.1 | LCP-2.1-6 |
| Remote resources (not in the container) | EPUB33 §3.6 lets audio, video, fonts and script-fetched data live outside it | - |

Further cases are ambiguities: obfuscated fonts (AMB-PUB-2), EPUB 2 covers (AMB-PUB-3), entries no manifest lists (AMB-PUB-4) and empty files (AMB-PUB-8).

- LCP §2.1 lists what must stay clear and does not require encrypting the rest. We: encrypt everything else that a package document manifest lists, and identify it in `encryption.xml` (LCP-2.2-1).
- A resource that any rendition puts in the clear set stays clear, because LCP §2.1 speaks of any package document.
- The `href` of a manifest item is a URL relative to the package document: it is resolved and percent-decoded before it is matched with a ZIP entry name (OCF §3.3).
- Inference: without a passphrase anyone can still read the package metadata (title, authors), the table of contents (navigation document, NCX), the cover, every file name and every `OriginalLength`. OCF §3.5.2.2 states that this encryption exposes the directory structure and file naming.
- The observed server's clear and encrypted sets match LCP §2.1 for an EPUB 3 (OBS-9).

### Compression before encryption

Order: resource bytes, then Deflate (Non-Codec only), then padding, then AES-CBC with the IV in front, then a ZIP entry that is stored.

- Non-Codec resources should be compressed and the algorithm must be Deflate (LCP-2.2-2, LCP-2.2-3). Codec resources should be stored without compression (LCP-2.2-4). OCF §3.5.2.2.1 says the same.
- The Deflate stream is raw, without a zlib header ([RFC 1951](https://www.rfc-editor.org/rfc/rfc1951)): the server writes it so (OBS-10) and the three apps inflate it so ([K-decrypt], [S-zlib], [T-inflate]).
- Padding: N-1 arbitrary bytes and a last byte N, with N from 1 to 16 (XMLENC §5.2.1). The 16-byte IV precedes the cipher text (XMLENC §5.2.3) and differs for every encryption (XMLENC §5.2). Which pad bytes to write belongs to the cryptography analysis.
- The basic profile encrypts resources with AES 256 CBC (LCP-6.3-2).
- The ZIP entry of an encrypted resource should be stored, not deflated again (OCF §3.5.2.2).

LCP §1.2 defines Codec by intrinsic binary format qualities and gives video and audio as examples. We classify by manifest `media-type` (AMB-PUB-1):

| Manifest `media-type` | Class | Treatment |
| --- | --- | --- |
| `audio/*`, `video/*`; `image/png`, `jpeg`, `gif`, `webp`, `avif`, `jxl`; `font/woff`, `woff2`; `application/font-woff`, `pdf`, `zip` | Codec | no Deflate, `Method="0"` |
| All others: XHTML, CSS, SVG, JavaScript, SMIL, JSON, text, TTF, OTF | Non-Codec | raw Deflate, `Method="8"` |

We: keep the deflated form even when it is larger than the input. Inference: the growth is about 0.03% at worst, as [zlib](https://zlib.net/zlib_tech.html) states for its default settings, and one rule keeps the pipeline single-pass. LCP-2.2-2 is a should, so storing such a resource with `Method="0"` stays open.

### `META-INF/encryption.xml`

The root element is `encryption` in the namespace `urn:oasis:names:tc:opendocument:xmlns:container` (OCF §3.5.2.2). The file is never encrypted (LCP-2.1-1). We write this form, with the prefixes of the LCP §2.2 example:

```xml
<?xml version="1.0" encoding="UTF-8"?>
<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"
    xmlns:enc="http://www.w3.org/2001/04/xmlenc#"
    xmlns:ds="http://www.w3.org/2000/09/xmldsig#">
  <enc:EncryptedData>
    <enc:EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes256-cbc"/>
    <ds:KeyInfo>
      <ds:RetrievalMethod URI="license.lcpl#/encryption/content_key"
          Type="http://readium.org/2014/01/lcp#EncryptedContentKey"/>
    </ds:KeyInfo>
    <enc:CipherData>
      <enc:CipherReference URI="OEBPS/chapter%201.xhtml"/>
    </enc:CipherData>
    <enc:EncryptionProperties>
      <enc:EncryptionProperty xmlns:comp="http://www.idpf.org/2016/encryption#compression">
        <comp:Compression Method="8" OriginalLength="3619"/>
      </enc:EncryptionProperty>
    </enc:EncryptionProperties>
  </enc:EncryptedData>
</encryption>
```

| Item | Rule | Source |
| --- | --- | --- |
| `EncryptedData` | One per encrypted resource, a child of the root. `Id` is optional; no app reads it. No `EncryptedKey`: the key is in the licence, as in the LCP §2.2 example. | XMLENC §3.1; [K-parse], [S-parse] |
| Child order | `EncryptionMethod`, `KeyInfo`, `CipherData`, `EncryptionProperties` | XMLENC §3.1 schema |
| `EncryptionMethod/@Algorithm` | The profile's resource algorithm | LCP-6.3-2 |
| `ds:RetrievalMethod` | Present, with the `URI` and `Type` shown | LCP-2.2-7, LCP-2.2-8, LCP-2.2-9 |
| `CipherReference/@URI` | Path from the container root as a percent-encoded relative URL (a literal `%` is `%25`) | OCF §3.3; XMLENC §3.3.1; [K-href], [S-href], [T-match] |
| `Compression/@Method` | `8` Deflate, `0` none | OCF §3.5.2.2.1 |
| `Compression/@OriginalLength` | Size before compression and encryption, a positive integer. Required when compressed (LCP-2.2-5), recommended otherwise (LCP-2.2-6). We: write it for every encrypted resource; empty files stay clear (AMB-PUB-8). | LCP §2.2; OCF §3.5.2.2.1 |

Inference: the prefixes are free, because all three apps match namespace URIs, not prefixes.

The `URI` is the literal `license.lcpl#/encryption/content_key` (LCP-2.2-8), a JSON Pointer into the License Document (LCP §2.2). Kotlin and Swift recognise LCP by this exact string and ignore `Type` ([K-parse], [S-parse]), although LCP §7.1 names `Type` as the means of detection. We: never rewrite or rebase it (AMB-PUB-5).

### Embedded License Document

- In an EPUB it is at `META-INF/license.lcpl` (LCP-3.2-5) and is not encrypted (LCP-2.1-3).
- LCP §1.3 (informative) gives two delivery methods: the provider adds the licence to the container, or the reading system downloads the publication and adds it (LCP §7.2, LCP-7.2-6).
- The stored protected publication holds no licence; the observed server's holds none either (OBS-9). We: never copy a licence from the input.
- Inference: the `publication` link's `length` and `hash` (LCP-3.5-8, LCP-3.5-9) describe the file served at that link, so they cannot include a licence that carries them.

### Container (ZIP) rules

| Rule | Source |
| --- | --- |
| `mimetype` is the first entry, holds `application/epub+zip` without padding or byte order mark, is not compressed and has no extra field | OCF §4.3 |
| Only stored and Deflate entries; no ZIP encryption; no split or spanned archive | OCF §4.2 |
| ZIP64 "Version 1" only, and only when needed | OCF §4.2 |
| Local header version needed is 10, 20 or 45; method is 0 or 8 | OCF §4.2 |
| Names are UTF-8, at most 255 bytes each and 65535 per path, without the forbidden characters, unique after case normalisation | OCF §3.4, §4.2 |
| Forward slashes, no leading slash or drive letter | APPNOTE §4.4.17 |

We: set general purpose bit 11 on non-ASCII names, since without it a reader may assume code page 437 (APPNOTE Appendix D). We write sizes into the local header and use a data descriptor only for output we cannot seek in (APPNOTE §4.3.9.1).

## LCP for PDF

The package is a Readium package following the PDF Profile (PDF-1): a ZIP with `manifest.json` at the root, without `mimetype` or `META-INF` (RPF §3, §5; OBS-12). Its extension is `.lcpdf` (PDF-2) and its media type `application/pdf+lcp` (PDF-3); RPF §3 requires a protected package to use its own. Thorium picks its parser by the `.lcpdf` extension ([T-dispatch]), so downloads must keep it.

### Layout

| Entry | Treatment | Source |
| --- | --- | --- |
| `manifest.json` | Clear, deflated | RPF §4, §5 |
| `license.lcpl` | Clear, at the root; added at delivery, absent from the stored package | PDF-4; OBS-12 |
| `publication.pdf` | Encrypted whole, stored in the ZIP, not deflated before encryption (AMB-PUB-6) | PDF-8 |
| `cover.jpg` | Clear, stored | PDF-6, PDF-7; RPF §4 |

Order for the PDF: the input bytes, no Deflate, padding, AES-CBC with the IV in front, then a stored ZIP entry.

The manifest (title, authors, page count), the cover and the file names are readable by anyone who has the package. The PDF, its own metadata included, is encrypted as one file (OBS-12).

### Manifest requirements

| ID | Requirement | We |
| --- | --- | --- |
| PDF-1 | PDF Profile packaging | `conformsTo` has `https://readium.org/webpub-manifest/profiles/pdf` (PDFP §1); `readingOrder` holds PDF links without fragments (PDFP §2); `href` is a URL-encoded relative path (RPF §5) |
| PDF-5 | `metadata.numberOfPages` | Count the pages of the input PDF |
| PDF-6 | A cover in `resources` | With `rel` `cover`, when there is one (see Decisions) |
| PDF-7 | The cover is not encrypted | Never encrypt it |
| PDF-9 | `type` is `application/pdf` | As required |
| PDF-10 | `size`, bytes before compression and encryption | The input file's length (AMB-PUB-7) |
| PDF-11 | `properties.encrypted` on the PDF | As required |
| PDF-12 | `encrypted.scheme` | `http://readium.org/2014/01/lcp` |
| PDF-13 | `encrypted.algorithm` | `http://www.w3.org/2001/04/xmlenc#aes256-cbc` |
| PDF-14 | Valid against the LCP for PDF schema | Checked by a test |
| PDF-15 | Valid against the publication schema: `metadata` and `readingOrder` | `metadata.title` is required by the [metadata schema](https://readium.org/webpub-manifest/schema/metadata.schema.json); each link needs `href` and `type` |
| PDF-16 | Every `readingOrder` `type` is `application/pdf` | One PDF per package: PDFP §2 notes that most reading systems support only one |

The manifest we write:

```json
{
  "@context": "https://readium.org/webpub-manifest/context.jsonld",
  "metadata": { "@type": "http://schema.org/Book", "title": "Example", "numberOfPages": 2,
    "conformsTo": "https://readium.org/webpub-manifest/profiles/pdf" },
  "readingOrder": [{
    "href": "publication.pdf",
    "type": "application/pdf",
    "size": 989,
    "properties": { "encrypted": {
      "scheme": "http://readium.org/2014/01/lcp",
      "algorithm": "http://www.w3.org/2001/04/xmlenc#aes256-cbc",
      "originalLength": 989
    } }
  }],
  "resources": [{ "href": "cover.jpg", "type": "image/jpeg", "rel": "cover" }]
}
```

## Large files, streaming and range requests

### Producing

- For `n` bytes entering encryption (after any Deflate), the entry is `16 + 16 × (floor(n / 16) + 1)` bytes: an IV, then the padded blocks (XMLENC §5.2.1, §5.2.3). The observed PDF of 989 bytes (OBS-12) makes a 1008-byte entry.
- CBC encryption chains blocks, so one resource is encrypted in sequence ([SP 800-38A](https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-38a.pdf) §6.2). Resources are encrypted independently (OCF §3.5.2.2), so they can run in parallel.
- Inference: Deflate and AES can run as one bounded-memory pipeline. The size of a deflated entry is known only at the end: seek back to patch the header, or use a data descriptor (APPNOTE §4.4.4, bit 3).
- ZIP64 sizes are needed past `0xFFFFFFFF` bytes (APPNOTE §4.3.9.2; OCF §4.2).
- We: take `OriginalLength` from the bytes actually read, not from the input ZIP header, and write `encryption.xml` or `manifest.json` after the resources.

### Reading

- CBC decryption of block `j` needs cipher blocks `j` and `j-1` only, the IV standing before the first ([SP 800-38A] §6.2).
- Inference: plaintext bytes `a` to `b` of a resource come from entry bytes `16 × floor(a / 16)` to `16 × floor(b / 16) + 31`.
- This works only if the entry is stored in the ZIP and was not deflated before encryption. A deflated resource is read from its start; Kotlin and Swift hold it whole in memory ([K-decrypt], [S-decrypt]). OCF §3.5.2.2.1 warns that compression with some encryption schemes can defeat partial requests.
- LCP §2.2 asks for the original size for this reason: it gives the length before playback. Without it a reader decrypts the end of the entry and takes the entry length less the IV and the pad count ([K-decrypt], [S-decrypt]).
- Kotlin reports `OriginalLength` as the resource length, and Thorium uses it as the plaintext size ([K-decrypt], [T-length]). Inference: a wrong value truncates or over-reads, so it must be exact.
- Inference: a range read cannot be checked against the licence's `hash`, which covers the whole file (LCP-7.2-7 is a check of the download). Integrity belongs to the cryptography analysis.
- Inference: Kotlin keeps the start offset of its read cache in a 32-bit integer ([K-decrypt]), so resources beyond 2 GiB are not established to work.
- Open question: whether e-reader hardware reads ZIP64 and data descriptors.

## How reading apps read protected publications

| Behaviour | Kotlin toolkit | Swift toolkit | Thorium desktop |
| --- | --- | --- | --- |
| Detect an LCP EPUB | `license.lcpl`, or the literal `URI` ([K-sniff]) | Same ([S-sniff]) | `license.lcpl` ([T-epub]) |
| Find encrypted resources | Entries with the literal `URI` ([K-parse]) | Same ([S-parse]) | With a licence, every entry that is not an obfuscation, matched by decoded path against manifest resources ([T-match]); decrypts only AES 256 CBC under the basic, 1.0 or 2.x profile ([T-supports]) |
| `Compression` | `Method="8"` means Deflate, only if `OriginalLength` parses ([K-parse]) | `Method="8"`, only with both attributes ([S-parse]) | `Method="8"` means Deflate ([T-match]) |
| `OriginalLength` | Resource length when present ([K-decrypt]) | Length of deflated resources; computed from the last blocks otherwise ([S-decrypt]) | Plaintext size when above 0 ([T-length]) |
| Open an LCP PDF | Extension or media type, or a PDF Profile manifest with `license.lcpl` or an LCP `scheme` ([K-sniff]); reads `encrypted` from `readingOrder` and `resources` ([K-protect]); all `readingOrder` items PDF ([K-webpub]) | Same ([S-rpf], [S-parse], [S-webpub]) | `.lcpdf` extension, root `license.lcpl` ([T-dispatch], [T-package]) |

What the apps need beyond, or more strictly than, the specification:

- The exact `RetrievalMethod` `URI`; `Type` is not read by Kotlin or Swift ([K-parse], [S-parse]).
- Inference: a deflated resource without both `Compression` attributes reaches the Kotlin and Swift renderers still compressed.
- Thorium decrypts only AES 256 CBC under the profiles listed above, and needs the `.lcpdf` extension ([T-supports], [T-dispatch]).
- Kotlin and Swift fail on an LCP EPUB that has no `META-INF/encryption.xml` ([K-protect], [S-parse]). We: always write it.

## Observed packages compared

The `OBS-` findings, plus the ZIP headers of the two packages the server produced, read on 2026-12-25 with Python's `zipfile` from the outputs kept for [the observation](../implementation/observed-lcp-server.md).

| Item | Observed | Against the specification |
| --- | --- | --- |
| Clear set (OBS-9) | As LCP §2.1 | No divergence |
| Non-Codec deflated raw, PNG with `Method="0"`, entries stored (OBS-10) | As LCP §2.2, OCF §3.5.2.2 | No divergence |
| `encryption.xml` (OBS-11) | Default namespaces, no `Id`, deflated in the ZIP | No divergence |
| EPUB ZIP headers | `mimetype` first, stored, no extra field; data descriptor flag on every entry | Diverges from APPNOTE §4.3.9.1, a `SHOULD`, if the output was seekable; OCF does not forbid it |
| PDF manifest (OBS-12) | `encrypted.originalLength`; no `size`, `profile` or `compression` | Diverges from PDF-10 (`SHOULD`) and from RWPM-ENC, which requires `profile` for LCP |
| `publication.pdf` (OBS-12) | Stored, not deflated | No divergence |
| `cover.jpg` (OBS-12) | Deflated in the ZIP | Diverges from RPF §4: a Codec resource should be stored |

Open question: the observation covers no obfuscated font, existing `encryption.xml`, EPUB 2, second rendition, audio or video, large file, non-ASCII or spaced name, or hostile input.

## Newer EPUB and OCF versions

LCP cites EPUB 3.2 and OCF 3.2. OCF is now EPUB33 §4.

| Change | Where | Effect |
| --- | --- | --- |
| Compression order, the `Compression` element, stored encrypted entries, the never-encrypted files: same substance as OCF 3.2 | EPUB33 §4.2.6.3.2 | None |
| `encryption` content model requires one or more `EncryptedKey` | EPUB33 §4.2.6.3.2.1 | An LCP file has none; EPUB34 corrects the model to zero or more (change log, 13 November 2026) |
| Obfuscation restricted to fonts, with a SHA-1 key | EPUB33 §4.4 | AMB-PUB-2 |
| Names unique after canonical normalisation and full case folding | EPUB33 §4.2.3 | Our duplicate check uses this stricter form |
| The ZIP rules bind containers and creators; OCF 3.2 also told processors to treat violations as errors | EPUB33 §4.3.2 | We keep rejecting |
| Font obfuscation listed as outdated, support in publications not intended past 2030 | EPUB34 §E.1 | Existing fonts stay readable |
| `EncryptedData` must name its resource with a `CipherReference`; encrypted entries should not be compressed in the ZIP | EPUB34 §4.2.6.3.2 | Already met |
| AVIF and JPEG XL become core media types | EPUB34 change log | In the Codec table |

## Hostile input

The publication and PDF parsers read untrusted files. We: unless a row says otherwise, reject the whole input with a typed error, never extract an entry to disk under its own name, and never fetch a URL found in the input. Every row needs a test.

| Case | Danger | We | Source |
| --- | --- | --- | --- |
| Absolute path, drive letter, `..`, backslash or NUL in a ZIP name | Writes outside the target on extraction, here or in an app that receives our copy | Reject | APPNOTE §4.4.17; OCF §3.4 |
| `full-path`, `href` or `CipherReference` that leaves the root after percent-decoding, or an absolute URL | Traversal, server-side request | Resolve inside the container only | OCF §3.3; EPUB33 §3.6 |
| Name that is not UTF-8, with or without bit 11 | Without the bit a reader may assume code page 437 and see another name | Reject; read every name as UTF-8 | OCF §3.4; APPNOTE Appendix D |
| `full-path` or relative manifest `href` with a query or fragment | The entry we encrypt may not be the one an app matches | Reject | EPUB33 §4.2.6.3.1.3, §5.6.2 allow neither; Inference |
| Manifest item whose entry is not in the ZIP | A parser that assumes it exists fails, or lists it as encrypted | Keep the item, write no `EncryptedData`; a missing package document is rejected | EPUB33 §4.2.5; Inference |
| One entry listed with `media-type`s of both classes, as by two renditions | Its treatment depends on reading order | Encrypt once; do not deflate it if any item is Codec | LCP-2.2-2, LCP-2.2-4; Inference |
| Duplicate names, or names equal after case folding or normalisation | Two parsers pick different content | Reject | OCF §3.4; EPUB33 §4.2.3 |
| Local header and central directory disagree; entries overlap | Parser differential; overlap bomb | Reject | APPNOTE §4.3.6; [Fifield](https://www.bamsoftware.com/hacks/zipbomb/) |
| Data before the first local header, a second end of central directory record outside entry data, or an archive comment holding one | Another parser reads a second archive | Reject: the first local header is at offset 0, and the one end record's comment ends the file | APPNOTE §4.3.6, §4.3.16; Inference |
| Symbolic or hard link (UNIX extra field, or Unix mode bits) | Escape on extraction | Reject | APPNOTE §4.4.15, §4.5.7 |
| ZIP encryption, other method, split archive, other version needed | Defined as errors | Reject | OCF §4.2 |
| Decompression bomb | Deflate reaches 1032:1; overlapping entries reach 28 million to 1 | Cap entry count, inflated bytes per entry and in total, and ratio; count real bytes | [zlib](https://zlib.net/zlib_tech.html); [Fifield] |
| Declared sizes that are false | Huge allocation, truncated output | Never allocate from a header; verify size and CRC | Inference |
| XML external entities | File disclosure, request forgery | Never resolve; reject external entity declarations and XInclude. A `DOCTYPE` alone is allowed | XML §4.2.2; EPUB33 §3.9 |
| Entity expansion | Memory exhaustion: XML forbids recursion, not growth | Reject a `DOCTYPE` whose internal subset declares entities | XML §4.1, Appendix D; Inference |
| Deep nesting, huge documents or attribute lists | Stack or memory exhaustion | Limit depth, size and counts | Inference |
| Unexpected XML encoding | Parser differential | Accept UTF-8 and UTF-16 only | EPUB33 §3.9 |
| Input already protected: `license.lcpl`, or an `encryption.xml` entry whose algorithm is not a font obfuscation (an LCP entry, another DRM) | Unreadable output | Reject; font obfuscation is not DRM and is kept (AMB-PUB-2) | Inference |
| Obfuscation entry naming a resource that is not a font | It would ship without LCP encryption | Reject (AMB-PUB-2) | EPUB33 §4.4; Inference |
| Hostile or password-protected PDF | Parser exploit or exhaustion; a second password prompt after LCP | Reject a PDF that needs a password to open and one that makes the parser panic. The parser's time, stack and memory are not bounded in-process until process isolation is built ([record 0018](../decisions/0018-publication-processing-details.md), decision 7; delegated decision of the unsupervised run) | [qpdf](https://qpdf.readthedocs.io/en/stable/encryption.html); Inference |

## Ambiguities

### AMB-PUB-1: which media types are Codec

- Specification: LCP §1.2 defines Codec by intrinsic binary format and names video and audio; images and fonts are not named.
- Observed: PNG treated as Codec, XHTML and CSS as Non-Codec (OBS-10).
- Reading apps: handle both methods for any type ([K-decrypt], [S-decrypt]).
- We: the table under Compression, unknown types as Non-Codec.
- PO decision: no.

### AMB-PUB-2: entries already in `encryption.xml`

- Specification: obfuscated fonts must have an entry with `http://www.idpf.org/2008/embedding` (OCF §5.4) and obfuscation precedes compression (OCF §5.3). Neither LCP nor OCF says how LCP combines with it. Adobe's obfuscation, `http://ns.adobe.com/pdf/enc#RC`, is in neither OCF nor EPUB33.
- Observed: not established.
- Reading apps: all three deobfuscate both algorithms by the entry's `Algorithm` ([K-deobf], [S-deobf], [T-obf]), and Thorium gives neither an LCP scheme ([T-match]). Inference: one path has one effective entry, so a font LCP-encrypted while still obfuscated stays obfuscated after decryption.
- We: keep a font obfuscated with either algorithm, and its entry, unchanged and unencrypted by LCP. Both keys come from the publication identifier ([K-deobf], [S-deobf]), in the package document, which we do not change. Reject either algorithm on a resource that is not a font, and reject any other algorithm or a `license.lcpl` as already protected.
- PO decision: yes.

### AMB-PUB-3: the cover of an EPUB 2

- Specification: LCP-2.1-6 names only the `cover-image` property. EPUB 2 marks its cover with a `meta` element (EPUB33 §5.9.3).
- Observed: not established.
- Reading apps: treat that `meta` cover as the cover ([K-cover], [S-cover]).
- We: keep it clear, so a library can show it before the passphrase.
- PO decision: yes.

### AMB-PUB-4: entries no package document lists

- Specification: LCP §2.2 covers Publication Resources; OCF §3.5.1 allows extra files in `META-INF`.
- Observed: not established.
- Reading apps: Thorium applies encryption data to manifest resources ([T-match]); Kotlin decrypts whatever `encryption.xml` names ([K-protect]).
- We: copy them clear, and never encrypt anything in `META-INF`.
- PO decision: yes.

### AMB-PUB-5: base of the `RetrievalMethod` URI

- Specification: LCP §2.2 fixes `license.lcpl#/encryption/content_key`; OCF §3.3 resolves URLs in `META-INF` files from the root, where no `license.lcpl` exists (LCP-3.2-5).
- Observed: the literal string (OBS-11).
- Reading apps: compare the literal string ([K-parse], [S-parse]).
- We: write the literal string.
- PO decision: no.

### AMB-PUB-6: Deflate before encrypting the PDF

- Specification: the PDF must not be compressed in the package (PDF-8); RPF §4 asks to deflate Non-Codec resources; RWPM-ENC allows `compression: deflate` before encryption.
- Observed: not deflated (OBS-12).
- Reading apps: a deflated resource loses random access ([K-decrypt], [S-decrypt]).
- We: do not deflate it.
- PO decision: yes.

### AMB-PUB-7: size and `encrypted` properties of the PDF

- Specification: `size` should be set (PDF-10); RWPM-ENC defines `originalLength`, `compression` and `profile`, and requires `profile` for LCP; LCP-PDF requires only `scheme` and `algorithm`.
- Observed: `originalLength` only (OBS-12).
- Reading apps: read `originalLength` ([K-decrypt], [T-length]); Thorium also accepts a missing `profile` ([T-supports]).
- We: write `size` and `originalLength`, omit `compression`, and omit `profile` so one package serves licences of any profile (NOTE-PU-2). Omitting `profile` follows LCP-PDF and departs from RWPM-ENC.
- PO decision: yes.

### AMB-PUB-8: empty resources

- Specification: `OriginalLength` is a positive integer (OCF §3.5.2.2.1); an empty file has length 0. An uncompressed resource only should declare it (LCP-2.2-6).
- Observed: not established.
- Reading apps: not established.
- We: leave empty files clear, which discloses nothing. The alternative is to encrypt one undeflated, with no `Compression` element.
- PO decision: no.

## Decisions for the product owner

- AMB-PUB-2: keep fonts obfuscated by either algorithm, IDPF or Adobe, outside LCP and reject other protected input (recommended), or deobfuscate fonts and encrypt them with LCP. Refusing Adobe's would refuse files that all three apps read.
- AMB-PUB-3: leave EPUB 2 covers clear (recommended), or encrypt them.
- AMB-PUB-4: copy unlisted entries clear (recommended), encrypt them, or drop them.
- AMB-PUB-6: keep the PDF undeflated (recommended), or deflate it for smaller downloads.
- AMB-PUB-7: the property set above (recommended), or also `profile`, which RWPM-ENC requires and which ties a package to one profile.
- Strictness: reject only dangerous or unreadable input (recommended), or every OCF violation, which refuses some publisher files.
- PDF cover: take one from the operator when supplied, else none (recommended); or render page 1, as the observed server does (OBS-12), with a permissively licensed renderer. MuPDF is [AGPL](https://github.com/ArtifexSoftware/mupdf/blob/master/README) licensed. Inference: linking it would put AGPL terms on an MIT project's binary.
- PDF title: the operator's, else the PDF's own metadata, else the file name (recommended).
- Delivery: offer only the licence file, or also the publication with the licence embedded (both in LCP §1.3).
- Size limit: the largest publication accepted, as an operator setting with a default (recommended).

## Sources

All read on 2026-12-25.

| Source | Version | Licence |
| --- | --- | --- |
| [LCP 1.0](https://readium.org/lcp-specs/releases/lcp/latest), [LCP for PDF](https://readium.org/lcp-specs/notes/lcp-for-pdf.html), [LCP for PDF schema](https://readium.org/lcp-specs/schema/lcpdf.schema.json) | Revision 5 and 2, commit `812dd91d6b90087e657a5c94d04e6f16abd8873b` | BSD 3-Clause |
| [OCF 3.2](https://www.w3.org/publishing/epub32/epub-ocf.html) | EPUB 3.2 | W3C document use |
| [EPUB 3.3](https://www.w3.org/TR/2026/REC-epub-33-20260113/) | Recommendation, 13 January 2026 | W3C permissive document license |
| [EPUB 3.4](https://www.w3.org/TR/2026/CRD-epub-34-20261218/) | Candidate Recommendation Draft, 18 December 2026 | W3C permissive document license |
| [XML Encryption 1.1](https://www.w3.org/TR/xmlenc-core1/) | Recommendation, 11 April 2013 | W3C document use |
| [XML 1.0](https://www.w3.org/TR/xml/) | Fifth Edition | W3C document use |
| [APPNOTE](https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT) | 6.3.11 | PKWARE, all rights reserved |
| [RFC 1951](https://www.rfc-editor.org/rfc/rfc1951) | May 1996 | Free to copy, stated in the RFC |
| [SP 800-38A](https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-38a.pdf) | 2001 | Not subject to copyright |
| [RPF](https://readium.org/webpub-manifest/packaging.html), [PDFP](https://readium.org/webpub-manifest/profiles/pdf.html), [RWPM-ENC](https://readium.org/webpub-manifest/modules/encryption.html), [manifest](https://readium.org/webpub-manifest/), [publication schema](https://readium.org/webpub-manifest/schema/publication.schema.json), metadata schema | As served, unversioned | BSD 3-Clause, `readium/webpub-manifest` |
| [zlib Technical Details](https://zlib.net/zlib_tech.html) | As served | Not stated |
| [Fifield, A better zip bomb](https://www.bamsoftware.com/hacks/zipbomb/) | WOOT 2019, page as served | Not stated |
| [qpdf documentation, PDF Encryption](https://qpdf.readthedocs.io/en/stable/encryption.html) | 12.4.4 | Not stated on the page |
| [MuPDF README](https://github.com/ArtifexSoftware/mupdf/blob/master/README) | `master` | AGPL 3.0 or later |
| [Kotlin toolkit](https://github.com/readium/kotlin-toolkit) | `89b96c20c447d0aec17db57a06456b7decffde4c` | BSD 3-Clause |
| [Swift toolkit](https://github.com/readium/swift-toolkit) | `56821b0e0454a9213635c789a1242953633e2559` | BSD 3-Clause |
| [Thorium desktop](https://github.com/edrlab/thorium-reader) | `d0cf2ac629d39dba23594579eeac6b1a736c9469` | BSD 3-Clause |

[SP 800-38A]: https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-38a.pdf
[Fifield]: https://www.bamsoftware.com/hacks/zipbomb/
[K-decrypt]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/LcpDecryptor.kt
[K-protect]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/LcpContentProtection.kt
[K-parse]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/shared/src/main/java/org/readium/r2/shared/publication/epub/EpubEncryptionParser.kt
[K-href]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/shared/src/main/java/org/readium/r2/shared/util/Url.kt#L394
[K-sniff]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/shared/src/main/java/org/readium/r2/shared/util/format/Sniffers.kt
[K-webpub]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/streamer/src/main/java/org/readium/r2/streamer/parser/readium/ReadiumWebPubParser.kt#L141
[K-deobf]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/streamer/src/main/java/org/readium/r2/streamer/parser/epub/EpubDeobfuscator.kt
[K-cover]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/streamer/src/main/java/org/readium/r2/streamer/parser/epub/ResourceAdapter.kt#L101
[S-decrypt]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Content%20Protection/LCPDecryptor.swift
[S-parse]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Content%20Protection/EncryptionParser.swift
[S-zlib]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Toolkit/DataCompression.swift#L81
[S-href]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Shared/Toolkit/URL/RelativeURL.swift#L146
[S-sniff]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Shared/Toolkit/Format/Sniffers/EPUBFormatSniffer.swift#L60
[S-rpf]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Shared/Toolkit/Format/Sniffers/RPFFormatSniffer.swift
[S-deobf]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Streamer/Parser/EPUB/Resource%20Transformers/EPUBDeobfuscator.swift
[S-webpub]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Streamer/Parser/Readium/ReadiumWebPubParser.swift#L202
[S-cover]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Streamer/Parser/EPUB/OPFParser.swift#L153
[T-epub]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-shared-js/parser/epub.ts#L200
[T-match]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-shared-js/parser/epub.ts#L872-L925
[T-obf]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-shared-js/transform/transformer.ts#L173-L174
[T-supports]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/transform/transformer-lcp.ts#L60-L130
[T-length]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/transform/transformer-lcp.ts#L295-L330
[T-inflate]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/transform/transformer-lcp.ts#L636
[T-dispatch]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-shared-js/parser/publication-parser.ts#L28
[T-package]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-shared-js/parser/divina.ts#L154

# Feature matrix

The inventory of the requirements of Readium LCP, License Status Document and LCP for PDF, with the IDs other documents cite. It also lists the server features that the Automatic Key Retrieval and Profile Upgrade notes describe. A second table lists behaviour of the observed Go server that no specification requires, and the extensions we propose.

Read from [readium/lcp-specs](https://github.com/readium/lcp-specs) at commit `812dd91d6b90087e657a5c94d04e6f16abd8873b`:

| Document | Version | Source cell | File |
| --- | --- | --- | --- |
| Readium Licensed Content Protection | 1.0, Revision 5 | `LCP §` | `releases/lcp/latest.md` |
| Readium License Status Document | 1.0, Revision 5 | `LSD §` | `releases/lsd/latest.md` |
| Readium LCP for PDF | 1.0, Revision 2 | `LCP-PDF` | `notes/lcp-for-pdf.md` |
| Automatic Key Retrieval | 1.0, Revision 3 | `Key Retrieval note` | `notes/lcp-key-retrieval.md` |
| Profile Upgrade | 1.0, Revision 1 | `Profile Upgrade note` | `notes/lcp-profile-upgrade.md` |
| JSON schemas | at the commit above | file name | `schema/` |

## Reading the table

- LCP has two headings numbered 2.1; `LCP §2.1` means Encrypted Resources.
- Sections are normative unless labelled informative, and examples are informative (LCP §1.4, LSD §1.4). Informative text gives no rows; `Notes` mentions it where it contradicts a rule.
- `Lines` are line numbers in the file above; `-` for schema and note rows.
- `Applies to`: `Provider` is our server or encryption tool, `Client` a reading system, `Document` a file or JSON document.
- `Level`: the RFC 2119 keyword, or `Stated` for a requirement worded without one. A table entry marked required is `Stated`; one marked highly recommended is `SHOULD`; one marked not required is `MAY`. A request parameter marked not required is `Stated` for the server: the client may leave it out, so the server accepts the request without it.
- `validation` in `Notes`: a tool of ours could run the same check on a license (schema, signature, certificate path, revocation, dates).

`Class` follows the first rule that matches:

1. `out of scope`: binds only a `Client` (we build no reading app), or concerns an excluded format. Every such row here is `Client` only.
2. `required`: binds `Provider` or `Document` with `MUST`, `MUST NOT` or `Stated`.
3. `optional`: binds `Provider` or `Document` with `SHOULD`, `SHOULD NOT` or `MAY`.

A `required` row about an optional feature or link applies when the feature or link is used.

The second table, [Server features and extensions](#server-features-and-extensions), lists what no specification requires. Its `Lines` and `Level` are `-`, and its `Class` is one of:

- `existing-server behaviour` (`SRV-<n>`): what the observed server does, with the `OBS-` finding as `Source` ([observation document](observed-lcp-server.md)). `Notes` says whether we propose the same.
- `proposed extension` (`EXT-<n>`): what we propose beyond the specifications, with the [architecture proposal](../architecture/architecture-proposal.md) as `Source`. `Notes` names the open choice it depends on.

## Rows per class

| Class | LCP | LSD | PDF | NOTE | SRV | EXT | Total |
| --- | --- | --- | --- | --- | --- | --- | --- |
| required | 95 | 74 | 14 | 0 | 0 | 0 | 183 |
| optional | 36 | 20 | 2 | 4 | 0 | 0 | 62 |
| out of scope | 43 | 27 | 0 | 0 | 0 | 0 | 70 |
| existing-server behaviour | 0 | 0 | 0 | 0 | 18 | 0 | 18 |
| proposed extension | 0 | 0 | 0 | 0 | 0 | 16 | 16 |
| all | 174 | 121 | 16 | 4 | 18 | 16 | 349 |

## Specification requirements

| ID | Source | Lines | Applies to | Level | Requirement | Class | Notes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| LCP-2.1-1 | LCP §2.1 | 203, 205-219 | Provider | Stated | Never encrypt `mimetype`, or `container.xml`, `encryption.xml`, `manifest.xml`, `metadata.xml`, `rights.xml` and `signatures.xml` in `META-INF`. | required | Inherited from OCF. |
| LCP-2.1-2 | LCP §2.1 | 203, 221 | Provider | Stated | Never encrypt an EPUB rootfile (the Package Document of any rendition). | required | Inherited from OCF. |
| LCP-2.1-3 | LCP §2.1 | 223, 225 | Provider | MUST NOT | `META-INF/license.lcpl` is not encrypted. | required |  |
| LCP-2.1-4 | LCP §2.1 | 223, 227 | Provider | MUST NOT | Navigation Documents referenced by any Package Document (`nav` property) are not encrypted. | required |  |
| LCP-2.1-5 | LCP §2.1 | 223, 229 | Provider | MUST NOT | NCX documents referenced by any Package Document (media type `application/x-dtbncx+xml`) are not encrypted. | required |  |
| LCP-2.1-6 | LCP §2.1 | 223, 231 | Provider | MUST NOT | Cover images (`cover-image` property) are not encrypted. | required |  |
| LCP-2.2-1 | LCP §2.2 | 235 | Provider | MUST | Identify every encrypted Publication Resource in `META-INF/encryption.xml`, using XML Encryption. | required |  |
| LCP-2.2-2 | LCP §2.2 | 237 | Provider | SHOULD | Compress Non-Codec resources. | optional | Codec and Non-Codec are defined at lines 47-53. |
| LCP-2.2-3 | LCP §2.2 | 237 | Provider | MUST | Compression of Non-Codec resources uses Deflate. | required |  |
| LCP-2.2-4 | LCP §2.2 | 239 | Provider | SHOULD | Store Codec resources without compression. | optional | Codec and Non-Codec are defined at lines 47-53. |
| LCP-2.2-5 | LCP §2.2 | 243 | Provider | MUST | A resource compressed before encryption declares its original size in `EncryptionProperties`, using the OCF Compression element. | required |  |
| LCP-2.2-6 | LCP §2.2 | 244 | Provider | SHOULD | A resource not compressed before encryption also declares its original size in `EncryptionProperties`. | optional |  |
| LCP-2.2-7 | LCP §2.2 | 248 | Document | MUST | `ds:KeyInfo` points to the Content Key with a `ds:RetrievalMethod` element. | required |  |
| LCP-2.2-8 | LCP §2.2 | 250 | Document | MUST | `ds:RetrievalMethod` has `URI` `license.lcpl#/encryption/content_key`, a JSON Pointer into the License Document. | required |  |
| LCP-2.2-9 | LCP §2.2 | 252 | Document | MUST | `ds:RetrievalMethod` has `Type` `http://readium.org/2014/01/lcp#EncryptedContentKey`. | required |  |
| LCP-3.2-1 | LCP §3.2 | 292, 296 | Document | MUST | A License Document meets the conformance constraints of JSON documents. | required |  |
| LCP-3.2-2 | LCP §3.2 | 292, 298 | Document | MUST | A License Document is encoded in UTF-8. | required |  |
| LCP-3.2-3 | LCP §3.2 | 302 | Document | MUST | A License Document file name has the extension `.lcpl`. | required |  |
| LCP-3.2-4 | LCP §3.2 | 304 | Document | Stated | The media type of a License Document is `application/vnd.readium.lcp.license.v1.0+json`. | required |  |
| LCP-3.2-5 | LCP §3.2 | 306 | Document | MUST | In the Container, the License Document is at `META-INF/license.lcpl`. | required | EPUB. For PDF see PDF-4, which puts it at `license.lcpl`. |
| LCP-3.3-1 | LCP §3.3 | 310, 314 | Document | MUST | The License Document has `id`, a string that uniquely identifies the license. | required |  |
| LCP-3.3-2 | LCP §3.3 | 310, 315 | Document | MUST | The License Document has `issued`, the ISO 8601 date and time of first issue. | required | LCP-schema-2 narrows the format. |
| LCP-3.3-3 | LCP §3.3 | 310, 316 | Document | MUST | The License Document has `provider`, a URI that uniquely identifies the Provider. | required | The informative final example of §5.4.1 (lines 795-823) omits `provider`. |
| LCP-3.3-4 | LCP §3.3 | 318, 322 | Document | MAY | The License Document may have `updated`, the ISO 8601 date and time of the last update. | optional | LCP-schema-2 narrows the format. |
| LCP-3.4-1 | LCP §3.4 | 326 | Document | MUST | The License Document has an `encryption` object. | required |  |
| LCP-3.4-2 | LCP §3.4 | 326, 330 | Document | MUST | `encryption` has `profile`, a URI identifying the Encryption Profile. | required |  |
| LCP-3.4-3 | LCP §3.4 | 332 | Document | MUST | `encryption` has a `content_key` object. | required |  |
| LCP-3.4-4 | LCP §3.4 | 332 | Document | MUST | `encryption` has a `user_key` object. | required |  |
| LCP-3.4-5 | LCP §3.4 | 334, 338 | Document | MUST | `content_key` has `encrypted_value`: the Content Key that encrypts the resources, encrypted with the User Key, in Base64. | required |  |
| LCP-3.4-6 | LCP §3.4 | 334, 339 | Document | MUST | `content_key` has `algorithm`, the XML Encryption URI of the algorithm that encrypts the Content Key. | required |  |
| LCP-3.4-7 | LCP §3.4 | 339 | Document | MUST | `content_key/algorithm` matches the Content Key algorithm of the profile in `encryption/profile`. | required |  |
| LCP-3.4-8 | LCP §3.4 | 341, 345 | Document | MUST | `user_key` has `text_hint`, a hint shown to the User to help them remember the passphrase. | required |  |
| LCP-3.4-9 | LCP §3.4 | 341, 346 | Document | MUST | `user_key` has `algorithm`, the XML Encryption URI of the algorithm that makes the User Key from the passphrase. | required |  |
| LCP-3.4-10 | LCP §3.4 | 346 | Document | MUST | `user_key/algorithm` matches the User Key hash algorithm of the profile in `encryption/profile`. | required |  |
| LCP-3.4-11 | LCP §3.4 | 341, 347 | Document | MUST | `user_key` has `key_check`, a Base64 value. | required |  |
| LCP-3.4-12 | LCP §3.4 | 347 | Document | Stated | `key_check` is the license `id` encrypted with the User Key, using the algorithm of `content_key/algorithm`. | required | Lets a reading system test a User Key. |
| LCP-3.5-1 | LCP §3.5 | 378 | Document | MUST | The License Document has a `links` object. | required | The prose says object; the examples (lines 424, 711) and LCP-schema-3 use an array. |
| LCP-3.5-2 | LCP §3.5 | 380, 388 | Document | Stated | Each Link Object has `href`, a URI or URI Template. | required | Table: Required, Yes. |
| LCP-3.5-3 | LCP §3.5 | 380, 389 | Document | Stated | Each Link Object has `rel`: well-known relation values, or URIs for extensions. | required | Table: Required, Yes. LCP-schema-10 allows a string or an array. |
| LCP-3.5-4 | LCP §3.5 | 390 | Document | MAY | A Link Object may have `title`, a string. | optional |  |
| LCP-3.5-5 | LCP §3.5 | 391 | Document | SHOULD | A Link Object has `type`, the expected media type of the linked resource. | optional | Table: not required, highly recommended. |
| LCP-3.5-6 | LCP §3.5 | 392 | Document | MAY | A Link Object may have `templated`, a boolean that marks `href` as a URI Template; default false. | optional |  |
| LCP-3.5-7 | LCP §3.5 | 393 | Document | MAY | A Link Object may have `profile`, a URI identifying the external resource. | optional |  |
| LCP-3.5-8 | LCP §3.5 | 394 | Document | MAY | A Link Object may have `length`, the content length in octets, as an integer. | optional | The informative example at line 428 gives a string. |
| LCP-3.5-9 | LCP §3.5 | 395 | Document | MAY | A Link Object may have `hash`, the SHA-256 of the resource in Base64. | optional | The informative example at line 429 gives 64 hexadecimal characters. |
| LCP-3.5-10 | LCP §3.5 | 397 | Document | Stated | A templated `href` follows the URI Template specification (RFC 6570). | required |  |
| LCP-3.5-11 | LCP §3.5 | 405 | Document | Stated | `links` has a `hint` link: where a User finds information about the passphrase. | required | Table: Required, Yes. |
| LCP-3.5-12 | LCP §3.5 | 406 | Document | Stated | `links` has a `publication` link: where the Publication can be downloaded. | required | Table: Required, Yes. The informative examples of §5.3.1 and §5.4.1 have no `publication` link. |
| LCP-3.5-13 | LCP §3.5 | 407 | Document | MAY | `links` may have a `self` link, identifying the context. | optional |  |
| LCP-3.5-14 | LCP §3.5 | 408 | Document | MAY | `links` may have `support` links: a website, an email address or a telephone number. | optional |  |
| LCP-3.5-15 | LCP §3.5 | 412 | Document | MAY | A vendor may add its own link relations. | optional |  |
| LCP-3.5-16 | LCP §3.5 | 412 | Document | MUST | A vendor link relation is identified by a URI, not a plain string. | required |  |
| LCP-3.6-1 | LCP §3.6 | 466 | Document | MAY | The License Document may express rights in a `rights` object. | optional |  |
| LCP-3.6-2 | LCP §3.6 | 466, 470 | Document | MAY | `rights` may have `print`: the integer number of pages that can be printed over the life of the license. | optional |  |
| LCP-3.6-3 | LCP §3.6 | 466, 471 | Document | MAY | `rights` may have `copy`: the integer number of characters that can be copied to the clipboard over the life of the license. | optional |  |
| LCP-3.6-4 | LCP §3.6 | 466, 472 | Document | MAY | `rights` may have `start`, the ISO 8601 date and time when the license begins. | optional |  |
| LCP-3.6-5 | LCP §3.6 | 466, 473 | Document | MAY | `rights` may have `end`, the ISO 8601 date and time when the license ends. | optional |  |
| LCP-3.6-6 | LCP §3.6 | 476 | Document | Stated | A right absent from `rights` is unconstrained. | required |  |
| LCP-3.6-7 | LCP §3.6 | 478 | Document | MUST NOT | `print` and `copy` have no leading zeroes. | required |  |
| LCP-3.6-8 | LCP §3.6 | 478 | Document | Stated | A negative `print` or `copy` means unconstrained. | required | Contradicts LCP-schema-7, which sets a minimum of 0. |
| LCP-3.6-9 | LCP §3.6 | 480-486 | Client | Stated | A page for `print` is the publication's own page if pre-paginated, else its `page-list` page, else 1024 Unicode characters. | out of scope | Client only. Inference: only the reading system counts pages. |
| LCP-3.6-10 | LCP §3.6 | 488 | Client | Stated | `copy` covers only copying text to the clipboard. | out of scope | Client only. Inference: only the reading system counts copied text. |
| LCP-3.6-11 | LCP §3.6 | 492 | Document | MAY | An implementor may add rights to `rights`. | optional |  |
| LCP-3.6-12 | LCP §3.6 | 492 | Document | MUST | Each added right is identified by a URI that the implementor controls. | required |  |
| LCP-3.7-1 | LCP §3.7 | 517 | Document | MAY | The License Document may describe the User in a `user` object. | optional |  |
| LCP-3.7-2 | LCP §3.7 | 521 | Document | SHOULD | `user` has `id`, a string identifying the User at the Provider. | optional | Table: not required, highly recommended. |
| LCP-3.7-3 | LCP §3.7 | 522 | Document | MAY | `user` may have `email`, a string. | optional |  |
| LCP-3.7-4 | LCP §3.7 | 523 | Document | MAY | `user` may have `name`, a string. | optional |  |
| LCP-3.7-5 | LCP §3.7 | 524, 530 | Document | MUST | When any user field is encrypted, `user/encrypted` is an array naming every encrypted field. | required |  |
| LCP-3.7-6 | LCP §3.7 | 528 | Document | MAY | An implementor may add fields to `user`. | optional |  |
| LCP-3.7-7 | LCP §3.7 | 528 | Document | MUST | Each added user field is identified by a URI that the implementor controls. | required |  |
| LCP-3.7-8 | LCP §3.7 | 530 | Document | MAY | Any `user` field except `encrypted` may be encrypted. | optional |  |
| LCP-3.7-9 | LCP §3.7 | 530 | Document | MUST | `user/encrypted` stays in plain text. | required |  |
| LCP-3.7-10 | LCP §3.7 | 530 | Document | MUST | An encrypted user field is encrypted with the User Key and the algorithm of `content_key`. | required | The text gives no encoding for the encrypted value. |
| LCP-3.8-1 | LCP §3.8 | 555 | Document | MUST | The License Document has a `signature` object. | required |  |
| LCP-3.8-2 | LCP §3.8 | 555, 560 | Document | MUST | `signature` has `algorithm`, the XML Signature URI of the signature algorithm. | required |  |
| LCP-3.8-3 | LCP §3.8 | 560 | Document | MUST | `signature/algorithm` matches the signature algorithm of the profile in `encryption/profile`. | required |  |
| LCP-3.8-4 | LCP §3.8 | 555, 561 | Document | MUST | `signature` has `certificate`, the X.509 Provider Certificate in DER, Base64 encoded. | required |  |
| LCP-3.8-5 | LCP §3.8 | 555, 562 | Document | MUST | `signature` has `value`, the signature in Base64. | required |  |
| LCP-3.8-6 | LCP §3.8 | 564 | Provider | SHOULD | Calculate, encode and process the signature and certificate as section 5 describes. | optional | Cross-reference. §5.4 states the signing steps with must (LCP-5.4-1). |
| LCP-4.2-1 | LCP §4.2 | 597 | Provider | MUST | The User Passphrase is a UTF-8 string. | required | Same line: no restriction on length or content, and no rule on how it is created. |
| LCP-4.2-2 | LCP §4.2 | 597 | Client | MUST | The User Passphrase is a UTF-8 string. | out of scope | Client only. |
| LCP-4.2-3 | LCP §4.2 | 599 | Provider | Stated | The User Key is the hash of the passphrase, with the algorithm in `encryption/user_key`. | required |  |
| LCP-4.2-4 | LCP §4.2 | 599 | Client | Stated | The User Key is the hash of the passphrase, with the algorithm in `encryption/user_key`. | out of scope | Client only. |
| LCP-4.2-5 | LCP §4.2 | 599 | Provider | MUST NOT | No processing of the passphrase before hashing, including whitespace escaping or normalization. | required | Keyword: shall not. |
| LCP-4.2-6 | LCP §4.2 | 599 | Client | MUST NOT | No processing of the passphrase before hashing, including whitespace escaping or normalization. | out of scope | Client only. Keyword: shall not. |
| LCP-4.3-1 | LCP §4.3 | 605, 609 | Provider | SHOULD | `text_hint` is human-readable, addressed to the User, and helps them enter the passphrase. | optional |  |
| LCP-4.3-2 | LCP §4.3 | 607, 609 | Provider | SHOULD | The resource at the `hint` link is human-readable, addressed to the User, and helps them enter the passphrase. | optional |  |
| LCP-4.4-1 | LCP §4.4 | 613 | Provider | SHOULD | Use the same User Key for all licenses issued to the same User. | optional |  |
| LCP-4.4-2 | LCP §4.4 | 615 | Provider | SHOULD | Secure User Keys and passphrases throughout the licensing workflow. | optional |  |
| LCP-4.4-3 | LCP §4.4 | 617 | Provider | SHOULD | Passphrases are complex enough to resist brute force. | optional |  |
| LCP-4.4-4 | LCP §4.4 | 619 | Provider | MUST NOT | Passphrases are not transmitted in plain text. | required |  |
| LCP-4.4-5 | LCP §4.4 | 621 | Provider | SHOULD | Systems that share User Key information send User Keys, not passphrases. | optional |  |
| LCP-4.4-6 | LCP §4.4 | 621 | Provider | SHOULD | User Key information shared between systems travels over secure channels. | optional |  |
| LCP-4.4-7 | LCP §4.4 | 623 | Client | MUST NOT | Do not store User Passphrases. | out of scope | Client only. |
| LCP-4.4-8 | LCP §4.4 | 623 | Client | SHOULD | Store only User Keys. | out of scope | Client only. |
| LCP-5.2.1-1 | LCP §5.2.1 | 664 | Provider | MUST | The Provider has an X.509 v3 Provider Certificate, issued and signed by the License Authority with the Root Certificate. | required |  |
| LCP-5.2.1-2 | LCP §5.2.1 | 664 | Document | SHOULD | The subject of the Provider Certificate represents the Content Provider. | optional |  |
| LCP-5.2.1-3 | LCP §5.2.1 | 666 | Provider | MUST | Put the Provider Certificate in `signature/certificate` of every License Document issued. | required |  |
| LCP-5.2.1-4 | LCP §5.2.1 | 666 | Provider | MUST | Sign the License Document with the private key that pairs with the Provider Certificate. | required |  |
| LCP-5.2.1-5 | LCP §5.2.1 | 666 | Document | MUST | A valid License Document has a Provider Certificate that was valid at the `issued` time. | required | Contradicts LCP-5.5.1-4, which checks the time of the last update. |
| LCP-5.2.1-6 | LCP §5.2.1 | 666 | Document | MUST NOT | A valid License Document has a Provider Certificate that is not revoked. | required |  |
| LCP-5.2.2-1 | LCP §5.2.2 | 670 | Client | MUST | Obtain the X.509 v3 Root Certificate from the License Authority. | out of scope | Client only. |
| LCP-5.2.2-2 | LCP §5.2.2 | 670 | Client | SHOULD | Keep the Root Certificate up to date. | out of scope | Client only. |
| LCP-5.2.2-3 | LCP §5.2.2 | 670 | Client | MUST | Embed the Root Certificate for offline use. | out of scope | Client only. |
| LCP-5.3-1 | LCP §5.3 | 674 | Document | Stated | The signature is calculated and validated over the canonical form built by the serialization rules of this section. | required |  |
| LCP-5.3-2 | LCP §5.3 | 676 | Document | MUST | The canonical form omits the `signature` object. | required |  |
| LCP-5.3-3 | LCP §5.3 | 678 | Document | MUST | Object members are sorted lexicographically by Unicode code point, at every level of nesting. | required | The informative examples (lines 737-743, 754, 776) leave the members of the link object unsorted, and the SHA-256 at line 782 is the hash of that unsorted form (computed from line 776). |
| LCP-5.3-4 | LCP §5.3 | 680 | Document | MUST NOT | Array element order is unchanged. | required |  |
| LCP-5.3-5 | LCP §5.3 | 682 | Document | MUST NOT | Numbers have no insignificant leading or trailing zeroes. | required |  |
| LCP-5.3-6 | LCP §5.3 | 682 | Document | MUST | Non-integers are written as number, fraction and exponent, in normalized scientific notation with an upper-case `E`. | required |  |
| LCP-5.3-7 | LCP §5.3 | 684 | Document | MUST | Strings escape only what JSON requires: backslash, double quote and U+0000 to U+001F. | required |  |
| LCP-5.3-8 | LCP §5.3 | 684 | Document | MUST | Hexadecimal digits in control-character escapes are upper case. | required | The text does not say whether JSON two-character escapes such as `\n` (RFC 4627 §2.5) are allowed. |
| LCP-5.3-9 | LCP §5.3 | 686 | Document | MUST | Non-significant whitespace is removed. | required |  |
| LCP-5.3-10 | LCP §5.3 | 686 | Document | MUST | Whitespace inside strings is kept. | required |  |
| LCP-5.4-1 | LCP §5.4 | 760 | Provider | MUST | Sign a License Document by performing the steps of this section in order. | required |  |
| LCP-5.4-2 | LCP §5.4 | 762 | Provider | MUST | Create the canonical form of the License Document by the rules of section 5.3. | required |  |
| LCP-5.4-3 | LCP §5.4 | 764 | Provider | MUST | Calculate the signature over the canonical form, with the `algorithm` value and the Provider Certificate's private key. | required |  |
| LCP-5.4-4 | LCP §5.4 | 766 | Provider | MUST | Put the signature, Base64 encoded, in `signature/value`. | required |  |
| LCP-5.4-5 | LCP §5.4 | 768 | Provider | MUST | Put the Provider Certificate that validates the signature in `signature/certificate`. | required |  |
| LCP-5.4-6 | LCP §5.4 | 768 | Document | MUST | The certificate is DER, Base64 encoded. | required |  |
| LCP-5.5.1-1 | LCP §5.5.1 | 830 | Client | MUST | Check the signature of the Provider Certificate with the embedded Root Certificate. | out of scope | Client only. validation: certificate path. |
| LCP-5.5.1-2 | LCP §5.5.1 | 832 | Client | MUST | When a network is available, periodically update the Certificate Revocation List. | out of scope | Client only. validation: revocation. |
| LCP-5.5.1-3 | LCP §5.5.1 | 834 | Client | MUST | Check that the Provider Certificate is not revoked. | out of scope | Client only. validation: revocation. |
| LCP-5.5.1-4 | LCP §5.5.1 | 836 | Client | MUST | Check that the Provider Certificate was not expired when the License Document was last updated. | out of scope | Client only. validation: dates. Contradicts LCP-5.2.1-5, which uses `issued`. |
| LCP-5.5.2-1 | LCP §5.5.2 | 840 | Client | MUST | Validate the signature by the steps of this section, in order. | out of scope | Client only. validation: signature. |
| LCP-5.5.2-2 | LCP §5.5.2 | 842 | Client | MUST | Extract and remove the signature from the License Document. | out of scope | Client only. validation: signature. |
| LCP-5.5.2-3 | LCP §5.5.2 | 844 | Client | MUST | Compute the canonical form of the License Document. | out of scope | Client only. validation: signature. |
| LCP-5.5.2-4 | LCP §5.5.2 | 846 | Client | MUST | Recalculate the signature as section 5.4 defines. | out of scope | Client only. validation: signature. §5.4 signs with the private key; the informative §5.1 (line 654) verifies with the public key. |
| LCP-5.5.2-5 | LCP §5.5.2 | 848 | Client | MUST | Check that the calculated value is consistent with the extracted signature. | out of scope | Client only. validation: signature. |
| LCP-6.2-1 | LCP §6.2 | 865-873 | Document | MUST | An Encryption Profile names algorithms for Publication Resources, Content Key and user fields, User Passphrase, and signature. | required | Binds any new profile. |
| LCP-6.2-2 | LCP §6.2 | 875 | Document | SHOULD | Profile algorithms are ones defined by XML Encryption or XML Signature. | optional | Binds any new profile. |
| LCP-6.2-3 | LCP §6.2 | 877 | Document | MUST | A profile identifies itself with a URI in `encryption/profile`. | required | Binds any new profile. |
| LCP-6.3-1 | LCP §6.3 | 881 | Document | Stated | The Basic Encryption Profile 1.0 is `http://readium.org/lcp/basic-profile` in `encryption/profile`. | required | For test only (§6.1, line 859, informative). |
| LCP-6.3-2 | LCP §6.3 | 887 | Provider | Stated | Basic profile: Publication Resources use AES 256 CBC (`http://www.w3.org/2001/04/xmlenc#aes256-cbc`), named in `encryption.xml`. | required |  |
| LCP-6.3-3 | LCP §6.3 | 888 | Provider | Stated | Basic profile: the Content Key and encrypted user fields use AES 256 CBC (`http://www.w3.org/2001/04/xmlenc#aes256-cbc`). | required |  |
| LCP-6.3-4 | LCP §6.3 | 889 | Provider | Stated | Basic profile: the User Passphrase is hashed with SHA-256 (`http://www.w3.org/2001/04/xmlenc#sha256`). | required |  |
| LCP-6.3-5 | LCP §6.3 | 890 | Provider | Stated | Basic profile: the signature is RSA with SHA-256 (`http://www.w3.org/2001/04/xmldsig-more#rsa-sha256`). | required |  |
| LCP-7.1-1 | LCP §7.1 | 903 | Client | SHOULD | Tell the User when `encryption.xml` references an LCP Content Key and the License Document is missing. | out of scope | Client only. |
| LCP-7.2-1 | LCP §7.2 | 909 | Client | MUST | Ignore name/value pairs that are not understood. | out of scope | Client only. |
| LCP-7.2-2 | LCP §7.2 | 911 | Client | MUST NOT | Do not store unencrypted Content Keys or encrypted user fields. | out of scope | Client only. |
| LCP-7.2-3 | LCP §7.2 | 915, 917 | Client | MUST | Validate the syntax and completeness of the License Document. | out of scope | Client only. validation: schema. |
| LCP-7.2-4 | LCP §7.2 | 915, 919 | Client | MUST | Validate the signature as section 5.5 defines. | out of scope | Client only. validation: signature, certificate path, revocation, dates. |
| LCP-7.2-5 | LCP §7.2 | 923 | Client | MUST | For a License Document delivered alone, download the Publication from `links/publication/href`. | out of scope | Client only. |
| LCP-7.2-6 | LCP §7.2 | 925 | Client | MUST | When the Publication file is made accessible to the User, add the License Document at `META-INF/license.lcpl`. | out of scope | Client only. |
| LCP-7.2-7 | LCP §7.2 | 927 | Client | SHOULD | Verify the downloaded Publication against the `hash`, if given. | out of scope | Client only. |
| LCP-7.2-8 | LCP §7.2 | 929 | Client | SHOULD | Report to the User any failure to acquire the Publication. | out of scope | Client only. |
| LCP-7.3-1 | LCP §7.3 | 933, 935 | Client | MUST | Show the text hint and hint URL when prompting for the passphrase. | out of scope | Client only. |
| LCP-7.3-2 | LCP §7.3 | 937, 939 | Client | SHOULD | Store the User Key securely. | out of scope | Client only. |
| LCP-7.3-3 | LCP §7.3 | 937, 941 | Client | SHOULD | Try stored User Keys before prompting the User. | out of scope | Client only. |
| LCP-7.3-4 | LCP §7.3 | 943, 945 | Client | MAY | Discover and exchange the User Key in the background by another technique. | out of scope | Client only. |
| LCP-7.3-5 | LCP §7.3 | 943, 947 | Client | MAY | Associate User Keys with Providers and User IDs. | out of scope | Client only. |
| LCP-7.3-6 | LCP §7.3 | 949, 951 | Client | MUST NOT | Do not store the User Passphrase, only the User Key. | out of scope | Client only. |
| LCP-7.4-1 | LCP §7.4 | 955, 957 | Client | MUST | Validate the signature and Provider Certificate as section 5.5 defines. | out of scope | Client only. validation: signature, certificate path, revocation, dates. |
| LCP-7.4-2 | LCP §7.4 | 955, 959 | Client | MUST | Update the Certificate Revocation List regularly. | out of scope | Client only. validation: revocation. |
| LCP-7.4-3 | LCP §7.4 | 961, 963 | Client | SHOULD | Be able to update the Root Certificate. | out of scope | Client only. |
| LCP-7.4-4 | LCP §7.4 | 965, 967 | Client | MAY | Open a Publication even if the reading system's own Root Certificate is deprecated. | out of scope | Client only. |
| LCP-7.4-5 | LCP §7.4 | 969, 971 | Client | MUST NOT | Do not open a Publication with an invalid signature or Provider Certificate. | out of scope | Client only. validation: signature, certificate path, revocation, dates. |
| LCP-7.4-6 | LCP §7.4 | 969, 973 | Client | MUST NOT | Do not block the User when the network or the Certificate Revocation List is unreachable. | out of scope | Client only. |
| LCP-7.5-1 | LCP §7.5 | 977, 979 | Client | MUST | Respect all rights limitations in the License Document. | out of scope | Client only. validation: dates (`rights/start`, `rights/end`). |
| LCP-7.5-2 | LCP §7.5 | 981, 983 | Client | MAY | Delete a Protected Publication whose license has expired. | out of scope | Client only. |
| LCP-7.5-3 | LCP §7.5 | 985, 987 | Client | MUST NOT | Do not store unencrypted Publication Resources. | out of scope | Client only. |
| LCP-schema-1 | license.schema.json | - | Document | Stated | A License Document validates against the published license schema. | required | LCP Appendix A names this schema for validating a license. |
| LCP-schema-2 | license.schema.json | - | Document | Stated | `issued`, `updated`, `rights/start` and `rights/end` have the JSON Schema `date-time` format. | required | That format is RFC 3339 §5.6 (JSON Schema draft-07 validation §7.3.1), narrower than the ISO 8601 of §3.3 and §3.6. |
| LCP-schema-3 | license.schema.json | - | Document | Stated | `links` is a JSON array of Link Objects. | required | The prose of §3.5 calls it an object. |
| LCP-schema-4 | license.schema.json | - | Document | Stated | No two Link Objects in `links` are identical (`uniqueItems`). | required |  |
| LCP-schema-5 | license.schema.json | - | Document | Stated | `encryption/user_key` has no members beyond `algorithm`, `key_check` and `text_hint`. | required | `additionalProperties` is false. §7.2 tells reading systems to ignore pairs they do not understand. |
| LCP-schema-6 | license.schema.json | - | Document | Stated | `signature` has no members beyond `algorithm`, `certificate` and `value`. | required | `additionalProperties` is false. §7.2 tells reading systems to ignore pairs they do not understand. |
| LCP-schema-7 | license.schema.json | - | Document | Stated | `rights/print` and `rights/copy` are integers of at least 0. | required | Contradicts LCP-3.6-8. |
| LCP-schema-8 | license.schema.json | - | Document | Stated | At least one `hint` link has an `href` in `uri` format (the schema's `contains`), so a URI Template alone does not satisfy it. | required | §3.5 allows a URI Template in any `href`. Every link also falls under LCP-schema-11. |
| LCP-schema-9 | license.schema.json | - | Document | Stated | At least one `publication` link has an `href` in `uri` format (the schema's `contains`), so a URI Template alone does not satisfy it. | required | §3.5 allows a URI Template in any `href`. Every link also falls under LCP-schema-11. |
| LCP-schema-10 | link.schema.json | - | Document | MAY | `rel` may be one string or an array of strings. | optional | Also applies to Status Document links. |
| LCP-schema-11 | link.schema.json | - | Document | Stated | A link's `href` is in `uri-template` format when `templated` is true, and otherwise in `uri` format. | required | A `uri` has a scheme, so a relative reference fails (JSON Schema draft-07 validation §7.3.5). Also applies to Status Document links. |
| LCP-schema-12 | link.schema.json | - | Document | Stated | A link's `profile`, when present, is in `uri` format. | required | The format of the URI of LCP-3.5-7 and LSD-2.5-7. Also applies to Status Document links. |
| LSD-2.1-1 | LSD §2.1 | 125, 127 | Document | MUST | A Status Document meets the conformance constraints of JSON documents. | required |  |
| LSD-2.1-2 | LSD §2.1 | 125, 128 | Document | MUST | A Status Document parses as a single JSON object. | required |  |
| LSD-2.1-3 | LSD §2.1 | 125, 129 | Document | MUST | A Status Document is encoded in UTF-8. | required |  |
| LSD-2.1-4 | LSD §2.1 | 131 | Provider | MUST NOT | Access to a Status Document requires no authentication. | required |  |
| LSD-2.1-5 | LSD §2.1 | 133 | Provider | SHOULD NOT | Do not serve a Status Document over an insecure connection. | optional |  |
| LSD-2.1-6 | LSD §2.1 | 135 | Document | Stated | The media type of a Status Document is `application/vnd.readium.license.status.v1.0+json`. | required |  |
| LSD-2.1-7 | LSD §2.1 | 135 | Provider | MUST | HTTP servers set `Content-Type` to the Status Document media type. | required |  |
| LSD-2.2-1 | LSD §2.2 | 139, 143 | Document | MUST | The Status Document has `id`, the unique identifier of its License Document. | required |  |
| LSD-2.2-2 | LSD §2.2 | 139, 144 | Document | MUST | The Status Document has `status`, the current status of the license. | required |  |
| LSD-2.2-3 | LSD §2.2 | 139, 145 | Document | MUST | The Status Document has `message`, text for the User about the current status. | required |  |
| LSD-2.2-4 | LSD §2.2 | 147 | Provider | SHOULD | Localize `message` according to the request's `Accept-Language` header. | optional |  |
| LSD-2.3-1 | LSD §2.3 | 151-161 | Document | Stated | `status` is one of `ready`, `active`, `revoked`, `returned`, `cancelled`, `expired`. | required |  |
| LSD-2.3-2 | LSD §2.3 | 156 | Provider | Stated | `ready`: the License Document is available and the User has not yet accessed it or the Status Document. | required | The text says and/or. |
| LSD-2.3-3 | LSD §2.3 | 157 | Provider | Stated | `active`: the license is active and a device is registered for it. | required |  |
| LSD-2.3-4 | LSD §2.3 | 157 | Provider | Stated | `active` is the default when the License Document has no registration link or registration mechanism. | required | §3.3 puts the `register` link in the Status Document, not in the License Document. |
| LSD-2.3-5 | LSD §2.3 | 158 | Provider | Stated | `revoked`: the Issuer has invalidated the license. | required |  |
| LSD-2.3-6 | LSD §2.3 | 159 | Provider | Stated | `returned`: the User has invalidated the license. | required |  |
| LSD-2.3-7 | LSD §2.3 | 160 | Provider | Stated | `cancelled`: the license was cancelled before activation. | required | §3.4 also gives this status to a User's return of a `ready` license. |
| LSD-2.3-8 | LSD §2.3 | 161 | Provider | Stated | `expired`: the license has expired. | required |  |
| LSD-2.4-1 | LSD §2.4 | 165, 169 | Document | MUST | `updated/license` is the ISO 8601 time the License Document was last updated. | required |  |
| LSD-2.4-2 | LSD §2.4 | 165, 170 | Document | MUST | `updated/status` is the ISO 8601 time the Status Document was last updated. | required |  |
| LSD-2.5-1 | LSD §2.5 | 174 | Document | MUST | The Status Document has `links`, an array of Link Objects. | required |  |
| LSD-2.5-2 | LSD §2.5 | 178 | Document | Stated | Each Link Object has `href`, a URI or URI Template. | required | Table: Required, Yes. Line 174 says an object may contain these keys. |
| LSD-2.5-3 | LSD §2.5 | 179 | Document | Stated | Each Link Object has `rel`: well-known relation values, or URIs for extensions. | required | Table: Required, Yes. Line 174 says an object may contain these keys. |
| LSD-2.5-4 | LSD §2.5 | 180 | Document | MAY | A Link Object may have `title`. | optional |  |
| LSD-2.5-5 | LSD §2.5 | 181 | Document | SHOULD | A Link Object has `type`, the expected media type of the resource. | optional | Table: not required, highly recommended. |
| LSD-2.5-6 | LSD §2.5 | 182 | Document | MAY | A Link Object may have `templated`; default false. | optional |  |
| LSD-2.5-7 | LSD §2.5 | 183 | Document | MAY | A Link Object may have `profile`, a URI identifying the external resource. | optional |  |
| LSD-2.5-8 | LSD §2.5 | 186, 190 | Document | MUST | `links` has at least one link with relation `license`, the location of the License Document. | required |  |
| LSD-2.5-9 | LSD §2.5 | 190 | Document | Stated | The `license` link is not templated. | required |  |
| LSD-2.5-10 | LSD §2.5 | 190 | Provider | Stated | The License Document is fetched from the `license` link with GET. | required |  |
| LSD-2.6-1 | LSD §2.6 | 195 | Document | MAY | The Status Document may list possible changes to the license in `potential_rights`. | optional |  |
| LSD-2.6-2 | LSD §2.6 | 197-201 | Document | MAY | `potential_rights/end` gives an ISO 8601 time at which the license ends. | optional |  |
| LSD-2.7-1 | LSD §2.7 | 205 | Document | MAY | The Status Document may list events about changes in license status. | optional |  |
| LSD-2.7-2 | LSD §2.7 | 205 | Document | Stated | The event list is ordered. | required | No ordering key is stated. The prose says list and object (lines 205, 207); status.schema.json says array. |
| LSD-2.7-3 | LSD §2.7 | 209, 211 | Document | Stated | An event has `type`, the kind of event. | required | status.schema.json requires no event key. |
| LSD-2.7-4 | LSD §2.7 | 209, 212 | Document | Stated | An event has `name`, the client name given during the interaction. | required | status.schema.json requires no event key. |
| LSD-2.7-5 | LSD §2.7 | 209, 213 | Document | Stated | An event has `id`, the client identifier given during the interaction. | required | status.schema.json requires no event key. |
| LSD-2.7-6 | LSD §2.7 | 209, 214 | Document | Stated | An event has `timestamp`, the ISO 8601 time it occurred. | required | status.schema.json requires no event key. |
| LSD-2.7-7 | LSD §2.7 | 217-225 | Document | Stated | Event `type` is `register`, `renew`, `return`, `revoke` or `cancel`, naming the event that occurred. | required |  |
| LSD-3-1 | LSD §3 | 229 | Provider | Stated | Interactions are offered through the Status Document's `links`. | required |  |
| LSD-3.1-1 | LSD §3.1 | 233 | Provider | MUST | Report errors as Problem Details JSON objects (RFC 7807). | required | Keyword not tagged. RFC 7807 §3 identifies the format with the media type `application/problem+json`, which LSD does not name. Inference: error responses use it. OBS-18: the observed server sends `application/json`. |
| LSD-3.1-2 | LSD §3.1 | 233, 235 | Provider | MUST | A Problem Details object has `title` and `type`. | required |  |
| LSD-3.1-3 | LSD §3.1 | 236 | Provider | SHOULD | Localize `title` and `detail` according to `Accept-Language`. | optional |  |
| LSD-3.1-4 | LSD §3.1 | 238 | Provider | Stated | A failed interaction returns one of the failure types listed for that interaction. | required |  |
| LSD-3.2-1 | LSD §3.2 | 242 | Client | SHOULD | Retrieve the Status Document regularly to update the License Document. | out of scope | Client only. |
| LSD-3.2-2 | LSD §3.2 | 244 | Client | MUST | If `updated/license` is later than the local License Document's timestamp, download the License Document again and replace the copy. | out of scope | Client only. The text does not say whether the local timestamp is `issued` or `updated`. |
| LSD-3.2-3 | LSD §3.2 | 246 | Client | MUST | With several `license` links, choose one by its `profile`. | out of scope | Client only. Line 246 says link order does not matter; the Profile Upgrade note says legacy clients take the first (NOTE-PU-1). Inference: a server that offers several needs `profile` on each. |
| LSD-3.2-4 | LSD §3.2 | 246 | Client | MUST | The chosen link has the highest profile the client can handle. | out of scope | Client only. No order between profile URIs is defined. |
| LSD-3.2-5 | LSD §3.2 | 248 | Client | MUST | With no usable profile, treat no updated license as available. | out of scope | Client only. |
| LSD-3.2-6 | LSD §3.2 | 250 | Client | Stated | Where `status` contradicts the up-to-date License Document, the License Document wins. | out of scope | Client only. |
| LSD-3.2-7 | LSD §3.2 | 252 | Client | MUST NOT | Do not block access to the Publication when the Status Document or network is unavailable. | out of scope | Client only. |
| LSD-3.3-1 | LSD §3.3 | 260 | Client | MUST | Try to register through the Status Document link when first opening a license. | out of scope | Client only. |
| LSD-3.3-2 | LSD §3.3 | 261 | Client | MUST NOT | Do not block access to the Publication if registration fails. | out of scope | Client only. |
| LSD-3.3-3 | LSD §3.3 | 262 | Client | MUST | Try to register again if the first attempt failed. | out of scope | Client only. |
| LSD-3.3-4 | LSD §3.3 | 264 | Client | MUST | Always send the same unique identifier for a device, whatever the Status Document. | out of scope | Client only. |
| LSD-3.3-5 | LSD §3.3 | 264 | Client | SHOULD | Use the same identifier and name in later interactions with a provider. | out of scope | Client only. |
| LSD-3.3-6 | LSD §3.3 | 264 | Client | SHOULD | Consider User privacy when generating the identifier. | out of scope | Client only. |
| LSD-3.3-7 | LSD §3.3 | 264 | Client | MAY | Generate a different identifier for each provider. | out of scope | Client only. |
| LSD-3.3-8 | LSD §3.3 | 266 | Provider | SHOULD | A provider that uses registration to monitor abuse guards against forged registrations. | optional |  |
| LSD-3.3-9 | LSD §3.3 | 270 | Document | MAY | The Status Document may offer a `register` link. | optional | Table: Required, No. |
| LSD-3.3-10 | LSD §3.3 | 270 | Document | Stated | The `register` link is templated. | required |  |
| LSD-3.3-11 | LSD §3.3 | 270 | Provider | Stated | Registration is a POST request. | required |  |
| LSD-3.3-12 | LSD §3.3 | 275 | Provider | Stated | Registration takes `id`, a unique device identifier, as a required parameter. | required |  |
| LSD-3.3-13 | LSD §3.3 | 276 | Provider | Stated | Registration takes `name`, a human-readable device name, as a required parameter. | required |  |
| LSD-3.3-14 | LSD §3.3 | 275 | Client | Stated | Send `id` when registering. | out of scope | Client only. |
| LSD-3.3-15 | LSD §3.3 | 276 | Client | Stated | Send `name` when registering. | out of scope | Client only. |
| LSD-3.3-16 | LSD §3.3 | 282 | Provider | Stated | Register the device named by `id` and return the updated Status Document with HTTP 200. | required |  |
| LSD-3.3-17 | LSD §3.3 | 282 | Provider | MUST | Registration updates `updated/status`. | required |  |
| LSD-3.3-18 | LSD §3.3 | 282 | Provider | MUST | Registration changes status `ready` to `active`. | required |  |
| LSD-3.3-19 | LSD §3.3 | 282 | Provider | MAY | Registration adds an event. | optional |  |
| LSD-3.3-20 | LSD §3.3 | 282 | Client | MUST NOT | Do not register the device again after success. | out of scope | Client only. |
| LSD-3.3-21 | LSD §3.3 | 288 | Provider | Stated | Registration failure: type `http://readium.org/license-status-document/error/registration`, HTTP 400, title `Your device could not be registered properly.` | required |  |
| LSD-3.3-22 | LSD §3.3 | 289 | Provider | Stated | Registration server error: type `http://readium.org/license-status-document/error/server`, HTTP 5xx, title `An unexpected error has occurred.` | required |  |
| LSD-3.4-1 | LSD §3.4 | 310 | Client | SHOULD | Retry a failed return later, without necessarily asking the User again. | out of scope | Client only. |
| LSD-3.4-2 | LSD §3.4 | 314 | Document | MAY | The Status Document may offer a `return` link. | optional | Table: Required, No. |
| LSD-3.4-3 | LSD §3.4 | 314 | Document | Stated | The `return` link is templated. | required |  |
| LSD-3.4-4 | LSD §3.4 | 314 | Provider | Stated | Return is a PUT request. | required |  |
| LSD-3.4-5 | LSD §3.4 | 319 | Provider | Stated | Accept a return request with or without `id`, the device identifier. | required | Table: Required, No. Inference: the client may leave it out, so the server accepts the request without it. OBS-25: the observed server refuses a return without it. |
| LSD-3.4-6 | LSD §3.4 | 320 | Provider | Stated | Accept a return request with or without `name`, the device name. | required | Table: Required, No. Inference: the client may leave it out, so the server accepts the request without it. OBS-25: the observed server refuses a return without it. |
| LSD-3.4-7 | LSD §3.4 | 326 | Provider | MUST | Return sets the license `end` to the current date and time, so the license expires. | required |  |
| LSD-3.4-8 | LSD §3.4 | 326 | Provider | MUST | Return responds with the updated Status Document and HTTP 200. | required |  |
| LSD-3.4-9 | LSD §3.4 | 326 | Provider | MUST | Return changes status `active` to `returned`. | required |  |
| LSD-3.4-10 | LSD §3.4 | 326 | Provider | MUST | Return changes status `ready` to `cancelled`. | required |  |
| LSD-3.4-11 | LSD §3.4 | 326 | Provider | MUST | Return updates both `updated/license` and `updated/status`. | required |  |
| LSD-3.4-12 | LSD §3.4 | 326 | Provider | MAY | Return adds an event. | optional |  |
| LSD-3.4-13 | LSD §3.4 | 326 | Client | MUST | Process the updated Status Document after a return. | out of scope | Client only. |
| LSD-3.4-14 | LSD §3.4 | 326 | Client | MUST | Download the updated License Document after a return. | out of scope | Client only. |
| LSD-3.4-15 | LSD §3.4 | 326 | Client | MUST NOT | Do not let the User open the Publication after a return. | out of scope | Client only. |
| LSD-3.4-16 | LSD §3.4 | 326 | Client | SHOULD NOT | Do not attempt to return the license again. | out of scope | Client only. |
| LSD-3.4-17 | LSD §3.4 | 333 | Provider | Stated | Return failure: type `http://readium.org/license-status-document/error/return`, HTTP 400, title `Your publication could not be returned properly.` | required |  |
| LSD-3.4-18 | LSD §3.4 | 334 | Provider | Stated | Already returned: type `http://readium.org/license-status-document/error/return/already`, HTTP 403, title `Your publication has already been returned before.` | required |  |
| LSD-3.4-19 | LSD §3.4 | 335 | Provider | Stated | Already expired: type `http://readium.org/license-status-document/error/return/expired`, HTTP 403, title `Your publication has already expired.` | required |  |
| LSD-3.4-20 | LSD §3.4 | 336 | Provider | Stated | Return server error: type `http://readium.org/license-status-document/error/server`, HTTP 5xx, title `An unexpected error has occurred.` | required |  |
| LSD-3.5-1 | LSD §3.5 | 360 | Document | MAY | The Status Document may offer a `renew` link that extends the license expiry date. | optional | Table: Required, No. |
| LSD-3.5-2 | LSD §3.5 | 367 | Provider | Stated | A programmatic `renew` link takes PUT and returns a Status Document, with the Status Document media type. | required | Applies to this kind of renewal (line 363). |
| LSD-3.5-3 | LSD §3.5 | 367 | Document | Stated | A programmatic `renew` link is templated. | required | Applies to this kind of renewal (line 363). |
| LSD-3.5-4 | LSD §3.5 | 368 | Provider | Stated | An interactive `renew` link takes GET and returns an HTML page, with media type `text/html`. | required | Applies to this kind of renewal (line 363). |
| LSD-3.5-5 | LSD §3.5 | 368 | Document | Stated | An interactive `renew` link is not templated. | required | Applies to this kind of renewal (line 363). |
| LSD-3.5-6 | LSD §3.5 | 368 | Provider | SHOULD | The interactions on the HTML page end by extending the license term. | optional |  |
| LSD-3.5-7 | LSD §3.5 | 371, 375 | Provider | Stated | Accept a programmatic renew request with or without `id`, the device identifier. | required | Table: Required, No. Inference: the client may leave it out, so the server accepts the request without it. OBS-23: the observed server refuses a renew without it. |
| LSD-3.5-8 | LSD §3.5 | 371, 376 | Provider | Stated | Accept a programmatic renew request with or without `name`, the device name. | required | Table: Required, No. Inference: the client may leave it out, so the server accepts the request without it. OBS-23: the observed server refuses a renew without it. |
| LSD-3.5-9 | LSD §3.5 | 371, 377 | Provider | Stated | Accept a programmatic renew request with or without `end`, the new ISO 8601 expiry date. | required | Table: Required, No. Inference: the client may leave it out, so the server accepts the request without it. OBS-22: the observed server accepts a renew without it. |
| LSD-3.5-10 | LSD §3.5 | 383 | Provider | MUST | A renewal updates the license `end`. | required |  |
| LSD-3.5-11 | LSD §3.5 | 383 | Provider | MAY | The new `end` is the requested date, or results from an extension period the server controls. | optional |  |
| LSD-3.5-12 | LSD §3.5 | 383 | Provider | MUST | A renewal responds with the updated Status Document and HTTP 200. | required |  |
| LSD-3.5-13 | LSD §3.5 | 383 | Provider | MUST | A renewal updates both `updated/license` and `updated/status`. | required |  |
| LSD-3.5-14 | LSD §3.5 | 383 | Provider | MAY | A renewal adds an event. | optional |  |
| LSD-3.5-15 | LSD §3.5 | 383 | Client | MUST | Process the updated Status Document after a renewal. | out of scope | Client only. |
| LSD-3.5-16 | LSD §3.5 | 383 | Client | MUST | Download the updated License Document after a renewal. | out of scope | Client only. |
| LSD-3.5-17 | LSD §3.5 | 383 | Client | MAY | Attempt to renew again later. | out of scope | Client only. |
| LSD-3.5-18 | LSD §3.5 | 389 | Provider | Stated | Renew failure: type `http://readium.org/license-status-document/error/renew`, HTTP 4xx, title `Your publication could not be renewed properly.` | required | No single status code is given. |
| LSD-3.5-19 | LSD §3.5 | 390 | Provider | Stated | Wrong period: type `http://readium.org/license-status-document/error/renew/date`, HTTP 403, title `Incorrect renewal period, your publication could not be renewed.` | required |  |
| LSD-3.5-20 | LSD §3.5 | 391 | Provider | Stated | Renew server error: type `http://readium.org/license-status-document/error/server`, HTTP 5xx, title `An unexpected error has occurred.` | required |  |
| LSD-4.2-1 | LSD §4.2 | 437 | Document | MAY | A License Document may link to its Status Document with relation `status`. | optional | Table: Required, No. |
| LSD-4.2-2 | LSD §4.2 | 439 | Client | MUST | Without a `status` link, process the License Document by the core LCP specification. | out of scope | Client only. |
| LSD-4.2-3 | LSD §4.2 | 441 | Client | MUST | With a `status` link, process the Status Document by the rules of LSD section 3. | out of scope | Client only. |
| LSD-4.2-4 | LSD §4.2 | 443 | Provider | MUST | The resource at the `status` link is a valid Status Document. | required |  |
| LSD-schema-1 | status.schema.json | - | Document | Stated | A Status Document validates against the published status schema. | required | LSD Appendix A names this schema for validating a status document. |
| LSD-schema-2 | status.schema.json | - | Document | Stated | `updated/license`, `updated/status`, `potential_rights/end` and event `timestamp` have the JSON Schema `date-time` format. | required | RFC 3339 §5.6, narrower than the ISO 8601 of the prose. See LCP-schema-2. |
| LSD-schema-3 | status.schema.json | - | Document | Stated | No two Link Objects in `links` are identical (`uniqueItems`). | required |  |
| PDF-1 | LCP-PDF | 13 | Document | Stated | An LCP for PDF package follows the packaging requirements of the Readium Web Publication Manifest PDF Profile. | required |  |
| PDF-2 | LCP-PDF | 14-15 | Document | MUST | The package uses the `.lcpdf` extension. | required |  |
| PDF-3 | LCP-PDF | 14, 16 | Document | MUST | The package uses the `application/pdf+lcp` media type. | required |  |
| PDF-4 | LCP-PDF | 17 | Document | MUST | An embedded License Document is at `license.lcpl`. | required | Differs from LCP-3.2-5, the EPUB location. |
| PDF-5 | LCP-PDF | 18 | Document | MUST | The manifest `metadata` has `numberOfPages`. | required | Reading systems use it for progression. |
| PDF-6 | LCP-PDF | 19 | Document | SHOULD | The manifest `resources` references a cover. | optional |  |
| PDF-7 | LCP-PDF | 19 | Document | MUST NOT | A cover, if present, is not encrypted. | required |  |
| PDF-8 | LCP-PDF | 20 | Document | MUST NOT | The encrypted PDF in `readingOrder` is not compressed in the package. | required | Open question: whether this also forbids Deflate before encryption. |
| PDF-9 | LCP-PDF | 21 | Document | MUST | The PDF document has `type` `application/pdf`. | required |  |
| PDF-10 | LCP-PDF | 22 | Document | SHOULD | The PDF document has `size`, its bytes before compression and encryption. | optional | Speaks of the size before compression, although PDF-8 forbids compressing the PDF in the package. |
| PDF-11 | LCP-PDF | 23 | Document | MUST | The PDF document's `properties` has `encrypted`. | required |  |
| PDF-12 | LCP-PDF | 23-24 | Document | MUST | `encrypted/scheme` is `http://readium.org/2014/01/lcp`. | required |  |
| PDF-13 | LCP-PDF | 23, 25 | Document | MUST | `encrypted/algorithm` names the algorithm applied, currently `http://www.w3.org/2001/04/xmlenc#aes256-cbc`. | required | The note fixes one current value, while LCP §6.2 lets each profile name its resource algorithm. |
| PDF-14 | lcpdf.schema.json | - | Document | Stated | The manifest validates against the LCP for PDF schema. | required | LCP-PDF names this schema for validating a manifest. |
| PDF-15 | lcpdf.schema.json | - | Document | Stated | The manifest also validates against the Readium Web Publication Manifest publication schema, which requires `metadata` and `readingOrder`. | required |  |
| PDF-16 | lcpdf.schema.json | - | Document | Stated | A `type` on any `readingOrder` item is `application/pdf`. | required | The schema description says one or more PDF documents; the prose speaks of one encrypted PDF. |
| NOTE-KR-1 | Key Retrieval note | - | Provider | MAY | Send an authenticated User's hashed passphrase with the license link in OPDS, so the reading app need not prompt. | optional | The note requires authentication for such an entry (line 191). OPDS 1 text says hex (line 202) but its sample is Base64 (line 212); OPDS 2 says Base64 (line 222). |
| NOTE-KR-2 | Key Retrieval note | - | Provider | MAY | Link from the License Document to an OPDS Publication that gives the hashed passphrase after the User authenticates. | optional | Link relation `http://opds-spec.org/acquisition`, type `application/opds-publication+json`. The note's sample (line 267) puts `user_key` outside `encryption`, unlike LCP §3.4. |
| NOTE-PU-1 | Profile Upgrade note | - | Provider | MAY | Advertise in the Status Document one `license` link per supported Encryption Profile, each with `profile`, the legacy one first. | optional | The note says order matters to legacy clients (line 258); LSD §3.2 says it does not. The note says servers that support a new profile must keep serving clients of the legacy one, at least for a reasonable transitional phase (line 21). |
| NOTE-PU-2 | Profile Upgrade note | - | Provider | MAY | Serve a license in each supported profile at its own URL, keeping the encrypted publication and Content Key. | optional | The note words the extra routes as must (line 252), within an optional mechanism. |

## Server features and extensions

| ID | Source | Lines | Applies to | Level | Requirement | Class | Notes |
| --- | --- | --- | --- | --- | --- | --- | --- |
| SRV-1 | OBS-30 | - | Provider | - | A provider route receives each newly encrypted publication from the encryption tool, with its Content Key in clear. | existing-server behaviour | Not proposed: publications are added through our admin API (ARCH-7), and the Content Key stays in the server. |
| SRV-2 | OBS-7 | - | Provider | - | Licence generation takes the User Key from the provider as hex `pass_hash`, in either case; the passphrase never reaches the server. | existing-server behaviour | Proposed in substance: our admin API takes a 32-byte User Key (ARCH-5). The observed server also accepts 16 bytes, which we refuse (AMB-CRY-8). |
| SRV-3 | OBS-29 | - | Provider | - | A fresh licence is built by the provider's gateway calling the server again with the user data and `pass_hash`; the `license` link points to that gateway. | existing-server behaviour | Option (c) of ARCH-4 and option (b) of ARCH-6; the proposal recommends otherwise. |
| SRV-4 | OBS-29 | - | Provider | - | A fresh licence re-encrypts `content_key` and `key_check` with new IVs. | existing-server behaviour | Not required by LCP; ARCH-4 option (a) reuses the first values. |
| SRV-5 | OBS-26 | - | Provider | - | An authenticated revoke route sets `cancelled` on a never-registered licence and `revoked` on a registered one, and moves the end to the revocation time. | existing-server behaviour | Proposed as separate revoke and cancel operations of our admin API (AMB-LSD-9). |
| SRV-6 | OBS-22 | - | Provider | - | A renewal without `end` sets the end to now plus a configured default period, which can shorten a loan. | existing-server behaviour | Not proposed: AMB-LSD-5 recommends adding the period to the current end. |
| SRV-7 | OBS-23 | - | Provider | - | A renewal beyond a configured maximum is capped at the maximum without error. | existing-server behaviour | Depends on AMB-LSD-6. |
| SRV-8 | OBS-28 | - | Provider | - | `potential_rights.end` is the first end plus a configured maximum, fixed through renewals. | existing-server behaviour | Depends on AMB-LSD-4. That §2.6 means how far a licence may be extended is the observation document's reading, not the specification's words. |
| SRV-9 | OBS-21 | - | Provider | - | A repeated registration of the same device adds no event; device `id` and `name` of 300 characters are refused. | existing-server behaviour | Proposed: one registration per licence and device (Storage). A length limit is proposed; its value is ours. |
| SRV-10 | OBS-20 | - | Provider | - | Revoke and cancel events carry `system` and `admin` as the client `name` and `id`. | existing-server behaviour | Not proposed: LSD-2.7-4 and LSD-2.7-5 describe the client of an interaction. |
| SRV-11 | OBS-24 | - | Provider | - | Renewal of an expired loan is accepted and the licence becomes `active` again, with a configuration switch documented to refuse it by default. | existing-server behaviour | Depends on AMB-LSD-7. |
| SRV-12 | OBS-12 | - | Provider | - | The PDF cover is a rendering of the first page. | existing-server behaviour | Not proposed: a cover only when the operator supplies one (publication analysis, Decisions). |
| SRV-13 | OBS-31 | - | Provider | - | The Content Key is stored in clear; device identifiers and names are stored; the passphrase, User Key, hint and user name and e-mail are not. | existing-server behaviour | ARCH-3 and ARCH-10. |
| SRV-14 | OBS-30 | - | Provider | - | A health route answers without authentication. | existing-server behaviour | Proposed as EXT-9. |
| SRV-15 | OBS-30 | - | Provider | - | Provider routes use HTTP Basic authentication. | existing-server behaviour | One option of ARCH-8. |
| SRV-16 | OBS-2 | - | Provider | - | Licence creation with `?link=true` answers `303` to the fresh-licence link. | existing-server behaviour | Not proposed. |
| SRV-17 | OBS-30 | - | Provider | - | A licence information route returns the stored record. | existing-server behaviour | Proposed in substance as EXT-4. |
| SRV-18 | OBS-32 | - | Provider | - | The production library is linked at build time, as a static archive through cgo, under a build tag. | existing-server behaviour | ARCH-2 option (a) is the nearest equivalent. |
| EXT-1 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Admin API: add, get, list and withdraw publications; the server encrypts. | proposed extension | ARCH-7. |
| EXT-2 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Admin API: issue a purchase or a loan, returning the signed licence. | proposed extension | ARCH-5, ARCH-14. |
| EXT-3 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Admin API: renew, return, revoke and cancel a licence. | proposed extension | AMB-LSD-9; revoke and cancel have no request in LSD. |
| EXT-4 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Admin API: get a licence record, its current document and its Status Document with the device list. | proposed extension | ARCH-10 for the device list. |
| EXT-5 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Problem Details for admin API errors, with our own `type` URIs. | proposed extension | Mirrors LSD-3.1-1 on the reader-facing side. |
| EXT-6 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Fresh licence served by our server at a public, unguessable URL, rendered from the stored record. | proposed extension | ARCH-4, ARCH-6. |
| EXT-7 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Content Keys encrypted at rest under a key-encryption key. | proposed extension | ARCH-3. |
| EXT-8 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Several signing credentials with their validity, chosen per licence, checked at start, with expiry warnings. | proposed extension | AMB-CRY-5, ARCH-12. |
| EXT-9 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Health and readiness routes. | proposed extension | Readiness covers database, file store and credentials. |
| EXT-10 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Rate limits and a registration cap per licence on the unauthenticated LSD routes. | proposed extension | AMB-LSD-13; LSD-3.3-8. |
| EXT-11 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | CLI: `encrypt`, `inspect`, `verify`, `key check`, `db migrate`, and the admin operations. | proposed extension | Same service as the API. |
| EXT-12 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Licence verification by our tools, against a given root, CRL and time. | proposed extension | ARCH-11. |
| EXT-13 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Profile registry; experimental profiles off by default and offered only as an additional `license` link after the legacy one. | proposed extension | ARCH-13; NOTE-PU-1. |
| EXT-14 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Retention and purge of device data and user data of ended licences. | proposed extension | ARCH-10. |
| EXT-15 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | OpenAPI document of the HTTP API, generated from the code. | proposed extension | `AGENTS.md`, Testing. |
| EXT-16 | [architecture proposal](../architecture/architecture-proposal.md) | - | Provider | - | Operator limits on publication size, entry count and inflated size. | proposed extension | Publication analysis, Hostile input. |

## Decisions for the product owner

- Every `EXT-` row is a proposal; the choices it depends on (`ARCH-` and `AMB-` IDs in its `Notes`) are listed in the [architecture proposal](../architecture/architecture-proposal.md).

## Sources

All read on 2026-12-25.

| Source | URL | Version or commit | Licence |
| --- | --- | --- | --- |
| LCP 1.0 | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md | Revision 5, commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| LSD 1.0 | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md | Revision 5, commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| LCP for PDF 1.0 | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-for-pdf.md | Revision 2, commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| Automatic Key Retrieval 1.0 | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-key-retrieval.md | Revision 3, commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| Profile Upgrade 1.0 | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md | Revision 1, commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| License schema | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/license.schema.json | commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| Link schema | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/link.schema.json | commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| Status schema | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/status.schema.json | commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| LCP for PDF schema | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/lcpdf.schema.json | commit `812dd91` | BSD-3-Clause, repository `LICENSE` |
| RFC 4627, JSON | https://www.rfc-editor.org/rfc/rfc4627.txt | July 2006 | The Internet Society (2006), BCP 78 |
| RFC 7807, Problem Details | https://www.rfc-editor.org/rfc/rfc7807 | March 2016 | IETF Trust, BCP 78 |
| JSON Schema Validation, draft-07 | https://json-schema.org/draft-07/draft-handrews-json-schema-validation-01 | draft-handrews-json-schema-validation-01 | IETF Trust Legal Provisions |
| Readium Web Publication Manifest publication schema | https://readium.org/webpub-manifest/schema/publication.schema.json | as served, unversioned | not stated in the file |
| Observation of EDRLab's LCP Server 2.1.0 | [observed-lcp-server.md](observed-lcp-server.md) | this repository | MIT |
| Architecture proposal | [architecture-proposal.md](../architecture/architecture-proposal.md) | this repository | MIT |

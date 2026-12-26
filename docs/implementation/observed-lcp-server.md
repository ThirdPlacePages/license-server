# Observed behaviour of EDRLab's LCP Server 2.1.0

This document records what EDRLab's Go LCP Server (`lcpserver`, `lcpencrypt`, `lcpchecker`) does, observed by running it and checking its output with `openssl` and Python, not with the server's own code. It is observation only: a behaviour recorded here is not a requirement, and agreement with this server is not compatibility with any reading app.

Findings carry IDs `OBS-<n>`. Each gives what the specification says and what the server does. Ambiguities in the specifications are analysed, with their `AMB-` IDs, in the LCP, LSD, cryptography and publication analyses, which cite these findings.

No source file of the server was opened. Its behaviour was learned from its public documentation (`README.md`, `docs/`, `config-example.yaml`, `config/README.md`, `Dockerfile`, `compose.yaml`, `Makefile`, `go.mod`) and from experiment.

## Environment

| Item | Value |
|---|---|
| Server | [edrlab/lcp-server](https://github.com/edrlab/lcp-server), tag `v2.1.0`, commit `27d193dcf5d51d2e9a61073d708ec7cfac1c2db4`, BSD 3-Clause |
| Build image | `golang:1.24-trixie` (the `Dockerfile` names Go 1.24), `go1.24.13 linux/arm64`, with `gcc`, `libc6-dev`, `libmupdf-dev` as in the `Dockerfile` |
| Build | default build (no build tag), `CGO_ENABLED=1`, which selects SQLite; source mounted read-only |
| Runtime image | `debian:trixie-slim` with `mupdf-tools`, `python3`, `python3-cryptography`, `openssl`, `sqlite3`, `curl` |
| Host | macOS on arm64, Docker; all containers on a private Docker network, one port published on `127.0.0.1` |
| Certificate | the EDRLab test certificate and key shipped in the server's `config/` folder, used in place |
| Specifications | [readium/lcp-specs](https://github.com/readium/lcp-specs) commit `812dd91d6b90087e657a5c94d04e6f16abd8873b`: LCP 1.0 Revision 5, LSD 1.0 Revision 5, LCP for PDF 1.0 Revision 2 |
| Date | 2026-12-25 |

### Configuration used

| Setting | Value |
|---|---|
| `dsn` | `sqlite3:///db/lcp.db` (see OBS-1) |
| `public_base_url` | `http://tpp-obs-server:8989` |
| `license.provider` | `https://provider.example` |
| `license.profile` | `http://readium.org/lcp/basic-profile` |
| `license.hint_link` | `https://provider.example/hint/{license_id}` |
| `status.fresh_license_link` | `http://tpp-obs-stub:8080/fresh/{license_id}`, a stub of ours that answers with the licence fetched from the provider API |
| `status.renew_max_days` | `40` |
| `status.renew_default_days` | `7` |
| `status.allow_renew_on_expired_licenses` | not set |
| `access.username`, `access.password` | `obsapi`, `<api-password>` |

The stub also serves the encrypted publications over HTTP inside the Docker network, so publication links resolve for `lcpchecker`.

## How to reproduce

The scripts are kept outside the repository, in the reference folder `work/02-observed-server/scripts/`. With `W` that folder and `SRC` the server checkout:

```bash
# 1. Build the three tools inside a Go 1.24 container, source read-only
docker run --rm --name tpp-obs-build -v "$SRC":/src:ro -v "$W/bin":/out \
  -e GOFLAGS=-buildvcs=false -e CGO_ENABLED=1 -w /src golang:1.24-trixie bash -c '
  apt-get update && apt-get install -y gcc libc6-dev libmupdf-dev
  export GOCACHE=/tmp/gocache
  go build -o /out/lcpserver ./cmd/lcpserver
  go build -o /out/lcpencrypt ./cmd/lcpencrypt
  go build -o /out/lcpchecker ./cmd/lcpchecker'

# 2. Start the server and the stub on a private network
docker network create tpp-obs-net
docker run -d --name tpp-obs-server --network tpp-obs-net -p 127.0.0.1:18989:8989 \
  -v "$W/bin":/app:ro -v "$SRC/config":/lcp/config:ro -v "$W/config":/config:ro \
  -v "$W/db":/db -v "$W/storage":/storage -e LCPSERVER_CONFIG=/config/lcpserver.yaml \
  tpp-obs-runtime /app/lcpserver
docker run -d --name tpp-obs-stub --network tpp-obs-net ... tpp-obs-runtime python3 -I /scripts/stub.py

# 3. Encrypt, notifying the server
docker run --rm --network tpp-obs-net ... tpp-obs-runtime /app/lcpencrypt \
  -input /input/obs-epub.epub -storage /storage -url http://tpp-obs-stub:8080/files \
  -lcpsv "http://obsapi:<api-password>@tpp-obs-server:8989" -verbose

# 4. Generate a licence
curl -u obsapi:<api-password> -H 'Content-Type: application/json' \
  -d '{"publication_id":"<publication-uuid>","user_id":"user-obs-1","pass_hash":"<user-key-hex>",
       "text_hint":"The obs passphrase","user_name":"Obs Reader","user_email":"reader@provider.example",
       "user_encrypted":["email"],"print":10,"copy":1000,
       "start":"2026-12-25T10:00:00Z","end":"2027-01-08T10:00:00Z"}' \
  http://tpp-obs-server:8989/licenses/

# 5. Check the signature of a licence (canonical form of OBS-13 and OBS-14)
openssl x509 -inform DER -in cert.der -pubkey -noout > pub.pem
openssl dgst -sha256 -verify pub.pem -signature sig.bin canonical.json

# 6. Run the checker
lcpchecker -verbose -level 4 -passphrase <passphrase> license.lcpl
```

`<user-key-hex>` is the SHA-256 of `<passphrase>`, in hex. The probes are scripts `05` to `17` in that folder; each writes its output to `work/02-observed-server/out/`.

### Test publications

Both were written by a script of ours; no third-party content.

| Publication | Content |
|---|---|
| EPUB 3 | `mimetype`, `META-INF/container.xml`, `OEBPS/package.opf`, navigation document `nav.xhtml` (`nav` property), `toc.ncx`, `images/cover.png` (`cover-image` property), `images/figure.png`, `css/style.css`, `text/chapter1.xhtml` and `text/chapter2.xhtml` (identical text) |
| PDF | a two-page PDF 1.4 with an information dictionary (title, author) |

## Behaviour by area

### Encryption tool

`lcpencrypt` encrypts the file, writes it to the storage folder named by its UUID, exports a cover image beside it, and notifies the server with `POST /publications/`. The notification, printed with `-verbose`, holds `uuid`, `title`, `authors`, `description`, `cover_url`, `encryption_key` (the content key, base64, in clear), `href`, `content_type`, `size` and `checksum` (lowercase hex SHA-256 of the encrypted file). See OBS-9 to OBS-12.

### Licence generation

`POST /licenses/` with HTTP Basic authentication returns `201` and the licence. Required request members are `publication_id` (or `alt_id`), `user_id`, `pass_hash` and `text_hint`; optional are `user_name`, `user_email`, `user_encrypted`, `start`, `end`, `print`, `copy`, `profile`. See OBS-2 to OBS-8.

### Status document

Public routes: `GET /status/{id}`, `POST /register/{id}`, `PUT /renew/{id}`, `PUT /return/{id}`. Provider route: `PUT /revoke/{id}`. See OBS-18 to OBS-28.

### Responses observed for the status interactions

Licence A is a loan (start yesterday, end in 14 days); B a loan no device registered; C a licence without dates; D and E loans revoked; F a loan that had expired five days before; G a registered loan probed with parameters left out; H a registered loan revoked before further registrations. Every response with a body had `Content-Type: application/json`; the `401` and `405` responses had an empty body and no `Content-Type`.

| Case | HTTP | Result |
|---|---|---|
| A: status before registration | 200 | `ready`; `updated.license` = `updated.status` = issue time with nanoseconds; `potential_rights.end` = end + 40 days; no `events` member |
| A: register device 1 | 200 | `active`; `updated.status` changed, to second precision; one `register` event |
| A: register device 1 again | 200 | unchanged, no new event |
| A: register device 2 | 200 | second `register` event |
| A: register without `id` and `name` | 400 | `about:blank`, "Invalid request", "missing required device identifier and name" |
| A: renew without `end` | 200 | end = now + 7 days, earlier than the previous end (OBS-22); `renew` event; `updated.license` changed |
| A: renew with `end` = now + 30 days | 200 | end set as requested |
| A: renew with `end` beyond the maximum | 200 | end set to the maximum (OBS-23) |
| A: renew with `end` earlier than the current end | 400 | `.../error/renew`, "Error extending a license", "the new end date is before the current end date" |
| A: renew with `end` in the past | 400 | `.../error/renew`, "the new end date is in the past" |
| A: renew with `end=not-a-date` or `end=2027-01-14` | 400 | `about:blank`, "invalid date end parameter" |
| A: return | 200 | `returned`; `potential_rights` gone; `return` event; end = return time |
| A: return again | 400 | `.../error/return`, "Error returning a license", "requesting a return on a non-active license is prohibited" |
| A: renew after return | 400 | `.../error/renew`, "requesting a renew on a non-active license is prohibited" |
| A: register a third device after return | 400 | `.../error/registration`, "Error registering a device", "registering a device on an license that is neither ready nor active is not allowed" |
| B: return, never registered | 400 | `.../error/return`, "requesting a return on a non-active license is prohibited" (OBS-25) |
| B: return without `id` and `name` | 400 | `about:blank`, "missing required device identifier and name" |
| C: register | 200 | `active`, no `potential_rights` |
| C: renew | 400 | `.../error/renew`, "requesting a renew on a license that has no end date" |
| C: return | 400 | `.../error/return`, "requesting a return on a license that has no end date" |
| D: revoke, never registered | 200 | `cancelled`; `cancel` event; end = revocation time |
| D: register after revoke | 400 | `.../error/registration` |
| E: revoke after registration | 200 | `revoked`; `revoke` event |
| E: revoke again | 200 | unchanged, no new event |
| E: renew or return after revoke | 400 | `.../error/renew` or `.../error/return`, "non-active license" |
| F: status of an expired loan | 200 | `expired`, message "The license has expired on 20 Dec 26 21:37 UTC"; `potential_rights.end` = end + 40 days |
| F: register on the expired loan | 200 | status stays `expired`; `register` event added |
| F: renew on the expired loan | 200 | `active` (OBS-24) |
| F: return after that renew | 200 | `returned` |
| G: renew without `id` and `name`, with or without `end`, or with only one of `id` and `name` | 400 | `about:blank`, "missing required device identifier and name" |
| G: return without `id` and `name`, or with only one of them, on the `active` loan | 400 | `about:blank`, "missing required device identifier and name"; status stays `active` |
| H: register after revoke, the same device or a new one | 400 | `.../error/registration` |
| Unknown licence: status | 404 | `about:blank`, "Resource not found" |
| Unknown licence: register | 400 | `.../error/registration`, "license not found or failed to get license info" |
| `GET` or `PUT` on the register route | 405 | empty body, no `Content-Type` |
| `PUT /revoke` without authentication | 401 | empty body, no `Content-Type` |
| Register with a 300-character `id` and `name` | 400 | `about:blank`, "device identifier and name must be shorter" |
| Register with `id` only | 400 | `about:blank`, "missing required device identifier and name" |
| Renew into the past with `Accept-Language: fr` | 400 | same English body, no `Content-Language` (OBS-27) |
| Return again with `Accept-Language: fr` | 400 | same English body |

The links of every status document, in every state, were `license`, `register`, `renew`, `return` (OBS-19).

## lcpchecker results

`lcpchecker` was built from the same tag and run inside the Docker network as `lcpchecker -verbose -level 4 -passphrase <passphrase> <licence>` on new licences: one without dates (EPUB), one loan (EPUB), one loan (PDF).

| Check | Without dates | Loan (EPUB and PDF) |
|---|---|---|
| Licence valid against its JSON schema | passed | passed |
| Status link uses `https` | warning: "should be an https url" | same |
| Hint page reachable | error: unreachable (expected: `provider.example` does not resolve) | same |
| Copy right of at least 5000 characters | warning (1000 and 100 were granted) | same |
| Print right of at least 10 pages | no warning (10) | warning for the PDF licence (5) |
| Signature | "The signature is valid" | same |
| Key check with the passphrase | passed | passed |
| Status document valid against its JSON schema | passed | passed |
| Self link in the status document | "No self link is present" (information) | same |
| Fresh licence fetched through `fresh_license_link`, checked again | passed | passed |
| Registration | passed, with warning "The status doc timestamp has not been updated" | passed |
| Renew without `end` | skipped: "This license has no end date; won't check renew" | passed; reported the new end, now + 7 days |
| Renew with explicit `end` | skipped | passed |
| Renew with an invalid `end` (`2000`) | skipped | server returned 400, reported as a warning |
| Renew beyond the maximum | skipped | "successful" (the server capped the end) |
| Return, then fresh licence end = return time | skipped: "won't check return" | passed |

Also observed:

* With a wrong passphrase, `lcpchecker -level 1` logs an error "key check failed" and stops; its exit status is still 0. Every run above also exited 0 despite the logged errors.
* Without `-passphrase` it logs "the key_check property is not checked".
* It did not report the `application/json` media types (OBS-2, OBS-18), the event member names (OBS-20), the `templated` licence link (OBS-19), nor the loan being shortened by a renew (OBS-22).
* Inference: it does not download the publication or compare its `hash` and `length`, since its verbose output mentions neither.
* It validates the certificate chain against the EDRLab test root it embeds: built from this tag unchanged, it refused a licence signed under a throwaway chain, "failed to verify the certificate: x509: certificate signed by unknown authority" (seen 2026-12-26; [record 0016](../decisions/0016-clean-room-and-test-material.md#go-tools-with-a-throwaway-chain-amendment-2026-12-26)). Revocation was not observed.

## Findings

### OBS-1: SQLite data source name

The configuration example (`config-example.yaml`) writes the SQLite DSN as `sqlite:///data/lcp.db`. Version 2.1.0 refuses it ("invalid dialect: sqlite") and stops; `sqlite3:///db/lcp.db`, the form in `docs/configuration.md`, starts the server and creates the file. No specification applies.

### OBS-2: Licence media type

LCP §3.2: the licence media type is `application/vnd.readium.lcp.license.v1.0+json`. The server answers `POST /licenses/` and `POST /licenses/{id}` with `Content-Type: application/json` and no `Content-Disposition`. The body is compact JSON followed by one newline. With `?link=true` it answers `303` with a `Location` header holding the expanded `fresh_license_link`.

### OBS-3: Licence members, order and dates

LCP §3.3 requires `id`, `issued`, `provider`, and allows `updated`. A new licence has, in this order: `provider`, `id`, `issued`, `encryption` (`profile`, `content_key`, `user_key`), `links`, `user`, `rights`, `signature`. A fresh licence adds `updated` after `issued`.

| Member | Form observed |
|---|---|
| `id` | UUID |
| `issued` | UTC, nanosecond fraction: `2026-12-25T21:34:49.152494796Z` |
| `updated` | absent at first; after a renew, return or revoke, UTC to the second: `2026-12-25T21:37:41Z` |
| `rights.start`, `rights.end` | the request's text, kept as sent: `2027-01-08T10:00:00+01:00` stays with its offset, `.5Z` keeps its fraction (OBS-23) |
| `encryption.user_key` | `algorithm` (`http://www.w3.org/2001/04/xmlenc#sha256`), `text_hint`, `key_check` |
| `encryption.content_key` | `algorithm` (`http://www.w3.org/2001/04/xmlenc#aes256-cbc`), `encrypted_value` |
| `signature` | `certificate` (base64 DER), `value` (base64), `algorithm` (`http://www.w3.org/2001/04/xmldsig-more#rsa-sha256`) |

A date without a zone (`2027-01-08T10:00:00`) is refused with `400`. An `end` before `start` is accepted and signed.

### OBS-4: Links of the licence

LCP §3.5 gives `hash` as "Base 64 encoded octet sequence", while its own example in the same section writes a 64-character hex string. The server writes three links:

| `rel` | Members, in order | Observed |
|---|---|---|
| `publication` | `rel`, `href`, `type`, `title`, `length`, `hash` | `type` `application/epub+zip` or `application/pdf+lcp`; `title` the publication title; `length` the encrypted file size; `hash` lowercase hex SHA-256 of the encrypted file |
| `status` | `rel`, `href`, `type` | `type` `application/vnd.readium.license.status.v1.0+json` |
| `hint` | `rel`, `href`, `type` | `type` `text/html`; `{license_id}` expanded |

`length` and `hash` matched the stored file, checked with Python. No link carries `templated`.

### OBS-5: Rights

LCP §3.6: an absent right is unconstrained; a negative value is unconstrained; no leading zeroes. The server writes `print` and `copy` as integers when given. `print: -1` is dropped from the licence and stored as `-1`; an absent right is also stored as `-1`. `print: 0` and `copy: 0` are written as `0`. A licence with no right writes `"rights":{}`. `print: 1.5` and `copy: "10"` are refused with `400`.

### OBS-6: User object

LCP §3.7: encrypted fields use the user key and the content-key algorithm, and are listed in `encrypted`. The server writes `user.id`, then `email` and `name` when given, then `encrypted` when `user_encrypted` is given. Encrypted values are base64 of IV and cipher text (OBS-8); `name` and `email` can both be encrypted. `user_encrypted: ["phone"]` gives `500` with an empty body. `user_name` and `user_email` are not stored by the server.

### OBS-7: User key and `pass_hash`

LCP §4.2: the user key is the SHA-256 of the UTF-8 passphrase, with no processing. The server takes the user key from the provider, hex-encoded, as `pass_hash`; upper and lower case hex both work. Decrypting `key_check` with SHA-256 of `<passphrase>` gave the licence `id`, so the user key is the SHA-256 of the passphrase. A `pass_hash` that is not hex gives `500` "failed to decode the user passphrase". A 16-byte `pass_hash` is accepted: its `key_check` decrypts with the 16 bytes as an AES-128 key, while the licence still declares `aes256-cbc`, which LCP §6.3 makes AES 256-bit. A `profile` other than the basic profile gives `500` "this development version can only process LCP basic profile".

### OBS-8: Wire format of encrypted keys and fields

LCP §6.3 names AES-256-CBC. XML Encryption 1.1 §5.2 places the IV before the cipher text; §5.2.1 pads with N-1 arbitrary bytes and a final byte N, N from 1 to the block size. Checked with `python3-cryptography`, independently of the server:

| Value | Bytes after base64 | Layout | Plaintext | Padding observed |
|---|---|---|---|---|
| `key_check` | 64 | 16-byte IV, 48 bytes cipher text | the licence `id` (36 bytes) | 11 random bytes, then `0x0C` |
| `content_key.encrypted_value` | 64 | 16-byte IV, 48 bytes | the 32-byte content key, equal to the key `lcpencrypt` notified | a full block: 15 random bytes, then `0x10` |
| `user.email` (23 characters) | 48 | 16-byte IV, 32 bytes | the e-mail address | 8 random bytes, then `0x09` |

The padding bytes are random, not PKCS#7: a decryptor must read only the last byte and remove that many bytes, which gives the plaintext. A decryptor that checks PKCS#7 padding rejects such a value unless the random bytes happen to match or the padding is one byte long; `openssl enc -d` without `-nopad` rejected the encrypted PDF with "bad decrypt". Each licence, and each fresh licence, has a new IV for `key_check` and `content_key` (OBS-29).

### OBS-9: Which EPUB entries are encrypted

LCP §2.1 forbids encrypting `mimetype`, `META-INF/` files, the package document, navigation documents, NCX documents and cover images. In our EPUB the server encrypted `css/style.css`, `text/chapter1.xhtml`, `text/chapter2.xhtml` and `images/figure.png`. It left clear `mimetype`, `META-INF/container.xml`, `package.opf`, `nav.xhtml`, `toc.ncx` and `images/cover.png`; the cover is byte-identical to the original. It adds no `META-INF/license.lcpl` to the stored EPUB. `mimetype` stays the first entry, stored.

### OBS-10: Compression before encryption

LCP §2.2: non-codec resources should be compressed with Deflate, codec resources stored. The server compressed the XHTML and CSS resources with raw Deflate (no zlib header; `zlib.decompress(data, -15)` restores them, a zlib decode fails), then encrypted them, then stored the result in the ZIP without ZIP compression (method 0). `Compression Method="8"` gives `OriginalLength` as the size before compression. The PNG was encrypted without compression and marked `Method="0"` with its original length. Each resource has its own random 16-byte IV at the start of the entry; the two identical chapters have different cipher texts. The padding is as in OBS-8 (for example 4 random bytes, then `0x05`).

### OBS-11: Structure of `encryption.xml`

LCP §2.2 asks for `ds:KeyInfo` with `ds:RetrievalMethod`, `URI="license.lcpl#/encryption/content_key"` and `Type="http://readium.org/2014/01/lcp#EncryptedContentKey"`. The server writes one `EncryptedData` per encrypted entry, without `Id`, containing in order `EncryptionMethod` (`Algorithm` aes256-cbc), `KeyInfo` with that `RetrievalMethod`, `CipherData` with `CipherReference URI` (the path from the container root), and `EncryptionProperties`/`EncryptionProperty`/`Compression` (`Method`, `OriginalLength`) in the namespace `http://www.idpf.org/2016/encryption#compression`. Every element redeclares its namespace as the default namespace, and empty elements are written with an end tag. `encryption.xml` is Deflate-compressed in the ZIP.

### OBS-12: PDF package

LCP for PDF: the package uses `.lcpdf` and `application/pdf+lcp`; the cover, if any, is in `resources` and not encrypted; the PDF in `readingOrder` is not compressed and carries an `encrypted` property. The server produced a ZIP with, in order, `cover.jpg` (Deflate, a rendering of the first page), `publication.pdf` (stored, encrypted) and `manifest.json` (Deflate). No `META-INF/` folder and no licence inside. The manifest has `@context` `https://readium.org/webpub-manifest/context.jsonld`; `metadata` with `@type` `http://schema.org/Book`, `conformsTo` `https://readium.org/webpub-manifest/profiles/pdf`, `title`, `author`, `numberOfPages` 2; `readingOrder` with `publication.pdf`, `type` `application/pdf`, `title` `publication`, and `properties.encrypted` holding `scheme` `http://readium.org/2014/01/lcp`, `algorithm` aes256-cbc and `originalLength` 989; `resources` with `cover.jpg`, `rel` `cover`. The PDF document has no `size`, which LCP for PDF says should be set, as the size before compression and encryption. In its place the server writes `properties.encrypted.originalLength`, 989, the size of the input file: LCP for PDF does not name that member; the [Readium Web Publication Manifest Encryption Module](https://readium.org/webpub-manifest/modules/encryption.html) defines it in its Encryption Object as the original length of the resource before compression and/or encryption. `encrypted` has no `profile` either, which the same module requires on an LCP resource. The PDF is encrypted whole: 16-byte IV, cipher text, padding as in OBS-8 (2 random bytes, then `0x03`), no compression. Decrypted with `openssl enc -d -aes-256-cbc -nopad`, then stripped by the last byte, it is byte-identical to the original.

### OBS-13: Canonical form, member order

LCP §5.3 rule 2 sorts members by code point at every level of nesting; the §5.3.1 example leaves the link object in the order `rel`, `href`, `type`. For licences with links of six members and the serialisation `json.dumps(doc, sort_keys=True, separators=(",", ":"), ensure_ascii=False)` without `signature`, `openssl dgst -sha256 -verify` with the public key of `signature.certificate` returns "Verified OK". Keeping the served member order inside the link objects, with everything else sorted, fails; keeping the served order everywhere fails. The server sorts members inside objects in arrays too. This held for the licence without dates, the loan, the PDF licence, and every fresh licence after renew, return and revoke.

Not observed: keys outside ASCII, for which ordering by code point and by UTF-16 code unit could differ, because the API gives no way to add extension members.

### OBS-14: Canonical form, string escaping

LCP §5.3 rule 5 allows escaping only where JSON requires it (`"`, `\`, U+0000 to U+001F) and asks for upper-case hex when escaping control characters. LCP's normative JSON reference, RFC 4627 §2.5, allows any character to be written as `\u` with hex digits in either case, and also has the two-character escapes `\b`, `\t`, `\n`, `\f` and `\r`. Rule 5 does not say whether it excludes those, so it has two readings:

* `\u` reading: every control character is written `\u00XX`, upper-case hex.
* Short-escape reading: a control character with a two-character escape uses it; any other is `\u00XX`, upper-case hex.

Open question: which reading rule 5 means.

We generated licences whose `user.name` was `A<c>B` for each character below, and tried 97 serialisations for each: the Python form above, and sorted forms with each combination of short escapes, upper- or lower-case hex, `\u` escapes for `<`, `>`, `&`, `\u` escapes for U+2028 and U+2029, and `\u` escapes for all non-ASCII. The signed form is:

| Character | In the signed form | Python form verifies | `\u` reading verifies | Short-escape reading verifies |
|---|---|---|---|---|
| `é` U+00E9, emoji U+1F600, U+FEFF, `e` + U+0301 | raw UTF-8; no normalisation | yes | yes | yes |
| `<`, `>`, `&` | raw | yes | yes | yes |
| `/` | raw | yes | yes | yes |
| `"` | `\"` | yes | yes | yes |
| `\` | `\\` | yes | yes | yes |
| U+000A, U+0009, U+0008, U+000C, U+000D | `\n`, `\t`, `\b`, `\f`, `\r` | yes | no | yes |
| U+0001, U+0000 | `\u0001`, `\u0000` (no letter, so case does not matter) | yes | yes | yes |
| U+001F | `\u001f`, lower case | yes | no | no |
| U+007F | raw | yes | yes | yes |
| U+2028, U+2029 | `\u2028`, `\u2029` | no | no | no |

So the signed bytes are: members sorted at every level; no whitespace; strings as UTF-8 with `"` and `\` escaped, `\b \f \n \r \t` for those five controls, other controls as `\u00XX` in lower-case hex, U+2028 and U+2029 as `\u2028` and `\u2029`, and nothing else escaped. Python's `json.dumps` form differs only for U+2028 and U+2029. Under either reading, §5.3 rule 5 differs for lower-case hex and for U+2028 and U+2029; under the `\u` reading it also differs for the five two-character escapes. Numbers seen were integers only; no non-integer number reached a licence (OBS-5).

Inference: under either reading, a verifier that follows §5.3 rule 5 rejects this server's licences whenever a signed string holds U+2028, U+2029, or a control character without a two-character escape whose code has a hex letter (U+000B, U+000E, U+000F, U+001A to U+001F; only U+001F was tried). Under the `\u` reading it also rejects those holding U+0008, U+0009, U+000A, U+000C or U+000D.

### OBS-15: Served escaping differs from signed escaping

The served licence escapes `<`, `>` and `&` as `\u003c`, `\u003e`, `\u0026`, and U+2028 and U+2029 as `\u2028`, `\u2029`; the signed form leaves `<`, `>`, `&` raw (OBS-14). The served bytes are therefore not the signed bytes, even apart from member order and the `signature` member. A verifier must parse and serialise again; hashing the served text with `signature` cut out does not verify.

### OBS-16: Input the server does not reject

A lone surrogate (`\ud800`) or an invalid UTF-8 byte in `user_name` is accepted and replaced by U+FFFD in the licence, which verifies. U+0000 is accepted and written as `\u0000`. No character in a string was refused. The refusals seen were of types and structure: non-integer `print`, string `copy`, missing `user_id`, `pass_hash` or `text_hint`, unknown publication, date without zone, malformed JSON (`400`); non-hex `pass_hash`, unknown encrypted field, unknown profile (`500`); missing authentication (`401`, `WWW-Authenticate: Basic realm="restricted"`, empty body).

### OBS-17: Provider certificate and test root

LCP §5.2 and §5.5.1: the provider certificate is checked against the root embedded in the reading system, and for revocation. Seen with `openssl x509 -text` on `signature.certificate`:

| Item | Provider certificate | `pkg/check/data/cacert-edrlab-test.pem` |
|---|---|---|
| Subject | `C=FR, L=Paris, O=EDRLab, OU=LCP Tests, CN=Test provider certificate`, plus an e-mail address at `edrlab.org` | `C=FR, L=Paris, O=EDRLab, OU=LCP Tests, CN=EDRLab Readium LCP test CA` |
| Issuer | `CN=EDRLab Readium LCP test CA` (same name as the root) | self-signed |
| Key | RSA 4096 bits, exponent 65537 | RSA 4096 bits |
| Signature | sha256WithRSAEncryption | sha256WithRSAEncryption |
| Validity | 2026-03-23 15:03:54 UTC to 2036-03-20 15:03:54 UTC | 2026-03-23 14:55:01 UTC to 2038-03-20 14:55:01 UTC |
| Extensions | `CA:FALSE` (critical); key usage Digital Signature, Key Encipherment; extended key usage TLS Web Server Authentication | `CA:TRUE, pathlen:0` (critical); key usage Digital Signature, Certificate Sign, CRL Sign (critical) |
| Revocation list | no CRL Distribution Points extension | |

`openssl verify -CAfile cacert-edrlab-test.pem` on the provider certificate returns OK. With `-crl_check -crl_download` it fails, "unable to get certificate CRL", since the certificate names no CRL. The served certificate is byte-identical to `config/cert-edrlab-test.pem`. Root SHA-256 fingerprint: `E8:4B:D4:E6:29:C6:5A:BC:22:A6:90:C4:47:52:FB:9F:A9:97:FB:C3:63:9F:E7:55:95:4D:16:F2:53:70:CD:33`.

### OBS-18: Status document media type

LSD §2.1: servers must set `Content-Type: application/vnd.readium.license.status.v1.0+json`. Every status response with a body, from status, register, renew, return and revoke, has `Content-Type: application/json`. Errors are also `application/json`, not `application/problem+json`. Bodies are compact JSON followed by a newline.

### OBS-19: Status document members and links

LSD §2.2 to §2.6. Members in order: `id`, `status`, `message`, `updated` (`license`, `status`), `links`, `potential_rights` (loans in `ready` or `active` or `expired` state only), `events` (once there is one). The links are always:

| `rel` | `href` | `type` | `templated` |
|---|---|---|---|
| `license` | expanded `fresh_license_link` | `application/vnd.readium.lcp.license.v1.0+json` | `true` |
| `register` | `{base}/register/{id}{?id,name}` | `application/vnd.readium.license.status.v1.0+json` | `true` |
| `renew` | `{base}/renew/{id}{?end,id,name}` | same | `true` |
| `return` | `{base}/return/{id}{?id,name}` | same | `true` |

LSD §2.5 marks the `license` link as not templated; the server marks it `templated: true` although its `href` holds no template. All four links are present whatever the status, including `returned`, `revoked`, `cancelled`, and for licences without an end date, where renew and return then fail (`400`). No `self` link. `message` is a fixed English sentence, "The license is in <status> state", or, for `expired`, "The license has expired on 20 Dec 26 21:37 UTC".

### OBS-20: Events

LSD §2.7 gives event members `type`, `name`, `id`, `timestamp`. The server writes `timestamp`, `type`, `device_name`, `device_id`. Revoke and cancel events carry `device_name: "system"`, `device_id: "admin"`. Timestamps are UTC to the second. Events are listed in the order they happened.

### OBS-21: Registration

LSD §3.3: `id` and `name` are required; the status moves from `ready` to `active`; `updated.status` changes. The server:

* refuses a missing `id` or `name` with `400` `about:blank`, and values of 300 characters with `400` ("must be shorter");
* adds a `register` event for a new device and none when the same device registers again, answering `200` both times;
* sets `updated.status` to the second, so a registration in the same second as issue can leave the timestamp looking unchanged; `lcpchecker` warned of this once;
* accepts a registration on an `expired` licence (`200`, event added, status stays `expired`), and refuses it on `returned`, `revoked` (a new device and a registered one alike) and `cancelled` with `400` `.../error/registration`.

### OBS-22: Renew without `end` can shorten a loan

LSD §3.5: renewing "extends the expiration date of a license into the future"; the new end may be the one asked or "an extension period controlled by the server". On a loan ending in 14 days, a renew without `end` set the end to now + `renew_default_days` (7 days), seven days earlier than before, and answered `200` with a `renew` event. An explicit `end` earlier than the current end is refused (`400`, "before the current end date").

### OBS-23: Renew parameters

LSD §3.5 makes `id`, `name` and `end` optional. The server accepts a renew without `end` (OBS-22) but refuses one without `id` or `name`, with or without `end`, with `400` `about:blank` "missing required device identifier and name".

LSD §3.5 failure types: `.../error/renew` (4xx), `.../error/renew/date` (403). Observed for `end`:

| Requested `end` | Result |
|---|---|
| later than current end, within the maximum | `200`, end set as given, kept textually (`+02:00` offset and `.5` fraction preserved) |
| beyond the maximum (current `potential_rights.end`) | `200`, end set to the maximum, no error |
| earlier than the current end | `400` `.../error/renew` |
| in the past | `400` `.../error/renew` |
| not a date, or a date without time | `400` `about:blank` |

The server never used `.../error/renew/date` or `403`.

### OBS-24: Renew on an expired loan

`docs/configuration.md` says renew on expired licences is false if `allow_renew_on_expired_licenses` is not set. With it not set, a renew without `end` on a loan that had expired five days earlier answered `200` and set the status to `active`.

### OBS-25: Return

LSD §3.4: `id` and `name` are optional; the end is set to now; `active` becomes `returned` and `ready` becomes `cancelled`; it lists the failure types `.../error/return/already` and `.../error/return/expired`, both `403`. Inference: these answer a second return and the return of an expired licence. The server:

* on an `active` loan: `200`, `returned`, end = now, `updated.license` and `updated.status` changed, `return` event, `potential_rights` removed;
* on a `ready` loan (never registered): `400` `.../error/return` "non-active license", status unchanged;
* without `id` or `name`: `400` `about:blank`, on a `ready` and on an `active` loan, although LSD §3.4 makes both optional;
* a second time: `400` `.../error/return`, not `403`;
* on a licence without an end date: `400` `.../error/return`.

### OBS-26: Revoke

LSD §2.3: `revoked` is invalidated by the issuer, `cancelled` was cancelled before activation. `PUT /revoke/{id}` with Basic authentication answers `200` and a status document. A licence never registered becomes `cancelled` with a `cancel` event; a registered one becomes `revoked` with a `revoke` event. In both, the end becomes the revocation time and `updated.license` changes; the fresh licence carries that end. A second revoke answers `200` with no new event.

### OBS-27: Errors and localisation

LSD §3.1: Problem Details with `title` and `type`, localised by `Accept-Language`. The server's problem bodies have `type`, `title`, `detail`, no `status`. Parameter errors use `type: "about:blank"` with `title` "Invalid request"; state errors use the LSD types with their own titles ("Error registering a device", "Error extending a license", "Error returning a license"), not the titles in LSD §3.3 to §3.5. `Accept-Language: fr` changes nothing, and no `Content-Language` is sent. `401` and `405` have empty bodies; an unknown encrypted user field gives `500` with an empty body.

### OBS-28: Potential rights

LSD §2.6: `potential_rights.end` is how far the licence may be extended. The server sets it to the loan's first end + `renew_max_days` (40), and keeps it fixed through renews (stored as `max_end`). It is absent for licences without an end date and after return or revoke, and present for an expired loan.

### OBS-29: Fresh licence

LSD §3.2: when `updated.license` is newer than the local licence, the client downloads it again. The `license` link points to the provider's gateway; the server builds the licence on `POST /licenses/{id}` with Basic authentication and the user data again (`user_id`, `pass_hash`, `text_hint`, optional `user_name`, `user_email`, `user_encrypted`), answering `200` (not `201`). After a renew, a return or a revoke the fresh licence had the same `id`, `issued` and `provider`, a new `updated` (to the second), the new `rights.end`, a newly encrypted `content_key` and `key_check` (new IVs), and a signature that verifies with the form of OBS-13 and OBS-14. A fresh licence with another `pass_hash` is also issued, with a different `key_check`. An unknown id gives `404`.

### OBS-30: Provider endpoints used

| Endpoint | Authentication | Used for |
|---|---|---|
| `POST /publications/` | Basic (from `lcpencrypt -lcpsv`) | publication notification, with the content key in clear |
| `POST /licenses/` | Basic | new licence (`201`); `?link=true` gives `303` |
| `POST /licenses/{id}` | Basic | fresh licence (`200`) |
| `GET /licenses/{id}` | | `405` |
| `GET /licenseinfo/{id}` | Basic | stored licence data |
| `PUT /revoke/{id}` | Basic | revoke or cancel |
| `GET /status/{id}`, `POST /register/{id}`, `PUT /renew/{id}`, `PUT /return/{id}` | none | status interactions |
| `GET /health` | none | `200`, text "The LCP Server is running!" |

At start the server logs the dashboard accounts configured under `jwt.admin`; the dashboard was not exercised.

### OBS-31: Data the server keeps

Seen in the SQLite file (categories only):

| Table | Holds |
|---|---|
| `publications` | UUID, alternative id, provider, media type, title, description, authors, publishers, cover URL, `href`, size, checksum, and the content key as a 32-byte blob in clear |
| `license_infos` | licence UUID, provider, `user_id`, publication id, `start`, `end`, `max_end`, `copy`, `print` (`-1` for unconstrained), status, status time, device count, timestamps |
| `events` | time, type, device name, device id, licence id |

Not stored: passphrase, `pass_hash`, hint, user name, user e-mail. Device identifiers and names sent by reading apps are stored.

### OBS-32: How the production library is linked

From the public build files only:

* The `Dockerfile` copies `config/lib/linux-amd64/libuserkey.a` into `pkg/lic/` and builds `lcpserver` with the build tag `PLCP` and `CGO_ENABLED=1` when that file exists and the target architecture is `amd64`. Otherwise it builds without `PLCP`, with `CGO_ENABLED=0`.
* `docs/checker.md` builds a production `lcpchecker` with `-tags "PLCP"`.
* The `Dockerfile` also copies `config/cert-production.pem` and `config/privkey-production.pem` into the image.
* `pkg/check/data/` holds a file `cacert-edrlab-prod.pem` beside the test root; it was not opened.
* Inference: the production library exists for Linux on amd64 only, as a static archive linked with cgo.

The library, production certificates and keys were not looked for, opened or inspected.

## What was not observed

* Reading apps: no licence or publication was opened in Thorium, a Readium toolkit app or e-reader hardware.
* Production profiles: the server was built without `PLCP`; nothing about production profiles was observed.
* Non-integer numbers and non-ASCII member names in the canonical form: the API offers no way to put them in a licence.
* Licence extensions: the API offers no extension rights or user fields, so their serialisation was not seen.
* Audiobooks, Divina and Readium packages: out of scope.
* MySQL and PostgreSQL builds, S3 storage, the `lcpencrypt -serve` mode, the dashboard, `renew_link`, `allow_renew_on_expired_licenses: true`.
* `lcpchecker` with the hint page reachable: `provider.example` does not resolve, so the hint check always failed.
* Certificate expiry and revocation handling: the test certificate has no CRL, and no expired certificate was tried.

## Decisions for the product owner

* Whether our server signs with the escaping this server uses (OBS-14: short escapes, lower-case hex, U+2028 and U+2029 escaped), with the escaping of LCP §5.3 rule 5 under one of its two readings, or avoids the difference by refusing or replacing control characters, U+2028 and U+2029 in signed strings.
* Whether link `hash` values are written in hex, as this server and the LCP §3.5 example do, or in base64, as the LCP §3.5 table says (OBS-4).
* Whether a renew without `end` may shorten a loan (OBS-22), and whether a renew beyond the maximum is capped or refused (OBS-23).
* Whether returning a licence that no device registered cancels it, as LSD §3.4 says, or is refused, as this server does (OBS-25).
* Whether a return or a renew without `id` and `name`, which LSD §3.4 and §3.5 make optional, is accepted, or refused as this server does (OBS-23, OBS-25).
* Whether content keys are stored in clear, as this server does (OBS-31), or protected at rest.

## Sources

| Source | Version | Licence | Read |
|---|---|---|---|
| [EDRLab lcp-server](https://github.com/edrlab/lcp-server): `README.md`, `LICENSE`, `docs/`, `config-example.yaml`, `config/README.md`, `Dockerfile`, `compose.yaml`, `Makefile`, `go.mod`, `pkg/check/data/cacert-edrlab-test.pem`; binaries built from it and run | tag `v2.1.0`, `27d193dcf5d51d2e9a61073d708ec7cfac1c2db4` | BSD 3-Clause | 2026-12-25 |
| [Readium LCP 1.0](https://readium.org/lcp-specs/releases/lcp/latest), §2, §3, §4.2, §5.2 to §5.5, §6.3 | Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b` | BSD 3-Clause | 2026-12-25 |
| [Readium LSD 1.0](https://readium.org/lcp-specs/releases/lsd/latest), §2, §3 | Revision 5, same commit | BSD 3-Clause | 2026-12-25 |
| [LCP for PDF](https://readium.org/lcp-specs/notes/lcp-for-pdf.html) | Revision 2, same commit | BSD 3-Clause | 2026-12-25 |
| [Status document JSON schema](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/status.schema.json) | same commit | BSD 3-Clause | 2026-12-25 |
| [XML Encryption Syntax and Processing 1.1](https://www.w3.org/TR/xmlenc-core1/), §5.2, §5.2.1 | W3C Recommendation | not checked | 2026-12-25 |
| [RFC 4627](https://www.rfc-editor.org/rfc/rfc4627.txt), §2.5 | July 2006 | The Internet Society (2006), BCP 78 | 2026-12-25 |
| [Readium Web Publication Manifest, Encryption Module](https://readium.org/webpub-manifest/modules/encryption.html) | as served, unversioned | BSD 3-Clause, `readium/webpub-manifest` | 2026-12-25 |

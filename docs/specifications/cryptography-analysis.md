# Cryptography analysis

The algorithms, byte formats, signature rules and certificate rules that a server compatible with Readium LCP 1.0 needs, and what is public about production encryption profiles. It analyses LCP §3.4, §3.7, §3.8, §4, §5 and §6 of [Readium LCP 1.0, Revision 5](https://readium.org/lcp-specs/releases/lcp/latest), read from [readium/lcp-specs](https://github.com/readium/lcp-specs) at commit `812dd91d6b90087e657a5c94d04e6f16abd8873b`. Requirement IDs are those of [the feature matrix](../implementation/feature-matrix.md); `OBS-` IDs are findings of [the observation of EDRLab's LCP Server 2.1.0](../implementation/observed-lcp-server.md).

This document proposes and decides nothing. Choices are listed under [Decisions for the product owner](#decisions-for-the-product-owner). Choosing crates belongs to the architecture proposal.

## Reading this document

- An unmarked statement is a fact with its citation. `Inference:` and `Open question:` mark the others.
- `Producer` is what our server or encryption tool emits; `consumer` is what a reader of the value, including our own tooling, accepts.
- Experiments were run on 2026-12-25 with OpenSSL 4.1.1 and Python 3, from scripts kept outside the repository in the reference folder `work/05-cryptography-analysis/`. They used throwaway values only; no passphrase, user key or content key appears here. `<passphrase>`, `<user-key-hex>` and `<content-key-hex>` stand for such values.

## Basic Encryption Profile 1.0

LCP §6.3 defines the profile `http://readium.org/lcp/basic-profile` (LCP-6.3-1). It is for test only (LCP §6.1, informative; [profiles registry](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/registries/profiles.md)).

| Target | Algorithm | URI | Where named | Row |
|---|---|---|---|---|
| Publication Resources | AES-256-CBC | `http://www.w3.org/2001/04/xmlenc#aes256-cbc` | `encryption.xml` | LCP-6.3-2 |
| Content Key, encrypted user fields | AES-256-CBC | `http://www.w3.org/2001/04/xmlenc#aes256-cbc` | `encryption/content_key/algorithm` | LCP-6.3-3 |
| User Passphrase | SHA-256 | `http://www.w3.org/2001/04/xmlenc#sha256` | `encryption/user_key/algorithm` | LCP-6.3-4 |
| Signature | RSA with SHA-256 | `http://www.w3.org/2001/04/xmldsig-more#rsa-sha256` | `signature/algorithm` | LCP-6.3-5 |

- Every profile names algorithms for these four targets (LCP-6.2-1), should take them from XML Encryption or XML Signature (LCP-6.2-2), and identifies itself by a URI in `encryption/profile` (LCP-6.2-3).
- The three `algorithm` members must match the profile: `content_key/algorithm` (LCP-3.4-7), `user_key/algorithm` (LCP-3.4-10), `signature/algorithm` (LCP-3.8-3). The observed server writes the three URIs above (OBS-3).
- XML Encryption 1.1 §5.2.3: AES is used in CBC mode with a 128-bit IV; `aes256-cbc` takes a 256-bit key. §5.8.2 gives the SHA-256 identifier.
- RFC 9231 §2.3.2: `rsa-sha256` is the PKCS#1 v1.5 signature (RSASSA-PKCS1-v1_5, RFC 8017 §8.2.1, by reference to RFC 9231 §2.3.1) with the SHA-256 algorithm designator.
- Producer: we emit exactly these URIs when the profile is the basic profile. Consumer: a value other than the profile's is a mismatch that LCP-3.4-7, LCP-3.4-10 and LCP-3.8-3 forbid.

## Data flow, byte for byte

### Passphrase to User Key

| Step | Rule | Source |
|---|---|---|
| Passphrase | A UTF-8 string, no limit on length or content | LCP-4.2-1 |
| No processing | No trimming, whitespace escaping or Unicode normalisation before hashing | LCP-4.2-5 |
| User Key | `SHA-256(UTF-8 bytes of the passphrase)`: 32 bytes | LCP-4.2-3, LCP-6.3-4 |

- The observed server takes the User Key from the provider as hex (`pass_hash`), in either case (OBS-7); it never sees the passphrase (OBS-31).
- The three reading apps hash the UTF-8 bytes with SHA-256 and pass the lowercase hex to the private library: Kotlin ([`PassphrasesService.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/PassphrasesService.kt), [`Digest.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/util/Digest.kt)), Swift ([`String+SHA256.swift`](https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Toolkit/String+SHA256.swift)), Thorium ([`utils/lcp.ts`](https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/utils/lcp.ts), [`main/services/lcp.ts`](https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/services/lcp.ts)).
- Kotlin and Swift also try the typed text unchanged as a User Key when it is 64 hexadecimal characters, in either case, besides its hash (Kotlin `PassphrasesService.kt`, Swift [`PassphrasesService.swift`](https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Services/PassphrasesService.swift)). Thorium's unlock code only hashes it (`main/services/lcp.ts`). So on Kotlin and Swift a passphrase that looks like a SHA-256 hex string is accepted in two forms, as a passphrase and as a User Key.
- Inference: a User Key in hex therefore works at the prompt of those two toolkits, which matters for any passphrase or User Key format our server generates or documents.
- Inference: because a reading app normalises nothing, a passphrase typed in another Unicode normalisation form or with a trailing space gives another User Key; our server must not normalise either (LCP-4.2-5).
- The Provider should use the same User Key for all licences of a User (LCP-4.4-1).

### AES-256-CBC wire format

Every value encrypted in the basic profile has the same layout (XML Encryption 1.1 §5.2, §5.2.1):

```text
value  = IV || C
IV     = 16 bytes
C      = AES-256-CBC-Encrypt(key, IV, P || pad)
pad    = (N - 1) arbitrary bytes || byte N,  1 <= N <= 16,  len(P || pad) a multiple of 16
```

- Base64 values in the licence (`encrypted_value`, `key_check`, encrypted user fields) carry the bytes of `value` (LCP-3.4-5, LCP-3.4-11). Resources carry them raw in the ZIP entry (OBS-10, OBS-12).
- XML Encryption 1.1 §5.2.1 lets the pad bytes before the last be arbitrary, and tells a decryptor to take the last byte, sanity-check it, and strip that many bytes. The observed server fills them with random bytes, so its values are not PKCS#7 padded, and a strict PKCS#7 decryptor rejects them except when `N` is 1 or the random bytes happen to equal `N` (OBS-8). A throwaway round trip of ours confirmed it: OpenSSL with `-nopad`, then stripping by the last byte, recovered the plaintext; OpenSSL's default PKCS#7 check rejected it.
- Each encryption takes a new IV: the observed server uses one per value and per licence (OBS-8, OBS-10, OBS-29).
- A CBC IV must be unpredictable: for a given plaintext, nobody can predict the IV before it is generated (NIST SP 800-38A, Appendix C). A counter used as the IV, or a value anyone can compute from the licence `id`, does not meet this. Neither LCP nor XML Encryption 1.1 §5.2.3 says how to generate it.
- Producer: each IV comes from a cryptographically secure random generator, the second of the two methods App. C recommends (it asks for a FIPS-approved one).

| Producer emits | Consumer accepts |
|---|---|
| A fresh, unpredictable 16-byte IV, then whole blocks | Length a multiple of 16 and at least 32; anything else is malformed |
| `N` from 1 to 16, so a full block of padding when `len(P)` is a multiple of 16 | Last byte `N` with 1 <= N <= 16 and `N` <= length of the decrypted text; other pad bytes not checked |
| Pad bytes per AMB-CRY-6 | Random or PKCS#7 pad bytes alike |

### Content Key

- `content_key/encrypted_value` is the Content Key that encrypts the resources, encrypted with the User Key and base64 encoded (LCP-3.4-5); `content_key/algorithm` names AES-256-CBC (LCP-3.4-6, LCP-6.3-3).
- With a 32-byte Content Key the value is `IV (16) || C (48)`: 64 bytes, 88 base64 characters, a full block of padding (OBS-8).
- LCP §3.4 makes it the key of the Publication Resources, so every licence for one publication carries the same Content Key under a different User Key. Inference: it is generated once per encrypted publication; LCP does not say how, and a cryptographically secure generator of 32 bytes is the conservative reading.

### `key_check`

- `key_check` is the licence `id` encrypted with the User Key and the algorithm of `content_key/algorithm` (LCP-3.4-11, LCP-3.4-12). It lets a reading system test a User Key.
- Plaintext: the UTF-8 bytes of the `id` string as written in the licence. For a 36-character UUID the value is `IV (16) || C (48)`, 64 bytes, 88 base64 characters, with 12 pad bytes (OBS-8). Our throwaway round trip gave the same sizes.
- Consumer: decrypt, strip, compare the bytes with `id`. Thorium's fallback code, used without the private library, does exactly that, keeping only the last pad byte ([`lcp.ts`](https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/parser/epub/lcp.ts)).
- A fresh licence (LSD) re-encrypts `key_check` and `content_key` with new IVs (OBS-29).
- The User Key must be 32 bytes: LCP §6.3 names AES 256-bit. The observed server also accepts a 16-byte `pass_hash` and encrypts with AES-128 under an `aes256-cbc` label (OBS-7); see AMB-CRY-8.

### Encrypted user fields

- Any `user` field except `encrypted` may be encrypted (LCP-3.7-8); `encrypted` stays in plain text (LCP-3.7-9) and lists every encrypted field (LCP-3.7-5). Encryption uses the User Key and the `content_key` algorithm (LCP-3.7-10). Extension fields are named by URIs (LCP-3.7-6, LCP-3.7-7); `id`, `email` and `name` are optional (LCP-3.7-1, LCP-3.7-2, LCP-3.7-3, LCP-3.7-4).
- The specification gives no encoding for the encrypted value; see AMB-CRY-7.
- The observed server writes base64 of `IV || C` over the UTF-8 string: a 23-character address gives 48 bytes (OBS-6, OBS-8).

### Publication Resources

- Each resource is `IV || AES-256-CBC(Content Key, IV, R || pad)`, where `R` is the resource after optional raw Deflate (LCP-6.3-2, LCP-2.2-3, OBS-10). A compressed resource declares its original size (LCP-2.2-5). Which resources are encrypted, and `encryption.xml`, belong to the publication analysis (LCP-2.2-1, OBS-9, OBS-11).
- The PDF of an LCP for PDF package follows the same layout, uncompressed (OBS-12).
- Both Readium toolkits compute the plaintext size from the last byte of the last block and strip padding by that byte alone: Swift [`LCPDecryptor.swift`](https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Content%20Protection/LCPDecryptor.swift), Kotlin [`LcpDecryptor.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/LcpDecryptor.kt). The block decryption itself happens in the private library.

### Base64

- LCP §3.4, §3.8 and §5.4 say "Base 64" without naming an alphabet or padding rule. The observed server writes the standard alphabet with `=` padding and no line breaks; the specification's examples use `+`, `/` and `=` (LCP §3.4 Example 2, §5.4.1).
- Producer: standard alphabet, padded, no line breaks. Open question: whether reading apps accept the URL-safe alphabet, missing padding or line breaks; not established, so we would emit none of them.

### Decryption by a consumer

LCP §7.2 lists syntax validation, then signature validation (LCP-7.2-3, LCP-7.2-4). Inference: nothing in the licence is used to decrypt before both pass.

1. Validate the syntax and completeness of the licence (LCP-7.2-3), and check `encryption/profile` and the three `algorithm` members (LCP-3.4-7, LCP-3.4-10, LCP-3.8-3).
2. Validate the certificate and the signature (LCP §5.5; LCP-7.2-4). Stop on failure. Which certificate checks our own tooling repeats is open ([Issuer duties and reading-system checks](#issuer-duties-and-reading-system-checks)).
3. User Key = SHA-256 of the passphrase, or the stored User Key.
4. Decrypt `key_check`; compare with `id`; on mismatch the User Key is wrong.
5. Decrypt `content_key/encrypted_value`; the result must be 32 bytes.
6. For each resource in `encryption.xml`: split the IV, decrypt, strip, inflate when compressed, compare with `OriginalLength` when given.

- Inference: a tool that decrypts before step 2 acts on unverified values and exposes a `key_check` oracle: whoever supplies a file learns whether a User Key fits it before any signature is checked.

## Canonical form

The signature is calculated and validated over the canonical form of LCP §5.3 (LCP-5.3-1). The table compares each rule with RFC 8785 (JSON Canonicalization Scheme), which LCP does not reference, and with the observed server. LCP's normative JSON reference is RFC 4627 (LCP Normative References).

| LCP §5.3 rule | Row | RFC 8785 | Observed server | Same as RFC 8785? |
|---|---|---|---|---|
| 1. Remove `signature` | LCP-5.3-2 | no such rule; the caller removes it | removed | n/a |
| 2. Sort members by Unicode code point, recursively | LCP-5.3-3 | sort by UTF-16 code units, recursively (§3.2.3) | sorted at every level, inside arrays too (OBS-13) | no, beyond the BMP (AMB-CRY-4) |
| 3. Keep array order | LCP-5.3-4 | same (§3.2.3) | kept (OBS-13) | yes |
| 4. No insignificant zeroes; non-integers in normalised scientific notation with `E` | LCP-5.3-5, LCP-5.3-6 | ECMAScript number-to-string (§3.2.2.3): `1.5` stays `1.5`, exponents with lower-case `e` | only integers seen (OBS-14) | no (AMB-CRY-2) |
| 5. Escape only `\`, `"`, U+0000 to U+001F; upper-case hex | LCP-5.3-7, LCP-5.3-8 | `\b \t \n \f \r` for five controls, other controls `\u00xx` in lower case (§3.2.2.2) | short escapes, lower-case hex, and also `\u2028`, `\u2029` (OBS-14) | no (AMB-CRY-3) |
| 6. Remove non-significant whitespace; keep it in strings | LCP-5.3-9, LCP-5.3-10 | no whitespace between tokens (§3.2.1) | none (OBS-13) | yes |
| Input | none stated | must be I-JSON; duplicate names forbidden; lone surrogates are an error (§3.1, §3.2.2.2) | lone surrogates and invalid UTF-8 replaced by U+FFFD before signing (OBS-16) | n/a (AMB-CRY-9) |

- Non-ASCII text other than U+2028 and U+2029 is written raw as UTF-8, without normalisation, in both LCP §5.3 and the observed signed form (OBS-14). Inference: the canonical form is UTF-8, since LCP §5.3 forbids every other escape; LCP never says so in words.
- The served licence is not the signed byte sequence: the server escapes `<`, `>`, `&` and U+2028, U+2029 differently when serving (OBS-15). A verifier must parse and re-serialise.
- Our own experiment repeated OBS-13 on two observed licences (loan, PDF): the form sorted everywhere gave `Verified OK`; keeping the served member order inside the link objects failed.

### AMB-CRY-1: unsorted link objects in the specification's example

- Specification: LCP §5.3 rule 2 sorts members at every level (LCP-5.3-3). The informative example of §5.3.1 and §5.4.1 keeps the link object as `rel`, `href`, `type`.
- Experiment: the SHA-256 of the canonical form printed in §5.4.1 is `23c68442c7214ba294ddd1a2902756e9fe575116a88f36e55baf94590a90c2ad`, the value §5.4.1 states. The same document sorted at every level (`href`, `rel`, `type`) hashes to `5e9fe451c40b0b7a3187c4144c9ff8cb580d39e23e228c592ddbf420a4886cda`. So the stated hash is of the unsorted form, as the matrix notes for LCP-5.3-3.
- Observed server: sorts inside link objects; only the fully sorted form verifies (OBS-13).
- Reading apps: canonicalisation happens in the private library (see [Reading apps](#reading-apps)); not established. Inference: they accept the fully sorted form, since EDRLab's own server signs it and its `lcpchecker` reports such signatures valid (OBS-13, observation document, `lcpchecker` results). To be proven by an interoperability test with a reading app (basic profile).
- What we should do: sort at every level, as the rule says, and never use the §5.4.1 hash as a test vector.
- PO decision: no.

### The §5.4.1 signature and certificate as a test vector

| Check | Result |
|---|---|
| `openssl x509 -dates` on `signature.certificate`, the same certificate as in LCP §3.8 Example 6 | `notBefore` 2014-01-02 21:26:16 GMT, `notAfter` 2015-01-02 21:26:16 GMT: expired |
| Validity at the example's `issued`, 2013-11-04 | not yet valid, against LCP-5.2.1-5 |
| Certificate | version 1 (no extensions), self-signed `C=US, ST=California, L=Everywhere, CN=localhost`, RSA 2048 bits, signed with `sha1WithRSAEncryption` |
| `openssl pkeyutl -verifyrecover -pkeyopt rsa_padding_mode:pkcs1` on `signature.value` | succeeds: a PKCS#1 v1.5 block holding a DigestInfo for **SHA-1**, digest `7bd1b407e2011ecd6b06241a78e9b057f29c921a` |
| That digest against SHA-1 of the printed form, the sorted form, each with a newline, the example licence, and the SHA-256 value as hex or raw | no match: what was signed is not established |
| `openssl dgst -sha256 -verify` over the printed and the sorted form | `Verification failure` for both |
| The signed example licence | has no `provider` member, which LCP §3.3 requires |

- The example is not an RSA-SHA256 test vector: its signature uses SHA-1 over an unknown input, and its certificate is a v1 certificate, while LCP-5.2.1-1 requires v3 and RFC 5280 §4.1.2.1 requires v3 when extensions are used. The hash in §5.4.1 is usable only as a SHA-256 check of the unsorted printed form.
- The example values of LCP §3.4 do not fit the format either: its `key_check` decodes to 48 bytes, which leaves 32 bytes after the IV, too short for its 36-byte `id` plus padding; its §3.7 encrypted e-mail (95 characters) is not valid base64.
- Inference: test vectors for signing have to come from our own throwaway keys, checked against a second implementation (OpenSSL), and from licences of the observed server checked as in OBS-13.

### AMB-CRY-2: non-integer numbers

- Specification: "normalized scientific notation" with upper-case `E` (LCP-5.3-6). It does not say whether the exponent carries `+`, whether `E0` is written, or how many digits are kept; `1.5` could be `1.5E0` or `1.5E+0`. RFC 8785 writes `1.5`.
- Observed server: never wrote a non-integer; the API refuses `print: 1.5` (OBS-5, OBS-14).
- Reading apps: not established.
- What we should do: emit no non-integer number in a signed document. Every number LCP defines is an integer (`rights/print`, `rights/copy`, `links/length`). Our verifier would refuse a licence holding one, as unverifiable.
- PO decision: yes (product behaviour: refusing non-integer extension values).

### AMB-CRY-3: escaping in strings

- Specification: escape only `\`, `"` and U+0000 to U+001F, with upper-case hex (LCP-5.3-7, LCP-5.3-8). It does not say whether the RFC 4627 two-character escapes (`\n`, `\t`, ...) count as the required escaping.
- Observed server: signs `\b \f \n \r \t`, other controls as lower-case `\u00xx`, and U+2028 and U+2029 escaped; a verifier following rule 5 literally rejects such licences (OBS-14).
- RFC 8785 matches the observed server except for U+2028 and U+2029.
- Reading apps: not established (private library). Issue [thorium-reader-doc#314](https://github.com/edrlab/thorium-reader-doc/issues/314) shows an EDRLab developer concerned that JSON serialisers differ where the signature depends on the canonical form (comment of 2026-07-04).
- What we should do: avoid the difference. Inference: if signed strings never hold U+0000 to U+001F, U+2028 or U+2029, the three forms produce the same bytes, so our server could refuse or replace those characters in every string it signs. Otherwise the escaping must follow the observed server, which is the only one shown to be accepted.
- PO decision: yes (also listed in the observation document).

### AMB-CRY-4: ordering outside the Basic Multilingual Plane

- Specification: sort by Unicode code point (LCP-5.3-3). RFC 8785 §3.2.3 sorts by UTF-16 code unit. Our experiment: the names U+E000 and U+1F600 sort `E000, 1F600` by code point and `1F600, E000` by UTF-16.
- Observed server: not observed, no way to add non-ASCII member names (OBS-13).
- Reading apps: not established.
- What we should do: sort by code point as written. Every member name LCP and its registries define is ASCII, so the two orders agree on them; our server would emit only ASCII member names, including extension URIs.
- PO decision: no.

### AMB-CRY-9: what the canonical form is computed from

- Specification: §5.5.2 removes the signature and computes the canonical form "of the License Document" (LCP-5.5.2-2, LCP-5.5.2-3); it does not say how duplicate member names, invalid UTF-8 or lone surrogates are treated.
- Observed server: replaces lone surrogates and invalid UTF-8 with U+FFFD and signs the result (OBS-16); serves bytes that differ from the signed ones (OBS-15).
- Reading apps: Swift and Thorium hand the downloaded text to the private library; Kotlin hands it a text re-serialised by `org.json` ([`LicenseValidation.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/LicenseValidation.kt), [`LicenseDocument.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/model/LicenseDocument.kt)). Inference: the library parses and canonicalises; it cannot hash the served bytes.
- What we should do: sign our in-memory model, never text; as a verifier, refuse duplicate names, invalid UTF-8 and lone surrogates rather than guess.
- PO decision: no.

## Signature

| Step (LCP §5.4) | Rule | Row |
|---|---|---|
| Order | Perform the steps in order | LCP-5.4-1 |
| 1 | Build the canonical form (above) | LCP-5.4-2 |
| 2 | RSASSA-PKCS1-v1_5 with SHA-256 over those bytes, with the private key of the Provider Certificate | LCP-5.4-3, LCP-5.2.1-4 |
| 3 | `signature/value` = base64 of the signature | LCP-5.4-4, LCP-3.8-5 |
| 4 | `signature/certificate` = base64 of the DER Provider Certificate | LCP-5.4-5, LCP-5.4-6, LCP-3.8-4, LCP-5.2.1-3 |
| | `signature/algorithm` = the `rsa-sha256` URI | LCP-3.8-2, LCP-3.8-3 |

- The licence must have a `signature` object (LCP-3.8-1); LCP §3.8 points to §5 for its processing (LCP-3.8-6).
- Our recovery of an observed licence signature with the public key of its certificate gave a PKCS#1 v1.5 block whose DigestInfo is `SEQUENCE { SEQUENCE { OID sha256, NULL }, OCTET STRING (32 bytes) }`; the signature is 512 bytes (684 base64 characters) for the RSA 4096-bit test key (OBS-17).
- LCP §5.1 (informative) describes verification as decrypting the signature with the public key and comparing hashes; §5.5.2 says "recalculate the signature" (LCP-5.5.2-4). Inference: for RSASSA-PKCS1-v1_5 both readings reduce to the same check, because the scheme is deterministic.
- The `signature` member order is free: it is removed before canonicalisation (LCP-5.3-2); the observed server writes `certificate`, `value`, `algorithm` (OBS-3).

## Public key infrastructure

| Item | Rule | Source |
|---|---|---|
| Provider Certificate | X.509 v3, issued and signed by the License Authority with the Root Certificate | LCP-5.2.1-1 |
| Subject | should represent the Content Provider | LCP-5.2.1-2 |
| In every licence | the Provider Certificate in `signature/certificate` | LCP-5.2.1-3 |
| Signing key | the private key paired with that certificate | LCP-5.2.1-4 |
| Validity | the certificate was valid at `issued` and is not revoked | LCP-5.2.1-5, LCP-5.2.1-6 |
| Root Certificate | X.509 v3 from the License Authority, embedded in the reading system, kept up to date | LCP-5.2.2-1, LCP-5.2.2-2, LCP-5.2.2-3 |
| Reading system | checks the certificate's signature with the root, keeps a CRL, checks revocation, checks expiry at the last update | LCP-5.5.1-1, LCP-5.5.1-2, LCP-5.5.1-3, LCP-5.5.1-4 |
| Reading system | validates the signature by the steps of §5.5.2, in order | LCP-5.5.2-1, LCP-5.5.2-5 |

- RFC 5280 §6.1.1 validates a path at "the current date/time"; LCP §5.2.1 and §5.5.1 replace that with a licence time. RFC 5280 §4.1.2.5 makes the validity period `notBefore` to `notAfter`, inclusive. A CA certificate that validates certificate signatures carries a critical basic constraints extension (RFC 5280 §4.2.1.9); `keyCertSign` needs `cA` (§4.2.1.3).
- The test root and the provider certificate fit these rules: root `CA:TRUE, pathlen:0`, key usage Certificate Sign and CRL Sign; provider `CA:FALSE`, Digital Signature (OBS-17).

### AMB-CRY-5: when the certificate must be valid

- Specification: valid at the time in `issued` (LCP-5.2.1-5); not expired when the licence was "last updated" (LCP-5.5.1-4), which for a licence with `updated` is that time.
- Observed server: a fresh licence keeps `issued` and gets a new `updated` (OBS-29). The test provider certificate runs to 2036 (OBS-17), so no expiry was seen.
- Reading apps: the libraries report "License has been issued by an expired certificate" (Kotlin [`LcpError.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/LcpError.kt), error 111 in [`LcpClient.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/LcpClient.kt)); Thorium shows it with the licence issue date ([`main/services/lcp.ts`](https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/services/lcp.ts)). Which date the library checks is not established.
- What we should do, as issuer: sign only with a certificate valid at both `issued` and `updated`, and never with an expired one.
- Certificate rotation: under the new certificate, LCP-5.2.1-5 cannot hold for a licence whose `issued` is earlier than that certificate's `notBefore` and keeps its value, as the observed server keeps it (OBS-29) and the [LCP analysis](lcp-analysis.md#profile-upgrade) infers it should. A licence left unchanged does not fail on expiry, which is checked at its last update (LCP-5.5.1-4).
- PO decision: yes, including how to refresh such a licence (LSD):

| Option | Keeps | Costs |
|---|---|---|
| A. Sign with the old certificate, same `issued` | both certificate rules and `issued` as first issue (LCP-3.3-2) | works only until the old certificate expires or is revoked, and while reading apps trust its root; the server holds several credentials |
| B. Sign with the new certificate, new `issued` | both certificate rules | `issued` is no longer the date of first issue (LCP-3.3-2), though the example of the [Profile Upgrade note](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md) gives a new one |
| C. Sign with the new certificate, same `issued` | `issued` as first issue | breaks LCP-5.2.1-5; whether reading apps refuse it is not established |
| D. Refuse to refresh it | no licence that breaks a certificate rule | a renewed end date never reaches the device, so renewal has to be refused too |

- Inference: A is the only option that refreshes without departing from a rule, and only while the old certificate lasts.

### Issuer duties and reading-system checks

| Ours, as issuer | A reading system's (out of scope rows) |
|---|---|
| Hold the Provider Certificate and its key; sign every licence (LCP-5.2.1-3, LCP-5.2.1-4) | Validate the certificate against its embedded root (LCP-5.5.1-1) |
| Sign only with a certificate valid at `issued` and not revoked (LCP-5.2.1-5, LCP-5.2.1-6) | Keep a CRL and check revocation (LCP-5.5.1-2, LCP-5.5.1-3) |
| Emit the canonical form exactly (LCP-5.4-2) | Check expiry at the last update (LCP-5.5.1-4) |
| | Validate the signature (LCP-5.5.2-1, LCP-7.2-4, LCP-7.4-1) |

Open question: whether our tooling repeats the reading-system checks (path to a configured root, CRL, dates) when it issues or audits a licence. LCP binds only the reading system to them; the observed `lcpchecker` checks the signature but, by inference, not the chain or revocation (observation document, `lcpchecker` results).

## Test and production certificates

| Item | Fact | Source |
|---|---|---|
| Test root | `CN=EDRLab Readium LCP test CA`, RSA 4096, 2026-03-23 to 2038-03-20 | OBS-17 |
| Test provider certificate | `CN=Test provider certificate`, RSA 4096, 2026-03-23 to 2036-03-20, no CRL distribution point | OBS-17 |
| Rotation in readium-lcp-server | commit [`7edf2b8`](https://github.com/readium/readium-lcp-server/commit/7edf2b86c0873f75579de07148fe50819ade11c8), 2026-03-23T17:20:27Z, files `test/cert/cert-edrlab-test.pem` and `test/cert/privkey-edrlab-test.pem` (date and names read through the GitHub API; the diff, which holds a private key, was not opened) | GitHub API |
| Older licences rejected | Thorium 3.4.0 refused basic-profile licences from a retailer with "Invalid LCP license certificate signature"; an EDRLab developer said they were made with an outdated certificate "which has since been replaced", linking commit `7edf2b8` (2026-07-04) | [thorium-reader-doc#314](https://github.com/edrlab/thorium-reader-doc/issues/314) |
| Production CA | the CRL bundled in Thorium is issued by `O=edrlab.org, OU=edrlab.org LCP, CN=EDRLab CA`, signed `sha256WithRSAEncryption`, last update 2026-09-13, next 2026-09-18, five entries | decoded with `openssl crl` from [`lcp-certificate.ts`](https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/parser/epub/lcp-certificate.ts) |
| CRL URLs | `http://crl.edrlab.telesec.de/rl/EDRLab_CA.crl` (all three apps); `.../Readium_LCP_Root_CA.crl` named as the authority list (Thorium) | same, Kotlin [`CRLService.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/CRLService.kt), Swift [`CRLService.swift`](https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Services/CRLService.swift) |

- Inference: the test root's `notBefore` (OBS-17, from edrlab/lcp-server, not from that commit) falls on the rotation date, so the root and provider certificate seem to have been replaced together on 2026-03-23, and reading apps whose library embeds only the new test root reject licences signed under the old one. The issue confirms the rejection for Thorium 3.4.0 and names the commit; that the cause is the embedded root is not stated.
- Inference: the CRL that the apps download is the production CA's, so it says nothing about test certificates, which name no CRL (OBS-17).
- Not established: the production root certificate, its validity, the provider certificate profile EDRLab issues, and how often the CRL changes beyond the one seen.
- The proposal's constraint stands: interoperability tests with reading apps are expected to need EDRLab's published test certificate and key, while tests use throwaway keys; that is for the product owner.

## Production profiles

What is public:

- Identifiers: the registry lists `http://readium.org/lcp/profile-1.0`, "Production Encryption Profile 1.0, defined by EDRLab" ([profiles registry](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/registries/profiles.md)). The three apps also accept `http://readium.org/lcp/profile-2.0` to `profile-2.9` (Kotlin `LicenseValidation.kt`, Swift [`LCPClient.swift`](https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/LCPClient.swift), Thorium [`lcp.ts`](https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/parser/epub/lcp.ts)). Thorium also requires `sha256` and `aes256-cbc` as the `user_key` and `content_key` algorithms for all of them.
- EDRLab's [encryption profiles page](https://www.edrlab.org/readium-lcp/encryption-profiles/): profile 1.0 dates from 2017, was reported breached in 2022, and was superseded in 2024 by ten profiles 2.0 to 2.9; each provider picks one at random and can change it.
- The [Profile Upgrade note](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md) says a new profile may change algorithms and "the secret routine that constructs the user-key from the user-passphrase", and keeps encrypted publications and Content Keys unchanged across profiles (NOTE-PU-1, NOTE-PU-2).
- What EDRLab delivers to a provider after the Terms of Use are signed: an X.509 certificate identifying the provider, its private key, "a small software library to integrate into the LCP server code", and a script to patch the server; the material is confidential ([become a licence provider](https://edrlab.org/?p=9165), step 6).
- How the observed server links it: a static archive `libuserkey.a` for Linux on amd64, built in with cgo under the build tag `PLCP`; production certificate and key files beside it (OBS-32).
- In reading apps the library is closed: Kotlin loads `org.readium.lcp.sdk.Lcp` by reflection, Swift takes an `LCPClient` facade, Thorium loads a native `lcp.node` (sources above).

What stays unknown:

- The production user-key routine, any other algorithm change, and the interface of the server library: its name suggests a user-key function (OBS-32), which is an inference, not a fact.
- Whether the library is available for other platforms, or callable from anything but Go through cgo.
- Whether the Terms of Use allow linking it into an MIT-licensed server.

Open question for EDRLab: the server library's interface, platforms and licence terms.

## Secrets our server holds or receives

| Secret | Where it comes from | What protecting it requires | Source |
|---|---|---|---|
| Content Key, one per publication | generated at encryption | anyone with it decrypts every copy; keep it out of logs and errors; whether it is encrypted at rest is the product owner's (the observed server stores it in clear and notifies it in clear, OBS-9, OBS-31) | LCP §3.4 |
| User Key (`SHA-256` of the passphrase) | the integrating platform | equivalent to the passphrase for every licence of the user (LCP-4.4-1); receive it only over secure channels (LCP-4.4-5, LCP-4.4-6); whether we store it is the product owner's (the observed server does not, OBS-31) | LCP §4.4 |
| User Passphrase | only if our API accepts it | must never travel in plain text (LCP-4.4-4); should be strong (LCP-4.4-3); we would hash and forget it | LCP §4.4 |
| Hashed passphrase sent to reading apps | the Key Retrieval note | sent only to an authenticated user (NOTE-KR-1) | Key Retrieval note |
| Text hint and hint page | the integrating platform | not secret, but may reveal the passphrase; should help the user (LCP-4.3-1, LCP-4.3-2, LCP-3.4-8) | LCP §4.3 |
| Encrypted user fields | the integrating platform | personal data; encrypted only under the User Key | LCP-3.7-10 |
| Provider private key | EDRLab (production) or throwaway (tests) | anyone with it signs licences readers trust; never in the repository, logs or errors | LCP §5.2.1, `AGENTS.md` |
| Production library | EDRLab | confidential; stays outside the repository | proposal D6 |

Inference: LCP-4.4-2 ("special care") and the SHA-256-only User Key mean a weak passphrase is open to brute force by anyone holding a licence, since `key_check` lets an attacker test guesses offline; passphrase strength is the platform's (LCP-4.4-3).

## Reading apps

| | Kotlin toolkit | Swift toolkit | Thorium desktop |
|---|---|---|---|
| Hands the private library | the licence re-serialised by `org.json`, the hashed passphrase, the CRL in PEM | the downloaded licence text, the hashed passphrase, the CRL in PEM | the downloaded licence text, the hashed passphrase, the CRL in PEM |
| Profile check before the library | outside production, only the basic profile; with the library, the list above | the library's list, or the list above | the list above, plus the two algorithms |
| CRL | fetched from the URL above, cached, refreshed after 7 days, kept only if it parses as X.509 | fetched from the URL above, refreshed after 7 days | fetched from the URL above (`src/main.ts`), with a CRL bundled at build time as fallback |
| Errors reported by the library | 11 licence outside its dates, 101 revoked, 102 certificate not signed by the CA, 111 issued by an expired certificate, 112 signature mismatch, 121 invalid context, 131 Content Key decryption failed, 141 key check failed, 151 content decryption failed | declares the same nine as `LCPClientError` cases (licence out of date, certificate revoked, certificate signature invalid, licence signature date invalid, licence signature invalid, context invalid, content key decrypt error, user key check invalid, content decrypt error) | codes 1 (no correct User Key), 11, 101, 102, 111, 112, 121, 131, 141 and 151 |
| Without the production library | cannot run with no library at all; with the test library only the basic profile is allowed, which a probe with a bundled production licence detects | not established | key check and Content Key in JavaScript, with no signature check |

Sources: Kotlin `LicenseValidation.kt`, `LcpClient.kt`, `CRLService.kt`, [`LcpService.kt`](https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/LcpService.kt); Swift `LCPClient.swift`, `License/LicenseValidation.swift`, `Services/CRLService.swift`; Thorium `r2-lcp-js/parser/epub/lcp.ts`, `lcp-certificate.ts`, `main/services/lcp.ts`, `main.ts`, at the commits under [Sources](#sources).

- Signature verification, canonicalisation, certificate path, revocation and date checks all happen inside the private library, called through `createContext`. How it canonicalises, which root it embeds, and which licence date it checks cannot be established from public sources.
- The error codes show that the library checks revocation, the CA signature, the certificate date and the licence signature, in line with LCP-5.5.1-1, LCP-5.5.1-3, LCP-5.5.1-4 and LCP-5.5.2-5.
- Inference: code 11 means the library also checks `rights.start` and `rights.end` itself. Kotlin expects never to see it, because the toolkit checks the dates before calling the library (`LcpClient.kt`).

## Primitives an implementation needs

| Primitive | Used for | Source |
|---|---|---|
| SHA-256 | User Key, publication `hash`, signature digest | LCP-6.3-4, LCP-6.3-5 |
| AES-256 block cipher in CBC mode, without built-in padding | Content Key, `key_check`, user fields, resources | LCP-6.3-2, LCP-6.3-3 |
| XML Encryption padding: add, and strip with a sanity check | every encrypted value | XML Encryption 1.1 §5.2.1 |
| Cryptographically secure random bytes | IVs, Content Keys, pad bytes | NIST SP 800-38A App. C for IVs; Inference, above, for the rest |
| RSASSA-PKCS1-v1_5 with SHA-256, sign and verify | `signature/value` | RFC 9231 §2.3.2 |
| X.509 v3 DER parsing; path validation at a given time; CRL parsing | `signature/certificate`, our own checks | LCP §5.2, RFC 5280 §6 |
| Base64 (standard alphabet, padded) and hex | licence values, `pass_hash`-style input | LCP §3.4, OBS-7 |
| Raw Deflate and inflate | resources before encryption | LCP-2.2-3 |
| A JSON serialiser we control byte for byte | the canonical form | LCP §5.3 |

## Room for a post-quantum profile

- A profile is a URI in `encryption/profile` with one algorithm URI per target (LCP-6.2-1, LCP-6.2-3); a post-quantum profile would need its own URI, an algorithm URI for the signature target at least, and its own certificate type.
- `content_key/algorithm`, `user_key/algorithm` and `signature/algorithm` already carry the choice per licence (LCP-3.4-6, LCP-3.4-9, LCP-3.8-2), and the Profile Upgrade note lets one status document offer licences in several profiles (NOTE-PU-1).
- Inference: no existing reading app would open such a licence, since all three check the profile against a fixed list (above); `AGENTS.md` keeps such profiles disabled and never issued to a legacy reader.

## Other ambiguities

### AMB-CRY-6: pad bytes

- Specification: the N-1 pad bytes are arbitrary (XML Encryption 1.1 §5.2.1, via LCP-6.3-2 and LCP-6.3-3).
- Observed server: random bytes (OBS-8).
- Reading apps: the toolkits read only the last byte (above); the private library's check is not established.
- What we should do: Inference: PKCS#7 bytes (each equal to N) are one choice of arbitrary bytes, so they satisfy XML Encryption and also any decryptor that checks PKCS#7; random bytes match the observed server. Either is conformant.
- PO decision: yes (cryptographic design).

### AMB-CRY-7: encoding of encrypted user fields

- Specification: encrypted with the User Key and the `content_key` algorithm (LCP-3.7-10); no encoding given; the [license schema](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/license.schema.json) types `email` and `name` as strings. The §3.7 example value is not valid base64.
- Observed server: base64 of `IV || C` over the UTF-8 value (OBS-6, OBS-8).
- Reading apps: no code that decrypts a user field was found in the three; use inside their libraries is not established.
- What we should do: the observed form, the same as `key_check` and `content_key/encrypted_value`.
- PO decision: yes (compatibility).

### AMB-CRY-8: User Key length

- Specification: SHA-256 gives 32 bytes (LCP-4.2-3); `aes256-cbc` needs a 256-bit key (LCP-6.3-3).
- Observed server: accepts a 16-byte `pass_hash` and encrypts with AES-128 while declaring `aes256-cbc` (OBS-7).
- Reading apps: not established.
- What we should do: refuse any User Key that is not 32 bytes.
- PO decision: no.

## Corrections reported to other documents

- OBS-8: a decryptor that checks PKCS#7 padding does not reject every observed value; it accepts one when `N` is 1 or the random bytes equal `N`.
- The note on LCP-5.3-3 in the feature matrix is confirmed by the experiment above, and OBS-13 and OBS-17 were reproduced where we repeated them.

## Decisions for the product owner

- AMB-CRY-2: whether signed documents may hold non-integer numbers, or our server refuses them.
- AMB-CRY-3: which string escaping our server signs with, or whether it refuses or replaces control characters, U+2028 and U+2029 in signed strings.
- AMB-CRY-5: which licence time the Provider Certificate must cover (`issued`, `updated` or both), and licence refresh after a certificate rotation (options A to D).
- AMB-CRY-6: random or PKCS#7 pad bytes.
- AMB-CRY-7: the encoding of encrypted user fields (base64 of IV and cipher text, as observed, recommended). AMB-LCP-9 is the same question, counted here.
- Whether our tooling repeats the reading-system checks (path, CRL, dates) when issuing or auditing licences.
- Whether Content Keys and User Keys are stored, and encrypted at rest (with the observation document's decision on Content Keys).
- Whether our API accepts passphrases at all, or only User Keys.
- Whether interoperability tests may use EDRLab's published test certificate and key, against the throwaway-key rule.

## Sources

| Source | Version | Licence | Read |
|---|---|---|---|
| [Readium LCP 1.0](https://readium.org/lcp-specs/releases/lcp/latest) §3.3 to §3.8, §4, §5, §6, Normative References | Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b` | BSD 3-Clause | 2026-12-25 |
| [LCP Encryption Profiles Registry](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/registries/profiles.md) | same commit | BSD 3-Clause | 2026-12-25 |
| [License schema](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/license.schema.json) | same commit | BSD 3-Clause | 2026-12-25 |
| [LCP Profile Upgrade 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md) | Revision 1, same commit | BSD 3-Clause | 2026-12-25 |
| [XML Encryption Syntax and Processing 1.1](https://www.w3.org/TR/xmlenc-core1/) §5.2, §5.2.1, §5.2.3, §5.8.2 | W3C Recommendation | not stated on the page read | 2026-12-25 |
| [RFC 9231](https://www.rfc-editor.org/rfc/rfc9231) §2.3.1, §2.3.2 | July 2022, obsoletes RFC 6931 | IETF Trust, BCP 78 | 2026-12-25 |
| [NIST SP 800-38A](https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-38a.pdf), Appendix C | 2001 Edition, December 2001 | stated as not subject to copyright | 2026-12-25 |
| [RFC 5280](https://www.rfc-editor.org/rfc/rfc5280) §4.1.2.1, §4.1.2.5, §4.2.1.3, §4.2.1.9, §4.2.1.13, §6.1.1 | RFC 5280 | not checked | 2026-12-25 |
| [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785) §3.1, §3.2.1 to §3.2.3 | RFC 8785, for comparison only | not checked | 2026-12-25 |
| [Readium Kotlin toolkit](https://github.com/readium/kotlin-toolkit), `readium/lcp/src/main/java/org/readium/r2/lcp/` | `89b96c20c447d0aec17db57a06456b7decffde4c` | BSD 3-Clause | 2026-12-25 |
| [Readium Swift toolkit](https://github.com/readium/swift-toolkit), `Sources/LCP/` | `56821b0e0454a9213635c789a1242953633e2559` | BSD 3-Clause | 2026-12-25 |
| [Thorium Reader](https://github.com/edrlab/thorium-reader), `src/r2-xxx-js/r2-lcp-js/`, `src/main/services/lcp.ts`, `src/main.ts`, `src/utils/lcp.ts` | `d0cf2ac629d39dba23594579eeac6b1a736c9469` | BSD 3-Clause | 2026-12-25 |
| [readium-lcp-server commit `7edf2b8`](https://github.com/readium/readium-lcp-server/commit/7edf2b86c0873f75579de07148fe50819ade11c8), date and file names through the GitHub API only | that commit | not applicable | 2026-12-25 |
| [thorium-reader-doc issue 314](https://github.com/edrlab/thorium-reader-doc/issues/314) | thread as of 2026-12-25 | not applicable | 2026-12-25 |
| [EDRLab, Become an LCP license provider](https://edrlab.org/?p=9165) | undated page | not stated | 2026-12-25 |
| [EDRLab, LCP Encryption Profiles](https://www.edrlab.org/readium-lcp/encryption-profiles/) | undated page | not stated | 2026-12-25 |
| [Feature matrix](../implementation/feature-matrix.md) and [observation document](../implementation/observed-lcp-server.md) | this repository | MIT | 2026-12-25 |

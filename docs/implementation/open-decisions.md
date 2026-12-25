# Open decisions

The choices that [`AGENTS.md`](../../AGENTS.md) reserves for the product owner and that Phase 0 leaves open. Each has its context, options, a recommendation and a consequence. Every entry is now decided: see [Decisions taken](#decisions-taken). The records in `docs/decisions/` state each decision; this document keeps the options weighed.

## Reading this document

- `OD-<n>` is this document's ID. It is never renumbered or reused. `ARCH-`, `AMB-`, `NOTE-` and `EXT-` are the IDs of the sources.
- Entries are grouped by the first phase of the roadmap that needs the answer, with the phases divided as in the [estimate](estimate.md).
- Context comes from the linked documents. Options and recommendations are proposals of this document. Inference: every consequence is a prediction.

## Decisions taken

All entries were decided on 2026-12-25, during an unsupervised run in which the product owner role was delegated. Each takes its recommended option, except the two departures below.

| Record | Entries |
| --- | --- |
| [0009](../decisions/0009-crate-set-and-production-profile-plugin.md): crate set, production-profile plug-in, no worker | OD-3, OD-24, OD-66 |
| [0010](../decisions/0010-canonical-form-and-signing.md): canonical form, signing, verification | OD-4, OD-5, OD-27, OD-28, OD-29 |
| [0011](../decisions/0011-license-wire-format.md): License Document wire format | OD-6, OD-7, OD-8, OD-9, OD-10, OD-31, OD-32, OD-33, OD-34, OD-35, OD-36, OD-37, OD-38 |
| [0012](../decisions/0012-cryptography-and-keys-at-rest.md): cryptographic backend, padding, keys at rest | OD-13, OD-14, OD-25, OD-26, OD-40 |
| [0013](../decisions/0013-publication-protection.md): publication protection | OD-15, OD-16, OD-17, OD-18, OD-19, OD-20, OD-21, OD-22, OD-23 |
| [0014](../decisions/0014-status-lifecycle.md): status lifecycle | OD-41, OD-42, OD-43, OD-44, OD-45, OD-46, OD-47, OD-48, OD-49, OD-50, OD-51, OD-52, OD-53, OD-54, OD-57, OD-58, OD-61 |
| [0015](../decisions/0015-api-access-and-privacy.md): API contracts, access, privacy | OD-30, OD-55, OD-56, OD-59, OD-60, OD-62, OD-63, OD-64, OD-65, OD-67 |
| [0016](../decisions/0016-clean-room-and-test-material.md): clean room, test material | OD-1, OD-2, OD-11, OD-12, OD-39, OD-68 |

Departures from the recommendation:

- OD-13: option (c), not (a). `aws-lc-rs` for RSA signing and verification and AES-256-GCM at rest; RustCrypto `aes`, `cbc` and `sha2` for the LCP value and resource format, so resources stream with XML Encryption padding and unpadded decryption needs no mode chained by hand; `rustls-webpki` for path and CRL checks; random bytes from `getrandom`, RSA blinding from AWS-LC's own generator.
- OD-28: neither option as written. Sign with a credential whose certificate is valid at both `issued` and `updated`; if none is, with one valid at `updated` (the reading-system check, LCP §5.5.1) and a warning in the log; if none is valid at `updated`, refuse. The middle step conflicts with LCP-5.2.1-5, as record 0010 states.

OD-39 and OD-68 are human actions, decided but not done: EDRLab has not been asked for the test-grade library, and no device has been bought.

## Decide first

- Clean room and secrets: OD-1, OD-2, OD-11.
- Cryptographic design: OD-4, OD-13, OD-25, OD-28, OD-40.
- Who can act on a loan or a server, and personal data: OD-55, OD-59, OD-65.

## Phase 1: workspace and foundations

| ID | Source and context | Options | Recommendation | Consequence |
| --- | --- | --- | --- | --- |
| OD-1 | Whether agents writing production code may read the Go servers' source. `AGENTS.md` asks to build from the specifications and never translate or copy; [provenance](provenance.md#go-source) records that one proposal-stage agent read routing code. | (a) no agent that writes or reviews production code opens a `.go` file; (b) as (a), but a separate agent may read named files, on the owner's yes per question, and writes prose only; (c) any agent may read them to understand behaviour | (a) | Behaviour comes from the specifications, the [observation](observed-lcp-server.md) and black-box runs; what they cannot show stays unknown until the owner allows (b). |
| OD-2 | Whether files produced by the Go server may be committed as test fixtures. Its [observed](observed-lcp-server.md) licences carry EDRLab's test certificate and its signature, and their keys are checked only with the passphrase; `AGENTS.md` keeps passphrases out of the repository and asks for throwaway keys. | (a) none committed: tests make them at run time with the server outside the repository; (b) commit outputs made with credentials and passphrases of ours, without the passphrases; (c) commit outputs under EDRLab's test key, without passphrases | (a) | Interoperability tests need Docker and the server built outside the repository, and are reported as not run without them. Expected values in committed tests are written by us. |
| OD-3 | [ARCH-1](../architecture/architecture-proposal.md#decisions-for-the-product-owner): the crate set. | (a) the nine proposed crates; (b) the roadmap's fifteen; (c) one library crate and two apps | (a) | The workspace is created with these boundaries; a later change moves public APIs. |
| OD-4 | [AMB-CRY-3](../specifications/cryptography-analysis.md#amb-cry-3-escaping-in-strings): escaping in the signed form. LCP §5.3 and the observed server differ (OBS-14); the reading libraries are closed. | (a) refuse control characters, U+2028 and U+2029 in every string we sign, so the forms agree; (b) sign as the observed server does; (c) sign as LCP §5.3 words it | (a), and verify other licences in the observed server's form | Names or titles with line breaks or tabs are rejected; our licences verify under either reading. |
| OD-5 | [AMB-CRY-2](../specifications/cryptography-analysis.md#amb-cry-2-non-integer-numbers): non-integer numbers have no settled canonical form. | (a) sign none and refuse to verify a licence holding one; (b) sign none, verify with a form we pick; (c) allow them with a form we pick | (a) | Extension values cannot be decimals. |
| OD-6 | [AMB-LCP-2](../specifications/lcp-analysis.md#amb-lcp-2-type-of-a-link-length): type of a link `length`. | (a) write an integer, report a string as a schema violation; (b) also convert a string silently | (a) | Matches the schema; a string from another producer is visible. |
| OD-7 | [AMB-LCP-3](../specifications/lcp-analysis.md#amb-lcp-3-links-as-object-or-array): `links` as object or array. | (a) array only, both ways; (b) also read an object | (a) | A licence with a `links` object is refused. |
| OD-8 | [AMB-LCP-5](../specifications/lcp-analysis.md#amb-lcp-5-extra-members-in-user_key-and-signature): extra members in `user_key` and `signature`. | (a) write none, warn on reading; (b) write none, refuse on reading | (a) | Follows LCP-7.2-1 when reading and LCP-schema-5 and LCP-schema-6 when writing. |
| OD-9 | [AMB-LCP-6](../specifications/lcp-analysis.md#amb-lcp-6-date-and-time-format): date and time format. | (a) write `YYYY-MM-DDTHH:MM:SSZ` in UTC; (b) keep the request's offset and fraction, as the observed server does (OBS-3) | (a) | The Kotlin and Swift parsers accept the form; the caller's offset is not echoed. |
| OD-10 | [AMB-LCP-8](../specifications/lcp-analysis.md#amb-lcp-8-rel-as-string-or-array): `rel` as string or array. | (a) write one string per link, read both; (b) write an array for several relations | (a) | Thorium, which compares one string, finds the links. |

## Phase 2: cryptography and publications

| ID | Source and context | Options | Recommendation | Consequence |
| --- | --- | --- | --- | --- |
| OD-11 | Whether tests may use EDRLab's published test certificate and key. `AGENTS.md` asks for throwaway keys; apps validate against their embedded root (LCP §5.5.1, LCP-5.5.1-1); see the [compatibility matrix](compatibility-matrix.md#what-a-reading-app-checks). | (a) throwaway keys only; (b) automated tests use throwaway keys, and hand-run reading-app checks may load the test pair from outside the repository; (c) automated interoperability tests may load it too | (b), the compatibility matrix's recommendation narrowed to hand-run checks | A written exception in `AGENTS.md`; the pair is never committed, logged or copied. With (a), no released app can be claimed before production. |
| OD-12 | [Manual reading-app checks](compatibility-matrix.md#decisions-for-the-product-owner): reading apps are checked by hand. | (a) the owner or operator runs a written checklist for each release that claims compatibility; (b) claim only what automated checks prove | (a) | Each claim is a dated check of a named app and profile. |
| OD-13 | [ARCH-15](../architecture/architecture-proposal.md#decisions-for-the-product-owner): cryptographic backend; see [the timing advisory](../architecture/architecture-proposal.md#rsa-and-the-timing-advisory). | (a) `aws-lc-rs`, with `rustls-webpki` for paths; (b) RustCrypto with `rsa` 0.10; (c) RustCrypto, `aws-lc-rs` for RSA signing only | (a) | The build needs a C compiler and keeps extra licence notices. `aws-lc-rs` streams CBC only with PKCS#7 padding and blinds RSA with its own generator, so (a) also settles OD-14 for streamed encryption; RustCrypto `cbc` streams unpadded. |
| OD-14 | [AMB-CRY-6](../specifications/cryptography-analysis.md#amb-cry-6-pad-bytes): pad bytes. XML Encryption allows any; the observed server writes random ones (OBS-8). | (a) PKCS#7 bytes; (b) random bytes | (a) | Values also decrypt where PKCS#7 is checked, and test vectors are simpler. |
| OD-15 | [AMB-PUB-2](../specifications/publication-analysis.md#amb-pub-2-entries-already-in-encryptionxml): obfuscated fonts and other protected input. | (a) keep obfuscated fonts outside LCP, reject other protection; (b) deobfuscate fonts and encrypt them with LCP | (a) | Obfuscated fonts stay readable without a licence. |
| OD-16 | [AMB-PUB-3](../specifications/publication-analysis.md#amb-pub-3-the-cover-of-an-epub-2): the EPUB 2 cover. | (a) leave clear; (b) encrypt | (a) | A library can show the cover before the passphrase. |
| OD-17 | [AMB-PUB-4](../specifications/publication-analysis.md#amb-pub-4-entries-no-package-document-lists): entries no package document lists. | (a) copy clear; (b) encrypt; (c) drop | (a) | Anyone can read those files. |
| OD-18 | [Strictness](../specifications/publication-analysis.md#decisions-for-the-product-owner) with publisher files. | (a) reject only dangerous or unreadable input; (b) reject every OCF violation | (a) | Some non-conforming books are accepted; each hostile case stays a rejection. |
| OD-19 | [Size limit](../specifications/publication-analysis.md#decisions-for-the-product-owner) of a publication. | (a) an operator setting with a default; (b) a fixed limit; (c) none | (a) | Phase 2 picks the default; the operator can raise it. Parse time cannot be a limit in-process. |
| OD-20 | [AMB-PUB-6](../specifications/publication-analysis.md#amb-pub-6-deflate-before-encrypting-the-pdf): Deflate the PDF before encrypting it; PDF-8 may or may not forbid it. | (a) do not deflate; (b) deflate | (a) | Readers keep random access; downloads are larger. |
| OD-21 | [AMB-PUB-7](../specifications/publication-analysis.md#amb-pub-7-size-and-encrypted-properties-of-the-pdf): size and `encrypted` properties of the PDF. | (a) `size` and `originalLength`, no `profile`; (b) also `profile`, as the Readium encryption module requires | (a) | One package serves every profile, departing from that module. |
| OD-22 | [PDF cover](../specifications/publication-analysis.md#decisions-for-the-product-owner). | (a) the operator's image, else none; (b) render page 1 with a permissively licensed renderer | (a) | Some PDFs have no cover; no renderer is added. |
| OD-23 | [PDF title](../specifications/publication-analysis.md#decisions-for-the-product-owner). | (a) the operator's, else the PDF's metadata, else the file name; (b) require the operator's | (a) | A title can come from unchecked PDF metadata. |

## Phase 3: licensing engine

| ID | Source and context | Options | Recommendation | Consequence |
| --- | --- | --- | --- | --- |
| OD-24 | [ARCH-2](../architecture/architecture-proposal.md#production-profile): how EDRLab's production library plugs in. Its interface is not public. | (a) a crate outside the repository with the operator's own `main`; (b) a shared library loaded at run time; (c) a separate process on a local socket; (d) EDRLab's patch script | (a), with (c) if it can only be called from Go; confirm after [EDRLab answers](edrlab-questions.md) | The operator builds the production binaries. |
| OD-25 | [ARCH-4](../architecture/architecture-proposal.md#producing-a-fresh-licence): what a fresh licence is made from. | (a) reuse the encrypted values of the first issue; (b) store the User Key encrypted; (c) ask the operator's system each time | (a) | No User Key is stored, but the reused values are encrypted under the User Key and allow offline passphrase guessing, so they are protected at rest with OD-40. Existing licences keep the old passphrase, and reach a later profile only if the User Key is supplied again. |
| OD-26 | [ARCH-5](../architecture/architecture-proposal.md#decisions-for-the-product-owner): passphrases in the admin API (LCP-4.4-5). | (a) 32-byte User Key only; (b) key or passphrase, hashed on arrival | (a) | The operator's platform hashes; the server never sees a passphrase. |
| OD-27 | [ARCH-12](../architecture/architecture-proposal.md#private-key-certificate-and-revocation): loading the private key. EDRLab's delivery format is unknown. | (a) an unencrypted file, refused if others can read it; (b) encrypted PKCS#8 with a passphrase file; (c) a hardware or cloud key service | (a) first | File permissions protect the key; (c) needs a signer interface later. |
| OD-28 | [AMB-CRY-5](../specifications/cryptography-analysis.md#amb-cry-5-when-the-certificate-must-be-valid): which time the certificate must cover (LCP-5.2.1-5, LCP §5.5.1). | (a) sign only with a certificate valid at both `issued` and `updated`; (b) require it at `updated` only | (a) | A licence that no configured certificate covers cannot be updated, so it cannot be renewed or returned. (b) keeps them but can break LCP-5.2.1-5. |
| OD-29 | [ARCH-11](../architecture/architecture-proposal.md#cli): what our tools verify. | (a) signature and schema; (b) also the path to a root and the dates; (c) also revocation from a given list | (b), and (c) when a list is given | The operator supplies the root and the list. |
| OD-30 | [ARCH-14](../architecture/architecture-proposal.md#decisions-for-the-product-owner): purchase or loan in the API. | (a) an explicit `kind`; (b) inferred from `end` | (a) | Callers state the kind; it decides links and transitions. |
| OD-31 | [AMB-LCP-1](../specifications/lcp-analysis.md#amb-lcp-1-encoding-of-a-link-hash): encoding of a link `hash`. | (a) write Base64, read both; (b) write hex, as the observed server does (OBS-4) | (a) | Follows the normative table; old app releases are not established. |
| OD-32 | [AMB-LCP-4](../specifications/lcp-analysis.md#amb-lcp-4-negative-print-and-copy): negative `print` and `copy`. | (a) never write one; omit for unlimited; (b) write `-1` | (a) | Avoids Kotlin blocking all printing and copying. |
| OD-33 | [AMB-LCP-7](../specifications/lcp-analysis.md#amb-lcp-7-templated-hint-and-publication-links): templated `hint` and `publication` links. | (a) expand before signing; (b) write `templated` | (a) | The licence holds final URLs. |
| OD-34 | [AMB-LCP-9](../specifications/lcp-analysis.md#amb-lcp-9-encoding-of-encrypted-user-fields): encoding of encrypted user fields. | (a) Base64 of IV and ciphertext; (b) encrypt no user field in the first version | (a) | Matches the observed server (OBS-6); what apps decrypt is not established. |
| OD-35 | [AMB-LCP-12](../specifications/lcp-analysis.md#amb-lcp-12-do-changed-print-and-copy-values-apply): do changed `print` and `copy` apply. | (a) fix them at first issue; (b) allow changes | (a) | A wrong limit is corrected by a new licence. |
| OD-36 | [AMB-LCP-13](../specifications/lcp-analysis.md#amb-lcp-13-which-bytes-length-and-hash-describe) and [delivery](../specifications/publication-analysis.md#decisions-for-the-product-owner): licence with or inside the publication. | (a) licence and unlicensed publication, separately; (b) also a download with the licence embedded | (a) | The linked bytes never change. |
| OD-37 | [User data in a licence](../specifications/lcp-analysis.md#decisions-for-the-product-owner) (LCP-3.7-2). | (a) an opaque `user.id` in clear, `name` and `email` only if supplied, encrypted; (b) no `user` object; (c) `name` and `email` in clear | (a) | Apps can look up stored keys by `user.id`; little personal data is readable. |
| OD-38 | [Provider extensions](../specifications/lcp-analysis.md#decisions-for-the-product-owner): own links, rights or user fields (LCP-3.5-16, LCP-3.6-12, LCP-3.7-7). | (a) none in the first version; (b) allow them, named by URIs | (a) | A smaller API; adding them later breaks nothing signed. |
| OD-39 | [Test-grade reading library](compatibility-matrix.md#decisions-for-the-product-owner) for iOS and Android, required by record [0007](../decisions/0007-required-reading-apps.md). | (a) ask EDRLab before the first release that claims mobile compatibility; (b) claim it only once an operator has production access | (a) | The owner contacts EDRLab; without the library no mobile claim is possible. |

## Phase 4: status documents

| ID | Source and context | Options | Recommendation | Consequence |
| --- | --- | --- | --- | --- |
| OD-40 | [ARCH-3](../architecture/architecture-proposal.md#secrets-what-is-held-and-how): Content Keys at rest. | (a) clear, as the observed server (OBS-31); (b) AES-256-GCM under a key read from a file, with a key ID; (c) an external key service | (b) | Taken with OD-25, the stored licence material (encrypted `content_key`, `key_check`, encrypted user fields) is sealed under the same key: material encrypted only under the User Key would let a dump test passphrase guesses offline and so reach Content Keys. A dump without the key file then opens nothing; losing the key file loses every Content Key and stored licence. |
| OD-41 | [AMB-LSD-2](../specifications/lsd-analysis.md#amb-lsd-2-first-status-and-what-ends-ready): what ends `ready`. | (a) only registration; issue `active` without a `register` link; (b) the first read of the status | (a) | A loan stays `ready` until a device registers. |
| OD-42 | [AMB-LSD-3](../specifications/lsd-analysis.md#amb-lsd-3-value-of-updatedlicense): value of `updated.license`. | (a) the licence's `updated`, else `issued`, to the second; (b) the time of the last status change | (a) | Apps download a fresh licence only when it changed. |
| OD-43 | [AMB-LSD-4](../specifications/lsd-analysis.md#amb-lsd-4-meaning-of-potential_rightsend): what `potential_rights.end` promises. | (a) the latest end a renewal can grant, omitted when none; (b) always omitted | (a) | The operator's maximum renewal is visible to readers. |
| OD-44 | [AMB-LSD-5](../specifications/lsd-analysis.md#amb-lsd-5-renewal-without-end): renewal without `end`. | (a) add the period to the current end, up to the maximum; (b) now plus the period (OBS-22); (c) refuse | (a) | Retries add periods, bounded by the maximum. |
| OD-45 | [AMB-LSD-6](../specifications/lsd-analysis.md#amb-lsd-6-an-end-that-cannot-be-granted): an `end` that cannot be granted. | (a) 403 `renew/date` if past or not later, cap beyond the maximum; (b) 403 also beyond the maximum; (c) 400 `renew` for earlier, cap beyond (OBS-23) | (a) | A caller asking too long gets less, without an error. |
| OD-46 | [AMB-LSD-7](../specifications/lsd-analysis.md#amb-lsd-7-renewal-of-an-expired-license): renewing an expired loan. | (a) refuse and offer no link; (b) reactivate it, as observed (OBS-24); (c) an operator setting, off by default | (a) | The reader borrows again. |
| OD-47 | [AMB-LSD-8](../specifications/lsd-analysis.md#amb-lsd-8-return-and-renewal-without-an-end-date): return and renew on a purchase. | (a) offer neither; (b) offer return | (a) | A purchase ends only by revocation or cancellation. |
| OD-48 | [AMB-LSD-9](../specifications/lsd-analysis.md#amb-lsd-9-revocation-of-a-ready-license): revoking a `ready` licence. | (a) `cancelled` from `ready`, `revoked` from `active`; (b) `revoked` from both | (a) | Apps show different reasons for the two. |
| OD-49 | [Return of a never-registered loan](observed-lcp-server.md#obs-25-return): LSD §3.4 cancels it (LSD-3.4-10); the observed server refuses. | (a) cancel it; (b) refuse it | (a) | Follows the specification; anyone with the licence can cancel an unopened loan. |
| OD-50 | [AMB-LSD-10](../specifications/lsd-analysis.md#amb-lsd-10-failures-the-specification-does-not-assign): failures LSD assigns to no status. | (a) the mapping recommended there; (b) 400 with the interaction's type for every refusal | (a) | Apps can tell "already returned" and "expired" from a fault. |
| OD-51 | [Transitions LSD does not state](../specifications/lsd-analysis.md#transitions): renewing a `ready` loan, and acting on a finished licence. | (a) renew from `ready` or `active`, status unchanged; cancel from `ready` only (LSD-2.3-7); `revoked`, `returned`, `cancelled` and `expired` never change; (b) as (a), renew from `active` only; (c) as (a), but an expired licence can be revoked | (a) | The operator can extend an unopened loan. |
| OD-52 | [`updated.status` at expiry](../specifications/lsd-analysis.md#clock-and-timestamps) (LSD-2.4-2). | (a) the end date, computed once it has passed; (b) the last stored change | (a) | The timestamp moves with the status, without a scheduled job. |
| OD-53 | [AMB-LSD-11](../specifications/lsd-analysis.md#amb-lsd-11-links-offered-in-each-status): links offered per status. | (a) only interactions that can succeed, `license` always; (b) all, as observed (OBS-19) | (a) | Apps show no button that must fail. |
| OD-54 | [AMB-LSD-12](../specifications/lsd-analysis.md#amb-lsd-12-form-of-query-values): leniency with query values. | (a) accept `Z` or offsets with or without colon, read a space as `+`, treat empty as absent; (b) strict RFC 3339 | (a) | Kotlin's `end=` and Swift's `+0000` work. |
| OD-55 | [AMB-LSD-13](../specifications/lsd-analysis.md#amb-lsd-13-authentication-of-interactions): authentication of register, renew and return. | (a) none; unguessable ids, rate limits, registration cap; (b) require the operator's authentication | (a) | Anyone holding the licence file can return or renew; with (b) the apps' requests fail. |
| OD-56 | [ARCH-6](../architecture/architecture-proposal.md#decisions-for-the-product-owner): where the fresh licence is served. | (a) our server, without authentication; (b) the operator's gateway (OBS-29) | (a) | The server is public and the licence id is the only credential, so it is kept out of logs and `name` and `email` are encrypted by default; with (b) the gateway must let apps in without credentials. |
| OD-57 | [AMB-LSD-1](../specifications/lsd-analysis.md#amb-lsd-1-order-of-several-license-links): order of several `license` links. | (a) legacy profile first, `profile` on each; (b) highest profile first | (a) | Apps that take the first link get a licence they open. |
| OD-58 | [NOTE-PU-1 and NOTE-PU-2](../specifications/lcp-analysis.md#profile-upgrade): per-profile links and routes. | (a) build them when a second profile exists; (b) build them now | (a) | One `license` link until then. |
| OD-59 | [ARCH-10](../architecture/architecture-proposal.md#personal-data): device data. | (a) store and publish `id` and `name`; (b) as (a), purged some time after the licence ends; (c) a keyed hash of `id`, no `name`, no `events` | (b), the period an operator setting | A purchase never ends, so its device data stays until deleted on request. |
| OD-60 | [Registration and logs](../specifications/lsd-analysis.md#personal-data): LSD puts device `id` and `name` in query strings. | (a) offer registration, keep query strings out of logs; (b) offer no registration; (c) offer it and log them | (a) | A proxy in front must be configured the same way. |
| OD-61 | [Languages](../specifications/lsd-analysis.md#decisions-for-the-product-owner) of `message`, `title` and `detail` (LSD-2.2-4, LSD-3.1-3). | (a) English only at first, ready for more; (b) several languages from the start | (a) | Departs from two SHOULD rows until a language is added. |

## Phase 5: infrastructure and interfaces

| ID | Source and context | Options | Recommendation | Consequence |
| --- | --- | --- | --- | --- |
| OD-62 | [Proposed extensions](feature-matrix.md#server-features-and-extensions). Most rest on an entry here; EXT-5, EXT-9, EXT-11 and EXT-15 (admin errors, health routes, CLI, OpenAPI) rest on none. | (a) take the set as the basis, and confirm each public contract in its task's proposal; (b) decide every row now | (a) | Names and shapes stay open until those proposals. |
| OD-63 | [AMB-LCP-14](../specifications/lcp-analysis.md#amb-lcp-14-encoding-of-the-hashed-passphrase-in-opds) and [NOTE-KR-1 and NOTE-KR-2](../specifications/lcp-analysis.md#automatic-key-retrieval): automatic key retrieval. | (a) do not offer it; (b) a licence link to an authenticated publication entry; (c) hashed passphrases in OPDS | (a) | Readers type the passphrase; no reader authentication or stored User Key is needed. |
| OD-64 | [ARCH-7](../architecture/architecture-proposal.md#decisions-for-the-product-owner): where publications are uploaded and served. | (a) admin API and our server; (b) admin API, served from the operator's storage; (c) encrypt with the CLI and register, sending the Content Key | (a), with (b)'s base URL as a setting | Downloads load the server unless a base URL is set. |
| OD-65 | [ARCH-8](../architecture/architecture-proposal.md#authentication): admin authentication. | (a) bearer tokens stored hashed; (b) HTTP Basic; (c) mutual TLS; (d) OAuth 2.0 client credentials | (a), unless the operator's platform needs another | One role; the operator rotates tokens and provides TLS; the admin API listens apart from the reader routes. |
| OD-66 | [ARCH-9](../architecture/architecture-proposal.md#worker): a worker. | (a) none, with scheduled CLI commands; (b) an `lcp-worker` binary; (c) tasks inside `lcp-api` | (a) | The operator schedules `lcp purge`. |

## Phase 6: post-quantum

| ID | Source and context | Options | Recommendation | Consequence |
| --- | --- | --- | --- | --- |
| OD-67 | [ARCH-13](../architecture/architecture-proposal.md#future-profiles): enabling an experimental profile. | (a) a Cargo feature and a configuration switch, both off; (b) a switch only | (a) | A default build cannot issue it. |

## Phase 7: production

| ID | Source and context | Options | Recommendation | Consequence |
| --- | --- | --- | --- | --- |
| OD-68 | [E-reader targets](compatibility-matrix.md#decisions-for-the-product-owner), which cost money. | (a) buy none until an operator has production access, then one current PocketBook and one current tolino; (b) buy now | (a) | No e-reader claim before production licences. |

## Sources

All read on 2026-12-25.

| Source | Version | Licence |
| --- | --- | --- |
| [Architecture proposal](../architecture/architecture-proposal.md), [feature matrix](feature-matrix.md), [compatibility matrix](compatibility-matrix.md), [observation document](observed-lcp-server.md), [provenance](provenance.md) | This repository | MIT |
| [LCP](../specifications/lcp-analysis.md), [LSD](../specifications/lsd-analysis.md), [cryptography](../specifications/cryptography-analysis.md) and [publication](../specifications/publication-analysis.md) analyses | This repository | MIT |
| `AGENTS.md` and the roadmap idea (§5, §10) | This repository | MIT |
| Decision records [0009](../decisions/0009-crate-set-and-production-profile-plugin.md) to [0016](../decisions/0016-clean-room-and-test-material.md) | This repository | MIT |

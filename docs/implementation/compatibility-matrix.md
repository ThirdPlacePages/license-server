# Compatibility matrix

How compatibility with each kind of reading app will be proven, what each specification section can be verified against, what EDRLab's certification asks, and how the two Go servers differ.

Nothing is implemented. No row of this document claims compatibility, and no licence or publication has been opened in a reading app ([observation document](observed-lcp-server.md), What was not observed).

## Terms

| Term | Meaning |
| --- | --- |
| Basic profile | `http://readium.org/lcp/basic-profile`, for test only (LCP §6.1, informative), with the URI and algorithms of LCP §6.3 |
| Production profiles | `http://readium.org/lcp/profile-1.0` and `profile-2.0` to `profile-2.9`, defined by EDRLab and not part of the open standard ([encryption profiles][profiles], [FAQ][faq]) |
| Test certificate | The provider certificate, private key and test root that EDRLab publishes with its servers (OBS-17, [v1 README][v1]) |

## What a reading app checks

A reading app checks the License Document's syntax and completeness (LCP §7.2), the Provider Certificate against the root it embeds, revocation and expiry at the last update (LCP §5.5.1), the signature (LCP §5.5.2) and the rights (LCP §7.5).

Inference: it also opens only a licence whose profile's algorithms it implements, since a profile names them by URI (LCP §6.1, §6.2).

Inference: an app that makes these checks refuses a licence signed with our own throwaway certificate. Of the outside software, throwaway keys then work only with an `lcpchecker` rebuilt to embed a throwaway root ([record 0016](../decisions/0016-clean-room-and-test-material.md#go-tools-with-a-throwaway-chain-amendment-2026-12-26)), since the unchanged one refuses a chain not issued under the EDRLab test root it embeds ([`lcpchecker` results](observed-lcp-server.md#lcpchecker-results)), and with Thorium built without its private library.

## Reading apps

| Class | Profile that can be tested | Needed from EDRLab | Verification | Who runs it | Blocked | Evidence so far |
| --- | --- | --- | --- | --- | --- | --- |
| Thorium desktop | Basic | Source build: nothing. Released app: the test certificate | Import the licence or package; read, copy, print, register, renew, return | A person, by hand | Production profiles | Public statements and source |
| Readium-based iOS apps | Inference: basic with a test-grade library, production with a production one | `R2LCPClient` library | The same, in a test app built on the toolkit, then in store apps | A person with a device | Building a test app; production profiles | Toolkit guide and source |
| Readium-based Android apps | Basic with a test-grade library, production with a production one | `liblcp` library | The same | A person with a device | Building a test app; production profiles | Toolkit guide and source |
| E-reader hardware | Production. Inference: basic on a PocketBook, from one report | Production certificate, key and server library | Side-load licences onto each device | A person with the devices | Everything, for production profiles | Statements by EDRLab, a maker and a retailer; one user report |

### Thorium desktop

- EDRLab states that the released Thorium "can open “test” LCP licenses" ([provider steps][provider], step 4). The v1 server's README states the same for basic-profile licences ([v1 README][v1]).
- Built from the open-source code without the production library, Thorium loads only basic-profile publications ([Thorium README][th-readme]).
- Such a build checks the profile, the algorithms and `key_check`, and verifies no signature ([`lcp.ts`][th-lcp]). It can test the package, `encryption.xml`, the keys and decryption, not the signature or certificate.
- Inference: it can also test status interactions, whose code is open ([`lsd.ts`][th-lsd]).
- Thorium 3.4.0 refused basic-profile licences signed under a test certificate that EDRLab had since replaced ([issue 314][th-314]). Inference: the released app verifies the chain, so its test needs the current test certificate, and passing it says nothing about production profiles.
- Using EDRLab's published test key conflicts with the throwaway-key rule in [`AGENTS.md`](../../AGENTS.md). [Record 0016](../decisions/0016-clean-room-and-test-material.md) allows it for hand-run checks only (OD-11).

### Readium-based iOS and Android apps

- Both toolkits need a private library from EDRLab, "customized for your application" ([Swift guide][sw-guide], [Kotlin guide][kt-guide]). Inference: what an app opens depends on the library built into it.
- EDRLab describes a "test" grade library with a test root, sent after direct contact with company details, and a "production" grade library with a production root, sent after the Terms of Use ([reading system provider][rsp], steps 2 and 6). Inference: the page predates the current toolkits, since it names the older `r2-lcp-swift` and `r2-lcp-kotlin` modules.
- The Kotlin toolkit refuses every profile but the basic one unless its library passes a production probe ([`LicenseValidation.kt`][kt-validation]).
- The Swift toolkit refuses a profile that its library does not list; an empty list leaves the decision to the library ([`LicenseValidation.swift`][sw-validation]).
- Apps built on Readium Mobile handle basic-profile licences according to the [v1 README][v1]; EDRLab names R2 Reader for iOS and Android as supporting the test variant ([provider steps][provider], step 4).
- Open question: whether a published store app accepts a basic-profile licence signed with the test certificate.

### E-reader hardware

- EDRLab's [LCP adopters][adopters] page says that PocketBook and inkBOOK e-readers can side-load LCP-protected EPUB and PDF, and that tolino e-readers are LCP-compliant since 2019. It lists adopters and does not call them certified.
- An EDRLab presentation names PocketBook, InkBook, Vivlio, Boox and Kobo (2026) ([presentation][jepa], slide 17).
- PocketBook's release notes add LCP to InkPad 3 in firmware 6.5.765 ([InkPad 3][pb-inkpad]), "profile 2.x" to Verse in 6.8.4081 ([Verse][pb-verse]), and protected PDF and audiobooks to Verse Pro in 6.9.850 ([Verse Pro][pb-verse-pro]).
- A retailer, not a maker, lists PocketBook and tolino models that cannot use a profile above 1.0, so that a profile 2.9 licence appears as a refused passphrase ([retailer article][ebooks]).
- Inference: results depend on model and firmware, so each tested device is recorded with both.
- A user reports that a protected EPUB bought on pocketbook.ua opens on their PocketBook e-reader although Thorium refuses it. An EDRLab developer found the licence of a free book from that shop to be in the basic profile, under a test certificate since replaced ([issue 314][th-314]).
- Inference: PocketBook e-readers have accepted a basic-profile licence under that certificate. Limits: one report; no model or firmware; the inspected licence is not shown to be the one opened on the device; it says nothing about other makers, the current test certificate, what the device checks or our licences.
- Open question: which e-readers, with which firmware, open a basic-profile licence signed under the current test certificate.
- Inference: a basic-profile check says nothing about production profiles, so e-reader compatibility of the licences an operator sells can be proven only with production licences, which need the Terms of Use, the fees and physical devices.
- EDRLab's public [production licence samples][devices] show that a device opens production licences, not that it opens ours.

## Order of proof

| Step | Proof | Needs | Manual |
| --- | --- | --- | --- |
| 1 | `lcpchecker` against our licences and status server | Throwaway keys | No |
| 2 | Thorium built from source | Throwaway keys | Yes |
| 3 | Released Thorium | Test certificate | Yes |
| 4 | Toolkit test apps and store apps | Test-grade library for a test app; test certificate | Yes |
| 5 | Reading apps and devices with production licences, then certification | Production material | Yes |

Steps 1 to 4 use the basic profile. A claim names the encryption profile and the client (`AGENTS.md`, Protocol and cryptography).

## Verification by specification section

One row for each specification section with `required` rows in the [feature matrix](feature-matrix.md). Each cell says what could verify the section; nothing has been verified. A `no` in every column means only our own tests and review can.

| Column | Meaning |
| --- | --- |
| Spec | A published schema or a usable example in the specification |
| Read | Our code reads what the observed server writes |
| Checker | The observed server's `lcpchecker` reads what we write: the licence, the Status Document and the fresh licence, then it registers, renews and returns ([checker][v2-check]) |
| App | A reading app exercises it. Inference throughout: none was tried. Signature and certificate checks need a build with the private library |

| Section | Subject | Spec | Read | Checker | App | Limit |
| --- | --- | --- | --- | --- | --- | --- |
| LCP §2.1 | Resources never encrypted | no | part | no | part | An app shows that encrypted files decrypt, not that exempt files stayed clear; compare with OBS-9 |
| LCP §2.2 | `encryption.xml`, compression | no | yes | no | yes | OBS-10, OBS-11 |
| LCP §3.2 | JSON conformance | yes | yes | part | yes | Checker applies the schema |
| LCP §3.3 | Core information | yes | yes | yes | yes | |
| LCP §3.4 | Keys and `key_check` | part | yes | yes | yes | The example `key_check` is unusable (AMB-LCP-10) |
| LCP §3.5 | Links | yes | part | part | part | The server writes `hash` in hex (OBS-4) |
| LCP §3.6 | Rights | yes | yes | part | part | Checker only warns on small rights (OBS-5) |
| LCP §3.7 | User information | part | yes | part | part | The encrypted example is not base64 (OBS-6) |
| LCP §3.8 | Signature object | part | yes | yes | yes | The example certificate is unusable (AMB-LCP-11) |
| LCP §4.2 | User Key | no | yes | yes | yes | OBS-7 |
| LCP §4.4 | Passphrase never sent in clear | no | no | no | no | Nothing yet |
| LCP §5.2.1 | Provider Certificate | no | part | no | part | Only the test certificate was seen (OBS-17) |
| LCP §5.3 | Canonical form | no | part | yes | yes | The example contradicts rule 2 (AMB-CRY-1); no non-integer number or non-ASCII name observed |
| LCP §5.4 | Signature generation | no | yes | yes | yes | The example signs with SHA-1; OBS-13 |
| LCP §6.2 | Profile identification | no | yes | part | yes | |
| LCP §6.3 | Basic profile | no | yes | yes | yes | |
| `license.schema.json` | License Document | yes | yes | yes | part | |
| `link.schema.json` | Link Objects of both documents | yes | yes | part | part | Checker did not report the `license` link marked `templated` (OBS-19) |
| LSD §2.1 | Format and media type | part | part | part | part | The server sends `application/json`, unreported by checker (OBS-18) |
| LSD §2.2 | `id`, `status`, `message` | yes | yes | yes | part | |
| LSD §2.3 | Status values | yes | yes | part | part | Checker neither revokes nor cancels |
| LSD §2.4 | `updated` | yes | yes | part | yes | |
| LSD §2.5 | Links | yes | part | part | yes | The `license` link is marked templated (OBS-19) |
| LSD §2.7 | Events | yes | part | no | part | Member names differ (OBS-20) |
| LSD §3 | Interactions offered by links | no | yes | yes | yes | |
| LSD §3.1 | Problem Details | no | part | no | part | Types and titles differ (OBS-27) |
| LSD §3.3 | Register | no | yes | yes | yes | OBS-21 |
| LSD §3.4 | Return | no | part | part | yes | The server refuses to return a `ready` licence (OBS-25) |
| LSD §3.5 | Renew | no | part | part | yes | The server can shorten a loan (OBS-22); no interactive renew was run |
| LSD §4.2 | Status link resolves | no | yes | yes | yes | |
| `status.schema.json` | Status Document | yes | yes | yes | part | |
| LCP for PDF | Package | part | yes | no | yes | OBS-12 |
| `lcpdf.schema.json` | Manifest | yes | yes | no | part | Inference: checker opens no package |

The server differs from the specifications in places, so agreement with it in the Read or Checker column is not conformance.

## Certification

EDRLab states that any implementation, reading system or distribution solution, "must be certified by EDRLab (as Certification Authority) before it is deployed" ([FAQ][faq]).

### Steps for a server provider

All from the [provider steps][provider].

| Step | What EDRLab asks |
| --- | --- |
| 1 | Choose a server. A provider may write its own from the specifications, and then "can jump to step 5" |
| 2 | Install it in test mode, the basic profile |
| 3 | Integrate it with the distribution platform |
| 4 | Check the integration with `lcpchecker`, Thorium and R2 Reader for iOS and Android |
| 5 | Sign the Terms of Use (LCP Agreement): EDRLab may verify conformity, for a yearly payment |
| 6 | Receive, confidentially: a provider X.509 certificate, its private key, a small library to integrate into the server, and a script that patches the server |
| 7 | Test production with R2 Reader for iOS and Android, Readium Desktop, Lisa and Baobab |
| 8 | Send licence samples; on success receive a test report and the "LCP Certified" logo |

- Inference: the tools of step 4 are useful to our server although its own-server route skips the step.
- Open question: how the library and patch script of step 6 serve a server not written in Go (ARCH-2, [architecture proposal](../architecture/architecture-proposal.md)).
- The Terms of Use require licensees to comply with Robustness Rules and to accept reasonable audit requests ([FAQ][faq]). The FAQ describes those rules as levels of protection for LCP-based apps and devices. Open question: whether any of them bind a server (RISK-35, [risk register](risk-register.md)).

### Test tools

- `lcpchecker`: for every integrator to check an integration before certification ([v2 README][v2]).
- A compliance testing tool that EDRLab developed for DRM service providers to prepare certification ([FAQ][faq]). Open question: whether it is `lcpchecker`.
- What `lcpchecker` 2.1.0, built with a throwaway root, reports at level 4 against our server, for the basic profile: [interoperability, Server](interoperability.md#server).

### Sample material

Step 8 of the [provider steps][provider], each sample with its passphrase.

| Sample | Content |
| --- | --- |
| b1 | Purchase (no start or end), `ready`, with any print or copy limits |
| b2 | Purchase, `cancelled` |
| b3 | Purchase, `revoked` |
| l1 | Loan, `ready`, lasting one week to one month |
| l2 | Loan, `expired` |
| e1 | Only if the platform embeds licences: a protected EPUB with a purchase licence |

### Fees

| Item | Amount | Source |
| --- | --- | --- |
| EDRLab membership, required to use LCP | €500 to €20,000 a year, by kind and size of organisation | [pricing][pricing], [dues][dues] |
| Server fee, by yearly revenue from digital publications | From €1,200 (up to €300K) to €60,000 (€30M to €100M), annual from contract signature, before tax; above that, "tbn" | [pricing][pricing] |
| Volume model, above one million licences a year | €100 per 10,000 licences; the higher of the two models applies | [pricing][pricing] |
| Reduction | 50% for classes A and B in listed low-income countries | [pricing][pricing] |

## The two Go servers

From their public READMEs, the version 1 wiki and the version 2 documentation; no source was read. Version 1 is [`readium/readium-lcp-server`][v1] (v1.14.0), version 2 [`edrlab/lcp-server`][v2] (v2.1.0).

| Topic | Version 1 | Version 2 |
| --- | --- | --- |
| Status | Points to version 2 as ready for production; advises existing users not to move in 2026, lacking a migration procedure; calls the two "functionally equivalent" [v1] | A "major evolution", not incremental; ready for production since 2.0.0 [v2] |
| Programs | `lcpencrypt`, `lcpserver` (intranet), `lsdserver` (public), a frontend test server [v1] | `lcpserver` (licences and status), `lcpencrypt` (command or watch folder), `lcpchecker`; dashboard and demo store apart [v2] |
| Go | 1.19 or later under Prerequisites, but 1.16 or later under Install [v1] | 1.24 or later [v2] |
| Databases | SQLite, MySQL, MS SQL, PostgreSQL; separate SQLite files for the two servers [v1] | SQLite by default, MySQL, PostgreSQL [v2]; SQL Server also named [v2-choices] |
| Publication notice | `PUT /contents/{id}` [v1-api] | `POST /publications/` [v2-api] |
| New licence | `POST /contents/{id}/license` with a partial licence [v1-api] | `POST /licenses/` with flat JSON [v2-api] |
| Fresh licence | `POST /licenses/{id}` with the user data again [v1-api] | The same route [v2-api] |
| Publication with licence | Two routes return it [v1-api] | A licence or a download link is described, no such route [v2-api] |
| Status routes | `status`, `register`, `return`, `renew` under `/licenses/{id}/` [v1-lsd] | `/status/{id}`, `/register/{id}`, `/renew/{id}`, `/return/{id}` [v2-api] |
| Revoke and cancel | `PATCH /licenses/{id}/status` with a partial status document [v1-lsd] | `PUT /revoke/{id}`, no body [v2-api] |
| Renewal settings | Switches for register, renew, return; maximum and default days; renew from now or expired; own renew page or URL [v1] | `renew_max_days` (unset removes renew and return links), `renew_default_days`, `allow_renew_on_expired_licenses`, `renew_link` [v2-conf] |
| Profile setting | `basic`, `1.0`, `2.0` to `2.9`, "peers, not versions" [v1] | A profile URI, per server or licence; other values from EDRLab on request [v2-conf], [v2-api] |
| Certificate change | `cert_date`, "a patch related to a temporary flaw" in several reading apps [v1] | No setting seen in [v2-conf] |
| API authentication | `htpasswd` file [v1] | HTTP Basic, credentials in the configuration [v2-conf] |

- The version 1 wiki says a device must not let the User open the publication if registration is rejected ([status API][v1-lsd]). This contradicts LSD §3.3 (LSD-3.3-2).

### Not established

- Whether the two produce the same canonical form and escaping: version 1 was not run.
- Whether version 1 behaves on status interactions as version 2 was observed to (OBS-18 to OBS-27).
- Whether `lcpchecker` accepts a version 1 licence.
- Whether the two ship the same test certificate. Inference: likely, since version 1 replaced its own on 2026-03-23 ([commit][v1-cert]) and the version 2 test root dates from that day (OBS-17).

## Decisions for the product owner

Each is decided. The options weighed are in the [open decisions](open-decisions.md), and the decisions in [record 0016](../decisions/0016-clean-room-and-test-material.md).

- Test certificate (OD-11, also in the [cryptography analysis](../specifications/cryptography-analysis.md)): automated tests, interoperability tests included, use throwaway keys; hand-run reading-app checks may load EDRLab's published test certificate and key from outside the repository.
- Test-grade reading library for iOS and Android (OD-39): EDRLab is asked for it before the first release that claims mobile compatibility. Not done: it means contacting EDRLab.
- E-reader targets, which cost money (OD-68): none is bought until an operator has production access, then one current PocketBook and one current tolino.
- Manual reading-app checks (OD-12): each release that claims compatibility has a written checklist, run by hand by the product owner or operator.

## Sources

All read on 2026-12-25. Web pages are as served that day.

| Source | Version or commit | Licence |
| --- | --- | --- |
| [LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §5 to §7 | Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b` | BSD 3-Clause |
| [LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §3 | Revision 5, same commit | BSD 3-Clause |
| EDRLab: [provider steps][provider], [reading system provider][rsp], [profiles][profiles], [FAQ][faq], [pricing][pricing], [dues][dues], [adopters][adopters], [device testing][devices] | Undated pages | Not stated |
| [EDRLab presentation, Implementing LCP in Reading Systems and Servers][jepa] | Undated; uploaded 2025-11 by its URL | Not stated |
| PocketBook release notes: [InkPad 3][pb-inkpad], [Verse][pb-verse], [Verse Pro][pb-verse-pro] | Firmware 6.5.765, 6.8.4081, 6.9.850 | Not stated |
| [ebooks.com support article][ebooks], through the help-centre API | Updated 2026-11-10 | Not stated |
| [Swift toolkit LCP guide][sw-guide] and [`LicenseValidation.swift`][sw-validation] | `56821b0e0454a9213635c789a1242953633e2559` | BSD 3-Clause |
| [Kotlin toolkit LCP guide][kt-guide] and [`LicenseValidation.kt`][kt-validation] | `89b96c20c447d0aec17db57a06456b7decffde4c` | BSD 3-Clause |
| Thorium [README][th-readme], [`lcp.ts`][th-lcp], [`lsd.ts`][th-lsd] | `d0cf2ac629d39dba23594579eeac6b1a736c9469` | BSD 3-Clause |
| [thorium-reader-doc issue 314][th-314] | Thread as of 2026-12-25 | Not stated |
| [readium-lcp-server README][v1] | v1.14.0, `32570b69d02948801f161e7923648dcc0bbfb178` | BSD 3-Clause |
| readium-lcp-server wiki: [licence API][v1-api], [status API][v1-lsd] | Wiki `0a109e03b972bdc534281a3ccc7ebdc89814f671` | Not stated |
| [readium-lcp-server commit `7edf2b8`][v1-cert], date and file names only | That commit | Not applicable |
| [lcp-server README][v2] and documentation: [configuration][v2-conf], [API][v2-api], [checker][v2-check], [choices][v2-choices] | v2.1.0, `27d193dcf5d51d2e9a61073d708ec7cfac1c2db4`; site as served | BSD 3-Clause |
| [Observation document](observed-lcp-server.md), [feature matrix](feature-matrix.md), [cryptography analysis](../specifications/cryptography-analysis.md), [LCP analysis](../specifications/lcp-analysis.md), [architecture proposal](../architecture/architecture-proposal.md), [open decisions](open-decisions.md), [risk register](risk-register.md), [record 0016](../decisions/0016-clean-room-and-test-material.md) | This repository | MIT |

[provider]: https://edrlab.org/?p=9165
[rsp]: https://www.edrlab.org/readium-lcp/how-to-lcp-reading-system-provider/
[profiles]: https://www.edrlab.org/readium-lcp/encryption-profiles/
[faq]: https://www.edrlab.org/readium-lcp/faq/
[pricing]: https://www.edrlab.org/readium-lcp/pricing/
[dues]: https://members.edrlab.org/join/
[adopters]: https://www.edrlab.org/readium-lcp/certified-apps-servers/
[devices]: https://www.edrlab.org/readium-lcp/testing-readium-lcp-compliant-devices/
[jepa]: https://www.jepa.or.jp/jepa_cms/wp-content/uploads/2025/11/LeMeur-LCP-requirements.pdf
[pb-inkpad]: https://support.pocketbook-int.com/fw/740/u/6.5.765/rn/ww/RN_PB_InkPad_3_EN.pdf
[pb-verse]: https://support.pocketbook-int.com/fw/629/u/6.8.4081/rn/ww/RN_PB_Verse_EN.pdf
[pb-verse-pro]: https://support.pocketbook-int.com/fw/634/u/6.9.850/rn/de/RN_PB_Verse_Pro_DE.pdf
[ebooks]: https://support.ebooks.com/api/v2/help_center/en-gb/articles/16172821912975.json
[sw-guide]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/docs/Guides/Readium%20LCP.md
[sw-validation]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/LicenseValidation.swift
[kt-guide]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/docs/guides/lcp.md
[kt-validation]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/LicenseValidation.kt
[th-readme]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/README.md
[th-lcp]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/r2-xxx-js/r2-lcp-js/parser/epub/lcp.ts
[th-lsd]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/services/lsd.ts
[th-314]: https://github.com/edrlab/thorium-reader-doc/issues/314
[v1]: https://github.com/readium/readium-lcp-server
[v1-api]: https://github.com/readium/readium-lcp-server/wiki/LCP-License-Server-API
[v1-lsd]: https://github.com/readium/readium-lcp-server/wiki/LCP-Status-Server-API
[v1-cert]: https://github.com/readium/readium-lcp-server/commit/7edf2b86c0873f75579de07148fe50819ade11c8
[v2]: https://github.com/edrlab/lcp-server
[v2-conf]: https://edrlab.github.io/lcp-server/configuration.html
[v2-api]: https://edrlab.github.io/lcp-server/api.html
[v2-check]: https://edrlab.github.io/lcp-server/checker.html
[v2-choices]: https://edrlab.github.io/lcp-server/choices.html

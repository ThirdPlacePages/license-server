# Provenance

Where everything in the documents under `docs/` came from: each source, its licence and how it was used, the clean-room record, and what could not be opened.

The record covers the documents under `docs/` at commit `7b68e57` and as changed by the review fix of the [compatibility matrix](compatibility-matrix.md) and the decision pack: the open decisions, risk register, estimate, questions for EDRLab and decision records. Every source was read on 2026-12-25.

## Reading the table

The Use column is one of: `specification` (what our software or its input must do), `observation` (behaviour of running software, seen from outside), `client behaviour` (what reading apps do, from their source, their makers or a retailer) or `fact` (any other statement a document relies on). A licence marked "Not stated" means none was found on the page read.

| Code | Document |
| --- | --- |
| FM | [Feature matrix](feature-matrix.md) |
| OBS | [Observation document](observed-lcp-server.md) |
| COMP | [Compatibility matrix](compatibility-matrix.md) |
| LCPA | [LCP analysis](../specifications/lcp-analysis.md) |
| LSDA | [LSD analysis](../specifications/lsd-analysis.md) |
| CRY | [Cryptography analysis](../specifications/cryptography-analysis.md) |
| PUB | [Publication analysis](../specifications/publication-analysis.md) |
| ARCH | [Architecture proposal](../architecture/architecture-proposal.md) |
| OPEN | [Open decisions](open-decisions.md) |
| RISK | [Risk register](risk-register.md) |
| EST | [Estimate](estimate.md) |
| ASK | [Questions for EDRLab](edrlab-questions.md) |
| REC | Decision records [0001](../decisions/0001-server-operator-first.md), [0002](../decisions/0002-sales-and-lending.md), [0003](../decisions/0003-epub-then-pdf.md), [0004](../decisions/0004-mit-licence.md), [0005](../decisions/0005-no-edrlab-material-in-repository.md), [0006](../decisions/0006-post-quantum-room-only.md), [0007](../decisions/0007-required-reading-apps.md), [0008](../decisions/0008-own-admin-api.md), [0009](../decisions/0009-crate-set-and-production-profile-plugin.md), [0010](../decisions/0010-canonical-form-and-signing.md), [0011](../decisions/0011-license-wire-format.md), [0012](../decisions/0012-cryptography-and-keys-at-rest.md), [0013](../decisions/0013-publication-protection.md), [0014](../decisions/0014-status-lifecycle.md), [0015](../decisions/0015-api-access-and-privacy.md), [0016](../decisions/0016-clean-room-and-test-material.md) |

## Pinned versions

| Short name | Repository | Version | Commit |
| --- | --- | --- | --- |
| `812dd91` | `readium/lcp-specs` | LCP and LSD 1.0, Revision 5 | `812dd91d6b90087e657a5c94d04e6f16abd8873b` |
| `27d193d` | `edrlab/lcp-server` | `v2.1.0`, the observed server | `27d193dcf5d51d2e9a61073d708ec7cfac1c2db4` |
| `32570b6` | `readium/readium-lcp-server` | `v1.14.0` | `32570b69d02948801f161e7923648dcc0bbfb178` |
| `89b96c2` | `readium/kotlin-toolkit` | `develop` | `89b96c20c447d0aec17db57a06456b7decffde4c` |
| `56821b0` | `readium/swift-toolkit` | `develop` | `56821b0e0454a9213635c789a1242953633e2559` |
| `d0cf2ac` | `edrlab/thorium-reader` | `develop` | `d0cf2ac629d39dba23594579eeac6b1a736c9469` |

## Source register

| Source | URL | Version or commit | Licence | Use | Used by |
| --- | --- | --- | --- | --- | --- |
| Readium LCP 1.0 | [latest.md](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) | Revision 5, `812dd91` | BSD 3-Clause | specification | FM, OBS, COMP, LCPA, CRY, PUB, ARCH, REC |
| Readium LSD 1.0 | [latest.md](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) | Revision 5, `812dd91` | BSD 3-Clause | specification | FM, OBS, COMP, LSDA, ARCH, REC |
| LCP for PDF 1.0 | [lcp-for-pdf.md](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-for-pdf.md) | Revision 2, `812dd91` | BSD 3-Clause | specification | FM, OBS, PUB, ARCH, REC |
| Automatic Key Retrieval 1.0 | [lcp-key-retrieval.md](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-key-retrieval.md) | Revision 3, `812dd91` | BSD 3-Clause | specification | FM, LCPA, REC |
| Profile Upgrade 1.0 | [lcp-profile-upgrade.md](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md) | Revision 1, `812dd91` | BSD 3-Clause | specification | FM, LCPA, LSDA, CRY, ARCH, REC |
| License, link, status and LCP for PDF schemas | [schema/](https://github.com/readium/lcp-specs/tree/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema) | `812dd91` | BSD 3-Clause | specification | FM, OBS, LCPA, LSDA, CRY, PUB, REC |
| Relations, rights, user and profiles registries | [registries/](https://github.com/readium/lcp-specs/tree/812dd91d6b90087e657a5c94d04e6f16abd8873b/registries) | `812dd91` | BSD 3-Clause | specification | LCPA, CRY |
| Processing model page | [processing-model.md](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/_pages/processing-model.md) | `812dd91` | BSD 3-Clause | fact | LCPA |
| `lcp-specs` issue 52 | [issue 52](https://github.com/readium/lcp-specs/issues/52) | Open, last comment 2021-12-31 | Not stated | fact | LCPA |
| RFC 4627, JSON | [RFC 4627](https://www.rfc-editor.org/rfc/rfc4627.txt) | July 2006 | The Internet Society, BCP 78 | specification | FM, OBS, LCPA |
| RFC 8259, JSON | [RFC 8259](https://www.rfc-editor.org/rfc/rfc8259) | RFC 8259 | IETF Trust, BCP 78 | specification | OBS, until it cited RFC 4627 instead |
| RFC 5280, X.509 | [RFC 5280](https://www.rfc-editor.org/rfc/rfc5280) | RFC 5280 | IETF Trust, BCP 78 | specification | CRY, REC |
| RFC 6931, XML security URIs | [RFC 6931](https://www.rfc-editor.org/rfc/rfc6931) | RFC 6931 | IETF Trust, BCP 78 | specification | CRY, until it cited RFC 9231 instead |
| RFC 9231, XML security URIs | [RFC 9231](https://www.rfc-editor.org/rfc/rfc9231) | July 2022 | IETF Trust, BCP 78 | specification | CRY |
| RFC 8785, JSON canonicalisation | [RFC 8785](https://www.rfc-editor.org/rfc/rfc8785) | For comparison only | IETF Trust, BCP 78 | fact | CRY |
| RFC 6570, URI Template | [RFC 6570](https://www.rfc-editor.org/rfc/rfc6570) | March 2012 | IETF Trust, BCP 78 | specification | LSDA |
| RFC 7807, Problem Details | [RFC 7807](https://www.rfc-editor.org/rfc/rfc7807) | March 2016 | IETF Trust, BCP 78 | specification | FM, LSDA |
| RFC 9457, Problem Details | [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457) | July 2023 | IETF Trust, BCP 78 | specification | LSDA, ARCH |
| RFC 3339, date and time | [RFC 3339](https://www.rfc-editor.org/rfc/rfc3339) | July 2002 | The Internet Society, copying permitted | specification | LSDA |
| RFC 9110, HTTP semantics | [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110) | June 2022 | IETF Trust, BCP 78 | specification | LSDA |
| RFC 1951, DEFLATE | [RFC 1951](https://www.rfc-editor.org/rfc/rfc1951) | May 1996 | Free to copy, stated in the RFC | specification | PUB |
| XML Encryption 1.1 | [xmlenc-core1](https://www.w3.org/TR/xmlenc-core1/) | 11 April 2013 | W3C document use | specification | OBS, CRY, PUB, REC |
| XML 1.0 | [xml](https://www.w3.org/TR/xml/) | Fifth Edition | W3C document use | specification | PUB |
| OCF 3.2 | [epub-ocf](https://www.w3.org/publishing/epub32/epub-ocf.html) | EPUB 3.2 | W3C document use | specification | PUB |
| EPUB 3.3 | [REC-epub-33](https://www.w3.org/TR/2026/REC-epub-33-20260113/) | 13 January 2026 | W3C permissive document license | specification | PUB |
| EPUB 3.4 | [CRD-epub-34](https://www.w3.org/TR/2026/CRD-epub-34-20261218/) | Draft, 18 December 2026 | W3C permissive document license | specification | PUB |
| NIST SP 800-38A | [sp800-38a](https://nvlpubs.nist.gov/nistpubs/Legacy/SP/nistspecialpublication800-38a.pdf) | 2001 | Not subject to copyright | specification | CRY, PUB |
| PKWARE APPNOTE, ZIP | [APPNOTE](https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT) | 6.3.11 | PKWARE, all rights reserved | specification | PUB |
| JSON Schema Validation | [draft-07](https://json-schema.org/draft-07/draft-handrews-json-schema-validation-01) | draft-handrews-01 | IETF Trust | specification | FM, LCPA |
| Readium Web Publication Manifest | [manifest](https://readium.org/webpub-manifest/), [packaging](https://readium.org/webpub-manifest/packaging.html), [PDF profile](https://readium.org/webpub-manifest/profiles/pdf.html), [encryption](https://readium.org/webpub-manifest/modules/encryption.html), [publication schema](https://readium.org/webpub-manifest/schema/publication.schema.json), [metadata schema](https://readium.org/webpub-manifest/schema/metadata.schema.json) | As served, unversioned | BSD 3-Clause | specification | FM, OBS, PUB, REC |
| EDRLab LCP Server, files and binaries built and run | [edrlab/lcp-server](https://github.com/edrlab/lcp-server) | `27d193d` | BSD 3-Clause | observation | OBS |
| Its README and documentation site | [documentation](https://edrlab.github.io/lcp-server/) | `27d193d`; site as served | BSD 3-Clause | fact | COMP |
| Readium LCP Server, README and licence | [readium-lcp-server](https://github.com/readium/readium-lcp-server) | `32570b6` | BSD 3-Clause | fact | COMP |
| Its wiki | [wiki](https://github.com/readium/readium-lcp-server/wiki) | `0a109e03b972bdc534281a3ccc7ebdc89814f671` | Not stated | fact | COMP |
| Its test certificate rotation, date and file names only | [commit 7edf2b8](https://github.com/readium/readium-lcp-server/commit/7edf2b86c0873f75579de07148fe50819ade11c8) | That commit | Not applicable | fact | CRY, COMP |
| Readium Kotlin toolkit, source and guide | [kotlin-toolkit](https://github.com/readium/kotlin-toolkit) | `89b96c2` | BSD 3-Clause | client behaviour | LCPA, LSDA, CRY, PUB, COMP |
| Readium Swift toolkit, source and guide | [swift-toolkit](https://github.com/readium/swift-toolkit) | `56821b0` | BSD 3-Clause | client behaviour | LCPA, LSDA, CRY, PUB, COMP |
| Thorium desktop, source and README | [thorium-reader](https://github.com/edrlab/thorium-reader) | `d0cf2ac` | BSD 3-Clause | client behaviour | LCPA, LSDA, CRY, PUB, COMP |
| `thorium-reader-doc` issue 314 | [issue 314](https://github.com/edrlab/thorium-reader-doc/issues/314) | Thread as read | Not stated | client behaviour | CRY, COMP |
| EDRLab, Become an LCP license provider | [page](https://edrlab.org/?p=9165) | Undated | Not stated | fact | CRY, COMP, ASK, REC |
| EDRLab, LCP Encryption Profiles | [page](https://www.edrlab.org/readium-lcp/encryption-profiles/) | Undated | Not stated | fact | CRY, COMP |
| EDRLab, LCP FAQ | [page](https://www.edrlab.org/readium-lcp/faq/) | Undated | Not stated | fact | COMP |
| EDRLab, Become an LCP reading system provider | [page](https://www.edrlab.org/readium-lcp/how-to-lcp-reading-system-provider/) | Undated | Not stated | fact | COMP, ASK |
| EDRLab, LCP pricing | [page](https://www.edrlab.org/readium-lcp/pricing/) | Undated | Not stated | fact | COMP |
| EDRLab, membership dues | [page](https://members.edrlab.org/join/) | Undated | Not stated | fact | COMP |
| EDRLab, LCP adopters | [page](https://www.edrlab.org/readium-lcp/certified-apps-servers/) | Undated | Not stated | fact | COMP |
| EDRLab, Testing LCP compliant devices | [page](https://www.edrlab.org/readium-lcp/testing-readium-lcp-compliant-devices/) | Undated | Not stated | fact | COMP |
| EDRLab presentation on implementing LCP | [PDF](https://www.jepa.or.jp/jepa_cms/wp-content/uploads/2025/11/LeMeur-LCP-requirements.pdf) | Undated, uploaded 2025-11 | Not stated | fact | COMP |
| PocketBook release notes | [InkPad 3](https://support.pocketbook-int.com/fw/740/u/6.5.765/rn/ww/RN_PB_InkPad_3_EN.pdf), [Verse](https://support.pocketbook-int.com/fw/629/u/6.8.4081/rn/ww/RN_PB_Verse_EN.pdf), [Verse Pro](https://support.pocketbook-int.com/fw/634/u/6.9.850/rn/de/RN_PB_Verse_Pro_DE.pdf) | 6.5.765, 6.8.4081, 6.9.850 | Not stated | client behaviour | COMP |
| ebooks.com support article on e-readers | [help-centre API](https://support.ebooks.com/api/v2/help_center/en-gb/articles/16172821912975.json) | Updated 2026-11-10 | Not stated | client behaviour | COMP |
| zlib Technical Details | [zlib_tech](https://zlib.net/zlib_tech.html) | As served | Not stated | fact | PUB |
| Fifield, A better zip bomb | [zipbomb](https://www.bamsoftware.com/hacks/zipbomb/) | WOOT 2019 | Not stated | fact | PUB |
| qpdf documentation, PDF Encryption | [encryption](https://qpdf.readthedocs.io/en/stable/encryption.html) | 12.4.4 | Not stated | fact | PUB |
| MuPDF README | [README](https://github.com/ArtifexSoftware/mupdf/blob/master/README) | `master` | AGPL 3.0 or later | fact | PUB |
| Rust crate registry | [crates.io API](https://crates.io/api/v1/crates) | Latest stable releases as listed | Per crate | fact | ARCH |
| Files and documentation of the candidate crates | No URL recorded; the files are named in ARCH | Releases listed in ARCH | Per crate | fact | ARCH |
| RustSec advisory database | [advisory-db](https://github.com/rustsec/advisory-db) | `bc59f0e1a3b483937cc168f612e1fee83e0216ec` | CC0 1.0 | fact | ARCH |
| `aws-lc-rs`, `cbc` and `rustls-webpki` documentation on docs.rs | [aws-lc-rs cipher](https://docs.rs/aws-lc-rs/latest/aws_lc_rs/cipher/index.html), [cipher::EncryptingKey](https://docs.rs/aws-lc-rs/latest/aws_lc_rs/cipher/struct.EncryptingKey.html), [aead::LessSafeKey](https://docs.rs/aws-lc-rs/latest/aws_lc_rs/aead/struct.LessSafeKey.html), [cbc::Encryptor](https://docs.rs/cbc/latest/cbc/struct.Encryptor.html), [rustls-webpki features](https://docs.rs/crate/rustls-webpki/latest/features) | 1.20.0, 0.2.1, 0.103.17 | Per crate | fact | ARCH, REC |
| AWS-LC RSA implementation | [rsa_impl.c](https://github.com/aws/aws-lc/blob/main/crypto/fipsmodule/rsa/rsa_impl.c) | `main` as served | Apache-2.0 OR ISC for new files | fact | ARCH, REC |
| The Marvin Attack | [marvin](https://people.redhat.com/~hkario/marvin/) | As served | Not stated | fact | ARCH |
| `AGENTS.md`, the task proposal and the roadmap idea | In this repository | `7b68e57` | MIT | fact | ARCH, COMP, OPEN, EST, REC |

Identifiers and namespaces in the documents, such as profile and algorithm URIs, are names and not sources. The CRL addresses in the cryptography analysis are quoted from app source; no document lists them as read.

## Clean-room record

### What the documents rest on

- The published specifications and public standards listed above.
- Black-box observation of EDRLab's LCP Server 2.1.0, built and run in containers, with its output checked by OpenSSL and Python. The results of its own `lcpchecker` are recorded apart, as the server's view of its output ([observation document](observed-lcp-server.md#lcpchecker-results)).
- The public READMEs and documentation pages of both Go servers, and the version 1 wiki.
- The source of three reading apps, described in our own words, with no code copied.
- Public web pages.

### Go source

| Work | `.go` files |
| --- | --- |
| Sections 01 to 07 of this research task | Each reported opening none |
| Section 08, this document and the compatibility matrix | None opened |
| Section 09, the decision pack | None opened |
| Review fix of section 07, the architecture proposal, open decisions and records 0009 to 0016 | None opened |
| Review fix of sections 08 and 09, the compatibility matrix and decision pack | None opened |
| Proposal stage, before the sections | An agent read the Go servers' routing and request handling source to list their endpoints for scoping; nothing from it was copied into the repository |

- The entries for sections 01 to 07 rest on each section's own report.
- Section 02 reported one deviation from its allow-list: one command compared the JSON schema files `pkg/check/data/status.schema.json` and `license.schema.json` of the server clone with the `lcp-specs` schemas. These are data files, not Go source. The output was not used or cited.

### The root `lcpchecker` embeds

That `lcpchecker` accepts only chains under an EDRLab test root embedded at build time was learned on 2026-12-26, without opening a `.go` file, from:

- a listing of the file names in `pkg/check/` of the server clone, which shows `data/cacert-edrlab-test.pem`, `data/cacert-edrlab-prod.pem` and the JSON schemas;
- the clone's Markdown documentation (`docs/checker.md`: usage and levels);
- black-box runs: the checker built from the unchanged clone refused a licence signed under a throwaway chain, "certificate signed by unknown authority"; one built from a copy in which only `data/cacert-edrlab-test.pem` was replaced by a throwaway root accepted it and refused a tampered signature. Seen first while the interoperability script was planned, and again on each run of it ([interoperability](interoperability.md#licences)).

### Confidential material

EDRLab's production library, certificates and keys were not looked for, opened or inspected during the observation (OBS-32). No private key, passphrase, User Key or Content Key is recorded in these documents.

## Entries that could not be opened

Every URL under a `## Sources` heading in the documents under `docs/`, and every URL of the source register, was requested on the night of 2026-12-25 to 26, after the review fixes.

| URL | Result |
| --- | --- |
| `https://crates.io/api/v1/crates` | 403 to `curl` with its default `User-Agent`; 200 with one naming the client |

All others returned 200. Line anchors (`#L…`) were not checked: an answer shows that a page exists, not that the cited lines do.

The retailer article's own web page, which no `## Sources` section lists, returned 403. The article was read through the site's help-centre API.

## Decisions for the product owner

None.

## Sources

| Source | Version | Licence | Read |
| --- | --- | --- | --- |
| The `## Sources` sections of [the feature matrix](feature-matrix.md), [the observation document](observed-lcp-server.md), [the LCP](../specifications/lcp-analysis.md), [LSD](../specifications/lsd-analysis.md), [cryptography](../specifications/cryptography-analysis.md) and [publication](../specifications/publication-analysis.md) analyses and [the architecture proposal](../architecture/architecture-proposal.md) | This repository, `7b68e57` | MIT | 2026-12-25 |
| The `## Sources` section of [the compatibility matrix](compatibility-matrix.md) | This repository | MIT | 2026-12-25 |
| The `## Sources` sections of [the open decisions](open-decisions.md), [the risk register](risk-register.md), [the estimate](estimate.md), [the questions for EDRLab](edrlab-questions.md) and the decision records listed above | This repository | MIT | 2026-12-25 |

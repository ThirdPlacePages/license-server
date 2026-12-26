# Risk register

What could stop the server from working with reading apps, reaching production or staying safe. `OD-` IDs are entries of the [open decisions](open-decisions.md); questions `Q` are in the [questions for EDRLab](edrlab-questions.md).

Inference: likelihood and impact (low, medium, high) are this document's judgment; `unknown` means no public fact bears on it.

## EDRLab and production

| ID | Risk | Likelihood | Impact | Mitigation | What would settle it |
| --- | --- | --- | --- | --- | --- |
| RISK-1 | EDRLab's library is not usable from Rust or on our platforms. The observed build links it through cgo, apparently for Linux on amd64 only ([OBS-32](observed-lcp-server.md#obs-32-how-the-production-library-is-linked)). | medium | high | Plug-in point outside the repository, in process or separate (OD-24) | Q1, Q2 |
| RISK-2 | EDRLab's terms do not allow linking the library into a binary built from MIT code ([cryptography analysis](../specifications/cryptography-analysis.md#production-profiles)). | unknown | high | The caller of the library stays outside the repository; a separate process (OD-24) | Q4, the Terms of Use |
| RISK-3 | The production profile changes more than the key derivation, so the profile interface must widen ([architecture](../architecture/architecture-proposal.md#profile-abstraction)). | low | medium | One small trait, widened when the interface is known | Q3 |
| RISK-4 | Certification of a server written from the specifications fails or asks for more than the public steps ([certification](compatibility-matrix.md#certification)). | low | high | Follow the provider steps; keep a test per requirement | Q13, the certification report |
| RISK-5 | EDRLab replaces production profiles, as it did in 2024 after profile 1.0 was breached in 2022 ([cryptography analysis](../specifications/cryptography-analysis.md#production-profiles)). | medium | medium | Profiles are a registry; several can be enabled | EDRLab's notice to providers |
| RISK-35 | The Terms of Use require compliance with Robustness Rules and audits ([certification](compatibility-matrix.md#certification)). The FAQ describes the rules for apps and devices; whether any bind a server, would dictate how the provider key and Content Keys are held, or would clash with a publicly documented MIT server is not established. | unknown | high | Ask before signing; keep key loading and keys at rest replaceable (OD-27, OD-40) | Q15, the Robustness Rules |
| RISK-37 | The production CRL's form (issuer, extensions, signature algorithm) is unverified: the one bundled in Thorium was only decoded with `openssl crl` ([cryptography analysis](../specifications/cryptography-analysis.md#test-and-production-certificates)), so `lcp verify` may report it `ListUnusable` or refuse it at load. | medium | medium | Typed revocation outcomes and load refusals ([record 0019](../decisions/0019-certificate-checks-in-verification.md)) | A check against EDRLab's published list once the operator has production access |

## Compatibility

| ID | Risk | Likelihood | Impact | Mitigation | What would settle it |
| --- | --- | --- | --- | --- | --- |
| RISK-6 | No verification on iOS or Android: apps need EDRLab's private library, and the page on the test-grade one predates the current toolkits ([reading apps](compatibility-matrix.md#readium-based-ios-and-android-apps)). | medium | high | Ask early (OD-39); claim nothing untested | Q7; a test app opening our licence |
| RISK-7 | Published store apps refuse basic-profile licences under the test certificate ([reading apps](compatibility-matrix.md#readium-based-ios-and-android-apps)). | medium | medium | Use a test app; wait for production | Q8; a hand-run check |
| RISK-8 | E-readers can be proven only with production licences and devices, and differ by model and firmware; a retailer lists models that cannot use a profile above 1.0 ([e-reader hardware](compatibility-matrix.md#e-reader-hardware)). | high | high | Record model and firmware per check (OD-68) | Q14; device tests |
| RISK-9 | EDRLab rotates the test certificate again, as on 2026-03-23, and apps refuse the old one ([issue 314](../specifications/cryptography-analysis.md#test-and-production-certificates)). | medium | medium | Load it from outside the repository; record its fingerprint in each check | Q6 |
| RISK-10 | Canonical form differences: the closed reading library computes other bytes than we sign, and refuses the licence ([canonical form](../specifications/cryptography-analysis.md#canonical-form)). | low | high | Refuse the characters where the forms differ, sign no non-integers, keep member names ASCII (OD-4, OD-5) | Q9, Q10; a released app opening our licence |
| RISK-11 | Apps are stricter than the specification on links, `length`, `hash`, dates and profiles ([LCP analysis](../specifications/lcp-analysis.md#reading-apps)). | medium | high | The `AMB-LCP` recommendations; a test per behaviour | Hand-run checks per app |
| RISK-12 | The observed server differs from the specifications ([divergences](../specifications/lsd-analysis.md#observed-server-divergences)), and agreement with it is taken for conformance. | medium | medium | Tests cite specification sections; divergences are listed | Review of each test |
| RISK-13 | Our own tests share our misreading; the specification's examples are not usable vectors ([cryptography analysis](../specifications/cryptography-analysis.md#the-541-signature-and-certificate-as-a-test-vector)). | medium | high | Check against OpenSSL, the observed server and `lcpchecker` | Reading-app checks; a usable test vector (Q16) |
| RISK-14 | Unobserved publication cases fail: obfuscated fonts, EPUB 2, several renditions, audio, video, large files, non-ASCII names ([observed packages](../specifications/publication-analysis.md#observed-packages-compared)). | medium | medium | A test publication for each; real publisher files | Hand-run checks |
| RISK-15 | E-readers do not read ZIP64 or data descriptors ([large files](../specifications/publication-analysis.md#large-files-streaming-and-range-requests)). | low | medium | Use ZIP64 only when needed, data descriptors only for unseekable output | Device tests |
| RISK-16 | Very large resources fail in apps: Kotlin's read offset is 32-bit, and deflated resources are held in memory ([reading](../specifications/publication-analysis.md#reading)). | low | medium | Size limits (OD-19) | A large-file check per app |
| RISK-17 | Kotlin fails a remote, read-only licence while the status server is unreachable, against LSD-3.2-7 ([reading apps](../specifications/lsd-analysis.md#retrieval-and-precedence)). | low | medium | Health checks; keep the status server available | A check against the toolkit |
| RISK-18 | The reading device's clock decides when a loan ends for Kotlin and Swift ([clock](../specifications/lsd-analysis.md#clock-and-timestamps)). | medium | low | None on the server | - |

## Security, privacy and dependencies

| ID | Risk | Likelihood | Impact | Mitigation | What would settle it |
| --- | --- | --- | --- | --- | --- |
| RISK-19 | The provider private key leaks, and anyone signs licences that apps trust ([secrets](../specifications/cryptography-analysis.md#secrets-our-server-holds-or-receives)). | low | high | File outside the repository, permissions checked, never logged (OD-27) | A key service; revocation by EDRLab (Q12) |
| RISK-20 | Outsiders time the signing on public routes; `rsa` before 0.10 has a timing advisory ([detail](../architecture/architecture-proposal.md#rsa-and-the-timing-advisory)). | low | high | OD-13; rate limits; cache signed licences | A check that the backend blinds, not yet made |
| RISK-21 | The certificate expires or rotates and older licences can no longer be updated ([rotation](../specifications/cryptography-analysis.md#amb-cry-5-when-the-certificate-must-be-valid)). | medium | high | Several credentials, expiry warnings (OD-28) | Q11, Q12 |
| RISK-22 | Content Keys leak with a database dump and open every copy ([secrets](../specifications/cryptography-analysis.md#secrets-our-server-holds-or-receives)). | low | high | Encrypt them at rest (OD-40) | - |
| RISK-23 | Weak passphrases are guessed offline from `key_check` ([secrets](../specifications/cryptography-analysis.md#secrets-our-server-holds-or-receives)). | medium | medium | State the duty to the operator's platform (LCP-4.4-3) | The platform's passphrase rule |
| RISK-24 | Anyone holding a licence file returns or renews the loan, or forges registrations (LSD-3.3-8; [AMB-LSD-13](../specifications/lsd-analysis.md#amb-lsd-13-authentication-of-interactions)). | medium | medium | Rate limits and a registration cap (OD-55) | Abuse seen in operation |
| RISK-25 | Device names, which can be a person's name, reach logs and the public `events` ([personal data](../specifications/lsd-analysis.md#personal-data)). | medium | medium | No query logging, purge (OD-59, OD-60) | Those decisions; the operator's privacy duties |
| RISK-26 | Concurrent renew, return and revoke revive a licence or register a device twice ([concurrency](../specifications/lsd-analysis.md#concurrency)). | medium | medium | One transaction with a row lock, unique constraint | Concurrency tests on PostgreSQL and SQLite |
| RISK-27 | Hostile publications exhaust or deceive the parsers ([hostile input](../specifications/publication-analysis.md#hostile-input)). | medium | high | Typed rejection and a test per case, limits, fuzzing | Phase 7 fuzzing and review |
| RISK-28 | A PDF aborts the process or exhausts memory; a thread does not bound memory ([crates](../architecture/architecture-proposal.md#third-party-crates), [hostile input](../specifications/publication-analysis.md#hostile-input)). | low | high | Time limits; a separate process in hardening | Phase 7 |
| RISK-29 | Advisories against chosen crates: `zip` had eight from October 2026; `serde_json`, `quick-xml`, `lopdf` and `libsqlite3-sys` need minimum versions ([crates](../architecture/architecture-proposal.md#third-party-crates)). | high | medium | Require the fixed versions; check RustSec when adding and before each release | The Phase 7 dependency audit |
| RISK-30 | A dependency falls short: `rustls-webpki` is untested on EDRLab chains, `tower_governor` has had no release since 2025-08 ([crates](../architecture/architecture-proposal.md#third-party-crates)). | low | low | Tests with throwaway chains; our own rate-limit layer | Phases 3 and 5 |
| RISK-31 | Zeroising does not reach copies of secrets made by the allocator or libraries ([zeroising](../architecture/architecture-proposal.md#zeroising-and-keeping-secrets-out-of-logs)). | low | medium | Short lifetimes, redacting types | - |
| RISK-32 | The clean-room claim is challenged: a proposal-stage agent read Go routing code ([provenance](provenance.md#go-source)). | low | high | Keep the record; no `.go` for production agents (OD-1) | A legal view, if ever needed |
| RISK-33 | An AGPL renderer for PDF covers would put AGPL terms on our binary ([publication analysis](../specifications/publication-analysis.md#decisions-for-the-product-owner)). | low | high | No renderer (OD-22) | - |
| RISK-34 | No reading app accepts a post-quantum profile, and no library has been evaluated ([room for a profile](../specifications/cryptography-analysis.md#room-for-a-post-quantum-profile)). | high | low | Experimental and off by default | The Phase 6 survey |
| RISK-36 | Our server issues basic-profile licences in real use, by misconfiguration: the profile is for test only (LCP §6.1) and is the default one ([record 0014](../decisions/0014-status-lifecycle.md)). A shop has done this with its licences ([issue 314](../specifications/cryptography-analysis.md#test-and-production-certificates)). | medium | high | Refuse the basic profile unless a setting allows it (OD-71, not decided) | OD-71 |
| RISK-38 | PostgreSQL connections are not encrypted, so whoever is on the network between the server and the database reads and changes what passes, user ids and device data included; Content Keys and licence material stay sealed ([record 0024](../decisions/0024-service-configuration.md)). | low | high | Run the database on the same host or a private network, as record 0024 asks | A TLS feature of the database driver, built and tested |
| RISK-39 | A slow or idle client, or a flood of connections, holds the reader listener's connections: `lcp-api` sets no header-read timeout and limits requests, not connections ([record 0026](../decisions/0026-reader-facing-http.md)). | medium | medium | A reverse proxy in front cuts slow clients and bounds connections ([behind a reverse proxy](../operations/configuration.md#behind-a-reverse-proxy)) | A connection limit and header timeout in the server, if operators run without a proxy |
| RISK-40 | Rate-limit counters are in memory and per instance, so a client may make the limit's requests at each instance, and a restart resets them ([record 0015](../decisions/0015-api-access-and-privacy.md)). | medium | low | The device cap is counted in the database; the proxy may limit across instances | Shared counters, if a deployment needs them |

## Sources

All read on 2026-12-25.

| Source | Version | Licence |
| --- | --- | --- |
| [Architecture proposal](../architecture/architecture-proposal.md), [compatibility matrix](compatibility-matrix.md), [observation document](observed-lcp-server.md), [provenance](provenance.md), [open decisions](open-decisions.md), [questions for EDRLab](edrlab-questions.md) | This repository | MIT |
| [LCP](../specifications/lcp-analysis.md), [LSD](../specifications/lsd-analysis.md), [cryptography](../specifications/cryptography-analysis.md) and [publication](../specifications/publication-analysis.md) analyses | This repository | MIT |
| [Feature matrix](feature-matrix.md) and [record 0014](../decisions/0014-status-lifecycle.md) | This repository | MIT |

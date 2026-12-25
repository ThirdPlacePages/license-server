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
| RISK-5 | EDRLab replaces production profiles, as it did in 2024 after profile 1.0 was reported breached. | medium | medium | Profiles are a registry; several can be enabled | EDRLab's notice to providers |

## Compatibility

| ID | Risk | Likelihood | Impact | Mitigation | What would settle it |
| --- | --- | --- | --- | --- | --- |
| RISK-6 | No verification on iOS or Android: apps need EDRLab's private library, and the page on the test-grade one predates the current toolkits ([reading apps](compatibility-matrix.md#readium-based-ios-and-android-apps)). | medium | high | Ask early (OD-39); claim nothing untested | Q7; a test app opening our licence |
| RISK-7 | Published store apps refuse basic-profile licences under the test certificate. | medium | medium | Use a test app; wait for production | Q8; a hand-run check |
| RISK-8 | E-readers can be proven only with production licences and devices, and differ by model and firmware; a retailer lists models that cannot use a profile above 1.0. | high | high | Record model and firmware per check (OD-68) | Q14; device tests |
| RISK-9 | EDRLab rotates the test certificate again, as on 2026-03-23, and apps refuse the old one ([issue 314](../specifications/cryptography-analysis.md#test-and-production-certificates)). | medium | medium | Load it from outside the repository; record its fingerprint in each check | Q6 |
| RISK-10 | Canonical form differences: the closed reading library computes other bytes than we sign, and refuses the licence. | low | high | Refuse the characters where the forms differ, sign no non-integers, keep member names ASCII (OD-4, OD-5) | Q9, Q10; a released app opening our licence |
| RISK-11 | Apps are stricter than the specification on links, `length`, `hash`, dates and profiles ([LCP analysis](../specifications/lcp-analysis.md#reading-apps)). | medium | high | The `AMB-LCP` recommendations; a test per behaviour | Hand-run checks per app |
| RISK-12 | The observed server differs from the specifications, and agreement with it is taken for conformance. | medium | medium | Tests cite specification sections; divergences are listed | Review of each test |
| RISK-13 | Our own tests share our misreading; the specification's examples are not usable vectors ([cryptography analysis](../specifications/cryptography-analysis.md#the-541-signature-and-certificate-as-a-test-vector)). | medium | high | Check against OpenSSL, the observed server and `lcpchecker` | Reading-app checks |
| RISK-14 | Unobserved publication cases fail: obfuscated fonts, EPUB 2, several renditions, audio, video, large files, non-ASCII names. | medium | medium | A test publication for each; real publisher files | Hand-run checks |
| RISK-15 | E-readers do not read ZIP64 or data descriptors. | low | medium | Use ZIP64 only when needed, data descriptors only for unseekable output | Device tests |
| RISK-16 | Very large resources fail in apps: Kotlin's read offset is 32-bit, and deflated resources are held in memory. | low | medium | Size limits (OD-19) | A large-file check per app |
| RISK-17 | Kotlin fails a remote, read-only licence while the status server is unreachable, against LSD-3.2-7. | low | medium | Health checks; keep the status server available | A check against the toolkit |
| RISK-18 | The reading device's clock decides when a loan ends for Kotlin and Swift. | medium | low | None on the server | - |

## Security, privacy and dependencies

| ID | Risk | Likelihood | Impact | Mitigation | What would settle it |
| --- | --- | --- | --- | --- | --- |
| RISK-19 | The provider private key leaks, and anyone signs licences that apps trust. | low | high | File outside the repository, permissions checked, never logged (OD-27) | A key service; revocation by EDRLab (Q12) |
| RISK-20 | Outsiders time the signing on public routes; `rsa` before 0.10 has a timing advisory ([detail](../architecture/architecture-proposal.md#rsa-and-the-timing-advisory)). | low | high | OD-13; rate limits; cache signed licences | A check that the backend blinds, not yet made |
| RISK-21 | The certificate expires or rotates and older licences can no longer be updated. | medium | high | Several credentials, expiry warnings (OD-28) | Q11, Q12 |
| RISK-22 | Content Keys leak with a database dump and open every copy. | low | high | Encrypt them at rest (OD-40) | - |
| RISK-23 | Weak passphrases are guessed offline from `key_check`. | medium | medium | State the duty to the operator's platform (LCP-4.4-3) | The platform's passphrase rule |
| RISK-24 | Anyone holding a licence file returns or renews the loan, or forges registrations (LSD-3.3-8). | medium | medium | Rate limits and a registration cap (OD-55) | Abuse seen in operation |
| RISK-25 | Device names, which can be a person's name, reach logs and the public `events`. | medium | medium | No query logging, purge (OD-59, OD-60) | Those decisions; the operator's privacy duties |
| RISK-26 | Concurrent renew, return and revoke revive a licence or register a device twice. | medium | medium | One transaction with a row lock, unique constraint | Concurrency tests on PostgreSQL and SQLite |
| RISK-27 | Hostile publications exhaust or deceive the parsers ([hostile input](../specifications/publication-analysis.md#hostile-input)). | medium | high | Typed rejection and a test per case, limits, fuzzing | Phase 7 fuzzing and review |
| RISK-28 | A PDF aborts the process or exhausts memory; a thread does not bound memory. | low | high | Time limits; a separate process in hardening | Phase 7 |
| RISK-29 | Advisories against chosen crates: `zip` had eight from October 2026; `serde_json`, `quick-xml`, `lopdf` and `libsqlite3-sys` need minimum versions ([crates](../architecture/architecture-proposal.md#third-party-crates)). | high | medium | Require the fixed versions; check RustSec when adding and before each release | The Phase 7 dependency audit |
| RISK-30 | A dependency falls short: `rustls-webpki` is untested on EDRLab chains, `tower_governor` has had no release since 2025-08. | low | low | Tests with throwaway chains; our own rate-limit layer | Phases 3 and 5 |
| RISK-31 | Zeroising does not reach copies of secrets made by the allocator or libraries. | low | medium | Short lifetimes, redacting types | - |
| RISK-32 | The clean-room claim is challenged: a proposal-stage agent read Go routing code ([provenance](provenance.md#go-source)). | low | high | Keep the record; no `.go` for production agents (OD-1) | A legal view, if ever needed |
| RISK-33 | An AGPL renderer for PDF covers would put AGPL terms on our binary. | low | high | No renderer (OD-22) | - |
| RISK-34 | No reading app accepts a post-quantum profile, and no library has been evaluated. | high | low | Experimental and off by default | The Phase 6 survey |

## Sources

All read on 2026-12-25.

| Source | Version | Licence |
| --- | --- | --- |
| [Architecture proposal](../architecture/architecture-proposal.md), [compatibility matrix](compatibility-matrix.md), [observation document](observed-lcp-server.md), [provenance](provenance.md), [open decisions](open-decisions.md), [questions for EDRLab](edrlab-questions.md) | This repository | MIT |
| [LCP](../specifications/lcp-analysis.md), [LSD](../specifications/lsd-analysis.md), [cryptography](../specifications/cryptography-analysis.md) and [publication](../specifications/publication-analysis.md) analyses | This repository | MIT |
| [Feature matrix](feature-matrix.md) | This repository | MIT |

# Architecture proposal

The Cargo workspace, its third-party dependencies, the cryptographic architecture, our own admin API, the reader-facing endpoints, the storage model, publication processing and the CLI of an LCP and LSD server in Rust. The choices that `AGENTS.md` reserves for the product owner were decided on 2026-12-25; each is named `ARCH-<n>` where the text depends on it, and cites the decision record that settles it. [Decisions for the product owner](#decisions-for-the-product-owner) lists them all.

Inputs, all in this repository: the [feature matrix](../implementation/feature-matrix.md), the [LCP analysis](../specifications/lcp-analysis.md), the [LSD analysis](../specifications/lsd-analysis.md), the [cryptography analysis](../specifications/cryptography-analysis.md), the [publication analysis](../specifications/publication-analysis.md), the [observation of EDRLab's LCP Server 2.1.0](../implementation/observed-lcp-server.md) and the [open decisions](../implementation/open-decisions.md) with their records in `docs/decisions/`. Requirement IDs are those of the feature matrix; `SRV-` and `EXT-` rows are in its second table; `AMB-` IDs are the analyses' ambiguities; `OD-` IDs are the open decisions.

An unmarked statement is a fact with its citation, or a decision of this design. `Inference:` and `Open question:` mark the rest.

## Principles

- Dependencies point inward: protocol, cryptography and publication crates take no HTTP framework, database or async runtime (`AGENTS.md`, Code).
- Domain operations are synchronous; async starts at the HTTP and database boundary.
- A crate exists only for a concrete reason: a dependency it isolates, a consumer that uses it alone, or a boundary that `AGENTS.md` names. An abstraction exists only for a concrete need, the first being EDRLab's production profile, which lives outside the repository (proposal D6).
- Everything confidential from EDRLab, and every private key, is supplied at build or run time from outside the repository (proposal D6, `AGENTS.md` Secrets).
- The apps own configuration: they parse files and the environment and hand typed settings to the service, which reads no file of its own ([record 0009](../decisions/0009-crate-set-and-production-profile-plugin.md)).

## Workspace

### Crates

The nine crates below are the crate set (ARCH-1, [record 0009](../decisions/0009-crate-set-and-production-profile-plugin.md)).

| Crate | Kind | Responsibility | Depends on (ours) | Public surface |
| --- | --- | --- | --- | --- |
| `lcp-crypto` | library | Encryption profiles, the basic profile (LCP-6.3-1), AES-256-CBC with XML Encryption padding, SHA-256, RSA PKCS#1 v1.5 signing and verification, X.509 checks, AES-256-GCM for data at rest, random source, secret types | none | `ProfileSpec`, `UserKeyDerivation`, `BasicProfile`, `ContentKey`, `UserKey`, `Signer`, `SigningCredential`, `CertificateCheck`, `KeyEncryptionKey`, `encrypt_value`, `decrypt_value`, `ResourceEncryptor` |
| `lcp-protocol` | library | License Document and Status Document models, parsing with limits, serialising, the canonical form of LCP §5.3, schema-level checks, Problem Details of LSD §3.1 | none | `LicenseDocument`, `StatusDocument`, `Link`, `Rights`, `User`, `Event`, `canonical_bytes`, `parse_license`, `parse_status`, `ProblemDetails`, `ProtocolError` |
| `lcp-license` | library | Licence issuance and the status lifecycle as pure functions of the record and the current time: building and signing a licence, the transitions of LSD §3, derived expiry, link sets per status | `lcp-crypto`, `lcp-protocol` | `LicenseRecord`, `LicenseKind`, `Status`, `Transition`, `issue`, `render_license`, `render_status`, `register`, `renew`, `return_license`, `revoke`, `cancel`, `verify_license`, `Policy` |
| `lcp-publication` | library | EPUB and LCP for PDF protection: ZIP and XML checks against hostile input, clear and encrypted sets, Deflate, resource encryption, `encryption.xml`, PDF manifest and page count, inspection | `lcp-crypto`, `lcp-protocol` (its strict JSON reader for `manifest.json`, [record 0018](../decisions/0018-publication-processing-details.md)) | `protect_epub`, `protect_pdf`, `inspect`, `Limits`, `ProtectedPublication`, `PublicationError` |
| `lcp-store` | library | PostgreSQL and SQLite storage through one type, migrations, transactions; the encrypted-file store on a file system | `lcp-license` | `Store`, `Tx`, `FileStore`, `StoreError`, `migrate` |
| `lcp-service` | library | Application services: typed settings, key material, use cases that combine store, licence, publication and crypto; the only place they meet | all of the above | `Service`, `Settings`, `AdminError`, use-case methods |
| `lcp-api` | app (library and binary) | Axum routers: the admin API and the reader-facing LSD and licence routes on separate listeners, health, OpenAPI; parses the configuration file and environment | `lcp-service` | `admin_router(Service)`, `reader_router(Service)`, `run(Profiles)` |
| `lcp-cli` | app (binary) | Commands for operators and offline tools; parses the configuration file and environment | `lcp-service`, `lcp-publication`, `lcp-license`, `lcp-protocol` | `lcp` commands, `run(Profiles)` |
| `lcp-test-support` | test helper, not published | Throwaway root and provider certificates and keys generated at test time, sample publications built by code and, later, database containers | none | builders used as `dev-dependencies` |

`lcp-test-support` exists because `lcp-license`, `lcp-service`, `lcp-api` and `lcp-cli` all need the same throwaway certificate chain, and `AGENTS.md` keeps every key, test ones included, out of the repository; generating them at test time satisfies both. It depends on no crate of ours: it returns bytes, so `lcp-crypto` can take it as a `dev-dependency` without a dependency cycle.

### Dependency graph

```mermaid
graph BT
  crypto[lcp-crypto]
  protocol[lcp-protocol]
  license[lcp-license] --> crypto
  license --> protocol
  publication[lcp-publication] --> crypto
  publication --> protocol
  store[lcp-store] --> license
  service[lcp-service] --> license
  service --> publication
  service --> store
  service --> crypto
  service --> protocol
  api[lcp-api] --> service
  cli[lcp-cli] --> service
  cli --> publication
  cli --> license
  cli --> protocol
  edr[production profile crate, outside the repository] -.-> crypto
```

Arrows point from a crate to what it uses, so inward. `lcp-crypto` and `lcp-protocol` are the core and use nothing of ours. Only `lcp-store` sees SQL, only `lcp-api` sees Axum, and `lcp-cli` reaches `lcp-publication`, `lcp-license` and `lcp-protocol` directly only for offline commands that touch no database (`encrypt`, `inspect`, `verify`).

### Changes from the idea's list

| Idea crate | Outcome | Reason |
| --- | --- | --- |
| `lcp-core` | dropped | "Domain types, shared errors and foundational interfaces" has no content of its own: document types belong to `lcp-protocol`, lifecycle types to `lcp-license`, and each crate keeps its own typed errors. A shared crate would be a dependency of everything with no boundary to enforce. |
| `lcp-protocol` | kept | Parsing and serialising untrusted documents, and the canonical form, are reusable without keys (a checker, a reading-app tool). |
| `lcp-license`, `lcp-status` | merged into `lcp-license` | A status transition changes the licence (`rights.end`, `updated`: LSD-3.4-7, LSD-3.4-11, LSD-3.5-10, LSD-3.5-13), and the fresh licence is rendered from the same record (OBS-29). Split, the two crates would share one record type and call each other. |
| `lcp-crypto`, `lcp-crypto-providers` | merged into `lcp-crypto` | The only provider in the repository is the basic profile. The production provider is outside the repository and implements a trait of `lcp-crypto` (see [Production profile](#production-profile)). |
| `lcp-publication`, `-epub`, `-pdf` | merged into `lcp-publication` | Both formats share the ZIP checks, the encryption pipeline and the limits; LCP for PDF is a Readium package, a ZIP (PDF-1). The only dependency PDF adds is the page counter. Split again if a third format arrives. |
| `lcp-storage`, `lcp-db` | merged into `lcp-store` | A storage trait would serve only mocking, and `AGENTS.md` forbids mocked repositories: tests run on PostgreSQL and SQLite. One concrete `Store` over both engines is enough. |
| `lcp-server` | renamed `lcp-service` | Application services, not a server; the name avoids confusion with the `lcp-api` binary. |
| `lcp-cli`, `lcp-api` | kept | Thin apps (`AGENTS.md`). |
| `lcp-worker` | dropped (ARCH-9) | No work needs it; see [Worker](#worker). |
| | added `lcp-test-support` | See above. |

## Third-party crates

Read from crates.io, the repositories and the RustSec advisory database (commit `bc59f0e1a3b483937cc168f612e1fee83e0216ec`, 2026-12-24) on 2026-12-25. "Open" means an advisory that affects the latest release; "none" means no advisory for the crate at all. The cryptographic backend is ARCH-15, settled by [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md): `aws-lc-rs` for RSA and AES-256-GCM, RustCrypto for the LCP value and resource format.

| Need | Crate | Version | Licence | Released | Advisories | Why, and alternatives |
| --- | --- | --- | --- | --- | --- | --- |
| AES-256-CBC without built-in padding | `aes` with `cbc` | 0.9.4 with 0.2.1 | MIT OR Apache-2.0 | 2026-11-02, 2026-05-20 | none | `cbc`'s `Encryptor` and `Decryptor` encrypt and decrypt block by block through `&mut self`, keeping the chaining state between calls, so one resource streams without padding and our code adds and strips the XML Encryption padding (AMB-CRY-6). `aws-lc-rs` streams CBC only as `cbc_pkcs7`; its unpadded CBC is the one-shot `EncryptingKey::cbc`, so streaming unpadded with it would mean chaining one-shot calls with each IV set by hand. `ring` has no CBC. |
| SHA-256 | `sha2` | 0.11.3 | MIT OR Apache-2.0 | 2026-11-30 | RUSTSEC-2021-0100, closed | User Key, publication `hash`, certificate fingerprints, admin token hashes. Signing hashes inside `aws-lc-rs`. |
| RSA PKCS#1 v1.5 SHA-256 sign and verify | `aws-lc-rs` | 1.20.0 | ISC AND (Apache-2.0 OR ISC) | 2026-12-12 | none for `aws-lc-rs`; its `aws-lc-sys` 0.48.0 has five, all closed (RUSTSEC-2026-0044 to RUSTSEC-2026-0048) | See [RSA and the timing advisory](#rsa-and-the-timing-advisory). `rsa` 0.10.0 (MIT OR Apache-2.0, 2026-11-08) is the pure-Rust alternative, patched for RUSTSEC-2023-0071 only in that release. `ring` signs too but caps the modulus at 4096 bits and uses no blinding (its `SIDE-CHANNELS.md`). |
| X.509 parsing (version, validity, key match) | `x509-cert` with `der` | 0.3.2; 0.8.3 | Apache-2.0 OR MIT | 2026-12-16; 2026-10-25 | none | Types only, no path validation. |
| X.509 path validation at a chosen time, CRLs | `rustls-webpki`, 0.103 series, feature `aws-lc-rs` | 0.103.17 | ISC | 2026-11-12 | six, all closed; RUSTSEC-2026-0049 (CRL distribution-point matching) and RUSTSEC-2026-0104 (panic in CRL parsing) concern CRLs | `verify_for_usage` takes a time, a custom EKU validator and CRL options; its `aws-lc-rs` feature verifies signatures with the same backend. Only for `lcp verify` (ARCH-11). Not tested against EDRLab chains. No other maintained crate builds paths and checks CRLs. |
| Random numbers | `getrandom` | 0.4.4 | MIT OR Apache-2.0 | 2026-12-07 | none | Content Keys, IVs, pad bytes when needed, AES-GCM nonces. RSA blinding inside `aws-lc-rs` uses AWS-LC's own generator. `rand` 0.10.5 is not needed. |
| Data at rest | `aws-lc-rs` AES-256-GCM (`aead::LessSafeKey` with a nonce we supply) | 1.20.0 | as above | as above | as above | Content Keys and licence material under the key-encryption key (ARCH-3). `aes-gcm` 0.11.1 (RUSTSEC-2023-0096, closed from 0.10.3) is the alternative. |
| Zeroising secrets | `zeroize` | 1.9.2 | Apache-2.0 OR MIT | 2026-11-17 | none | Our own redacting newtypes on top; `secrecy` 0.10.3 has had no release since 2024-10. |
| Base64, hex | `base64`; `hex` | 0.23.1; 0.4.3 | MIT OR Apache-2.0 | 2026-08-04; 2021-03-03 | `base64`: RUSTSEC-2017-0004, closed; `hex`: none | `hex` is small and stable; no release since 2021. |
| JSON | `serde`, `serde_json` | 1.0.230; 1.0.157 | MIT OR Apache-2.0 | 2026-12-08; 2026-12-07 | `serde_json`: three advisories of 2026-12-06, closed only from 1.0.157 (RUSTSEC-2026-0650: stack overflow on untrusted input) | Require 1.0.157 or later. Parsing limits (size, depth) are ours. |
| Canonical JSON (LCP §5.3) | write our own | | | | | LCP §5.3 differs from RFC 8785 (cryptography analysis, Canonical form), so `serde_json_canonicalizer` 0.4.1 (RFC 8785) and `olpc-cjson` 0.1.4 do not fit. A serialiser, not a primitive. |
| Date and time | `time` | 0.3.55 | MIT OR Apache-2.0 | 2026-08-01 | RUSTSEC-2020-0071, RUSTSEC-2026-0009, closed | `jiff` 1.1.1 (Unlicense OR MIT) is the alternative; `chrono` 0.4.46 has an open unmaintained advisory (RUSTSEC-2026-0543). |
| URI templates | our own | | | | | We emit fixed templates (`{?id,name}`) and expand the hint URL before signing (AMB-LCP-7, [record 0011](../decisions/0011-license-wire-format.md)); `iri-string` 0.7.16 has an RFC 6570 module if more is needed. `uritemplate-next` has had no release since 2020. |
| UUIDs | `uuid` | 1.30.0 | Apache-2.0 OR MIT | 2026-12-22 | none | Random licence and publication ids. |
| ZIP | `zip` | 9.10.1 | MIT | 2026-12-22 | nine, all closed, eight of them from October 2026 and fixed from 9.0.0 or 9.0.5 | We never call `extract`, where most advisories lie. Its `SECURITY.md` supports only the latest release, header consistency is off by default in 9.x, and there is no size limit by default: we turn the first on and enforce our own limits. 60 releases since 2025-05: pin and review updates. |
| Deflate | `flate2` with the `miniz_oxide` backend | 1.1.11; 0.9.1 | MIT OR Apache-2.0; MIT OR Zlib OR Apache-2.0 | 2026-11-06; 2026-03-13 | none | Raw Deflate both ways, pure Rust backend. |
| XML | `quick-xml` | 0.43.0 | MIT | 2026-12-20 | RUSTSEC-2026-0194, RUSTSEC-2026-0195 (denial of service), closed from 0.41.0 | Streaming reader and writer; resolves no external entity. Depth, size and `DOCTYPE` rules are ours (publication analysis, Hostile input). `roxmltree` 0.21.3 is a read-only alternative. |
| PDF page count | `lopdf` | 0.48.0 | MIT | 2026-12-04 | RUSTSEC-2026-0187 (stack overflow, process abort, from nested objects), closed from 0.42.0 | `load_metadata_*` reads `/Count` without loading the document; the count is the file's claim and a parse failure gives 0, which we treat as a rejection. The abort shows why parsing runs with limits. |
| Async runtime | `tokio` | 1.55.0 | MIT | 2026-12-20 | seven, all closed | |
| HTTP | `axum`, `tower`, `tower-http` | 0.8.9; 0.5.3; 0.7.1 | MIT | 2026-04-14; 2026-01-12; 2026-08-31 | `tower-http`: RUSTSEC-2022-0043, closed | `hyper` 1.13.1 underneath, its advisories all closed. |
| Rate limiting | `tower_governor`, or our own layer | 0.8.0 | MIT OR Apache-2.0 | 2025-08-14 | none | No release since 2025-08; a small layer of ours is the alternative. |
| Database | `sqlx` with PostgreSQL and SQLite | 0.9.1 | MIT OR Apache-2.0 | 2026-11-18 | RUSTSEC-2024-0363, closed from 0.8.1; `libsqlite3-sys` must resolve to 0.39 or later (RUSTSEC-2026-0459) | Compile-time-checked macros bind one engine per crate and the `Any` driver has no UUID, time or JSON type, so `lcp-store` uses runtime queries per engine, checked by tests on both engines. Transactions open with `Connection::begin_with` on a pooled connection; `Pool::begin_with` exists only under the `any` feature. `diesel` 2.4.1 (eight closed advisories) and `sea-query` 1.0.2 are alternatives; `rusqlite` 0.44.0 cannot be linked beside `sqlx`. |
| CLI | `clap` | 4.6.10 | MIT OR Apache-2.0 | 2026-11-24 | none | |
| Configuration | `toml` | 1.2.3 | MIT OR Apache-2.0 | 2025-10-09 | none | Used by the apps only: a file, with environment overrides through `clap`. |
| OpenAPI | `utoipa` | 6.0.0 | MIT OR Apache-2.0 | 2026-09-22 | none | `aide` 0.15.1 has had no stable release since 2025-08. |
| Logging | `tracing`, `tracing-subscriber` | 0.1.45; 0.3.24 | MIT | 2026-12-14 | RUSTSEC-2023-0078, RUSTSEC-2025-0055 (ANSI escapes from user input in logs), closed | |
| Test containers | `testcontainers`, `testcontainers-modules` | 0.29.2; 0.16.0 | MIT OR Apache-2.0; MIT | 2026-12-12; 2026-12-13 | none | PostgreSQL in tests (`AGENTS.md`, Definition of done). |
| Test certificates | `rcgen` | 0.14.12 | MIT OR Apache-2.0 | 2026-12-07 | none | Throwaway chains in `lcp-test-support`. |
| Schema checks in tests | `jsonschema` | 0.67.0 | MIT | 2026-12-20 | none | Validates our output against the Readium schemas (LCP-schema-1, LSD-schema-1, PDF-14). |
| Property and fuzz tests | `proptest`; `cargo-fuzz` with `libfuzzer-sys` | 1.12.0; 0.13.2 with 0.4.13 | MIT OR Apache-2.0; (MIT OR Apache-2.0) AND NCSA | 2026-10-10; 2026-06-09 | none | Parsers of outside input (`AGENTS.md`). |

Downloads, repositories and every advisory were read on 2026-12-25; the versions are the latest stable releases on that date. Every licence above is compatible with distributing an MIT-licensed binary, except that `aws-lc-sys` adds BSD-3-Clause and MIT-0 notices to keep. `aws-lc-rs` needs a C compiler in the build, no CMake or Go outside FIPS builds.

### RSA and the timing advisory

- RUSTSEC-2023-0071 says of `rsa` before 0.10: "information about the private key is leaked through timing information which is observable over the network. An attacker may be able to use that information to recover the key." The [Marvin Attack](https://people.redhat.com/~hkario/marvin/) it is named after is a timing attack on RSA decryption that "allows performing RSA decryption and signing operations with the private key". Our server never decrypts with RSA. Inference: the advisory's wording covers private-key arithmetic in general, so signing with `rsa` before 0.10 is not shown safe either.
- Bearing on our server: it signs on request, and the fresh-licence and LSD routes are unauthenticated (LSD-2.1-4, ARCH-6), so an outsider who holds a licence id can make it sign and time the answers. A leaked provider key lets anyone sign licences reading apps trust (cryptography analysis, Secrets).
- `rsa` 0.10.0, released 2026-11-08, moves to constant-time arithmetic with blinding and is the first release the advisory counts as patched. Its README says the code has diverged from its 2020 audit; GitHub's copy of the advisory still listed no patched version when read.
- `aws-lc-rs` signs RSA PKCS#1 v1.5 SHA-256 (`RSA_PKCS1_SHA256`) from PKCS#8 keys (`rsa::KeyPair::from_pkcs8`, 2048 to 8192 bits) or PKCS#1 `RSAPrivateKey` (`from_der`). AWS-LC blinds every private-key operation unless the key carries `RSA_FLAG_NO_BLINDING` or `RSA_FLAG_NO_PUBLIC_EXPONENT`, and exponentiates with `BN_mod_exp_mont_consttime` ([`crypto/fipsmodule/rsa/rsa_impl.c`](https://github.com/aws/aws-lc/blob/main/crypto/fipsmodule/rsa/rsa_impl.c), `rsa_default_private_transform`). The blinding factors come from AWS-LC's own generator, not from `getrandom`.
- The signatures an outsider can trigger are bounded by the rendered-licence cache, which is part of the design (see [Producing a fresh licence](#producing-a-fresh-licence)): a licence is signed once per state, profile and instance, not once per request.

## Cryptographic architecture

### Profile abstraction

A profile names one algorithm for each of four targets and identifies itself by a URI (LCP-6.2-1, LCP-6.2-3). The Profile Upgrade note says a new profile may change the algorithms and "the secret routine that constructs the user-key from the user-passphrase", while the encrypted publication and Content Key stay the same (NOTE-PU-2). The public facts about production profiles 1.0 and 2.0 to 2.9 are that reading apps expect the same `sha256` and `aes256-cbc` URIs (Thorium checks them) and that EDRLab's server library is named after the user key (cryptography analysis, Production profiles; OBS-32).

Inference: the smallest abstraction that serves the basic profile and a production profile is a description plus one function, the derivation of the key that encrypts `content_key` and `key_check` from the User Key the platform supplies.

| Part | Content | Basic profile |
| --- | --- | --- |
| `ProfileSpec` (data) | profile URI; resource, content key, user key and signature algorithm URIs; `legacy: bool` (understood by existing reading apps); `experimental: bool` | `http://readium.org/lcp/basic-profile` and the four URIs of LCP-6.3-2, LCP-6.3-3, LCP-6.3-4, LCP-6.3-5; legacy; not experimental |
| `UserKeyDerivation` (trait) | `spec() -> &ProfileSpec`; `derive(&UserKey) -> Result<LicenseKey, ProfileError>` | identity: the 32-byte SHA-256 User Key (LCP-4.2-3) |
| Resource, value and signature algorithms | fixed functions in `lcp-crypto`, chosen by the URIs in the spec | AES-256-CBC (XML Encryption padding), RSA PKCS#1 v1.5 SHA-256 |

- A `Profiles` registry holds the enabled profiles, keyed by URI. The service is built with it; nothing else knows which profiles exist.
- One enabled legacy profile is the default, named in the settings; the default setting is the basic profile. Every licence is issued in it ([record 0014](../decisions/0014-status-lifecycle.md)). The basic profile is for test only (LCP §6.1): it is issued only with the setting `allow_test_profile` on, and otherwise start-up fails (OD-71).
- Content encryption does not depend on the profile beyond the resource algorithm URI, so one protected publication serves licences of every profile (NOTE-PU-2, AMB-PUB-7).
- A profile that changes an algorithm, not just the derivation, adds a function to `lcp-crypto` and a URI to match. No trait is added for algorithms until a second one exists.
- Inference: if EDRLab's library also changes how `key_check` or `content_key` are encrypted, `UserKeyDerivation` widens to an `encrypt_for_license` method. That is unknown until EDRLab answers the open question of the cryptography analysis on the library's interface.

### Production profile

What EDRLab supplies is confidential: a provider certificate, its private key, "a small software library to integrate into the LCP server code" and a patch script (cryptography analysis, Production profiles). The observed server links it as a static archive for Linux on amd64 through cgo (OBS-32). Its interface, platforms and licence terms are not public.

The repository holds the trait and the basic profile only. The production profile is a crate the operator keeps outside the repository, implementing `UserKeyDerivation` over EDRLab's library. Way A below is the plug-in point, with C as the fallback if the library can be called only from Go, to be confirmed once EDRLab answers on the interface (ARCH-2, [record 0009](../decisions/0009-crate-set-and-production-profile-plugin.md)).

| Option | How | Fits an unknown interface | Cost |
| --- | --- | --- | --- |
| A. Out-of-tree crate, own `main` (chosen) | `lcp-api` and `lcp-cli` expose `run(Profiles)`; the operator's private workspace depends on them and on its profile crate, registers the profile and builds the binaries | any library with a C interface, through Rust FFI in the private crate | the operator builds the binaries; no `unsafe` in the repository |
| B. Shared library loaded at run time | the server loads a `.so` with a C interface we define | only if EDRLab's library can be wrapped to that interface | `unsafe` FFI and loading code in the repository; ABI drift |
| C. Separate process (fallback) | a small program linking EDRLab's library answers derivation requests over a local socket | any language, Go included | a User Key crosses a socket; one more process to run and secure |
| D. EDRLab's patch script | as EDRLab ships it for its own server | not established for a Rust server | patches our source; licensing unclear |

- Inference: a static archive linked through cgo has a C interface, so option A can call it; option C remains if it can only be called from Go.
- Whether EDRLab's terms allow linking its library into a binary built from MIT code is an open question for EDRLab (cryptography analysis). Options A and C keep the MIT code unchanged in every case.
- `lcp-cli verify` and our tests need no production library: signature checks use the certificate in the licence (LCP-3.8-4).

### Content keys, IVs and random numbers

- One Content Key per protected publication: 32 bytes from the operating system's cryptographically secure generator (Inference of the cryptography analysis, Content Key; LCP §3.4). It is never derived from anything.
- One fresh 16-byte IV per encrypted value and per resource, from the same generator (cryptography analysis, AES-256-CBC wire format; OBS-8, OBS-10).
- Pad bytes are PKCS#7 bytes, each equal to the pad length, which XML Encryption allows (AMB-CRY-6, [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)). Decryption in our tools strips by the last byte only and checks that it lies between 1 and 16 and within the value, so values with random pad bytes (OBS-8) also decrypt.
- Random bytes for Content Keys, IVs and AES-GCM nonces come from the operating system through `getrandom`, behind one `lcp-crypto` function. `aws-lc-rs` is used for no operation that draws an IV or nonce of its own; RSA blinding inside AWS-LC uses AWS-LC's generator.
- A failure of the generator is an error, never a fallback.

### Secrets: what is held and how

Settled by [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md) (ARCH-3, ARCH-4, ARCH-5) and [record 0010](../decisions/0010-canonical-form-and-signing.md) (ARCH-12).

| Secret | Held | At rest |
| --- | --- | --- |
| Content Key | needed for every licence of the publication (LCP-3.4-5) | AES-256-GCM under the key-encryption key, with its key ID (ARCH-3) |
| Licence material: encrypted `content_key`, `key_check`, encrypted user fields | needed for every fresh licence (ARCH-4) | AES-256-GCM under the key-encryption key, with its key ID |
| User Key | needed when a licence is first built (LCP-3.4-5, LCP-3.4-11) | never stored: fresh licences reuse the stored encrypted values (ARCH-4) |
| User Passphrase | never received: the admin API takes the User Key only (ARCH-5) | never stored (LCP-4.4-7) |
| Provider private key | loaded at start | an unencrypted PEM or DER file outside the repository and database, refused if others can read it (ARCH-12) |
| Key-encryption key | loaded at start | a file outside the database, refused if others can read it |
| Admin bearer tokens | presented by the operator's platform | SHA-256 of each token in the settings, never the token |

- The licence material is encrypted at rest because it is a test oracle: `key_check` and `content_key` are encrypted under the User Key, an unsalted SHA-256 of a human passphrase, so whoever reads them can test passphrase guesses offline, and each guess that succeeds opens the Content Key (cryptography analysis, Secrets). Each licence file already exposes its own values; the database would concentrate all of them. With both the Content Key and the material under the key-encryption key, a database dump without that key opens no Content Key and gives no offline test of any passphrase.
- Associated data binds each sealed value to its row (publication id for a Content Key; licence id and profile for material), so a value moved to another row fails to open.
- LCP §4.4: the same User Key for all licences of a User should be used (LCP-4.4-1); passphrases must never travel in plain text (LCP-4.4-4); User Keys rather than passphrases, over secure channels, between systems (LCP-4.4-5, LCP-4.4-6). The admin API is reached over TLS only, and takes the User Key (hex or base64, 32 bytes only: AMB-CRY-8).
- The User Key is equivalent to the passphrase for every licence of the User (cryptography analysis, Secrets); not storing it keeps the most valuable secret out of the database.
- Losing the key-encryption key loses every Content Key and every stored licence: the operator keeps a copy apart from the database backups.

### Private key, certificate and revocation

- A `SigningCredential` is a provider certificate (DER or PEM) and its private key (PKCS#8 or PKCS#1, PEM or DER), loaded from paths in the settings.
- At start, and in `lcp key check`: the private key matches the certificate's public key; the certificate is X.509 v3 (LCP-5.2.1-1); the key is RSA; the current time is inside its validity; refuse to start otherwise. Days to expiry are reported by the readiness endpoint and the logs.
- Several credentials may be configured, each with its validity, for rotation. The signer picks a credential whose certificate is valid at both `issued` and `updated`; if none is, one valid at `updated`, with a warning in the log; if none is valid at `updated`, it refuses to sign (AMB-CRY-5, [record 0010](../decisions/0010-canonical-form-and-signing.md)). The second branch produces a licence that meets the reading-system check LCP-5.5.1-4 but not LCP-5.2.1-5; record 0010 states this conflict.
- The licence record keeps the SHA-256 fingerprint of the certificate it was signed with, so a rotation or revocation can find the licences it affects.
- Revocation: LCP binds reading systems to the revocation list (LCP-5.5.1-2, LCP-5.5.1-3), and our certificate must not be revoked when we sign (LCP-5.2.1-6). The server itself fetches no list. When EDRLab revokes our certificate, the operator removes it from the settings and configures a new credential; licences are signed again with the new one when next rendered.
- The production root, CRL URL and profile are not public (cryptography analysis). A verification tool takes a root and an optional CRL file from the operator (ARCH-11).

### Zeroising and keeping secrets out of logs

- Content Keys, User Keys, licence keys, private keys, key-encryption keys and admin tokens live in types that zeroise on drop and whose `Debug` prints a redaction; none implements `Display` or `Serialize`.
- Errors carry what failed, never a key, a plaintext or a ciphertext. Decryption failures in our own tools say only that the key check failed.
- Logs:
  - no request or response bodies of admin routes, which carry User Keys;
  - the licence id is a capability on the unauthenticated routes (see [Reader-facing side](#reader-facing-side)) and is never logged in clear: request logs of both listeners record the route template (`/lsd/{license_id}/register`), not the path, and no log line carries a licence id;
  - the query strings of LSD routes, which hold device `id` and `name` (LSD analysis, Personal data), are not logged;
  - the default `tower-http` trace layer, which records the full URI, is replaced by one that records the matched route.
- A reverse proxy in front must be configured the same way; the operator documentation says so ([record 0015](../decisions/0015-api-access-and-privacy.md)).
- Inference: zeroising cannot reach copies made by the allocator or by third-party crates; it narrows exposure, it does not remove it.

### Future profiles

- A post-quantum or other new profile is a `ProfileSpec` with `experimental: true`, an implementation behind a Cargo feature that is off by default, and an entry in the settings that is off by default (ARCH-13, [record 0015](../decisions/0015-api-access-and-privacy.md)).
- It is never the licence a legacy reader receives: a new licence is always issued in the default legacy profile, and a further profile's licence is offered only as an additional `license` link in the Status Document, after the legacy one and with its `profile` (NOTE-PU-1). Reading apps take the first link (AMB-LSD-1), and a client that predates the mechanism "fetches the first available license URL" ([Profile Upgrade note](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md)).
- That licence is served at `/licenses/{license_id}?profile=<URI>` (NOTE-PU-2); the route and the extra link are built when a second profile is enabled ([record 0014](../decisions/0014-status-lifecycle.md)).
- A further-profile licence needs the profile's licence key. The values for each enabled profile are computed when the User Key is supplied, at issue; a profile enabled later reaches existing licences only when the operator supplies the User Key again.
- No reading app accepts a profile outside its fixed list (cryptography analysis, Room for a post-quantum profile), so an experimental profile is for our own tools until a reading app implements it.

## Admin API

Our own design (proposal D10), JSON over HTTPS under `/admin/v1`, described by an OpenAPI document generated from the code. Every operation maps to one method of `lcp-service`; `lcp-cli` calls the same methods. Names and shapes are confirmed in the proposal of the task that builds the API (OD-62).

### Listeners

- `lcp-api` serves two routers on two addresses from the settings: the admin router (`/admin/v1`) and the reader router (LSD, licence and publication routes, health). The admin address defaults to loopback, `127.0.0.1`; the reader address has no default and must be set ([record 0015](../decisions/0015-api-access-and-privacy.md)).
- The operator can firewall the admin listener apart from the internet-facing one. TLS is provided in front of each listener by the operator, as for any HTTP service.

### Resources and operations

| Operation | Method and path | Request | Result |
| --- | --- | --- | --- |
| Add a publication | `POST /admin/v1/publications` | the EPUB or PDF as the body, metadata (title, external reference, optional cover for PDF) as query or headers | `201`, the publication: id, kind, size, `hash`, `encryption.xml` summary |
| Get, list publications | `GET /admin/v1/publications/{id}`, `GET /admin/v1/publications?reference=` | | the publication, never its Content Key |
| Withdraw a publication | `POST /admin/v1/publications/{id}/withdraw` | | `200`, the publication with `withdrawn_at`; no new licence can be issued for it, existing licences and the file stay served; repeating it changes nothing |
| Issue a licence | `POST /admin/v1/licenses` | publication id; `kind` `purchase` or `loan` (ARCH-14); User Key; `text_hint`; hint URL; `user` (`id`, optional `name`, `email`; which supplied fields to leave in clear, default none); `print`, `copy`; for a loan `start`, `end` and renewal limits; optional `reference` | `201`, the signed License Document (`application/vnd.readium.lcp.license.v1.0+json`, LCP-3.2-4) and its id; `200` with the existing licence when `reference` repeats with the same publication and `user.id`; `409` when it repeats with another; `409` when the publication is withdrawn |
| Get a licence | `GET /admin/v1/licenses/{id}`, `GET /admin/v1/licenses?reference=` | | record: kind, status, dates, rights, devices count, certificate fingerprint, `reference` |
| Get the licence document | `GET /admin/v1/licenses/{id}/document` | | the current signed License Document |
| Get the status | `GET /admin/v1/licenses/{id}/status` | | the Status Document as a reader would get it, plus the stored device list |
| List licences | `GET /admin/v1/licenses?user=&publication=&status=` | | page of records |
| Renew | `POST /admin/v1/licenses/{id}/renew` | `end` or none | the updated record; same rules as LSD renew (LSD-3.5-10), without the reader's maximum if the operator says so |
| Return | `POST /admin/v1/licenses/{id}/return` | | as LSD return (LSD-3.4-7, LSD-3.4-9, LSD-3.4-10) |
| Revoke | `POST /admin/v1/licenses/{id}/revoke` | optional reason | `revoked` from `active`, `cancelled` from `ready` (AMB-LSD-9) |
| Cancel | `POST /admin/v1/licenses/{id}/cancel` | | `cancelled`, allowed from `ready` only (LSD-2.3-7) |
| Health, readiness | `GET /health`, `GET /ready` | | liveness; readiness checks the database, the file store and the signing credentials |

- Sales and lending: a purchase has no `rights.end` (LCP-3.6-6) and no return or renew link (AMB-LSD-8); a loan has `end`, a renewal policy and `potential_rights.end` (AMB-LSD-4). Records [0014](../decisions/0014-status-lifecycle.md) and [0015](../decisions/0015-api-access-and-privacy.md) settle the rules.
- The Issue request names no profile: the licence is issued in the default legacy profile of the settings, and material is computed for every other enabled profile.
- `user.name` and `user.email`, when supplied, are encrypted under the User Key by default and listed in `user.encrypted` (LCP-3.7-5, LCP-3.7-8, LCP-3.7-10); the request may ask for either to stay in clear. `user.id` is the operator's opaque id, in clear (LCP-3.7-2).
- `reference` is the operator's order id, unique across licences. A retry after a lost response therefore returns the licence already issued instead of a second sale.
- Status lookup returns what the reader sees, so the operator's support staff and the reading app agree.
- Revoke and cancel are provider actions with no request defined by LSD (LSD analysis, Transitions); these routes are ours.

### Error format

- Problem Details, `application/problem+json` ([RFC 9457](https://www.rfc-editor.org/rfc/rfc9457)), the format LSD §3.1 already requires on the reader-facing side (LSD-3.1-1, LSD-3.1-2).
- `type` under one base URI of ours per error kind (validation, not found, conflict with the current status, unsupported profile, publication rejected, unavailable), `title`, `status`, `detail`, and for validation an `errors` array of field and reason.
- `400` malformed input, `401` and `403` authentication and authorisation, `404` unknown id, `409` a transition the current status forbids, a repeated `reference` that does not match, or a withdrawn publication, `413` a publication over the size limit, `422` a publication rejected as hostile or unreadable, `503` a dependency down. No secret, stack trace or SQL text in any body.

### Authentication

Bearer tokens (ARCH-8, [record 0015](../decisions/0015-api-access-and-privacy.md)). The operator generates each token with at least 32 random bytes; the settings hold its SHA-256, never the token. A request carries `Authorization: Bearer <token>`; the server hashes the presented token and compares the hash in constant time with each configured hash. Requests travel over TLS. Authorisation is one role: a valid token may do everything under `/admin/v1`. Several tokens may be configured at once, so the operator rotates them without downtime.

## Reader-facing side

### Endpoints

| Route | Method | Spec | Notes |
| --- | --- | --- | --- |
| `/lsd/{license_id}` | GET | LSD §2, LSD-4.2-1 | Status Document, `application/vnd.readium.license.status.v1.0+json` (LSD-2.1-7), no authentication (LSD-2.1-4) |
| `/lsd/{license_id}/register{?id,name}` | POST | LSD §3.3 | LSD-3.3-12, LSD-3.3-13 |
| `/lsd/{license_id}/return{?id,name}` | PUT | LSD §3.4 | LSD-3.4-5, LSD-3.4-6 |
| `/lsd/{license_id}/renew{?end,id,name}` | PUT | LSD §3.5 | LSD-3.5-7, LSD-3.5-8, LSD-3.5-9 |
| `/licenses/{license_id}` | GET | LSD-2.5-8, LSD-2.5-10 | fresh licence in the default legacy profile (ARCH-6) |
| `/licenses/{license_id}?profile=<URI>` | GET | NOTE-PU-2 | the licence in a further enabled profile; built with the second profile; `404` for a profile not enabled or without material for this licence |
| `/publications/{publication_id}` | GET | LCP-3.5-12, LCP-7.2-5 | the protected file whose `length` and `hash` the licence states (AMB-LCP-13), or a redirect to the base URL of the operator's storage when one is set (ARCH-7) |

- Errors are Problem Details with the LSD types and the HTTP codes of the LSD analysis, Failures; unassigned cases follow AMB-LSD-10.
- The links offered per status follow AMB-LSD-11; `renew` and `return` carry the Status Document type, which Thorium needs (LSD analysis, What these apps need).
- Query values are parsed as AMB-LSD-12 settles. Rate limits and a registration cap per licence protect the unauthenticated routes (LSD-3.3-8, AMB-LSD-13).
- Rate limits key on the client address. Behind a reverse proxy the address comes from a forwarding header only when the connection comes from an address listed in the trusted-proxy setting; otherwise the connection's own address is used.
- Rate-limit counters are held in memory, per instance: with several instances behind a balancer each enforces its own limit. The registration cap is a database count, so it holds across instances.

### The licence id as a capability

- On every route above but `/publications/`, the licence id in the path is the only credential (LSD-2.1-4, AMB-LSD-13): whoever holds it can read the licence and its Status Document, register devices up to the cap, and return or renew the loan.
- It is a random UUID, so it cannot be guessed (AMB-LSD-13); it is in every copy of the licence and its status URL (LSD-4.2-1).
- It is treated as a secret outside the licence: never logged in clear by our server (see [Zeroising and keeping secrets out of logs](#zeroising-and-keeping-secrets-out-of-logs)), and the operator documentation asks the same of proxies.
- What it exposes is bounded: `user.name` and `user.email` are encrypted by default, so the licence shows in clear only the operator's opaque `user.id`, the `text_hint`, the dates and rights. Device `id` and `name` in `events` are purged 30 days after the licence ends ([record 0015](../decisions/0015-api-access-and-privacy.md)).

### Producing a fresh licence

Return and renew change the licence's end and both timestamps (LSD-3.4-7, LSD-3.4-11, LSD-3.5-10, LSD-3.5-13), and the client downloads it again (LSD §3.2). The fresh licence keeps `id`, `issued` and `provider` and gets a new `updated` (OBS-29, AMB-LSD-3). It needs the encrypted `content_key`, `key_check` and user fields, all made with the licence key (LCP-3.4-5, LCP-3.4-11, LCP-3.7-10).

The fresh licence reuses the encrypted values of the first issue (ARCH-4, [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)). The options weighed were:

| Option | Stored | Dependency at renew or return time | Personal data held |
| --- | --- | --- | --- |
| A. Keep the encrypted values of the first issue and reuse them (chosen) | `content_key.encrypted_value`, `key_check`, the encrypted user fields, under the key-encryption key; `text_hint` | the key-encryption key | what the licence holds |
| B. Store the User Key, encrypted at rest, and re-encrypt | the User Key | the key-encryption key | the User Key and what the licence holds |
| C. Ask the operator's system for the User Key and user data, as the observed server does (OBS-29) | nothing | the operator's platform must answer every fresh-licence request | none beyond the record |

- Option A is not what the observed server does: it re-encrypts with new IVs (OBS-29). LCP and LSD require no new IV for an unchanged plaintext under an unchanged key; reusing a ciphertext is not reusing an IV for a new plaintext. Under option A the fresh licence differs from the first only in `updated`, `rights` and `signature`, and RSA PKCS#1 v1.5 is deterministic, so the same state always renders the same bytes.
- With A, a change of the User's passphrase does not reach existing licences, which is also true of the licences already on the User's devices.
- The licence is rendered on request from the record; nothing signed is stored. Rendered licences are cached in memory, keyed by licence id, profile and record `version`, with a bounded number of entries and least-recently-used eviction ([record 0010](../decisions/0010-canonical-form-and-signing.md)). A state change raises `version`, so a stale entry is never served. Each instance signs a given state at most once while it stays cached.

## Storage

PostgreSQL and SQLite, the same schema in each dialect, migrations per engine run by `lcp db migrate` (idea, Phase 5). Timestamps are UTC to the second (AMB-LCP-6, AMB-LSD-3).

### Tables

| Table | Main columns | Notes |
| --- | --- | --- |
| `publications` | `id` (UUID), `reference` (operator's, unique), `kind` (`epub`, `pdf`), `title`, `media_type`, `file_key`, `size`, `sha256`, `content_key` (sealed, ARCH-3), `kek_id`, `created_at`, `withdrawn_at` | no licence inside the stored file (OBS-9, OBS-12); `withdrawn_at` set means no new licence |
| `licenses` | `id` (UUID), `publication_id`, `reference` (operator's order id, unique, nullable), `user_id` (opaque), `kind`, `profile`, `provider`, `issued`, `updated`, `rights_start`, `rights_end`, `print`, `copy`, `max_end`, `renew_period`, `status`, `status_updated`, `ended_at`, `cert_fingerprint`, `version` | `print` and `copy` fixed at issue (AMB-LCP-12); `ended_at` is when the licence left `ready` and `active`, for the purge |
| `license_material` | `license_id`, `profile`, `sealed` (AES-256-GCM of the encrypted `content_key`, `key_check` and encrypted user fields), `kek_id`, `text_hint`, `hint_url`, `user_clear` (`id` and any field left in clear) | one row per profile for which values exist (ARCH-4) |
| `devices` | `license_id`, `device_id`, `device_name`, `first_registered` | unique on (`license_id`, `device_id`) (LSD analysis, Concurrency) |
| `events` | `id` (sequence), `license_id`, `type`, `device_id`, `device_name`, `timestamp` | oldest first (AMB-LSD-14) |

### Transaction boundaries

Each transition is one transaction: read the licence row with a write lock, compute the transition with the pure function of `lcp-license`, given the current time, write the row with `version + 1`, insert the event and the device, commit. The LSD analysis asks for exactly this (Concurrency).

- PostgreSQL: `SELECT … FOR UPDATE` on the row.
- SQLite: the transaction opens with `BEGIN IMMEDIATE` through `Connection::begin_with`, which takes the database write lock at once and so serialises every transition. The database runs in WAL mode, so readers proceed during a write, with a busy timeout (default 5 seconds, a setting) so that a waiting writer queues instead of failing at once.

| Transition | Rows locked, then written in one transaction |
| --- | --- |
| Issue | locks the `publications` row and refuses when `withdrawn_at` is set; checks `reference`; writes `licenses`, `license_material` |
| Withdraw a publication | locks the `publications` row; sets `withdrawn_at` |
| Register | `devices` (insert, ignore duplicate), `licenses.status`, `status_updated`, `events` if new device |
| Return | `licenses.rights_end`, `status`, `updated`, `status_updated`, `ended_at`, `events` |
| Renew | `licenses.rights_end`, `updated`, `status_updated`, `events` |
| Revoke, cancel | `licenses.rights_end` (as OBS-26 does; see LSD analysis, Link with the License Document), `status`, `updated`, `status_updated`, `ended_at`, `events` |
| Add a publication | the file is written and synced under a temporary key, then `publications` is inserted; a failure removes the file |

- Because Issue and Withdraw lock the same publication row, an Issue that has started finishes before the withdrawal, and an Issue that starts after it sees `withdrawn_at` and is refused.
- A repeated `reference` is caught by the unique index as well as by the check, so two concurrent Issues with one `reference` cannot both commit; the loser reads the winner's licence and answers as for a repeat.
- Expiry is derived, never stored: `ready` or `active` with `rights_end` passed reads `expired` (LSD-2.3-8), and `updated.status` then reads the end date (OD-52). Every transition function of `lcp-license` takes the current time and acts on the derived status, so register, renew and return on a stored `active` licence whose end has passed are refused as on an `expired` one ([record 0014](../decisions/0014-status-lifecycle.md)). Nothing needs a scheduled job; `ended_at` of an expired licence is its `rights_end`.
- Signing happens outside every transaction, on rendering.

### Personal data

| Data | Where | Source |
| --- | --- | --- |
| `user_id`, and `name`, `email` as the licence holds them: encrypted under the User Key unless the operator asked otherwise, then sealed under the key-encryption key | `licenses`, `license_material` | LCP-3.7-2, LCP-3.7-3, LCP-3.7-4 |
| Device `id` and `name`, event times | `devices`, `events`, and the public `events` of the Status Document | LSD-2.7-4, LSD-2.7-5; LSD analysis, Personal data |

No User Key is stored. Device ids and names, and the events that carry them, are stored as sent, published in `events` and deleted by `lcp purge` once 30 days (a setting) have passed since `ended_at` (ARCH-10, [record 0015](../decisions/0015-api-access-and-privacy.md)). A purchase that is never revoked or cancelled never ends, so its device data stays until deleted on request. Deletion of a User's data is a service operation that removes devices and events and replaces `user_id` and user fields of ended licences.

## Publication processing

`lcp-publication` is synchronous and reads `Read + Seek`, writes `Write + Seek`, so it works on files, in the CLI and in the API alike (idea §3.2). The rules on protected input, covers, unlisted entries and PDFs are those of [record 0013](../decisions/0013-publication-protection.md).

- EPUB: the order of the publication analysis, EPUB protection: checks, clear set (LCP-2.1-1, LCP-2.1-2, LCP-2.1-3, LCP-2.1-4, LCP-2.1-5, LCP-2.1-6), raw Deflate of Non-Codec resources (LCP-2.2-2, LCP-2.2-3), encryption with a fresh IV, stored entries, `encryption.xml` with the literal `RetrievalMethod` (LCP-2.2-1, LCP-2.2-7, LCP-2.2-8, LCP-2.2-9) and `OriginalLength` for every resource (LCP-2.2-5, LCP-2.2-6).
- PDF: a Readium package with `manifest.json`, the PDF encrypted whole and stored (PDF-1, PDF-8, PDF-11, PDF-12, PDF-13), `numberOfPages` from the PDF (PDF-5), a cover only when the operator supplies one.
- Hostile input: every row of the publication analysis, Hostile input, is a typed rejection with a test. `Limits` holds input size, entry count, inflated bytes per entry and in total, inflation ratio and XML depth, set by the operator with defaults.
- Parse time is not a limit. A parse running on a blocking thread cannot be interrupted in-process (`spawn_blocking` tasks cannot be cancelled and `lopdf` has no interruption point), so a timeout would free the request but not the thread. Our own pipeline loop checks the limits above as it goes; bounding the time and memory of third-party parsing needs a separate process, which belongs to the production-hardening phase of the idea.
- Streaming: Deflate and AES-CBC run as one bounded-memory pipeline per resource, encrypting block by block with `cbc`'s `Encryptor` and appending the padding to the last block; resources are independent (publication analysis, Producing).
- Content Key: `protect_*` takes the key from the caller; `lcp-service` generates and seals it. The offline `lcp encrypt` writes it to a new file with mode 0600, never to the terminal.
- In the API a publication is processed on a blocking thread, so it does not hold the async runtime; the number of concurrent uploads is bounded by a setting.

## CLI

| Command | Needs a database | Does |
| --- | --- | --- |
| `lcp encrypt <in> <out> --key-out <file>` | no | protect an EPUB or PDF offline |
| `lcp inspect <file>` | no | structure of an EPUB, `.lcpdf`, licence or Status Document; schema-level findings; never decrypts without a key |
| `lcp verify <licence> --root <cert> [--crl <file>] [--at <time>] [--user-key-file <file>]` | no | signature, schema, certificate path to the root and dates; revocation when a CRL is given; key check with a User Key read from a file |
| `lcp db migrate` | yes | migrations |
| `lcp key check` | no | the configured credentials, as at server start |
| `lcp token new` | no | print a new admin token once, and its SHA-256 for the settings |
| `lcp kek rotate` | yes | open values sealed under a retired key-encryption key and seal them again under the current one |
| `lcp publication add\|show\|list\|withdraw` | yes | as the admin API |
| `lcp license create\|show\|document\|status\|renew\|return\|revoke\|cancel` | yes | as the admin API |
| `lcp purge` | yes | delete device data of licences ended more than the retention period ago (ARCH-10) |

- The idea's `lcp license inspect` is `lcp inspect`, and its `lcp server` is the `lcp-api` binary, which keeps Axum out of the CLI.
- Secrets are read from files, never from arguments, which other users can see in the process list.
- What our tools verify is ARCH-11, settled by [record 0010](../decisions/0010-canonical-form-and-signing.md): signature (LCP-5.5.2-1, LCP-5.5.2-2, LCP-5.5.2-3, LCP-5.5.2-4, LCP-5.5.2-5), certificate path to a given root (LCP-5.5.1-1), certificate date (LCP-5.5.1-4), schema (LCP-7.2-3), rights dates (LCP-7.5-1), and revocation from a given list (LCP-5.5.1-2, LCP-5.5.1-3) when one is given.

## Worker

Work that could be asynchronous, and where it goes:

| Work | Needs a worker? | Where |
| --- | --- | --- |
| Expiry | no | derived on read (see Storage) |
| Encrypting a large publication | no | blocking thread in the API, or the CLI |
| Retention of device data | no | `lcp purge`, scheduled by the operator |
| Certificate expiry warning | no | readiness endpoint and start-up log |
| Notifications to the operator's platform | not specified | no such feature is proposed |

There is no `lcp-worker` (ARCH-9, [record 0009](../decisions/0009-crate-set-and-production-profile-plugin.md)). A worker returns when a feature needs queued work.

## Reuse and feasibility

### Parts reusable on their own

| Crate | Reusable by | Without |
| --- | --- | --- |
| `lcp-protocol` | any tool that reads, writes or checks LCP and LSD documents | keys, network, database |
| `lcp-crypto` | anything needing the basic profile and the LCP value format | documents, network |
| `lcp-publication` | a stand-alone packager, like EDRLab's encryption tool (Encryption tool, observation document) | server, database |
| `lcp-license` | another server or a test harness: the lifecycle as pure functions | storage, HTTP |
| `lcp-cli` offline commands | operators and CI checking files | a server |

### Is a clean-room implementation feasible?

Yes for everything the basic profile covers, with reasons:

- The specifications define the formats completely enough to build from, where the analyses list the ambiguities that need a choice (AMB-LCP-1 to AMB-LCP-14, AMB-LSD-1 to AMB-LSD-14, AMB-CRY-1 to AMB-CRY-9, AMB-PUB-1 to AMB-PUB-8), none blocking.
- Every primitive is standard (cryptography analysis, Primitives an implementation needs) and available from maintained crates (Third-party crates).
- Byte-level behaviour was established without the Go server's source: signed form (OBS-13, OBS-14), value format (OBS-8), packages (OBS-9, OBS-10, OBS-11, OBS-12). Licences of the observed server give test vectors that a second implementation (OpenSSL) checks.
- Not feasible from public sources: the production profile, which needs EDRLab's confidential library, and certification, which is EDRLab's process. Both enter through the plug-in point above, outside the repository.
- Inference: compatibility with reading apps can be proven only with EDRLab's test certificate or a production certificate, since apps validate against an embedded root (LCP-5.5.1-1); [record 0016](../decisions/0016-clean-room-and-test-material.md) settles how the test certificate is used.

## Decisions for the product owner

Every ARCH item was decided on 2026-12-25, during an unsupervised run in which the product owner role was delegated; the [open decisions](../implementation/open-decisions.md) give the options weighed. Inputs from the analyses (`AMB-` decisions) are in the same records.

- **ARCH-1: crate set.** The nine crates above (OD-3, [record 0009](../decisions/0009-crate-set-and-production-profile-plugin.md)).
- **ARCH-2: how EDRLab's production library plugs in.** An out-of-tree crate with the operator's own `main`, with a separate process over a local socket as the fallback if the library can be called only from Go; confirmed after EDRLab answers on the interface (OD-24, record 0009).
- **ARCH-3: Content Keys at rest.** AES-256-GCM under a key-encryption key read from a file, with a key ID for rotation; the licence material of ARCH-4 is sealed the same way (OD-40, [record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)).
- **ARCH-4: what a fresh licence is made from.** The encrypted values of the first issue, reused; no User Key or passphrase is stored (OD-25, record 0012).
- **ARCH-5: passphrases in the admin API.** The 32-byte User Key only (OD-26, record 0012).
- **ARCH-6: where the fresh licence is served.** Our server, at `/licenses/{id}`, without authentication; the licence id is treated as a capability and `name` and `email` are encrypted by default (OD-56, [record 0015](../decisions/0015-api-access-and-privacy.md)).
- **ARCH-7: publications.** Uploaded through the admin API and served by our server, with a base URL of the operator's storage as a setting (OD-64, record 0015).
- **ARCH-8: admin authentication.** Bearer tokens stored as SHA-256 hashes, over TLS, on a separate listener that defaults to loopback (OD-65, record 0015).
- **ARCH-9: worker.** None; scheduled CLI commands (OD-66, record 0009).
- **ARCH-10: device data.** Stored and published as sent, purged 30 days (a setting) after the licence ends (OD-59, record 0015).
- **ARCH-11: what our tools verify.** Signature, schema, certificate path to a given root and dates; revocation when a CRL file is given (OD-29, [record 0010](../decisions/0010-canonical-form-and-signing.md)).
- **ARCH-12: private key loading.** An unencrypted PEM or DER file, refused if readable by others (OD-27, record 0010).
- **ARCH-13: enabling an experimental profile.** A Cargo feature, off by default, and a settings switch, off by default (OD-67, record 0015).
- **ARCH-14: purchase and loan in the API.** An explicit `kind` (OD-30, record 0015).
- **ARCH-15: cryptographic backend.** `aws-lc-rs` for RSA signing and verification and AES-256-GCM; RustCrypto `aes`, `cbc` and `sha2` for the LCP value and resource format; `rustls-webpki` for path and CRL checks; `getrandom` for random bytes (OD-13, record 0012).
- To review: the fallback signing rule of AMB-CRY-5 (OD-28) signs some fresh licences with a certificate that was not valid at `issued`, which LCP-5.2.1-5 forbids; record 0010 records it with that conflict.

## Sources

| Source | Version | Licence | Read |
| --- | --- | --- | --- |
| [Readium LCP 1.0](https://readium.org/lcp-specs/releases/lcp/latest) §3, §4, §5, §6 | Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b` | BSD 3-Clause | 2026-12-25 |
| [Readium LSD 1.0](https://readium.org/lcp-specs/releases/lsd/latest) §2, §3 | Revision 5, same commit | BSD 3-Clause | 2026-12-25 |
| [LCP for PDF](https://readium.org/lcp-specs/notes/lcp-for-pdf.html) | Revision 2, same commit | BSD 3-Clause | 2026-12-25 |
| [Profile Upgrade note](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md) | Revision 1, same commit | BSD 3-Clause | 2026-12-25 |
| [RFC 9457, Problem Details](https://www.rfc-editor.org/rfc/rfc9457) | July 2023 | IETF Trust, BCP 78 | 2026-12-25 |
| [RustSec advisory database](https://github.com/rustsec/advisory-db) | `bc59f0e1a3b483937cc168f612e1fee83e0216ec` | CC0 1.0 | 2026-12-25 |
| [crates.io API](https://crates.io/api/v1/crates), per crate in Third-party crates, and each crate's repository (`rsa` `CHANGELOG.md` and `README.md`, `ring` `SIDE-CHANNELS.md`, `aws-lc-rs` `README.md`, `zip` `SECURITY.md`, `sqlx` and `rustls-webpki` documentation, `lopdf` `src/reader.rs`) | latest stable releases as listed | per crate | 2026-12-25 |
| docs.rs: [`aws-lc-rs` `cipher`](https://docs.rs/aws-lc-rs/latest/aws_lc_rs/cipher/index.html), [`EncryptingKey`](https://docs.rs/aws-lc-rs/latest/aws_lc_rs/cipher/struct.EncryptingKey.html), [`aead::LessSafeKey`](https://docs.rs/aws-lc-rs/latest/aws_lc_rs/aead/struct.LessSafeKey.html); [`cbc::Encryptor`](https://docs.rs/cbc/latest/cbc/struct.Encryptor.html); [`rustls-webpki` features](https://docs.rs/crate/rustls-webpki/latest/features) | `aws-lc-rs` 1.20.0, `cbc` 0.2.1, `rustls-webpki` 0.103.17 | per crate, as in Third-party crates | 2026-12-25 |
| [AWS-LC `crypto/fipsmodule/rsa/rsa_impl.c`](https://github.com/aws/aws-lc/blob/main/crypto/fipsmodule/rsa/rsa_impl.c) | `main` as served | Apache-2.0 OR ISC for new files, inherited code under its own terms (repository `LICENSE`) | 2026-12-25 |
| [The Marvin Attack](https://people.redhat.com/~hkario/marvin/) | page as served | not stated | 2026-12-25 |
| Feature matrix, LCP, LSD, cryptography and publication analyses, observation document, open decisions and decision records 0009 to 0016 | this repository | MIT | 2026-12-25 |
| `AGENTS.md`, the task proposal and the roadmap idea (§3, §5, §7, §11) | this repository | MIT | 2026-12-25 |

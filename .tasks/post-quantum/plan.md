# Plan: Experimental post-quantum profile (Phase 6)

Proposal: [proposal.md](proposal.md)

## Approach

This task builds on `task/licensing` (Phase 3), `task/status-lifecycle` (Phase 4) and `task/interfaces` (Phase 5), which must all be merged into `main` before Execute starts (`progress.md`). The plan was written against the real code of `lcp-protocol`, `lcp-crypto` and `lcp-publication` on `main`, the real code of `lcp-license` on `task/licensing/integration` (sections 01 to 04 landed: `issue::issue` computes one `ProfileMaterial` per registered profile, the default first; `render::render_license` hard-codes `RSA_SHA256_URI`; `verify::verify_license` answers `SignatureCheck::UnsupportedAlgorithm` for any other algorithm), and against the APIs that `.tasks/status-lifecycle/` and `.tasks/interfaces/` fix for `lcp-store`, `lcp-service`, `lcp-api` and `lcp-cli`. Those plans are deleted when their tasks complete; what they built is described in `docs/crates/*.md`, `docs/operations/configuration.md` and records 0019 to 0027. Every section starts by reading, on the integration tip, `Cargo.toml`, `docs/conventions.md`, `docs/testing.md`, the docs page of each crate it changes and the real code of every item it calls. If an item named here does not exist on the tip or has another signature, the section adapts when the change is mechanical (a renamed function, an extra argument) and stops and reports otherwise.

The design is record 0028 (written by section 01), in short:

- **Profile.** `https://lcp-server.invalid/profiles/experimental/rsa-sha256-ml-dsa-65/v1`: resources, Content Key and User Key as the basic profile (AES-256-CBC, SHA-256; the licence key is the User Key, LCP-4.2-3), signature algorithm `https://lcp-server.invalid/algorithms/experimental/rsa-sha256-ml-dsa-65/v1`. `legacy: false`, `experimental: true`. A change of format gets a new `/v2` URI. `.invalid` (RFC 2606) follows the problem types of record 0027: names no one can own or resolve.
- **Signature.** `signature.algorithm` is the hybrid URI; `signature.certificate` is the RSA Provider Certificate, chosen as record 0010 and record 0025 say; `signature.value` is Base64 of the ML-DSA-65 signature (FIPS 204 pure ML-DSA, empty context, 3309 bytes) followed by the RSASSA-PKCS1-v1_5 SHA-256 signature (as long as the modulus), both over the same canonical form of LCP §5.3 as worded (`CanonicalForm::Specification`). The Readium schema's `signature` object (`additionalProperties: false`) is unchanged, so the licence stays schema-valid. The profile URI is inside the signed canonical form, so a licence of the profile whose signature is not the hybrid one is refused (no stripping to RSA alone). The two URIs are plain constants in every build, so the legacy verifier answers `UnsupportedAlgorithm` for a licence of the profile (and for any registered profile whose signature algorithm is not the licence's) and `render_license` refuses the profile, with or without the feature.
- **ML-DSA key and trust.** One ML-DSA-65 private key in the settings, an unencrypted PKCS#8 file (PEM or DER; seed, expanded or both forms of RFC 9881) read with the RSA key's permission rule. The licence carries no ML-DSA key: a verifier is given the provider's ML-DSA public keys (SubjectPublicKeyInfo, PEM or DER, OID 2.16.840.1.101.3.4.3.18, parameters absent) out of band and pins them; without one the licence is not valid. Trust in ML-DSA therefore never rests on RSA.
- **Where it is offered.** Only as the second `license` link of the Status Document (record 0014, NOTE-PU-1), served at `/licenses/{id}?profile=<URI>` (plan E5); enabled only when the build has the `experimental-pq` Cargo feature and `[experimental] hybrid_ml_dsa = true`, and only beside the basic profile as default, which itself needs `allow_test_profile = true` (record 0014): three opt-ins beyond the build (the profile's licence key is the basic one, so it must never accompany a stronger production profile).

Code by crate. `lcp-crypto` (01, 02) gains `ml_dsa` (keys, signing, verifying over `aws-lc-rs`, which is already the RSA backend) and `hybrid` (the value layout), and `profile` gains the profile spec and its registration. `lcp-license` gains `render::render_hybrid_license` (03), `status_document::render_status_with_profiles` (03, generic NOTE-PU links, no feature) and `verify::verify_hybrid_license` (04). `lcp-service` gains the `[experimental]` settings, `Service::open_experimental` (05), and rendering, status links and the fresh licence for the profile (06). `lcp-api` serves `?profile=` and `lcp-cli` verifies hybrid licences and checks and prints the ML-DSA key (07). Section 08 proves the ML-DSA half and the layout against OpenSSL 3.5 in a container, runs the existing interoperability scripts with every feature on, and documents the limits. `lcp-store` and `lcp-protocol` do not change: storage already keeps one sealed material per licence and profile (record 0022), and `NewSignature` takes any algorithm and value.

### Feature and checks

- Each of `lcp-crypto`, `lcp-license`, `lcp-service`, `lcp-api`, `lcp-cli` declares `experimental-pq`, off by default, forwarding to the crates below it (01 writes all five rows). No crate enables it in a dependency or dev-dependency, so `cargo test -p <crate>` builds without it.
- Code of the profile is under `#[cfg(feature = "experimental-pq")]`. Tests of the profile are in files starting `#![cfg(feature = "experimental-pq")]`; tests that the default build exposes nothing start `#![cfg(not(feature = "experimental-pq"))]`.
- Every section runs its crate's checks twice: `cargo clippy -p <crate> --all-targets -- -D warnings` and `cargo test -p <crate>` (default), then the same with `--features experimental-pq`.
- This plan adds two workspace checks before every merge from now on (section 01 adds them to `.agents/scripts/check.sh` and `docs/testing.md`): `cargo clippy --workspace --all-targets -- -D warnings` and `cargo test --workspace`, without `--all-features`, beside the three of `AGENTS.md`. Review of this task runs all five. `AGENTS.md` is the owner's rules file and is not edited by this task; adding the two checks to its Testing and merging section is left to the owner.

### Public API (the contract later sections build on)

All behind `experimental-pq` unless marked. Signatures are fixed in the section plans.

| Crate::module | Section | Items |
|---|---|---|
| `lcp_crypto::ml_dsa` | 01 | `MlDsaSigningKey`, `MlDsaPublicKey`, `MlDsaKeyError`, `MlDsaError`, `ML_DSA_65_OID`, `ML_DSA_65_SIGNATURE_LEN`, `ML_DSA_65_PUBLIC_KEY_LEN` |
| `lcp_test_support::ml_dsa` (no feature) | 01 | `TestMlDsaKey`, `ml_dsa_key`, `pkcs8_seed`, `pkcs8_expanded`, `pkcs8_both` |
| `lcp_crypto::hybrid` | 02 | `HYBRID_SIGNATURE_URI` (re-export), `sign_hybrid`, `split_hybrid`, `verify_hybrid`, `HybridParts`, `HybridVerification`, `MlDsaOutcome` |
| `lcp_crypto::profile` | 02 | `EXPERIMENTAL_HYBRID_PROFILE_URI` and `HYBRID_SIGNATURE_URI` (no feature), `ProfileSpec::EXPERIMENTAL_HYBRID`, `HybridProfile`; `Profiles::register` accepts the hybrid signature for an experimental profile |
| `lcp_license::render` | 03 | `render_hybrid_license`; `RenderError::NeedsMlDsaKey` (no feature) |
| `lcp_license::status_document` (no feature) | 03 | `render_status_with_profiles`, `profile_query`, `StatusError::ProfileNotQuerySafe` |
| `lcp_license::verify` | 04 | `verify_hybrid_license`, `HybridReport` (`is_valid`, `is_valid_hybrid`), `MlDsaCheck`; the profile rule of `signature_check` (no feature) |
| `lcp_service::settings`, `config` | 05 | `ExperimentalSettings`, `Config::experimental`, `load_ml_dsa_key` |
| `lcp_service::service` | 05 | `Service::open_experimental`, `ExperimentalParts`, `StartError::{ExperimentalNotEnabled, ExperimentalNeedsBasicDefault}` (the first without feature) |
| `lcp_service::licences` | 06 | `Service::fresh_license_query`, `Service::license_document_in` |

### Library choice

Facts read on 2026-12-26 from crates.io, docs.rs, the crates' repositories, the RustSec advisory database (commit `bc59f0e`, 2026-12-24) and NIST CMVP; the chosen API probed with throwaway code (below).

| Crate | Latest | Licence | Advisories | Audit, FIPS | Fit |
|---|---|---|---|---|---|
| **`aws-lc-rs`** (chosen) | 1.20.0, 2026-12-12; ML-DSA stable since 1.18.0 | ISC AND (Apache-2.0 OR ISC) | none on ML-DSA; `aws-lc-sys` advisories all patched by 0.48.0 | AWS-LC FIPS 140-3 module, CMVP #5595 and #5596, lists ML-DSA KeyGen, SigGen, SigVer (our build uses the non-FIPS `aws-lc-sys`, so no FIPS claim is made) | Already our RSA backend: no new dependency. Reads PKCS#8 seed, expanded and both; SPKI. Context strings need its `unstable` feature, not taken. |
| RustCrypto `ml-dsa` | 0.1.3, 2026-12-09 | Apache-2.0 OR MIT | RUSTSEC-2025-0144; GHSA-5x2r-hc65-25f9 and GHSA-h37v-hp6w-2pp8 (verification bugs) in the 2026 release candidates | README: "never been independently audited" | Pure Rust, but PKCS#8 seed form only: OpenSSL's default `both` key does not load. |
| `fips204` | 0.5.2, 2026-12-20 | MIT OR Apache-2.0 | RUSTSEC-2026-0682, RUSTSEC-2026-0707 (fixed in 0.5.2) | none | Raw bytes only, three security releases in eight days. |
| `libcrux-ml-dsa` | 0.0.13 | Apache-2.0 | four 2026 advisories (fixed) | pre-release by its README; verification claims disputed | Raw types only. |
| `pqcrypto-mldsa`, `pqcrypto-dilithium` | archived | MIT OR Apache-2.0 | RUSTSEC-2026-0166 unmaintained, unpatched advisories | none | Not usable. |
| `oqs` | 0.11.0, 2025-05 | MIT OR Apache-2.0 | none on ML-DSA | liboqs: not recommended for production | Needs CMake and libclang; stale. |

Probed with `aws-lc-rs` 1.20.0 on rustc 1.101.0 against `OpenSSL 3.5.10` in the `tpp-interop-runtime` image (Debian trixie): ML-DSA-65 signature 3309 bytes, raw public key 1952, SPKI 1974; two signatures of one message differ (hedged signing); OpenSSL verifies ours over a raw message (`openssl pkeyutl -verify -pubin -inkey pub.der -keyform DER -rawin -in msg -sigfile sig`) and refuses it for a changed message; we verify OpenSSL's; `PqdsaKeyPair::from_pkcs8` loads OpenSSL's `seed-only` (54 bytes DER), `priv-only` (4060), `seed-priv` (4098, OpenSSL's default) keys, gives OpenSSL's public key, and OpenSSL verifies what we sign with each; an ML-DSA-44 key is refused; an OpenSSL signature with a context string does not verify with the empty context; `to_pkcs8v1` writes the seed form, which OpenSSL reads. The SPKI starts `30 82 07 b2 30 0b 06 09 60 86 48 01 65 03 04 03 12`: OID 2.16.840.1.101.3.4.3.18, no parameters (RFC 9881 §2).

### ML-KEM

The idea asks for ML-KEM "where applicable"; the proposal says it is not applicable. Checked and right, with one gap. LCP establishes no key between parties with public keys: the Content Key is encrypted under the licence key (AES-256-CBC), which the reader derives from the passphrase (SHA-256 in the basic profile, LCP-4.2-3), publications are encrypted with the Content Key, and keys at rest are sealed with a symmetric KEK (record 0012). There is nothing to encapsulate, and adding a reader public key would be a new protocol that no reading app speaks. The gap: transport. Licences and Status Documents travel over HTTPS, and a recorded TLS session with classical key exchange could be decrypted later; hybrid ML-KEM key exchange (such as `X25519MLKEM768`) applies there, but TLS is terminated by the operator in front of our listeners (record 0026) and by the reading app's TLS stack, outside this repository. Section 08 writes this into the docs; nothing is built for it.

## Engineering decisions

| # | Decision | Reason |
|---|---|---|
| E1 | ML-DSA through `aws-lc-rs` 1.20.0's stable `signature` API (`PqdsaKeyPair`, `ML_DSA_65_SIGNING`, `UnparsedPublicKey` with `ML_DSA_65`); no `unstable` feature, so the context string is empty; no new dependency in a production crate. | Library choice above; `AGENTS.md`: maintained, reviewed crates. |
| E2 | The ML-DSA signature is hedged (randomised): a hybrid licence's bytes differ at each rendering; its cache entry (record 0010) is still keyed by licence, profile and `version`. Legacy licences stay deterministic. | Deterministic ML-DSA is not in the stable API; FIPS 204 makes hedged the default. Clients compare `updated.license`, not bytes. |
| E3 | Public additions never add a field to an existing struct that other crates or tests build by struct literal (`VerifyOptions`, `StatusSettings`, `ServiceParts`, `Credentials`, `RenderedLicense`); new functions take the new inputs. The one exception is `lcp_service::config::Config`, built only by the loader (05 checks). | `cargo test --workspace --all-features` must build every legacy test unchanged (AC6). |
| E4 | `render_status_with_profiles` and `profile_query` are generic Profile Upgrade code without the feature; `render_status` calls it with no further profile and stays byte-identical. | NOTE-PU-1 is not post-quantum; one code path, tested in the default build. |
| E5 | With no further profile enabled (no feature, or the setting off) the reader route is unchanged and ignores its query. With one enabled, a query that does not contain `profile=` is ignored too; one that does is matched exactly: `profile=<URI>` of the default, or of the enabled experimental profile when the licence has its material; anything else is 404 `about:blank`. This is how the proposal's "asking for an unknown or disabled profile is refused" is read (record 0028). `render_status_with_profiles` refuses a further profile URI with a character outside `A-Z a-z 0-9 - . _ ~ : / @`, so the href needs no percent-encoding and no decoder is written. Without the feature the route is unchanged. | The client follows the href it was given (LSD-2.5-9: not templated); no parser means nothing hostile to parse; record 0014 builds the route with the second profile. |
| E6 | `Service::open` refuses any registered profile marked experimental (`StartError::ExperimentalNotEnabled`, no feature needed); only `open_experimental` registers the hybrid profile, so with the setting off no material of it is computed or stored. | Proposal: with the setting off no stored value of the profile exists; embedders pass their own `Profiles`. |
| E7 | Section 01 writes every `[features]` row and the `lcp-test-support` dependency row; no later section changes a `Cargo.toml` or `Cargo.lock`. | Parallel sections own disjoint files. |
| E8 | OpenSSL 3.5 is the independent reference: a committed fixture (public key, message, signature made by OpenSSL 3.5 in the container) runs in `cargo test`; both directions over real licences, and OpenSSL's three private key forms, run in `.agents/scripts/interop-pq.sh`. Private keys are never committed. | AC4; `crates/lcp-crypto/tests/fixtures/README.md` commits only public material. |

## Sections

| # | Section | Area | After | Covers | Est. lines |
|---|---|---|---|---|---|
| 01 | [crypto-ml-dsa](01-crypto-ml-dsa/plan.md) | `lcp-crypto`, `lcp-test-support`, all `Cargo.toml`, record 0028, checks | - | AC3, AC4, AC1 (checks) | 750 |
| 02 | [crypto-hybrid](02-crypto-hybrid/plan.md) | `lcp-crypto` | 01 | AC3 | 450 |
| 03 | [license-render-status](03-license-render-status/plan.md) | `lcp-license` | 02 | AC1, AC2 | 550 |
| 04 | [license-verify](04-license-verify/plan.md) | `lcp-license` | 03 | AC3 | 600 |
| 05 | [service-config](05-service-config/plan.md) | `lcp-service`, docs | 02 | AC1, AC5 | 650 |
| 06 | [service-licences](06-service-licences/plan.md) | `lcp-service` | 04, 05 | AC1, AC2 | 700 |
| 07 | [apps](07-apps/plan.md) | `lcp-api`, `lcp-cli` | 06 | AC1, AC2, AC3 | 650 |
| 08 | [interop-docs](08-interop-docs/plan.md) | ops, `lcp-license` tests, docs | 07 | AC4, AC6, AC7 | 600 |

## Waves

- Wave 1: 01
- Wave 2: 02 (after 01)
- Wave 3: 03 (after 02), 05 (after 02)
- Wave 4: 04 (after 03)
- Wave 5: 06 (after 04, 05)
- Wave 6: 07 (after 06)
- Wave 7: 08 (after 07)

## Shared files

| File | Sections, in order | Rule |
|---|---|---|
| `crates/{lcp-crypto,lcp-license,lcp-service,lcp-api,lcp-cli,lcp-test-support}/Cargo.toml`, `Cargo.lock` | 01 | The `[features]` rows, the optional `pkcs8` in `lcp-crypto`, `aws-lc-rs` in `lcp-test-support` and the `serde_json` dev-dependency of `lcp-cli`; nobody else touches them. |
| `crates/lcp-crypto/src/lib.rs` | 01, 02 | 01 adds `#[cfg(feature = "experimental-pq")] pub mod ml_dsa;`; 02 adds the same line for `hybrid`. |
| `crates/lcp-crypto/src/profile.rs` | 02 | |
| `docs/crates/lcp-crypto.md` | 01, 02, 08 | 01 adds `## ML-DSA (experimental)`; 02 adds `## Hybrid signature (experimental)` and the profile lines; 08 reconciles. |
| `crates/lcp-license/src/render.rs`, `status_document.rs` | 03 | |
| `crates/lcp-license/src/verify.rs` | 04 | |
| `docs/crates/lcp-license.md` | 03, 04, 08 | 03: `## Rendering` and `## Status Document`; 04: one link to the verification page; 08 reconciles. |
| `docs/crates/lcp-license-verification.md` | 04 | |
| `crates/lcp-service/src/{settings,config,service}.rs` | 05 | 06 calls what 05 adds and does not edit them, except `service.rs` if 05's `further_profiles` is missing (report it). |
| `crates/lcp-service/src/{licences,lifecycle}.rs` | 06 | |
| `crates/lcp-service/tests/common/mod.rs` | 05, 06 | 05 appends `experimental_config` helpers; 06 appends issuing helpers at the end. |
| `docs/crates/lcp-service.md` | 05, 06 | 05: `## Experimental profile` with settings and start-up; 06: its `### Licences and status` subsection. |
| `docs/operations/configuration.md` | 05 | `## Experimental post-quantum profile`. |
| `crates/lcp-api/**`, `crates/lcp-cli/**`, `docs/crates/lcp-api.md`, `docs/crates/lcp-cli.md` | 07 | |
| `docs/decisions/0028-experimental-hybrid-profile.md` | 01 | Written whole by 01; 08 may only fix a fact found wrong, and says so in its report. |
| `docs/testing.md` | 01, 08 | 01: the two default-feature checks under `## Running the checks`; 08: the script under `## Interoperability`. |
| `.agents/scripts/check.sh` | 01 | |
| `.agents/scripts/interop-*.sh`, `docs/implementation/*.md`, `docs/architecture/architecture-proposal.md`, `docs/specifications/cryptography-analysis.md`, `README.md` | 08 | |
| `docs/decisions/0006-post-quantum-room-only.md` | 01 | The `Amended` line for record 0028 only; 08 does not touch it. |
| `.tasks/post-quantum/proposal.md` | none | Decisions D6 to D10 were added with this plan. |

## Risks

- Earlier tasks may land APIs that differ from their plans (`Service::open`, `Config`, the reader handler, `lcp verify`'s printing): every section reads the tip first and stops on a change that is not mechanical.
- `cfg` code is easy to leave unbuilt: every section runs clippy and tests with and without the feature, and the two new workspace checks cover the default build.
- `aws-lc-rs` may change ML-DSA in a later release (context strings are still `unstable`): the version is the workspace's pinned row; a change of format would need a `/v2` profile.
- Nobody but our tools and OpenSSL checks the format; no reading app opens such a licence. The compatibility matrix claims nothing for a reading app (08).
- Nobody has reviewed the design; production use is out of scope (proposal), recorded in the risk register and the docs (08).

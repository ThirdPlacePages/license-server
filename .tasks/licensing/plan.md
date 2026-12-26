# Plan: Licensing engine (Phase 3)

Proposal: [proposal.md](proposal.md)

## Approach

This task builds on `task/crypto-publication`, which must be merged into `main` before Execute starts (`progress.md`). Its sections 01 to 04 and 09 had landed on its integration branch when this plan was revised; `lcp_crypto::signing`, `profile` and `license_values` and `lcp_test_support::certs` were checked against that code (`ChainOptions` is `Copy`; `SigningCredential::from_pem_or_der` refuses a certificate outside its validity at the load time; `SignatureError` derives neither `Clone` nor `PartialEq`; `Profiles::register` refuses duplicates and legacy-and-experimental specs). Every section starts by reading, on the integration tip, `Cargo.toml`, `docs/conventions.md`, `docs/testing.md` and the real code of what it uses, because that task's plan may have moved while it ran:

- `lcp-protocol` (Phase 1): `license::{NewLicense, NewEncryption, NewRights, NewUser, UserValue, NewSignature, UnsignedLicense, LicenseDocument, parse_license, LICENSE_MEDIA_TYPE}`, `link::{NewLink, LinkRelation}`, `status::STATUS_MEDIA_TYPE`, `timestamp::Timestamp`, `canonical::{CanonicalForm, CanonicalError}`, `build_error::BuildError`, `json::Limits`, `violation::{ProtocolError, Violations}`.
- `lcp-crypto` (Phase 2): `secret::{ContentKey, UserKey, LicenseKey}`, `random::fill`, `hash::sha256`, `profile::{ProfileSpec, UserKeyDerivation, BasicProfile, Profiles, ProfileError, BASIC_PROFILE_URI, AES256_CBC_URI, SHA256_URI, RSA_SHA256_URI}`, `license_values::{encrypt_content_key, decrypt_content_key, key_check, verify_key_check, encrypt_user_field, decrypt_user_field}`, `signing::{SigningCredential, verify_signature, certificate_der, CredentialError, SignatureError}`, `error::CryptoError`.
- `lcp-test-support` (Phase 2): `certs::{TestChain, TestCertificate, ChainOptions, chain, chain_with, shared_chain, ec_certificate_der}`, `epub::EpubBuilder`.

If an item named above does not exist on the tip or has another signature, the section adapts to the real one when the change is mechanical (a renamed function, an extra argument) and stops and reports otherwise.

Two pieces are added below the new crate. `lcp_crypto::pki` (section 01) wraps `rustls-webpki` and `x509-cert`: certificate validity, the path from a provider certificate to the caller's roots at a chosen time, and revocation against CRLs the caller gives, each with its own typed result. `lcp-test-support` gains chains with an intermediate certificate and with an extended key usage, and CRLs signed at test time.

`lcp-license` is created with four modules. `record` and `issue` (section 02): the licence record that later tasks store, and `issue`, which takes the publication's facts and Content Key, the User Key, the user fields, the rights, the provider's settings and the enabled profiles, encrypts `content_key`, `key_check` and the encrypted user fields once per profile, and returns the record, which holds those values and never the User Key (record 0012). `render` (section 03): chooses the signing credential as record 0010 says, builds the License Document from the record through `lcp-protocol`'s builder, signs its canonical form and returns the bytes; the same record always renders the same bytes. `verify` (section 04): parses any licence and reports separately the document, the signature (both canonical forms of record 0010), the certificate path, the certificate dates at the signing time and at `issued`, revocation, the rights dates and the key check. Section 05 adds the interoperability script: OpenSSL verifies and decrypts our licences, EDRLab's `lcpchecker` checks them, and our verifier checks licences the observed server signs, all in containers outside `cargo test`, with throwaway keys only.

Independent references: the Readium licence schema (in `cargo test`, through `jsonschema`), an independent canonicaliser over `serde_json` and RustCrypto `cbc` with PKCS#7 checks in tests (not our canonical or value code), and in the script OpenSSL, `lcpchecker` 2.1.0 and `lcpserver` 2.1.0.

### Public API (the contract later tasks build on)

Modules are the API; no crate root re-exports anything (`lcp-protocol` convention). Every public enum that may grow is `#[non_exhaustive]`; errors are `thiserror` enums whose messages name the rule and never contain a licence id, a key, a user value, ciphertext or other input.

| Crate::module | Section | Items |
|---|---|---|
| `lcp_crypto::pki` | 01 | `CertificateCheck`, `Validity`, `certificate_validity`, `PkiError`, `PathError`, `RevocationStatus` |
| `lcp_test_support::certs` (added) | 01 | `ExtendedChainOptions`, `ExtendedChain`, `extended_chain`, `CrlOptions`, `crl` |
| `lcp_license::record` | 02 | `LicenseRecord`, `LicenseId`, `LicenseKind`, `LoanTerms`, `Rights`, `PublicationLink`, `UserRecord`, `FieldState`, `ProfileMaterial`, `StoredStatus`, `RecordError` |
| `lcp_license::issue` | 02 | `issue`, `IssueRequest`, `UserRequest`, `UserField`, `IssueSettings`, `IssueError` |
| `lcp_license::render` | 03 | `render_license`, `choose_credential`, `RenderedLicense`, `CredentialChoice`, `RenderError` |
| `lcp_license::verify` | 04 | `verify_license`, `VerifyOptions`, `VerificationReport`, `DocumentCheck`, `SignatureCheck`, `CertificateProblem`, `PathCheck`, `DateCheck`, `RevocationCheck`, `RightsCheck`, `KeyCheck` |

Signatures are fixed in the section plans.

### Dependencies

Versions, licences and advisories read from crates.io and the RustSec advisory database (commit `bc59f0e1a3b483937cc168f612e1fee83e0216ec`, 2026-12-24) on 2026-12-26; the APIs were probed with throwaway code on rustc 1.101.0.

| Crate | Version, features | Licence | Kind | Added by | Why; advisories |
|---|---|---|---|---|---|
| `rustls-webpki` (imported as `webpki`) | 0.103.17, `default-features = false`, `std`, `aws-lc-rs` | ISC | normal, `lcp-crypto` | 01 | Path building at a chosen time, CRLs (record 0012). Six advisories (RUSTSEC-2023-0053, 2026-0049, 0098, 0099, 0104, 0382), all patched by 0.103.17. Probed: `EndEntityCert::verify_for_usage` with a custom `ExtendedKeyUsageValidator`, `RevocationOptionsBuilder`, `OwnedCertRevocationList`. |
| `rustls-pki-types` | 1.16.0 | MIT OR Apache-2.0 | normal, `lcp-crypto` | 01 | `CertificateDer`, `UnixTime`, `TrustAnchor` for `webpki`, which does not re-export them. Already in the lock file through `rcgen`. None. |
| `x509-parser` (through `rcgen`'s `x509-parser` feature) | 0.18.1 | MIT OR Apache-2.0 | `lcp-test-support` only | 01 | `rcgen::Issuer::from_ca_cert_der`, to sign a CRL with a test certificate's key. None. |

Reused: `x509-cert` (01, 02 dev), `time`, `thiserror`, `hex` (02), `aws-lc-rs`, `cbc`, `aes`, `base64`, `serde_json`, `jsonschema`, `proptest` (dev), and the path rows `lcp-crypto`, `lcp-protocol`, `lcp-test-support` that Phase 2 declared in `[workspace.dependencies]`. No section adds an HTTP framework, database or async runtime.

## Engineering decisions

| # | Decision | Reason |
|---|---|---|
| E1 | X.509 path, validity and CRL checks live in `lcp_crypto::pki`; `lcp-license` composes them in `verify`. | The architecture proposal puts "X.509 checks" and `CertificateCheck` in `lcp-crypto`, and record 0012 puts `rustls-webpki` and `x509-cert` there; `lcp-license` keeps no cryptography dependency of its own. |
| E2 | `lcp-license` declares its four modules in section 02; `render.rs` and `verify.rs` start as files with a `//!` line only, replaced by 03 and 04. Each module has its own error type. | 03 and 04 run in parallel on disjoint files; a module with no items raises no dead-code warning. |
| E3 | `LicenseRecord` has public fields; `render` and `LicenseRecord::unsigned` check its consistency and fail with typed errors. | Storage (Phase 4) rebuilds records from rows; a constructor that hides fields would only move the checks. |
| E4 | The record holds every value the licence carries, already expanded and encrypted (publication link, hint and status URLs, text hint, user fields, one `ProfileMaterial` per profile with its algorithm URIs), plus the columns the architecture proposal's `licenses` table needs (`kind`, loan terms, `status`, `status_updated`, `version`, `ended_at`, `reference`, `publication_id`). It holds no transition logic. | Rendering takes only the record and the credentials (proposal, Behaviour), and the next tasks store and transition it. |
| E5 | The certificate fingerprint is returned by `render_license` (`RenderedLicense::certificate_sha256`), not kept in the record. | Rendering never changes the record; storage persists the fingerprint (architecture proposal, Private key, certificate and revocation). |
| E6 | The licence id is a random UUID version 4 built from `lcp_crypto::random::fill` (RFC 9562 §5.4), lower-case, without the `uuid` crate. | Twelve lines; storage adds `uuid` when it needs the type. |
| E7 | `lcp-license` tests reach the Readium schemas at `crates/lcp-protocol/tests/fixtures/readium/schema/` by path; nothing is copied. | One copy of the BSD-3-Clause files and their notice. |
| E8 | Tests that need an independent reference use, from `tests/common/mod.rs`: a canonicaliser over `serde_json` that sorts members itself, RustCrypto `cbc` with PKCS#7 checked, and `aws-lc-rs` with the public key read by `x509-cert`; the script adds OpenSSL, `lcpchecker` and `lcpserver`. | `AGENTS.md`: a round trip through our own code proves nothing. |
| E9 | The interoperability checks are `#[ignore]`d tests over `LCP_INTEROP_DIR`, driven by `.agents/scripts/interop-licensing.sh`; nothing they or the Go tools write is committed. | Record 0016; proposal D3. |
| E10 | `lcpchecker` embeds EDRLab's test root at build time and refuses any other chain (probed for this plan: "x509: certificate signed by unknown authority"). The script builds it from a copy of the clone in which `pkg/check/data/cacert-edrlab-test.pem` is replaced by the run's throwaway root; no `.go` file is opened or changed. `lcpserver` signs with the run's throwaway provider certificate, set in its configuration file. Section 05 amends record 0016. | Record 0016 forbids EDRLab's test key in automated checks; probed: the rebuilt `lcpchecker` accepted a throwaway-signed licence ("The signature is valid", "key check passed") and refused a tampered one. |
| E11 | Only one section changes `Cargo.lock` at a time: 01 (dependencies), then 02 (the new crate). | Parallel sections own disjoint files. |
| E12 | `issue` takes the `Profiles` registry and the default profile's URI from `IssueSettings`, not a slice of profiles. | `Profiles::register` refuses duplicate URIs and legacy-and-experimental specs; a slice would let a caller skip those checks. |

## Sections

| # | Section | Area | After | Covers | Est. lines |
|---|---|---|---|---|---|
| 01 | [crypto-pki](01-crypto-pki/plan.md) | `lcp-crypto`, `lcp-test-support`, record 0019 | - | AC4, AC7 | 750 |
| 02 | [license-record-issue](02-license-record-issue/plan.md) | `lcp-license`, record 0020 | 01 | AC2, AC7 | 850 |
| 03 | [license-render](03-license-render/plan.md) | `lcp-license` | 02 | AC1, AC2, AC3, AC5, AC7 | 550 |
| 04 | [license-verify](04-license-verify/plan.md) | `lcp-license` | 01, 02 | AC4, AC7 | 800 |
| 05 | [interop-licensing](05-interop-licensing/plan.md) | ops, `lcp-license` tests, docs, record 0016 amendment | 03, 04 | AC1, AC2, AC6 | 750 |

02 comes after 01 only because both change `Cargo.lock` (E11).

## Waves

- Wave 1: 01
- Wave 2: 02 (after 01)
- Wave 3: 03 (after 02), 04 (after 01, 02)
- Wave 4: 05 (after 03, 04)

## Shared files

| File | Sections, in order | Rule |
|---|---|---|
| `Cargo.toml` (workspace) | 01 | Adds the `rustls-webpki` and `rustls-pki-types` rows only. |
| `Cargo.lock` | 01, 02 | Regenerated by cargo; committed. Never `cargo update`. |
| `crates/lcp-crypto/src/lib.rs` | 01 | Adds `pub mod pki;` only. |
| `crates/lcp-license/src/lib.rs` | 02 | Declares all four modules; nobody else touches it. |
| `crates/lcp-license/src/render.rs` | 02, 03 | 02 creates it with a `//!` line; 03 replaces it. |
| `crates/lcp-license/src/verify.rs` | 02, 04 | 02 creates it with a `//!` line; 04 replaces it. |
| `crates/lcp-license/Cargo.toml` | 02 | Declares every dependency and dev-dependency 03 to 05 use. |
| `crates/lcp-license/tests/common/mod.rs` | 02 | 03, 04 and 05 use its helpers unchanged; a missing helper goes into the section's own test file. |
| `docs/crates/lcp-license.md` | 02, 03 and 04, 05 | 02 creates it with `## Rendering` and `## Verification` each reading "Filled when built."; 03 replaces only the line under `## Rendering`, 04 only the line under `## Verification` with the link to the page it creates (the two hunks are apart, so the parallel commits cherry-pick cleanly); 05 reconciles. |
| `docs/crates/lcp-license-verification.md` | 04, 05 | 04 creates it; 05 reconciles. |
| `docs/implementation/risk-register.md` | 01 | One row: the production CRL's form is unverified. |
| `docs/crates/lcp-crypto.md` | 01, 05 | 01 adds `## Certificate checks`; 05 reconciles. |
| `docs/crates/lcp-test-support.md` | 01 | The new helpers. |
| `docs/decisions/0016-clean-room-and-test-material.md` | 05 | The amendment of E10 only. |
| `docs/implementation/interoperability.md`, `docs/testing.md`, `README.md`, `docs/implementation/compatibility-matrix.md`, `docs/implementation/observed-lcp-server.md`, `docs/implementation/provenance.md` | 05 | See section 05. |

## Risks

- `crypto-publication` may land APIs that differ from its plan: every section reads the tip first (Approach) and stops on a change that is not mechanical.
- `lcpchecker`'s data layout may change in another `lcp-server` release: the script checks that `pkg/check/data/cacert-edrlab-test.pem` exists and that the clone is `v2.1.0`, and reports the check as not run otherwise.
- Offline, `lcpchecker` reports the publication, status and hint URLs as unreachable, and its levels 2 to 4 need a Status Document server, which comes in Phase 5: the script reports those checks as not run, with the reason (AC6 allows it).
- `rustls-webpki` is built for TLS: the path check accepts any extended key usage and every signature algorithm of its `aws-lc-rs` provider but ML-DSA, and runs at a time inside the provider certificate's validity so that path and dates are reported apart (record 0019). Production chains are not public (cryptography analysis); intermediates, beyond LCP-5.2.1-1, are accepted from the caller because the CRL bundled in Thorium is issued by an `EDRLab CA` below a `Readium LCP Root CA`.
- The production CRL's form is unverified: no test uses Thorium's or EDRLab's list (record 0019, risk register).
- No reading app is claimed: a licence signed with a throwaway root opens in none (compatibility matrix).

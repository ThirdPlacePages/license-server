# Plan: Legacy cryptography and publication protection (Phase 2)

Proposal: [proposal.md](proposal.md)

## Approach

This task builds on the workspace of `task/workspace-protocol`, merged into `main` before this task starts: the root `Cargo.toml` with its `[workspace.lints]`, `clippy.toml`, `rust-toolchain.toml` (1.101.0), `docs/conventions.md`, `docs/testing.md`, `.agents/scripts/check.sh`, and the crate `lcp-protocol` with its strict JSON reader `lcp_protocol::json::{parse, Limits, Value}`. Its workspace dependencies `thiserror` 2.0.24, `proptest` 1.12.0, `time` 0.3.55, `base64` 0.23.1, `hex` 0.4.3, `serde_json` 1.0.157 and `jsonschema` 0.67.0 are reused with `.workspace = true`. Every section starts by reading `Cargo.toml` and `docs/conventions.md` as they are on the integration tip.

Three crates are created. `lcp-crypto` holds the secret types, the AES-256-CBC value and resource formats with XML Encryption padding, SHA-256, random bytes, AES-256-GCM sealing, the profile registry with the basic profile, and RSA signing with credential loading (sections 01, 03, 09). `lcp-test-support` generates throwaway certificate chains and builds sample and hostile publications in code (02). `lcp-publication` protects, inspects and decrypts EPUB and LCP for PDF: the crate with its limits, errors and record 0018 (04), a safe ZIP reader (05), a safe XML reader, reference resolution and the encryption pipeline (06), the PDF package (07), and the EPUB in three steps: reading the structure, with the amendment of record 0013 (08), protecting (10), decrypting and inspecting (11). Section 12 adds the format detection, the interoperability script against OpenSSL and EDRLab's `lcpencrypt`, and closes the docs.

Every parser of outside input (ZIP, XML, PDF, `manifest.json`) runs through checks of ours before and around the third-party crate, bounded by `Limits`; every row of the publication analysis's Hostile input table is a typed rejection with a test (AC5). Independent references: NIST CAVP vectors for AES-CBC, AES-GCM and SHA-256; OpenSSL-made vectors committed with the commands that made them; the LCP for PDF and Readium schemas; and, in the interoperability script, OpenSSL and `lcpencrypt` run in containers.

### Public API (the contract later tasks build on)

Modules are the API; no crate root re-exports anything (`lcp-protocol` convention). Every public enum that may grow is `#[non_exhaustive]`; errors are `thiserror` enums whose messages name the rule and never contain input values, entry names, keys, plaintext or ciphertext.

| Crate::module | Section | Items |
|---|---|---|
| `lcp_crypto::error` | 01 | `CryptoError` |
| `lcp_crypto::secret` | 01 | `ContentKey`, `UserKey`, `LicenseKey` (zeroising, redacted `Debug`, no `Display`, `Clone` or serde) |
| `lcp_crypto::random` | 01 | `fill(&mut [u8]) -> Result<(), CryptoError>` |
| `lcp_crypto::hash` | 01 | `sha256(&[u8]) -> [u8; 32]`, `Sha256` (incremental, `std::io::Write`; for the publication link `hash` of LCP §3.5 computed without loading the file, Phase 3 and later) |
| `lcp_crypto::value` | 01 | `encrypt_value(&LicenseKey, &[u8])`, `decrypt_value(&LicenseKey, &[u8])`, `encrypted_value_len(usize)` |
| `lcp_crypto::seal` | 01 | `KeyEncryptionKey`, `KeyId`, `SealedValue` |
| `lcp_crypto::resource` | 03 | `ResourceEncryptor<W: Write>`, `ResourceDecryptor<R: Read>`, `encrypted_resource_len(u64)` |
| `lcp_crypto::profile` | 03 | `ProfileSpec`, `UserKeyDerivation`, `BasicProfile`, `Profiles`, `ProfileError`, URI constants |
| `lcp_crypto::license_values` | 03 | `encrypt_content_key`, `decrypt_content_key`, `key_check`, `verify_key_check`, `encrypt_user_field`, `decrypt_user_field` |
| `lcp_crypto::signing` | 09 | `SigningCredential`, `verify_signature`, `certificate_der`, `CredentialError`, `SignatureError` |
| `lcp_test_support::{certs, epub, pdf, png, raw_zip}` | 02 | `TestChain`, `TestCertificate`, `ChainOptions`, `chain`, `chain_with`, `shared_chain`, `ec_certificate_der`; `EpubBuilder`, `Method`; `sample_pdf`, `password_protected_pdf`, `empty_password_pdf`; `png_1x1`, `jpeg_stub`; `RawZip`, `RawEntry`, `RawLayout`, `deflate`, `descriptor`, `unix_mode` |
| `lcp_publication::{error, limits, protected}` | 04 | `PublicationError`, `LimitKind`, `Hostile`, `Unreadable`, `Protection`, `DecryptionFailure`; `Limits`; `ProtectedPublication`, `PublicationFormat` |
| `lcp_publication::pdf` | 07 | `protect`, `decrypt`, `inspect`, `PdfOptions`, `Cover`, `CoverType`, `PdfInspection`, `PdfResource` |
| `lcp_publication::epub` | 10, 11 | `protect` (10); `decrypt`, `DecryptedEpub`, `inspect`, `EpubInspection`, `EntryInspection`, `EntryState`, `EncryptedResource`, `ZipMethod` (11) |
| `lcp_publication::inspect` | 12 | `inspect`, `Inspection` |

Signatures are fixed in the section plans. Functions over publications read `R: Read + Seek` and write `W: Write + Seek` (EPUB, PDF package) or `W: Write` (decrypted PDF).

### Dependencies

Versions, licences and advisories read from crates.io and the RustSec advisory database on 2026-12-26; the APIs were probed with throwaway code on rustc 1.101.0. Each is added to `[workspace.dependencies]` by the section that first uses it.

| Crate | Version, features | Licence | Kind | Added by | Why; advisories |
|---|---|---|---|---|---|
| `aes` | 0.9.4 | MIT OR Apache-2.0 | normal | 01 | AES block cipher (record 0012). None. |
| `cbc` | 0.2.1, `default-features = false`, `zeroize` | MIT OR Apache-2.0 | normal | 01 | CBC through `BlockModeEncrypt::encrypt_block` / `BlockModeDecrypt::decrypt_block` on `&mut self`, chaining kept, no padding (record 0012). Probed: matches CBCMMT256. None. |
| `sha2` | 0.11.3, `zeroize` | MIT OR Apache-2.0 | normal | 01 | SHA-256; hasher state zeroised. RUSTSEC-2021-0100 closed. |
| `getrandom` | 0.4.4 | MIT OR Apache-2.0 | normal | 01 | `getrandom::fill`. None. |
| `zeroize` | 1.9.2 | Apache-2.0 OR MIT | normal | 01 | `Zeroizing`, `ZeroizeOnDrop`. None. |
| `aws-lc-rs` | 1.20.0 | ISC AND (Apache-2.0 OR ISC) | normal | 01 | AES-256-GCM `aead::LessSafeKey` (01); RSA sign and verify (09). `aws-lc-sys` advisories 2026-0044 to 0048 closed. Needs a C compiler. |
| `rcgen` | 0.14.12, `default-features = false`, `aws_lc_rs`, `pem` | MIT OR Apache-2.0 | normal (test helper) | 02 | Throwaway chains; `KeyPair::generate_rsa_for(&PKCS_RSA_SHA256, RsaKeySize::_2048)`, `CertificateParams::signed_by(&key, &Issuer::from_params(&ca_params, &ca_key))`. None. |
| `pkcs8` | 0.11.0 | Apache-2.0 OR MIT | normal (test helper) | 02 | PKCS#1 form of a test key: `PrivateKeyInfoRef::from_der(..).private_key.as_bytes()`; PEM through `pkcs8::der::pem`. None. |
| `zip` | `=9.10.1`, `default-features = false`, `deflate-flate2` | MIT | normal | 02 | Reading (`ZipArchive::with_config(Config { archive_offset: ArchiveOffset::Known(0) }, r)`, `validate_header_consistency`, `has_duplicate_names`, `by_index_raw`) and writing. Nine advisories, all closed; never call `extract`. |
| `flate2` | 1.1.11 (default `rust_backend`, miniz_oxide) | MIT OR Apache-2.0 | normal | 02 | Raw Deflate both ways. None. |
| `crc32fast` | 1.5.6 | MIT OR Apache-2.0 | normal | 02 | CRC-32 of entries we inflate ourselves and of hand-built ZIPs. None. |
| `lopdf` | 0.48.0, `default-features = false` | MIT | normal | 02 (test PDFs), 07 | `Document::load_metadata_mem` gives `page_count`, `title`, `encrypted`. RUSTSEC-2026-0187 closed. |
| `x509-cert` | 0.3.2, `pem` | Apache-2.0 OR MIT | normal | 09 | Certificate version, validity, SPKI; `x509_cert::der` for PEM. None. |
| `quick-xml` | 0.43.0 (default features: no `encoding`) | MIT | normal | 06 | `NsReader::from_str`, `read_resolved_event`; str-based events. RUSTSEC-2026-0194, 0195 closed. |
| `percent-encoding` | 2.3.2 | MIT OR Apache-2.0 | normal | 06 | Decoding hrefs, encoding `CipherReference`. None. |
| `unicode-normalization` | 0.1.26 | (MIT OR Apache-2.0) AND Unicode-3.0 | normal | 05 | NFD around case folding in the duplicate-name check (EPUB33 §4.2.3). None; Unicode-3.0 is permissive, its notice travels with binaries. |
| `unicase` | 2.10.0 | MIT OR Apache-2.0 | normal | 05 | Full Unicode case folding (`UniCase::to_folded_case`) for the duplicate-name and ambiguous-reference checks. None. |

Reused from Phase 1: `thiserror`, `proptest` (dev), `time` (02, 09), `base64` and `hex` (01), `serde_json` (07), `jsonschema` (07, dev). Path dependencies are declared in `[workspace.dependencies]` with `path = "crates/<name>"` by the first section that uses each: 04 `lcp-crypto`, 05 `lcp-test-support`, 07 `lcp-protocol` (09 uses `lcp-test-support`, already declared). None of the above is an HTTP framework, database or async runtime (AC8).

## Engineering decisions

| # | Decision | Reason |
|---|---|---|
| E1 | Proposal decisions D5 and D6 (record 0018, written by section 04): `Limits` defaults and the added limits, reference resolution, obfuscated fonts (IDPF and Adobe kept, delegated decision), rewritten `encryption.xml`, output layout, an empty encrypted set refused, mimetype handling, PDF held in memory, third-party panics caught, matching rules (cover ids per rendition, ambiguous references refused, unlisted clear entries counted, PO), ZIP name rules, `lcp-publication` reads `manifest.json` with `lcp-protocol`'s strict JSON reader, and `lcp-test-support` depends on no crate of ours. Section 08 amends record 0013 for the Adobe rule. | Record 0013 leaves the defaults to Phase 2 and does not cover these cases; each affects publication compatibility or hostile-input behaviour. |
| E2 | `lcp-crypto` takes bytes, never paths: credentials are loaded from the bytes of a file the caller read. The Unix file-mode check of record 0010 belongs to the code that opens the file (Phase 5). | Keeps I/O and configuration out of the cryptography crate (`AGENTS.md`, Code). |
| E3 | Value and resource encryption take the IV from `lcp_crypto::random`; only crate-private functions take a fixed IV or nonce, for the known-answer tests. | No public API lets a caller reuse an IV (cryptography analysis, AES-256-CBC wire format; record 0012). |
| E4 | `encrypt_value`, `key_check` and the user fields take a `LicenseKey`, the output of `UserKeyDerivation::derive`; resources take a `ContentKey`. Distinct types make it a compile error to encrypt a resource with a User Key. | Architecture proposal, Profile abstraction. |
| E5 | Crate-private modules of `lcp-publication` whose users land in later sections carry an unconditional `#[allow(dead_code, reason = "...")]` on their `mod` line (and `PublicationError::from_io` on the function); section 12 removes every such attribute and fixes what is left unused. | Sections 04 to 06 and 08 deliver internal layers whose callers come later, and clippy denies warnings. A `cfg_attr(not(test), ..)` form fails: items the unit tests do not use still warn in the test build (probed by the plan review). The removal is deferred to one section so parallel sections never touch the same file. |
| E6 | `lcp-publication` inflates entries itself (`by_index_raw` plus `flate2::read::DeflateDecoder`), counting real bytes and checking size and CRC-32 against the central directory. `zip`'s `deflate-flate2` feature, needed by its writer, also gives it a Deflate reader, which we never use for content. | The limits of record 0013 count real bytes (publication analysis, Decompression bomb, Declared sizes that are false). |
| E7 | Hostile-input unit tests of crate-private layers sit in `#[cfg(test)]` modules (in `src/<module>/tests.rs` files where long); integration tests in `crates/lcp-publication/tests/` go through the public API. | Integration tests cannot reach `pub(crate)` items. |
| E8 | Tests that need an independent decryptor use RustCrypto `cbc` directly with `block-padding` (PKCS#7 checked) and `flate2`, not our own decryption code; the interoperability script adds OpenSSL. | `AGENTS.md`: a round trip through our own code proves nothing. |
| E9 | The interoperability checks are `#[ignore]` integration tests driven by `LCP_INTEROP_DIR`, run by `.agents/scripts/interop-lcpencrypt.sh`; nothing they write is committed. | Record 0016 (no Go output committed); proposal D3. |
| E10 | Only one section adds dependencies at a time: the sections that change `Cargo.toml` or `Cargo.lock` (01, 02, 04, 05, 06, 07, 09) form one chain through `After`. | Parallel sections own disjoint files (`AGENTS.md`, Sections). |
| E11 | Errors keep no third-party error that carries input text: `zip` errors are mapped to typed kinds or to `Io` with a fixed message; `Io` holds only errors of the caller's reader or writer. | `docs/conventions.md`, Errors; `zip` messages embed entry names. |

## Sections

Line counts exclude copied schemas and fixtures. 01 and 07 are at the top of the range (about 900 lines each, half of them tests); each is one area with one public module set, so they are not split.

| # | Section | Area | After | Covers | Est. lines |
|---|---|---|---|---|---|
| 01 | [crypto-values](01-crypto-values/plan.md) | `lcp-crypto` | - | AC1, AC2, AC8 | 850 |
| 02 | [test-support](02-test-support/plan.md) | `lcp-test-support` | 01 | AC5, AC7, AC8 | 750 |
| 03 | [crypto-resources-profiles](03-crypto-resources-profiles/plan.md) | `lcp-crypto` | 01 | AC1, AC2 | 700 |
| 04 | [publication-crate](04-publication-crate/plan.md) | `lcp-publication`, record 0018 | 02, 03 | AC5, AC8 | 450 |
| 05 | [zip-reader](05-zip-reader/plan.md) | `lcp-publication` | 04 | AC5 | 850 |
| 06 | [xml-paths-pipeline](06-xml-paths-pipeline/plan.md) | `lcp-publication` | 05 | AC3, AC5 | 800 |
| 07 | [pdf-package](07-pdf-package/plan.md) | `lcp-publication` | 06 | AC4, AC5 | 900 |
| 08 | [epub-structure](08-epub-structure/plan.md) | `lcp-publication`, record 0013 amendment | 06 | AC3, AC5 | 800 |
| 09 | [crypto-signing](09-crypto-signing/plan.md) | `lcp-crypto` | 02, 07 | AC7, AC8 | 700 |
| 10 | [epub-protect](10-epub-protect/plan.md) | `lcp-publication` | 07, 08 | AC3, AC5 | 650 |
| 11 | [epub-decrypt-inspect](11-epub-decrypt-inspect/plan.md) | `lcp-publication` | 10 | AC2, AC3, AC5 | 700 |
| 12 | [interop-detection](12-interop-detection/plan.md) | ops, `lcp-publication`, `lcp-crypto` tests, docs | 07, 09, 11 | AC6, AC7, AC8 | 700 |

07 comes after 06 only because both change `Cargo.toml` and `Cargo.lock` (E10); 09 after 07 for the same reason and after 02 for its test chains; 10 after 07 for the test helpers of `tests/common/mod.rs`.

## Waves

- Wave 1: 01
- Wave 2: 02, 03 (after 01)
- Wave 3: 04 (after 02, 03)
- Wave 4: 05 (after 04)
- Wave 5: 06 (after 05)
- Wave 6: 07, 08 (after 06)
- Wave 7: 09 (after 02, 07), 10 (after 07, 08)
- Wave 8: 11 (after 10)
- Wave 9: 12 (after 07, 09, 11)

## Shared files

| File | Sections, in order | Rule |
|---|---|---|
| `Cargo.toml` (workspace) | 01, 02, 04, 05, 06, 07, 09 | Each adds only its rows of the Dependencies table; no section changes the lints or another row. |
| `Cargo.lock` | 01, 02, 04, 05, 06, 07, 09 | Regenerated by cargo; committed. Never `cargo update`. |
| `crates/lcp-crypto/Cargo.toml` | 01, 09 | 09 adds `x509-cert`, `time`, and `lcp-test-support` under `[dev-dependencies]`. |
| `crates/lcp-crypto/tests/fixtures/README.md` | 01, 03, 09 | Each adds the commands and sources of its own vectors. |
| `crates/lcp-crypto/src/lib.rs` | 01, 03, 09 | Each adds only its `pub mod` lines. |
| `crates/lcp-crypto/src/error.rs` | 01 | 01 defines every `CryptoError` variant 03 needs; 03 and 09 do not change it. |
| `crates/lcp-publication/Cargo.toml` | 04, 05, 06, 07 | As for the workspace file. |
| `crates/lcp-publication/tests/common/mod.rs` | 07 | 07 creates format-neutral helpers; 10 and 11 use them unchanged. |
| `crates/lcp-publication/src/lib.rs` | 04, 12 | 04 declares every module of the crate (stubs for later ones) with the attributes of E5; 12 removes the attributes and nothing else. |
| `crates/lcp-publication/src/epub/mod.rs` | 04, 08, 10, 11, 12 | 04 creates it with a `//!` doc only; each later section adds its `mod` and `pub use` lines; 12 removes E5 attributes. |
| `crates/lcp-publication/src/error.rs` | 04, 12 | 04 defines every variant the later sections use; they do not change it (a missing one stops the section). 12 only removes the E5 attribute on `from_io`. |
| `docs/crates/lcp-crypto.md` | 01, 03, 09, 12 | 01 creates it; 03 and 09 fill their own headings; 12 reconciles the page with the code. |
| `docs/crates/lcp-test-support.md` | 02, 12 | 12 reconciles only. |
| `docs/crates/lcp-publication-pdf.md` | 07, 12 | 12 reconciles only. |
| `docs/crates/lcp-publication.md` | 04, 05, 06, 08, 10, 11, 12 | 04 creates it with the headings; each section fills its own; 12 reconciles the page with the code. |
| `docs/decisions/0013-publication-protection.md` | 08 | The Adobe amendment only. |
| `docs/architecture/architecture-proposal.md` | 02, 07 | 02 changes the `lcp-test-support` row of the crate table (depends on none of ours); 07 changes the `lcp-publication` row (adds `lcp-protocol`) and the dependency graph. |
| `docs/testing.md` | 02, 12 | 02 adds "Test support"; 12 adds "Interoperability". |
| `README.md` | 12 | The crate list. |

## Risks

- `lcpencrypt` may refuse a sample built by `lcp-test-support` (for example, `mupdf` failing on our PDF): section 12 reports which input and why, keeps the other checks, and fixes the builder of section 02 only if the input is wrong by the specification.
- `zip` 9.x changes often (60 releases since 2025-05): the version is pinned exactly (`=9.10.1`) and the hostile-ZIP tests of section 05 pin the behaviour we rely on (`validate_header_consistency`, `ArchiveOffset::Known(0)`).
- A hostile PDF can hold the thread for as long as `lopdf` parses (record 0013, Consequences); a panic inside `lopdf` is caught (record 0018), an abort is not. Section 07's property test runs mutated PDFs to find panics early.
- `aws-lc-sys` needs a C compiler; the first build of section 01 takes minutes. If the build fails for want of a compiler, the section stops and reports.
- Obfuscated fonts (IDPF and Adobe) stay readable without a licence (delegated decision of the unsupervised run; record 0013 amended by section 08, record 0018 decision 3).
- Refusing `href`s that differ from their entry names only in case or normalisation (delegated decision) may refuse some publisher files that reading apps on case-insensitive file systems open; the refusal is typed, so the operator sees why.

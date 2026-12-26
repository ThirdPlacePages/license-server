# 05: Settings, key loading and start-up of the experimental profile

After: 02-crypto-hybrid

## Goal

Add to `lcp-service` the `[experimental]` settings and their variables (feature only), the ML-DSA key loading, the start-up refusals, and `Service::open_experimental`, which registers the hybrid profile and keeps the signing key; make `Service::open` refuse any experimental profile registered without them.

## Acceptance criteria

- AC1: "A default build and default settings expose nothing of the profile…" Here: without the feature `[experimental]` and its variables are unknown and refused; with the feature and the setting off, nothing is registered or loaded.
- AC5: "Making the experimental profile the default is refused."
- Proposal, Constraints: "ML-DSA private keys are loaded from files like the RSA key and never logged."
- Record 0028, Offering it: only with the basic profile as default.

## Specification

- Record 0014, Profiles: an experimental profile is never the default; the basic profile needs `allow_test_profile`.
- Record 0010, Private key loading, and record 0024: key files at a path, refused when readable or writable by group or others; unknown keys and `LCP_` variables refused; errors name the key, never a value.
- Record 0028 (01).

## Files

Owns:
- `crates/lcp-service/src/settings.rs`, `config.rs`, `service.rs`: modify
- `crates/lcp-service/tests/experimental_config.rs`: create (`#![cfg(feature = "experimental-pq")]`)
- `crates/lcp-service/tests/default_build.rs`: create (`#![cfg(not(feature = "experimental-pq"))]`)
- `crates/lcp-service/tests/common/mod.rs`: modify, append helpers at its end
- `docs/crates/lcp-service.md`: modify, add `## Experimental profile`
- `docs/operations/configuration.md`: modify, add `## Experimental post-quantum profile`

Must not touch:
- `crates/lcp-service/src/{licences,lifecycle,publications,error}.rs`: 06 and earlier tasks.
- `Cargo.toml`, `Cargo.lock`.

## Steps

1. Read record 0028, records 0010, 0014, 0024, 0025, `crates/lcp-service/src/{settings,config,service}.rs`, `tests/common/mod.rs`, `tests/config.rs`, `tests/start.rs`, `docs/operations/configuration.md`, `crates/lcp-crypto/src/{ml_dsa,profile}.rs`. Run `grep -rn "Config {" crates/` : if `lcp_service::config::Config` is built by a struct literal outside `config.rs`, stop and report (plan E3).
2. `settings.rs`, feature only: `#[derive(Debug, Clone, Default)] pub struct ExperimentalSettings { pub hybrid_ml_dsa: bool, pub ml_dsa_private_key: Option<PathBuf> }` (rustdoc: record 0028; both off and absent by default).
3. `config.rs`:
   - Raw struct: `#[cfg(feature = "experimental-pq")] #[serde(default)] experimental: Option<RawExperimental>` with `#[serde(deny_unknown_fields)] struct RawExperimental { hybrid_ml_dsa: Option<bool>, ml_dsa_private_key: Option<PathBuf> }`. Without the feature the raw struct is unchanged, so `[experimental]` is a `Shape` error.
   - The variable table gains, under the feature, `LCP_EXPERIMENTAL_HYBRID_ML_DSA` (boolean) and `LCP_EXPERIMENTAL_ML_DSA_PRIVATE_KEY` (string); without it they are unknown variables.
   - `Config` gains `#[cfg(feature = "experimental-pq")] pub experimental: ExperimentalSettings` (relative path resolved against the file's directory, as other paths are); the hand-written `Debug` shows `hybrid_ml_dsa` and whether a key path is set.
   - Checks, after the existing ones (each a `ConfigError` naming the key):
     - With the feature: `service.default_profile` equal to `EXPERIMENTAL_HYBRID_PROFILE_URI` → `Invalid { key: "service.default_profile", reason: "an experimental profile is never the default" }` (AC5), whatever `hybrid_ml_dsa` says.
     - `hybrid_ml_dsa` true and no `ml_dsa_private_key` → `Missing { key: "experimental.ml_dsa_private_key" }`.
     - `hybrid_ml_dsa` true and `service.default_profile` not `BASIC_PROFILE_URI` → `Unsafe { key: "experimental.hybrid_ml_dsa", reason: "the experimental profile uses the basic profile's licence key; enable it only with the basic profile as default" }`.
   - `#[cfg(feature = "experimental-pq")] pub fn load_ml_dsa_key(settings: &ExperimentalSettings) -> Result<Option<MlDsaSigningKey>, ConfigError>`: `None` when `hybrid_ml_dsa` is false (the file is not read); else `read_secret_file(path, "experimental.ml_dsa_private_key")` (permission rule) and `MlDsaSigningKey::from_pem_or_der`, a refusal being `Invalid { key: "experimental.ml_dsa_private_key", reason: "not an unencrypted ML-DSA-65 private key in PKCS#8" }` (or `"encrypted PKCS#8 is not supported"` for `EncryptedPrivateKey`).
   - `open_service`: with the feature, when `load_ml_dsa_key` gives a key, call `Service::open_experimental(parts, ExperimentalParts { ml_dsa: key })`, else `Service::open(parts)`.
4. `service.rs`:
   - `Service::open` (every build): after its existing profile checks, any registered profile whose `spec().experimental` is true → `StartError::ExperimentalNotEnabled` (message: "an experimental profile is registered but not enabled in the settings"). Implement `open` and `open_experimental` over one private function so the checks are not copied.
   - Feature only: `pub struct ExperimentalParts { pub ml_dsa: MlDsaSigningKey }` (`Debug` through the key's own); `pub async fn open_experimental(parts: ServiceParts, experimental: ExperimentalParts) -> Result<Service, StartError>`: refuse a default profile other than `BASIC_PROFILE_URI` (`StartError::ExperimentalNeedsBasicDefault`), register `HybridProfile` into `parts.profiles` (a `ProfileError` maps to a new `StartError::Profile(#[from] ProfileError)` if none exists), then the same checks as `open` without the `ExperimentalNotEnabled` one; keep the key and the profile URI in `Inner` (a `#[cfg]` field: `Inner` is built only here).
   - `pub(crate) fn further_profiles(&self) -> &[&'static str]`: `&[EXPERIMENTAL_HYBRID_PROFILE_URI]` when opened with the experimental parts, else `&[]` (without the feature always `&[]`); `#[cfg(feature)] pub(crate) fn ml_dsa_key(&self) -> Option<&MlDsaSigningKey>`. 06 uses both.
   - `Readiness` (if it lists credentials): with the feature, add nothing to its JSON shape; `lcp key check` reports the ML-DSA key (07).
5. `tests/common/mod.rs`, appended: `#[cfg(feature = "experimental-pq")] pub fn experimental_toml(key_path: &Path) -> String` (the `[experimental]` table on; every test configuration that enables it also sets `default_profile` to the basic profile and `allow_test_profile = true`) and a helper writing `lcp_test_support::ml_dsa::ml_dsa_key().seed_pkcs8_pem` at `0o600` into the test directory.
6. Docs: `docs/operations/configuration.md` `## Experimental post-quantum profile`: only in builds with `--features experimental-pq`; that enabling it takes three settings, `experimental.hybrid_ml_dsa = true`, `service.default_profile` the basic profile and `service.allow_test_profile = true` (the basic profile is for test only, record 0014); the two keys, their variables and defaults; the refusals; making a key with `openssl genpkey -algorithm ML-DSA-65` (OpenSSL 3.5 or later) at mode `0o600`; that it is for testing only (record 0028). `docs/crates/lcp-service.md` `## Experimental profile`: `open_experimental`, the refusals, `further_profiles`, then `### Licences and status` reading "Filled when built." (06).

## Tests

New:
- `tests/experimental_config.rs` (feature), on both engines where `open_service` runs (`on_both_engines!`):
  - `loads_the_table_and_variables`: `[experimental]` with `hybrid_ml_dsa = true` and a key path loads; `LCP_EXPERIMENTAL_HYBRID_ML_DSA=false` overrides it; the path variable overrides the path.
  - `experimental_default_refused` (AC5): `default_profile` = the experimental URI → `Invalid { key: "service.default_profile" }`, with the table on or absent.
  - `needs_key_and_basic_default`: on without a key → `Missing`; on with the basic default and `allow_test_profile = false` → refused at start naming `service.allow_test_profile` (the existing basic-profile refusal); on with `allow_test_profile = true` and a default profile other than the basic one → `Unsafe { key: "experimental.hybrid_ml_dsa" }`.
  - `key_file_rules`: the key at `0o644` → `Unsafe` naming `experimental.ml_dsa_private_key`; an RSA key, an encrypted PKCS#8, garbage → `Invalid`; seed, expanded and both forms load. The errors' `Display` and `Debug` hold no byte of the key file.
  - `off_reads_nothing`: `hybrid_ml_dsa = false` with a key path to a file that does not exist → loads and `open_service` succeeds; a licence issued through it (`Service::issue_license` with the helpers of `tests/common/mod.rs`) has a record with one material, the basic one.
  - `open_experimental_registers` (both engines): an issued licence's record holds two materials, the basic first.
  - `open_refuses_unrequested_experimental` (both engines): `Service::open` with `HybridProfile` registered by the caller → `ExperimentalNotEnabled`; `open_experimental` with a default other than basic → `ExperimentalNeedsBasicDefault`; with `HybridProfile` already registered → the profile error.
- `tests/default_build.rs` (no feature, AC1): a file with an `[experimental]` table → `ConfigError::Shape`; `LCP_EXPERIMENTAL_HYBRID_ML_DSA=true` → `UnknownVariable`; `Service::open` with a test-only experimental `UserKeyDerivation` (spec `experimental: true`, basic algorithms, defined in the test) → `ExperimentalNotEnabled`.

The existing `tests/config.rs`, `tests/start.rs` and every other test pass unchanged with and without the feature.

Run (affected only), each as written and with `--features experimental-pq`:
- `cargo fmt -p lcp-service`
- `cargo clippy -p lcp-service --all-targets -- -D warnings`
- `cargo test -p lcp-service` (`docker ps` first: PostgreSQL tests need Docker; without it name the tests not run)

## Docs

- `docs/operations/configuration.md`, `docs/crates/lcp-service.md`.

## Flags

Configuration and start-up behaviour (record 0028, under the delegated product-owner role). Public crate API (`open_experimental`, `ExperimentalParts`, `ExperimentalSettings`, `load_ml_dsa_key`, `StartError` variants). PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- `ExperimentalNotEnabled` applies in every build: an embedder's own experimental profile is also refused without the setting (plan E6).
- Never put the key path's contents into an error; the path itself is not secret but is not printed either (record 0024 keeps paths out of errors).

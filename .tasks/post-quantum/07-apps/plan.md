# 07: `?profile=` over HTTP, `lcp verify` and the ML-DSA key commands

After: 06-service-licences

## Goal

With the feature: the reader route `GET /licenses/{license_id}` passes its raw query to `Service::fresh_license_query`; `lcp verify` checks hybrid licences against pinned ML-DSA public keys and prints both signatures; `lcp key check` reports the ML-DSA key; `lcp key ml-dsa-public-key` prints its public key for verifiers. Without the feature, both apps are as they were.

## Acceptance criteria

- AC1: "A default build and default settings expose nothing of the profile…" Here: no option, command or query handling without the feature; with it and the setting off, the query is ignored as in the default build.
- AC2: "…listed second and served for `?profile=`, on PostgreSQL and SQLite." Here: over HTTP.
- AC3: "Verification fails when either signature is altered, missing or made with another key, each with a test." Here: through `lcp verify`.
- Proposal, Behaviour: "`lcp verify` reports each of the two signatures." "Asking for an unknown or disabled profile is refused with a problem response."

## Specification

- LCP-3.2-4: the licence is served as `application/vnd.readium.lcp.license.v1.0+json`; record 0026: `Cache-Control: no-store`, problems as `application/problem+json`; record 0014 (OD-50): 404 `about:blank`.
- Record 0028 (01): the query rule, pinned keys.

## Files

Owns:
- `crates/lcp-api/src/reader.rs`: modify, the licence handler only
- `crates/lcp-api/tests/experimental.rs`: create (feature); `crates/lcp-api/tests/default_build.rs`: create (`not(feature)`)
- `crates/lcp-cli/src/cli.rs`, `offline.rs`, `keys.rs`: modify
- `crates/lcp-cli/tests/experimental.rs`: create (feature); `crates/lcp-cli/tests/default_build.rs`: create (`not(feature)`)
- `docs/crates/lcp-api.md`, `docs/crates/lcp-cli.md`: modify

Must not touch:
- `crates/lcp-api/openapi.json`: the admin API does not change (check: `.agents/scripts/regen-openapi.sh` leaves it unchanged, with and without the feature).
- `crates/lcp-service/**`, `Cargo.toml`, `Cargo.lock`.

## Steps

1. Read record 0028, `crates/lcp-api/src/{reader,serve,problem}.rs`, `tests/common/mod.rs`, `tests/reader*.rs`, `crates/lcp-cli/src/{cli,lib,offline,keys,output}.rs`, `tests/common/mod.rs`, `tests/offline*.rs`, `crates/lcp-service/src/{config,licences}.rs` (05, 06), `docs/crates/lcp-api.md`, `docs/crates/lcp-cli.md`.
2. `reader.rs`: in the `GET /licenses/{license_id}` handler, `#[cfg(feature = "experimental-pq")]` take the request's `uri.query()` and call `fresh_license_query(&id, query)`; `#[cfg(not(..))]` keep the current call. Answers, headers and logs are as today (a 404 is the existing `not_found()` problem; never log the query).
3. `cli.rs`, feature only: `lcp verify … [--ml-dsa-public-key <FILE>]...` (`Vec<PathBuf>`); `lcp key ml-dsa-public-key` (no argument; reads the configuration like `key check`).
4. `offline.rs` `verify`, feature only: read each `--ml-dsa-public-key` file (public, `std::fs::read`, at most 64 KiB) with `MlDsaPublicKey::from_pem_or_der` (a refusal exits 1 naming the option); register `HybridProfile` in the command's `Profiles` when it is not there (for the key check); call `verify_hybrid_license`; print the lines it printed before, then `ml-dsa signature: <valid (public key sha256 <hex>) | invalid | no trusted key given | malformed | missing (the profile requires it) | profile mismatch | not applicable>`; exit 0 only when `HybridReport::is_valid()`; when at least one `--ml-dsa-public-key` is given the hybrid profile is required, so exit 0 only when `is_valid_hybrid()` (`not applicable` and `profile mismatch` exit 1). Without the feature the command is unchanged.
5. `keys.rs`, feature only: `key check` adds, when `experimental.hybrid_ml_dsa` is on, `load_ml_dsa_key` and one line `ml-dsa-65 key: loaded, public key sha256 <hex>` (or the error, exit 1); when off, `experimental profile: off`. `key ml-dsa-public-key`: load it the same way and print `MlDsaPublicKey::to_pem()`; off → exit 1, `lcp: the experimental profile is off`.
6. Docs: `docs/crates/lcp-api.md`, the licence route: the `?profile=` rule with the feature; `docs/crates/lcp-cli.md`: the option, the line it prints, the two key commands, all marked as needing `--features experimental-pq`.

## Tests

New:
- `crates/lcp-api/tests/experimental.rs` (feature; `TestApi` with the experimental table on, through the 05 helper; both engines):
  - `serves_the_second_licence` (AC2): `GET /lsd/<id>` → the two `license` links of 06; `GET` of the second link's path and query → 200, the licence media type, `Cache-Control: no-store`, a body whose `encryption.profile` is the experimental URI and that verifies with `verify_hybrid_license`; `GET /licenses/<id>` → the legacy licence, the same bytes as before the profile was enabled (render through a second `TestApi` over the same database with it off).
  - `refuses_other_queries`: `?profile=http://readium.org/lcp/profile-2.0`, `?profile=`, the experimental query on a licence issued with the profile off → 404 `about:blank`, `application/problem+json`; `?x=1` → the legacy licence; a query over 8 KiB → 414 as before.
  - `setting_off`: with the table off, the experimental query → 200, the legacy bytes; the Status Document has one link without `profile`.
  - `logs_hold_no_query`: the captured log of those requests holds neither the licence id nor `profile=`.
- `crates/lcp-api/tests/default_build.rs` (no feature, AC1): `GET /licenses/<id>?profile=https://lcp-server.invalid/profiles/experimental/rsa-sha256-ml-dsa-65/v1` → 200, the same bytes as without the query (the route ignores the query, as built); `GET /lsd/<id>` has one `license` link without `profile`.
- `crates/lcp-cli/tests/experimental.rs` (feature; a hybrid licence from `render_hybrid_license` with the chain and an ML-DSA test key written to files):
  - `verifies_both_signatures`: with `--root` and `--ml-dsa-public-key` → exit 0, both signature lines valid; without `--ml-dsa-public-key` → exit 1, `no trusted key given`.
  - `refuses_altered_or_missing` (AC3): ML-DSA half altered, RSA half altered, value reduced to its RSA half with the RSA algorithm (`missing`), another ML-DSA public key → exit 1 with the matching line.
  - `legacy_licence`: a basic licence without `--ml-dsa-public-key` → exit 0, `ml-dsa signature: not applicable`; with one → exit 1 (hybrid required); a hybrid licence with its profile changed to the basic URI and a key given → exit 1, `profile mismatch`.
  - `key_commands`: `key check` with the table on prints the key's fingerprint; `key ml-dsa-public-key` prints a PEM that `MlDsaPublicKey::from_pem_or_der` reads and that equals the test key's; with the table off → exit 1; with the key file at `0o644` → exit 1 naming `experimental.ml_dsa_private_key`; the private key never appears in standard output or error.
  - `bad_public_key_file`: garbage, an RSA public key, a missing file → exit 1 naming `--ml-dsa-public-key`.
- `crates/lcp-cli/tests/default_build.rs` (no feature, AC1): `lcp verify --ml-dsa-public-key x …` → usage error, exit 2; `lcp key ml-dsa-public-key` → usage error, exit 2.

Existing tests of both crates pass unchanged with and without the feature.

Run (affected only), each as written and with `--features experimental-pq`:
- `cargo fmt -p lcp-api -p lcp-cli`
- `cargo clippy -p lcp-api --all-targets -- -D warnings`, `cargo clippy -p lcp-cli --all-targets -- -D warnings`
- `cargo test -p lcp-api`, `cargo test -p lcp-cli` (`docker ps` first)
- `.agents/scripts/regen-openapi.sh`, then `git diff --exit-code crates/lcp-api/openapi.json`

## Docs

- `docs/crates/lcp-api.md`, `docs/crates/lcp-cli.md`.

## Flags

CLI contract (new option and command, feature only). Reader route behaviour with the feature (record 0028). No admin HTTP contract change. PostgreSQL tests need Docker.

## Manual checks

None.

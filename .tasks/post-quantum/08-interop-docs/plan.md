# 08: OpenSSL interoperability, the legacy scripts with the feature on, and the limits

After: 07-apps

## Goal

Prove the ML-DSA half and the hybrid layout of real licences against OpenSSL 3.5 in both directions in `.agents/scripts/interop-pq.sh`; run the existing interoperability scripts with every feature on; and document the profile's limits, threat model and the reasons ML-KEM has no place.

## Acceptance criteria

- AC4: "An independent implementation verifies our ML-DSA signature and we verify its."
- AC6: "The legacy tests and interoperability scripts still pass with the feature on."
- AC7: "The limits are documented: no reading app, no production use, not reviewed by people."
- Proposal, Scope: "the documented interoperability limits"; "A written evaluation of the Rust libraries, and why ML-KEM has no place" (record 0028 holds the evaluation; this section links it from the docs).

## Specification

- FIPS 204 and RFC 9881 through OpenSSL 3.5's `openssl pkeyutl -sign|-verify -rawin` and `openssl pkey` (seed, expanded and both PKCS#8 forms: `-provparam ml-dsa.output_formats=seed-only|priv-only|seed-priv`; probed for the plan).
- LCP §5.4: the RSA half checked with `openssl dgst -sha256 -verify` and the certificate's public key.
- Record 0016: clean room, throwaway keys only, nothing the tools write is committed.

## Files

Owns:
- `.agents/scripts/interop-pq.sh`: create
- `.agents/scripts/interop-lcpencrypt.sh`, `.agents/scripts/interop-licensing.sh`, `.agents/scripts/interop-server.sh`: modify, an `--all-features` option only
- `crates/lcp-license/tests/interop_pq.rs`: create (`#![cfg(feature = "experimental-pq")]`, `#[ignore]`d tests)
- `docs/implementation/post-quantum-profile.md`: create
- `docs/implementation/interoperability.md`, `compatibility-matrix.md`, `risk-register.md`: modify
- `docs/testing.md`: modify, `## Interoperability` only
- `docs/architecture/architecture-proposal.md`: modify, `### Future profiles` only
- `docs/specifications/cryptography-analysis.md`: modify, `## Room for a post-quantum profile` only (one pointer line)
- `docs/crates/lcp-crypto.md`, `docs/crates/lcp-license.md`: reconcile
- `README.md`: modify, the state and the feature

Must not touch:
- Source files of any crate; `docs/decisions/0028-*.md` except to fix a fact found wrong (say so in the report).

## Steps

1. Read record 0028, `.agents/scripts/interop-lcpencrypt.sh` (its structure, container names, `in_runtime`, `--record`, the runtime image), `.agents/scripts/interop/openssl_check.py`, `crates/lcp-crypto/tests/interop_openssl.rs`, `crates/lcp-license/tests/interop*.rs`, the other two scripts, `docs/implementation/interoperability.md`, `docs/implementation/compatibility-matrix.md`.
2. `crates/lcp-license/tests/interop_pq.rs`, two `#[ignore = "run by .agents/scripts/interop-pq.sh"]` tests over `LCP_INTEROP_DIR` (pattern of `interop_openssl.rs`):
   - `write_hybrid_material`: issue a licence with `BasicProfile` and `HybridProfile`, render it with `render_hybrid_license`; write `pq/ours/license.lcpl`, `canonical.json` (the canonical form of LCP §5.3, from `LicenseDocument::canonical_bytes(CanonicalForm::Specification)` of the parsed licence), `provider.pem`, `root.pem`, `ml-dsa-public.pem`, and nothing secret.
   - `verify_openssl_material`: for each of `pq/openssl/key-seed-only.pem`, `key-priv-only.pem`, `key-seed-priv.pem` (written by OpenSSL), load it with `MlDsaSigningKey::from_pem_or_der`, check its public key equals `pq/openssl/public.pem`, render a hybrid licence with it and write `pq/ours/license-<form>.lcpl` and its canonical form; verify `pq/openssl/signature.bin` over `pq/openssl/message.bin` with `public.pem`; print `PASS <check>` or `FAIL <check>` lines.
3. `.agents/scripts/interop-pq.sh` (structure, options `--record`, `--keep`, exit codes and cleanup of `interop-lcpencrypt.sh`; container `tpp-interop-pq`, `--network none`, the same runtime image; refuse with "not run" unless `openssl version` in it is 3.5 or later). In the container, with `python3 -I` for the parts OpenSSL cannot do: Base64-decode `signature.value`, split it into the first 3309 bytes and the rest (written independently of our code), then `openssl pkeyutl -verify -pubin -inkey ml-dsa-public.pem -rawin -in canonical.json -sigfile ml.bin` and `openssl x509 -in provider.pem -pubkey -noout > rsa.pub; openssl dgst -sha256 -verify rsa.pub -signature rsa.bin canonical.json`; check that `canonical.json` equals the licence without `signature`, members sorted and no whitespace (a short Python check, as `openssl_check.py` does for the legacy profile); OpenSSL generates an ML-DSA-65 key in the three forms, its public key, and signs `message.bin`; after `verify_openssl_material`, OpenSSL verifies the ML-DSA half of each `license-<form>.lcpl` with OpenSSL's public key. Report one line per check and, with `--record`, append the results (date, OpenSSL version, commit) to `docs/implementation/interoperability.md` `## Post-quantum profile`. Run it.
4. The three existing scripts: an `--all-features` option that adds `--all-features` to each `cargo` command they run (and to the binary build of `interop-server.sh`). Run each with it and without it; record both outcomes in `interoperability.md` (AC6). A script that cannot run (no clone, no Docker) is named with the reason.
5. `docs/implementation/post-quantum-profile.md`: what is built and how to enable it (link to configuration); the identifiers and layout (link to record 0028); trust and key handling (pinning, rotation, revocation); threat model: what the hybrid signature protects (a forger who breaks RSA, for verifiers that require the profile and pin the ML-DSA key) and what it does not (legacy licences, which every reading app uses; a forger who breaks both; the passphrase-derived licence key; transport, which is TLS's); content and key algorithms (AES-256, SHA-256) unchanged and why; ML-KEM (the plan's paragraph, with transport TLS named as the place it applies, outside the repository); the limits, each in its own bold line: **No reading app** opens or upgrades to such a licence; **Not for production**; **Not reviewed by people**: only by agents; interoperability proven only with OpenSSL 3.5 for the ML-DSA half and the layout; the library evaluation (link to record 0028).
6. Other docs: `compatibility-matrix.md`, a row "Experimental hybrid profile: no reading app; our tools and OpenSSL 3.5 only"; `risk-register.md`, rows "no human security review of the experimental profile" and "the experimental licence key is the basic profile's: never enable beside a production profile (refused at start-up)"; `testing.md`, the script; `architecture-proposal.md` `### Future profiles`, one line that the experimental hybrid profile is built (record 0028); `cryptography-analysis.md`, one pointer line; `lcp-crypto.md`, `lcp-license.md` reconciled; `README.md`, the state and the feature with its limits.

## Tests

New:
- `crates/lcp-license/tests/interop_pq.rs`: the two ignored tests, run only by the script.

Run (affected only):
- `cargo fmt -p lcp-license`
- `cargo clippy -p lcp-license --all-targets --features experimental-pq -- -D warnings`
- `cargo test -p lcp-license --features experimental-pq --no-run`
- `.agents/scripts/interop-pq.sh --record`
- `.agents/scripts/interop-lcpencrypt.sh`, `interop-licensing.sh`, `interop-server.sh`, each with and without `--all-features`
- `bash -n` and `shellcheck` (if installed) on every script changed

## Docs

- As listed under Files.

## Flags

Docker; the existing scripts need their clones outside the repository (record 0016). Human steps: none (no reading app is claimed).

## Manual checks

- (human: PO) Read `docs/implementation/post-quantum-profile.md` and decide whether the profile may be shown to anyone outside the project: expected, it stays experimental and off.

## Notes

- Keys made in the script live only in its work directory, removed unless `--keep`.
- Do not claim compatibility with any reading app or with the IETF composite signatures: our layout is ours (record 0028).

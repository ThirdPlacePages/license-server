# 08: Rotation of the signing certificate and the key-encryption key, end to end

After: 02-pdf-isolation-apps

## Goal

Test, through the real `lcp` and the service the API runs, that rotating the provider's signing certificate and rotating the key-encryption key, each exactly as `docs/operations/key-rotation.md` says, keeps existing licences working: they still verify, their Status Documents and fresh licences are served, reading-app interactions succeed, and publications still decrypt. Write that page.

## Acceptance criteria

- AC6: "Rotation of both kinds of key is tested end to end."
- Proposal, Behaviour: "Rotating the signing certificate and the key-encryption key as documented keeps existing licences working."
- AC7, in part: the rotation procedures describe the system as built.

## Specification

- LCP §5.2.1 (the provider certificate signs the licence and must be valid when the licence was issued), LCP §5.5.1 (what a reading system checks of the certificate), record 0010 (which credential signs a licence: one valid at both `issued` and `updated` if one exists, else one valid at `updated`; R7 of the run), record 0025 (active and retired credentials; a retired one loads when expired; at least one active credential valid at start), record 0019 (what `lcp verify` checks: the certificate at both `issued` and `updated`), record 0012 (KEK rotation: values sealed under a retired key ID are sealed again under the current one; a key ID is removed only when nothing refers to it). Read each on the tip; assert what they say, quoting the rule beside the assertion. Where a record and the code disagree, the test fails and the disagreement is reported.

## Files

Owns:
- `crates/lcp-cli/tests/rotation.rs`: create
- `crates/lcp-test-support/src/certs.rs`: modify, add `pub fn provider_under(chain: &TestChain, options: &ChainOptions) -> TestCertificate`: a new RSA 2048 provider certificate (`CA:FALSE`, `digitalSignature`, the provider name) valid as `options` say, signed by `chain.root`'s key (read back from `root.private_key_pkcs8_der` with `rcgen`'s key-pair and issuer constructors of the version in `Cargo.lock`)
- `crates/lcp-test-support/tests/builders.rs`: modify, a test that the new certificate chains to the root with `lcp_crypto::pki::CertificateCheck` and carries the given validity
- `docs/crates/lcp-test-support.md`: modify, the `provider_under` row only
- `docs/operations/key-rotation.md`: create

Must not touch:
- `crates/**/src/**` other than `lcp-test-support/src/certs.rs`, `crates/lcp-cli/tests/common/mod.rs`: helpers go into `tests/rotation.rs`. A defect is reported with the failing assertion.
- `crates/lcp-cli/tests/backup_restore.rs`: 07's.

## Steps

1. Read records 0010, 0012, 0019, 0025 and `docs/operations/configuration.md` (`[keys]`, `[[keys.kek]]`, `[[keys.signing]]`, `retired`); `crates/lcp-cli/src/{cli,admin,keys}.rs`; `crates/lcp-cli/tests/common/mod.rs` and the admin tests (how they write a configuration and run `lcp`); `crates/lcp-service/src/{licences,lifecycle,config}.rs`; `lcp_test_support::certs::{chain, chain_with, ChainOptions}` (several providers under one root, validity windows); `lcp_license::verify::{verify_license, VerifyOptions}`.
2. `tests/rotation.rs`, on both engines (`on_both_engines!` of the CLI helpers), the admin steps through the real `lcp`, the reader steps through `lcp_service::config::open_service` on the same configuration file, re-opened after each configuration change (a restart):
   - `kek_rotation_keeps_licences_working`: configuration with `current_kek = "kek-1"`; `db migrate`, `publication add` (EPUB and PDF), `license create` (loan and purchase), register a device; save each licence document and Status Document, and each publication's stored-file SHA-256. Add `kek-2` and make it current, `kek-1` still listed (the documented step); `lcp kek rotate` → exit 0 and its output says `kek-1` may be removed (usage zero); `lcp key check` lists both. Remove `kek-1` from the configuration and its file from disk; restart. Then: every licence document is byte-identical to before (re-sealing changes no licence field: status-lifecycle 11); every Status Document is the same; a renew and a new registration succeed; a new licence is issued; each publication's file is unchanged and decrypts with the Content Key the service gives for it (`lcp_publication::epub::decrypt` / `pdf::decrypt`).
   - `kek_removed_too_early_is_refused`: with `kek-2` current and `kek-1` removed before `kek rotate`, rendering an old licence fails with the error the tip gives (a typed refusal naming the missing key ID, not a panic), and putting `kek-1` back and rotating recovers. Assert what the docs then say.
   - Signer rule asserted throughout (record 0025, interfaces 04): the service renders with the active credentials first, `choose_credential` taking the first valid at both `issued` and `updated`, else the first valid at `updated` (record 0010, with the `UpdatedOnly` outcome); only when the active ones give `NoValidCredential` does it try the retired ones (`retired: true`); a retired credential is never preferred over an active one. Each expectation below names the step that applies and checks the certificate fingerprint of the rendered licence. Timing uses whole seconds (certificate validity and `Timestamp` are second-granular): let `T0` be the `issued` of the licences, read from the first licence document.
   - `signing_rotation_with_overlap`: root R from `certs::chain()`, its provider A (valid from yesterday for a year). Issue a loan and a purchase signed by A at `T0`; save their documents. Then B = `certs::provider_under(&chain, &ChainOptions { provider_not_before: T0 + 2 s, provider_not_after: T0 + 365 days })`; wait until the clock is past `T0 + 3 s`. Configuration: B active, A `retired = true`; restart. Expect: the saved documents still verify against R with `verify_license` (unchanged bytes); the purchase's `license document` (its `updated` is `T0`, before B's `not_before`) — active B gives `NoValidCredential`, so retired A signs it (`retired: true`, valid at both); after a renew of the loan (`updated` now, after B's `not_before`), the loan's fresh licence is signed by active B with the `UpdatedOnly` outcome (B is not valid at `T0`), never by A although A covers both dates; a newly issued licence is signed by B (valid at both); every licence verifies against R at its signing dates; `lcp key check` lists A as retired and B as active.
   - `signing_rotation_after_expiry`: A = the chain's provider built with `chain_with(&ChainOptions { provider_not_before: now − 1 day, provider_not_after: now + 4 s })`; issue a loan and a purchase at `T0` (within A's validity); B = `provider_under(&chain, { not_before: T0 + 2 s, not_after: + 365 days })`; wait until the clock is past A's `not_after` + 1 s. Configuration: B active, A `retired = true` (it loads though expired: record 0025); restart. Expect: the purchase re-rendered (`updated` = `T0`) is signed by retired A, which was valid then; the loan renewed now is signed by B with `UpdatedOnly`; `lcp verify` of that renewed loan reports what record 0019 says (date at issue fails, date at signing passes, and the overall verdict the tip computes), and the LCP §5.5.1 check as record 0010 reads it (valid at `updated`) passes; the page explains the consequence. The start must not need A to be valid now.
   - `no_active_credential_refused`: a configuration whose only `[[keys.signing]]` entry is `retired = true` → the loader refuses with `Missing { key: "keys.signing" }` (interfaces 01, record 0025), and `lcp key check` exits 1 naming `keys.signing`.
3. `docs/operations/key-rotation.md`:
   - Signing certificate: when (before expiry, with the days-left of `/ready` and `lcp key check`); get the new certificate from the provider's CA (for production, EDRLab: a human step); add it as a new `[[keys.signing]]`, mark the old one `retired = true`, keep it until no licence issued during its validity can be renewed or returned (the longest loan's `potential_rights.end`), restart, check `/ready` and `lcp key check`; what readers see (old licences unchanged; re-rendered ones signed per record 0010); what happens after the old one expires (the `signing_rotation_after_expiry` case and what it means for LCP §5.2.1 and §5.5.1, R7).
   - Key-encryption key: write a new 64-hex-digit file at `0o600`, add it as `[[keys.kek]]`, make it `current_kek`, keep the old one listed, restart, `lcp kek rotate` until it reports the old ID removable, then remove the old entry and file, restart; what refuses if the old key is removed too early and how to recover; that backups taken before the rotation need the old key (07's page).
   - Every command and setting as the test uses it.

## Tests

New: `crates/lcp-cli/tests/rotation.rs`, five tests on both engines (AC6).

Run (affected only):
- `cargo fmt -p lcp-cli`
- `cargo clippy -p lcp-cli --all-targets -- -D warnings`
- `cargo test -p lcp-cli --test rotation`
- `cargo fmt -p lcp-test-support`, `cargo clippy -p lcp-test-support --all-targets -- -D warnings`, `cargo test -p lcp-test-support --test builders`

## Docs

- `docs/operations/key-rotation.md`: created.

## Flags

Public test-support API (`certs::provider_under`). PostgreSQL tests need Docker. Human step in the procedure only (a production certificate comes from EDRLab); none in the test.

## Manual checks

None.

## Notes

- Publications are added through the real `lcp`, never through the service opened in the test binary, which cannot be the PDF child (plan E8). The service opened in the test binary reads the same configuration with `[pdf_isolation] enabled = false` appended (a second file written by the test), because `Service::open` probes the child at start (02) and a test binary fails that probe.
- Restart means re-opening the service from the changed file; the test never mutates a running service's settings.
- Certificates and keys are generated by `lcp-test-support` at test time and written at `0o600` (record 0016); none is committed.

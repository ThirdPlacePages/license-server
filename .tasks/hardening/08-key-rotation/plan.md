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
- `docs/operations/key-rotation.md`: create

Must not touch:
- `crates/**/src/**`, `crates/lcp-cli/tests/common/mod.rs`: helpers go into `tests/rotation.rs`. A defect is reported with the failing assertion.
- `crates/lcp-cli/tests/backup_restore.rs`: 07's.

## Steps

1. Read records 0010, 0012, 0019, 0025 and `docs/operations/configuration.md` (`[keys]`, `[[keys.kek]]`, `[[keys.signing]]`, `retired`); `crates/lcp-cli/src/{cli,admin,keys}.rs`; `crates/lcp-cli/tests/common/mod.rs` and the admin tests (how they write a configuration and run `lcp`); `crates/lcp-service/src/{licences,lifecycle,config}.rs`; `lcp_test_support::certs::{chain, chain_with, ChainOptions}` (several providers under one root, validity windows); `lcp_license::verify::{verify_license, VerifyOptions}`.
2. `tests/rotation.rs`, on both engines (`on_both_engines!` of the CLI helpers), the admin steps through the real `lcp`, the reader steps through `lcp_service::config::open_service` on the same configuration file, re-opened after each configuration change (a restart):
   - `kek_rotation_keeps_licences_working`: configuration with `current_kek = "kek-1"`; `db migrate`, `publication add` (EPUB and PDF), `license create` (loan and purchase), register a device; save each licence document and Status Document, and each publication's stored-file SHA-256. Add `kek-2` and make it current, `kek-1` still listed (the documented step); `lcp kek rotate` → exit 0 and its output says `kek-1` may be removed (usage zero); `lcp key check` lists both. Remove `kek-1` from the configuration and its file from disk; restart. Then: every licence document is byte-identical to before (re-sealing changes no licence field: status-lifecycle 11); every Status Document is the same; a renew and a new registration succeed; a new licence is issued; each publication's file is unchanged and decrypts with the Content Key the service gives for it (`lcp_publication::epub::decrypt` / `pdf::decrypt`).
   - `kek_removed_too_early_is_refused`: with `kek-2` current and `kek-1` removed before `kek rotate`, rendering an old licence fails with the error the tip gives (a typed refusal naming the missing key ID, not a panic), and putting `kek-1` back and rotating recovers. Assert what the docs then say.
   - `signing_rotation_with_overlap`: credentials A (the first provider of a root R, valid from yesterday) and, later, B (a second provider under R, `not_before` now, so after the licences' `issued`); issue a loan and a purchase signed by A; save their documents. Configuration: B active, A `retired = true`; restart. Then, by record 0010 and record 0025: the saved documents still verify against R with `verify_license` (nothing changed in them); the fresh licence of the loan (`fresh_license`) after a renew is signed by the credential record 0010 picks — A while A is valid at both `issued` and `updated`; the document says which and the test asserts the certificate fingerprint; a newly issued licence is signed by B; every licence verifies against R; `lcp key check` lists A as retired and B as active.
   - `signing_rotation_after_expiry`: A's validity ends (build A with `chain_with` to end in the past, loaded as retired, which record 0025 allows) and B is active: an old licence renewed now is signed by B, which is valid at `updated` and not at `issued`; assert what record 0010 says (signed with B) and what `lcp verify` reports for it under record 0019 (the date-at-issue check fails while the date-at-signing check passes; the overall verdict as the tip computes it), and that a reading system's check of LCP §5.5.1, as record 0010 reads it, passes (the certificate is valid at `updated`). The page explains the consequence.
   - `no_active_credential_refused`: only retired credentials → the service refuses to start with the record 0025 error.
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

## Docs

- `docs/operations/key-rotation.md`: created.

## Flags

PostgreSQL tests need Docker. Human step in the procedure only (a production certificate comes from EDRLab); none in the test.

## Manual checks

None.

## Notes

- Publications are added through the real `lcp`, never through the service opened in the test binary, which cannot be the PDF child (plan E8).
- Restart means re-opening the service from the changed file; the test never mutates a running service's settings.
- Certificates and keys are generated by `lcp-test-support` at test time and written at `0o600` (record 0016); none is committed.

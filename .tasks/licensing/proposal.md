# Licensing engine (Phase 3)

## Problem

Nothing can issue or check a License Document ([`.tasks/drm/idea.md`](../drm/idea.md), Phase 3; [architecture proposal](../../docs/architecture/architecture-proposal.md)). Phase 1 gives the document types and canonical form, Phase 2 the cryptography; nothing joins them.

## Goal

`lcp-license` issues a licence from a User Key and a publication's Content Key, renders and signs it again at any later time, and verifies a licence from any server.

## Who and where

| Who | What changes for them |
|---|---|
| Embedding application | Can issue, render and verify LCP licences through a Rust API, with its own storage. |
| Agents on later tasks | Store licence records and drive the status lifecycle over settled types. |
| Reading apps and readers | Licences exist, but none is claimed to open in an app until a person has tried one. |

Surfaces: crate API, docs.

## Behaviour

- Issuing takes the publication's facts and Content Key, the User Key, the user fields, the rights and the provider's settings, and returns a record to store: it holds the encrypted values of the licence and never the User Key (record [0012](../../docs/decisions/0012-cryptography-and-keys-at-rest.md)).
- Rendering takes a record and the signing credentials and returns the signed License Document; the same record renders the same bytes. The credential is chosen as record [0010](../../docs/decisions/0010-canonical-form-and-signing.md) says.
- Verification checks signature, schema, certificate path to a root the caller gives, certificate dates, rights dates, revocation when a CRL is given and the key check when a User Key is given, and reports each result separately (record 0010, "What our tools verify").
- Wire format choices are those of record [0011](../../docs/decisions/0011-license-wire-format.md).
- Sensitive values never appear in errors, `Debug` output or logs.

## Protocol and compatibility

| Specification section | What it requires here | Verified against |
|---|---|---|
| LCP 1.0 Rev 5 §3, §4 License Document and User Key | Members, encrypted values, `key_check`. | Readium schema; OpenSSL decrypts `content_key`, `key_check` and user fields. |
| LCP §5 Signature and Public Key Infrastructure | Canonical form, RSA-SHA256, provider certificate, path, dates, revocation. | OpenSSL verifies our signatures; EDRLab's `lcpchecker` run on our licences; our verifier on licences the observed server produced (not committed). |

## Scope

In:

- `lcp-license`: licence record, issue, render and sign, verify, certificate path and revocation checks, credential selection
- What `lcp-protocol` and `lcp-crypto` need for that, if something is missing
- Interoperability script: `lcpchecker` in a container, built from a clone outside the repository

Out:

- Status transitions, the Status Document and storage: Phase 4.
- HTTP, CLI and worker: Phase 5.
- The production profile: outside the repository (record [0009](../../docs/decisions/0009-crate-set-and-production-profile-plugin.md)).
- Opening a licence in a reading app: needs a person.

## Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | Records 0009 to 0012 and 0014 decide formats, signing, key handling and the basic profile's gate. | Settled there. |
| D2 | `lcp-license` performs no I/O and takes the current time as an argument. | Architecture proposal; testability. |
| D3 | `lcpchecker` runs from a script outside `cargo test`; nothing it or the observed server produces is committed. | Record 0016. |
| D4 | Record 0019, written by section 01: the path is checked at the signing time moved into the provider certificate's validity, so path and the two dates are reported apart; any extended key usage is accepted; certificate and CRL signatures may use any algorithm of `webpki`'s `aws-lc-rs` provider but ML-DSA; roots and intermediates (beyond LCP-5.2.1-1) come from the caller; at most one CRL per issuer; the provider certificate must be covered by a list given and intermediates are checked against any list given (RFC 5280 §6.1.3); not-covered, unusable and expired lists are reported as such; a licence verifies only if every check passes, a path not checked included, by the record's table. | Record 0010 asks for separate results but leaves these open; production chains are not public (cryptography analysis). Decided at planning, product-owner role delegated. |
| D5 | Record 0020, written by section 02: issue takes the profile registry and the default profile's URI; the basic profile is refused in any position unless `allow_test_profile` is on; loan and purchase rules, an end before the start refused, control characters refused in encrypted user values too; `{license_id}` as the only template expression; the links written and their order; what the record holds; among credentials the first in the caller's order; rendering applies record 0010 by `issued` and `updated` only, with no current time. | Records 0010 to 0014 leave these open. Decided at planning, product-owner role delegated. |
| D6 | Record 0016 amended by section 05: `lcpchecker` is built from a copy of the clone with its embedded test root replaced by the run's throwaway root, and `lcpserver` signs with the run's throwaway chain. | `lcpchecker` refuses any chain but EDRLab's test root (probed at planning), and record 0016 keeps EDRLab's test key out of automated checks. |

## Constraints

- Cryptography comes from the crates of record 0012; path checks use `rustls-webpki`.
- Test certificates are generated at test time; EDRLab's test certificate is used only in hand-run checks, loaded from outside the repository.
- Clean room: record 0016. No `.go` file is opened.

## Acceptance criteria

- AC1 An issued licence validates against the Readium schema and OpenSSL verifies its signature over the canonical form.
- AC2 OpenSSL, with the User Key, decrypts `content_key` to the Content Key, `key_check` to the licence id and each encrypted user field to its value.
- AC3 Rendering a record twice gives the same bytes; changing its end date changes only `updated`, `rights` and `signature`.
- AC4 A licence with a wrong signature, a certificate outside the path or its dates, a revoked certificate, a missing required member or a wrong User Key is reported as such, each with a test.
- AC5 The credential choice of record 0010 holds, including the refusal when no certificate is valid.
- AC6 `lcpchecker` accepts a licence we issue, or the script's report says which check could not run and why.
- AC7 No key, User Key, licence id or personal data appears in `Debug` output or errors.

## Open questions

None.

# Experimental post-quantum profile (Phase 6)

## Problem

A License Document's authenticity rests on RSA alone, which a large quantum computer would break. The architecture only leaves room for another profile (record [0006](../../docs/decisions/0006-post-quantum-room-only.md); [architecture proposal](../../docs/architecture/architecture-proposal.md#future-profiles)); nothing implements one ([`.tasks/drm/idea.md`](../drm/idea.md), Phase 6).

## Goal

An operator who opts in twice (at build time and in the settings) can issue, besides the legacy licence, an experimental licence whose signature needs both RSA and ML-DSA, and our tools verify it. Everything a reading app sees by default is unchanged.

## Who and where

| Who | What changes for them |
|---|---|
| Operator | Nothing unless they build and enable the experimental profile. |
| Embedding application | Gets the profile behind a Cargo feature. |
| Reading apps | Nothing: they read the first `license` link, which stays the legacy licence. |

Surfaces: crate APIs, CLI, HTTP API, configuration, docs.

## Behaviour

- Without the Cargo feature, or with the setting off, no route, link, option or stored value of the profile exists.
- With both on, issuing a licence also prepares the experimental profile's values while the User Key is at hand. The Status Document lists the legacy `license` link first and a second one with the experimental `profile`; the fresh-licence route serves that one for `?profile=<URI>`.
- The experimental profile is never the default profile; settings that make it so are refused at start-up.
- `lcp verify` reports each of the two signatures. A licence with either missing or wrong is invalid.
- A licence issued before the profile was enabled keeps its bytes and gets the second link only if it holds the profile's values.
- Asking for an unknown or disabled profile is refused with a problem response.

## Protocol and compatibility

| Specification section | What it requires here | Verified against |
|---|---|---|
| LCP profile upgrade note (NOTE-PU-1, NOTE-PU-2) | A further profile's licence is an extra `license` link with `profile`, after the legacy one. | Status Document tests; legacy link first. |
| LSD 1.0 §2.4 | Reading apps follow the first `license` link. | As above (architecture proposal, AMB-LSD-1). |
| FIPS 204 | ML-DSA signatures. | An independent implementation (OpenSSL 3.5) in a container. |

No LCP specification defines a post-quantum profile. The identifiers and the signature layout are ours, experimental and versioned; no reading app accepts them.

## Scope

In:

- The profile, hybrid signing and verification, its identifiers and a decision record
- Issue, render, status link, `?profile=` route, CLI and settings support, each behind the feature
- Migration tests and the documented interoperability limits
- A written evaluation of the Rust libraries, and why ML-KEM has no place

Out:

- ML-KEM and any hybrid key establishment: LCP exchanges no public key. The Content Key is encrypted under a key derived from a passphrase with AES-256 and SHA-256, so there is nothing to encapsulate; adding a reader public key would be a new protocol.
- New content or key-derivation algorithms: AES-256 and SHA-256 keep their strength against known quantum attacks, and publications would have to be encrypted again.
- Production use: needs a security review by people.

## Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | Hybrid signature, RSA-SHA256 and ML-DSA-65, both required, over the same canonical form. | Breaking it needs both; ML-DSA-65 is the middle parameter set of FIPS 204. |
| D2 | Publications and content encryption are those of the legacy profile. | One protected file serves both licences. |
| D3 | Off at build time and in the settings, never default, offered only as the second link. | Record 0006, `AGENTS.md`, architecture proposal. |
| D4 | Identifiers are our own URIs with a version number. | No standard names exist; a change of format gets a new identifier. |
| D5 | Maintained crates only; no primitive is written. | `AGENTS.md`. |
| D6 | Record 0028, written by section 01: identifiers `https://lcp-server.invalid/profiles/experimental/rsa-sha256-ml-dsa-65/v1` (profile) and `https://lcp-server.invalid/algorithms/experimental/rsa-sha256-ml-dsa-65/v1` (signature); `signature.value` is the ML-DSA-65 signature (3309 bytes, pure, empty context, hedged) followed by the RSA-SHA256 one, both over the LCP §5.3 canonical form as worded; `signature.certificate` stays the RSA Provider Certificate; the profile's other algorithms and licence key are the basic profile's. | Smallest layout that keeps the Readium schema valid and binds the profile URI into what both halves sign. Decided at planning, product-owner role delegated. |
| D7 | Record 0028: the licence carries no ML-DSA key; verifiers pin the provider's ML-DSA-65 public keys (SPKI); the private key is one unencrypted PKCS#8 file (RFC 9881 seed, expanded or both), loaded like the RSA key; rotation by a new key, verifiers keeping the earlier ones. | No ML-DSA PKI exists for LCP; binding the key to the RSA certificate would make ML-DSA trust fall with RSA. Decided at planning, product-owner role delegated. |
| D8 | Record 0028: the profile is enabled only with the `experimental-pq` feature, `[experimental] hybrid_ml_dsa = true` and the basic profile as default; with the setting off the `?profile=` query is ignored as in a default build, and with it on a query holding `profile=` that is not an advertised one is refused with 404, which is how "asking for an unknown or disabled profile is refused" is read; `Service::open` refuses an experimental profile registered without the setting. | Its licence key is the basic one, so it must never sit beside a production profile; nothing of it exists with the setting off. Decided at planning, product-owner role delegated. |
| D9 | ML-DSA from `aws-lc-rs` 1.20.0 (stable API since 1.18.0), already the RSA backend. ML-KEM stays out: LCP establishes no key with public keys; the one place it applies, TLS in transit, is the operator's terminator. | Library evaluation in the plan and record 0028: the only maintained candidate with a FIPS-validated ML-DSA module and OpenSSL's default key form; no new dependency. |
| D10 | Record 0028: the two experimental URIs are constants in every build; the legacy verifier answers `UnsupportedAlgorithm` for a licence of the experimental profile, and for a licence of any registered profile whose signature algorithm is not the licence's, and `render_license` refuses the experimental profile; `lcp verify` given an ML-DSA public key requires the hybrid profile. | An RSA-only copy of a hybrid licence must not pass any of our verifiers (LCP-3.8-3). Decided at planning review, product-owner role delegated. |

The product owner's role is delegated to this run. The layout of the hybrid signature and of the ML-DSA public key is settled by the plan and recorded in `docs/decisions/`.

## Constraints

- A legacy licence's bytes do not change when the profile is enabled.
- ML-DSA private keys are loaded from files like the RSA key and never logged.
- Clean room: record 0016.

## Acceptance criteria

- AC1 A default build and default settings expose nothing of the profile, and legacy licences and Status Documents are byte for byte what they were.
- AC2 Enabled, a licence of the experimental profile is issued, listed second and served for `?profile=`, on PostgreSQL and SQLite.
- AC3 Verification fails when either signature is altered, missing or made with another key, each with a test.
- AC4 An independent implementation verifies our ML-DSA signature and we verify its.
- AC5 Making the experimental profile the default is refused.
- AC6 The legacy tests and interoperability scripts still pass with the feature on.
- AC7 The limits are documented: no reading app, no production use, not reviewed by people.

## Open questions

None.

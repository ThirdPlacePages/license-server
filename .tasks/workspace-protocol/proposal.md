# Workspace and protocol foundations (Phase 1)

## Problem

The repository holds research and decisions only. There is no Cargo workspace, no licence file and no code that can read or write a License Document or a Status Document ([`.tasks/drm/idea.md`](../drm/idea.md), Phase 1; [architecture proposal](../../docs/architecture/architecture-proposal.md); [records 0010](../../docs/decisions/0010-canonical-form-and-signing.md) and [0011](../../docs/decisions/0011-license-wire-format.md)).

## Goal

A Cargo workspace with its conventions, and `lcp-protocol`: the library that parses, validates, serialises and canonicalises License Documents, Status Documents and Problem Details as the specifications and the decision records say.

## Who and where

| Who | What changes for them |
|---|---|
| Embedding application | Can read, check and write LCP and LSD documents with a documented Rust API. |
| Agents on later tasks | Build on settled conventions: errors, lints, checks. |
| Reading apps and readers | Nothing yet. |

Surfaces: crate APIs, docs.

## Behaviour

- Parsing takes bytes, is bounded in size and depth, rejects duplicate member names, invalid UTF-8 and lone surrogates, and returns typed errors that name the member at fault without echoing its value.
- Reading follows record 0011: `rel` as a string or an array, a link `hash` in Base64 or hex, `links` as an array only, a `length` that is not an integer reported as a schema violation, and unknown members kept.
- The canonical form is produced in two variants, the one of LCP §5.3 and the one the observed server signs (record 0010), so that a later verifier can check either.
- A parsed document that we did not create keeps every member, known or not, so that its canonical form covers what its signer signed.
- A document we build can only hold what the decision records allow: no control characters, U+2028 or U+2029 in any string, integers only, RFC 3339 UTC dates to the second.

## Protocol and compatibility

| Specification section | What it requires here | Verified against |
|---|---|---|
| LCP 1.0 Rev 5 §3 License Document | Model, required and optional members, links, rights, user, signature. | Specification examples; the Readium JSON schemas. |
| LCP 1.0 Rev 5 §5.3 Canonical form | Canonicalisation. | Vectors written from the specification and from observations OBS-13 and OBS-14. |
| LSD 1.0 Rev 5 §2 Status Document, §3.1 errors | Model and Problem Details. | Specification examples; the Readium JSON schema. |

This task claims compatibility with no reading app or server. Records 0010 and 0011 decide the ambiguities.

## Scope

In:

- Cargo workspace, toolchain file, formatting and lint configuration, workspace dependency versions
- `LICENSE` (MIT) and `README.md`
- `crates/lcp-protocol`
- A check script that runs the workspace checks of `AGENTS.md`
- Conventions document: errors, secrets, logging, tests

Out:

- Signing, verification and any cryptography: Phase 2 and 3.
- Lifecycle rules (which transition is allowed): Phase 4.
- CI: there is no remote repository (`AGENTS.md`); the check script stands in.
- The other crates of the architecture: each is created by the task that fills it.

## Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | Only `lcp-protocol` is created now. | An empty crate has nothing to test; the architecture names the rest. |
| D2 | `LICENSE` is the MIT text with the repository author as copyright holder, 2026. | Proposal D5 of Phase 0 chose MIT; the holder is the git author. |
| D3 | The Readium JSON schemas are copied into the crate's test fixtures with their BSD-3-Clause notice. | Tests must not need the network, and the schemas are the independent check on what we write. |
| D4 | Lints deny `unwrap`, `expect`, `panic!` and unchecked indexing in library code, workspace-wide. | `AGENTS.md`, Code. |
| D5 | Libraries emit no logs; logging belongs to the apps of Phase 5. | A parsing library has nothing to log that its error does not say. |

## Constraints

- Clean room: record 0016. No `.go` file is opened.
- No private keys, passphrases or user keys in the repository.
- MIT licence; dependencies must be compatible with it.

## Acceptance criteria

- AC1 `cargo fmt --all --check`, `cargo clippy --workspace --all-targets --all-features -- -D warnings` and `cargo test --workspace --all-features` pass, and one script runs them.
- AC2 `lcp-protocol` parses every License Document and Status Document example of the two specifications that is valid JSON, and reports a typed error for each example that breaks a rule, naming the rule.
- AC3 Every License Document and Status Document the crate serialises validates against the Readium JSON schema.
- AC4 The canonical form matches hand-written vectors for member sorting at every level, string escaping, and the refusals of record 0010.
- AC5 Parsing rejects, with a typed error and without panicking, oversized input, excessive nesting, duplicate member names, invalid UTF-8, lone surrogates, truncated input and wrong JSON types.
- AC6 The crate depends on no HTTP framework, database or async runtime, and its public items have rustdoc.
- AC7 `docs/` describes the conventions and the crate as built.

## Open questions

None.

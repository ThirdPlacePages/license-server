# Legacy cryptography and publication protection (Phase 2)

## Problem

Nothing can encrypt a publication or a value of a License Document ([`.tasks/drm/idea.md`](../drm/idea.md), Phase 2; [architecture proposal](../../docs/architecture/architecture-proposal.md)). Licensing (Phase 3) needs the cryptography, and both need publications protected as the specifications and records [0012](../../docs/decisions/0012-cryptography-and-keys-at-rest.md) and [0013](../../docs/decisions/0013-publication-protection.md) say.

## Goal

`lcp-crypto` implements the Basic Encryption Profile and the other primitives the records name, and `lcp-publication` turns an EPUB or a PDF into a protected publication, inspects one, and decrypts one for verification.

## Who and where

| Who | What changes for them |
|---|---|
| Embedding application | Can protect EPUB and PDF publications through a Rust API. |
| Agents on later tasks | Sign, verify, seal and protect through settled types. |
| Reading apps and readers | Nothing until licences exist (Phase 3). |

Surfaces: crate APIs, docs. The CLI commands come with Phase 5.

## Behaviour

- Protecting a publication takes the input, a Content Key and limits, and writes the protected file, without buffering whole resources larger than a fixed block in memory where the format allows.
- Input that is dangerous or unreadable is refused with a typed error naming the case; an already protected publication is refused (record 0013).
- Inspecting a protected publication reports what is encrypted and how, without a key. Decrypting needs the Content Key and yields the original bytes of every resource.
- Secrets have types that redact `Debug`, cannot be displayed or serialised, and zeroise on drop.
- Signing credentials are checked when loaded (record 0010, private key loading).

## Protocol and compatibility

| Specification section | What it requires here | Verified against |
|---|---|---|
| LCP 1.0 Rev 5 §2 Publication | EPUB clear and encrypted sets, compression, `encryption.xml`. | Specification; OpenSSL decrypts our output; our code decrypts a publication made by EDRLab's `lcpencrypt` 2.1.0. |
| LCP 1.0 Rev 5 §4, §6.3 Basic Encryption Profile | User Key, AES-256-CBC, SHA-256, RSA-SHA256. | Known-answer vectors of the primitives' standards; OpenSSL. |
| LCP for PDF 1.0 Rev 2 | Package layout and manifest. | The specification's schema; our code decrypts a package made by `lcpencrypt` 2.1.0. |

No reading app is claimed: that needs a licence (Phase 3) and a person.

## Scope

In:

- `lcp-crypto`: profile registry and basic profile, value and resource encryption, hashing, random bytes, RSA signing and verification, signing credential loading and checks, AES-256-GCM sealing for data at rest
- `lcp-test-support`: throwaway certificate chain generated at test time, sample publications built by code
- `lcp-publication`: EPUB and LCP for PDF protection, inspection, decryption
- Interoperability script that runs `lcpencrypt` in a container from a clone outside the repository

Out:

- Licence building, signing of documents and certificate path or revocation checks: Phase 3.
- Storage and use of the key-encryption key: Phase 4 and 5.
- CLI commands: Phase 5.
- Trying a publication in a reading app: needs a licence and a person.
- The production profile: outside the repository (record 0009).

## Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | Crates and backends are those of record 0012; no other cryptographic crate. | Settled there. |
| D2 | Records 0012 and 0013 decide padding, clear sets, PDF layout and limits. | Settled there. |
| D3 | EDRLab's tool is run by a script outside `cargo test`; no file it produces is committed. | Record 0016. |
| D4 | Test certificates and keys are generated while the tests run. | `AGENTS.md`, Secrets. |

## Constraints

- Cryptography comes from the named crates; no primitive or mode is written by hand.
- No key, passphrase or certificate private key in the repository, logs or errors.
- Clean room: record 0016. No `.go` file is opened.

## Acceptance criteria

- AC1 The basic profile's User Key, content key, `key_check` and field encryption round-trip, and match vectors produced by OpenSSL.
- AC2 Decryption accepts any pad bytes XML Encryption allows and rejects an invalid pad length; encryption writes PKCS#7 bytes.
- AC3 A valid EPUB is protected: every resource LCP §2.1 excludes stays clear, Non-Codec resources are deflated first, `encryption.xml` lists exactly the encrypted ones, and decrypting yields the original bytes.
- AC4 A valid PDF becomes an LCP for PDF package whose manifest validates against the specification's schema and whose document decrypts to the original bytes.
- AC5 Every hostile-input case of the publication analysis is a typed rejection with a test, and no input panics the library.
- AC6 OpenSSL, run by the interoperability script, decrypts resources of our protected EPUB and PDF to the original bytes, and our code decrypts an EPUB and a PDF protected by `lcpencrypt` 2.1.0. The script records its result.
- AC7 RSA signatures made by the library verify with OpenSSL and the reverse; a certificate that does not match its key, is not X.509 v3 or is outside its validity is refused.
- AC8 The crates take no HTTP framework, database or async runtime; public items have rustdoc; `docs/` describes them as built.

## Open questions

None.

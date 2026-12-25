# Cryptography lens

Apply `principles.md` first. Cryptographic design is the PO's: a design choice the diff makes that no proposal or `docs/decisions/` record covers is a `PO decision`.

## C. Use of cryptography
- **C1 Primitives** come from maintained, reviewed crates: no hand-written cipher, padding, key derivation or comparison. **Critical**.
- **C2 Profiles.** Algorithms are exactly those of the declared profile. An algorithm or profile identifier read from input is checked against an allow-list and never selects freely. **Critical**.
- **C3 Randomness.** Keys and IVs come from the operating system's CSPRNG, and none is reused or derived from predictable data unless the specification requires the derivation. **Critical**.
- **C4 Comparisons** of secrets and tags are constant-time. **High**.
- **C5 Oracles.** A remote caller cannot tell decryption or verification failures apart by message, status or timing where the difference leaks information. **High**.
- **C6 Signatures and certificates.** Verify before trusting any field; check the chain, validity and revocation as the specification requires; fail closed. **Critical**.

## K. Keys and secrets
- **K1** Private keys, content keys, user keys and passphrases never reach logs, errors, `Debug`, serialised output, command-line arguments or committed fixtures. **Critical**.
- **K2** Operator keys are loaded at runtime from configuration, with no default and no fallback key. **High**.
- **K3 Rotation.** What was signed before a key change still verifies, and the key or certificate used is identifiable. **Medium**.

## Q. Post-quantum
- **Q1** It sits behind a non-default feature and its own profile identifier, and a licence for a legacy reader cannot be issued with it. **Critical**.
- **Q2** ML-KEM is used for key establishment and ML-DSA for signatures, and neither is presented as a drop-in replacement for an LCP algorithm.

## T. Tests
- **T1** Known-answer tests from a standard or specification, plus tampered-input and wrong-key tests. A round trip alone proves nothing about security.

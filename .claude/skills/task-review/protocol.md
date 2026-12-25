# Protocol and publication lens

Apply `principles.md` first. Read the specification sections the diff implements; do not judge conformance from memory.

## S. Specification conformance
- **S1 Traceability.** Every field, header, status code, media type and state transition the diff adds or changes is in a specification section or a record in `docs/decisions/`. A mismatch, or behaviour with neither, is **High**.
- **S2 Required and optional.** A required member is always produced, and its absence is rejected. An optional member with no value is emitted only as the specification allows.
- **S3 Signed documents.** Verification runs over the exact form the specification defines. Re-serialising a parsed struct that dropped or reformatted a member (extension members, date-time offsets and precision, number forms, escaping) is **Critical**.
- **S4 Strictness.** Accept what the specification permits and existing clients and servers produce, and reject the rest. A leniency is a recorded decision.

## L. Licence and status lifecycle
- **L1 Transitions.** Every status transition the specification does not allow is rejected, and each rejection has a test. **High**.
- **L2 Time.** Expiry and rights are evaluated against an injected clock, in UTC, with the boundary instants tested.

## X. Untrusted files and documents
- **X1 Archives.** Entry paths that are absolute or escape the root, duplicate entries, symlinks, and decompression bombs (bounded size, ratio and entry count) are rejected. **Critical**.
- **X2 XML.** No external entities or unbounded entity expansion; depth and size are bounded; namespaces are matched by URI, not prefix. **Critical**.
- **X3 Memory.** A large publication is streamed, not held whole. **Medium**.
- **X4 Encrypted set.** Exactly the resources the specification says are encrypted or left clear, and the encryption metadata lists exactly the encrypted ones. **High**.

## T. Tests
- **T1** Compatibility is proven with material our code did not produce: specification examples, or output of a reference server or client. Test publications are freely licensed or generated.
- **T2** Each parser has tests with malformed and hostile input, and a fuzz target where the repo has fuzzing.

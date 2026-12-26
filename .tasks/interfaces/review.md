# Review: interfaces

## 02-service-publications

Verdict: approve with minor suggestions. All live.

1. Should fix. `lcp-service/src/publications.rs:262`: every error of `Store::add_publication` removes the committed file, an ambiguous one too (connection lost or timeout after the commit), which leaves a row without its file. Remove it only on a definite refusal (`Conflict`, `Invalid`).
2. Should fix. `docs/crates/lcp-store.md:84`, `lcp-store/src/files.rs:7`: a crash between `commit` and the insert, or a failed removal, leaves a file without a row that nothing sweeps; the docs say an abort leaves files in `incoming/` only. State it.
3. Should fix. `publications.rs:264`, `files.rs:281`: the clean-up discards its errors silently. Make the discard deliberate and documented.
4. Should fix. `files.rs:164`: `probe` never hard-links, so on a filesystem without links, or with `incoming/` on another device, start-up and `/ready` pass and every upload fails. Probe through `commit`.
5. Should fix. `lcp-service/tests/publications.rs`: nothing tests that a caller that stops waiting leaves no file without its row (`add_survives_a_dropped_caller`).
6. Nit. `publications.rs:237`: `kind_of` runs after `commit`, so its failure would orphan the file. Compute the kind before.
7. Nit. `publications.rs:403`: a `Path` source that is a directory or a FIFO is opened as it is: 503, or a blocked permit. Require a regular file.
8. Nit. `publications.rs:477`, `files.rs:261`: the output is synced twice.
9. Nit. `lcp-service/src/service.rs:214`: blocking file calls on the async runtime at start-up.
10. Nit. `files.rs:213`: one stale `.part` that cannot be removed stops the server from starting. Skip it.

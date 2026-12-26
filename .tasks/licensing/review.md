# Review: Licensing engine (Phase 3)

## 03-license-render

Verdict: approve with minor suggestions.

| # | Sev | Where | Finding | Outcome |
|---|---|---|---|---|
| R1 | Nit | crates/lcp-license/src/render.rs:75 | `NoValidCredential` says "last update"; the failed time may be `issued`. | |
| R2 | Nit | crates/lcp-license/tests/render.rs:337, :433, :444 | Line comments in tests. | |

## 01-crypto-pki

Verdict: approve with minor suggestions.

| # | Sev | Where | Finding | Outcome |
|---|---|---|---|---|
| K1 | Should | crates/lcp-crypto/tests/pki.rs:197-314 | No test passes different `path_time` and `now` to `check_revocation`. | |
| K2 | Should | crates/lcp-crypto/src/pki.rs:352, :441 | `IssuerNotCrlSigner` and the pass-2 `ListUnusable` branch are untested. | |
| K3 | Nit | crates/lcp-crypto/tests/pki.rs:406 | The property test never reaches the PEM decoders. | |
| K4 | Nit | crates/lcp-crypto/src/pki.rs:64 | `Validity` claims to be built only by us but has public fields. | |
| K5 | Nit | crates/lcp-crypto/src/pki.rs:323 | With no CRL, `check_revocation` returns `Ok` without building the path, against its `# Errors`. | |
| K6 | Nit | crates/lcp-crypto/src/pki.rs:345 | A cross-certified twin of a revoked intermediate hides the revocation; record 0019 does not say so. | |

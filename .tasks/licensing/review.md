# Review: Licensing engine (Phase 3)

## 03-license-render

Verdict: approve with minor suggestions.

| # | Sev | Where | Finding | Outcome |
|---|---|---|---|---|
| R1 | Nit | crates/lcp-license/src/render.rs:75 | `NoValidCredential` says "last update"; the failed time may be `issued`. | fixed in 9e186ac |
| R2 | Nit | crates/lcp-license/tests/render.rs:337, :433, :444 | Line comments in tests. | fixed in 9e186ac |

## 01-crypto-pki

Verdict: approve with minor suggestions.

| # | Sev | Where | Finding | Outcome |
|---|---|---|---|---|
| K1 | Should | crates/lcp-crypto/tests/pki.rs:197-314 | No test passes different `path_time` and `now` to `check_revocation`. | fixed in 91baaa5 |
| K2 | Should | crates/lcp-crypto/src/pki.rs:352, :441 | `IssuerNotCrlSigner` and the pass-2 `ListUnusable` branch are untested. | fixed in 91baaa5 |
| K3 | Nit | crates/lcp-crypto/tests/pki.rs:406 | The property test never reaches the PEM decoders. | fixed in 91baaa5 |
| K4 | Nit | crates/lcp-crypto/src/pki.rs:64 | `Validity` claims to be built only by us but has public fields. | fixed in 91baaa5 |
| K5 | Nit | crates/lcp-crypto/src/pki.rs:323 | With no CRL, `check_revocation` returns `Ok` without building the path, against its `# Errors`. | fixed in 91baaa5 |
| K6 | Nit | crates/lcp-crypto/src/pki.rs:345 | A cross-certified twin of a revoked intermediate hides the revocation; record 0019 does not say so. | fixed in 91baaa5 |

## 05-interop-licensing

Verdict: approve with minor suggestions.

| # | Sev | Where | Finding | Outcome |
|---|---|---|---|---|
| I1 | Should | interop-licensing.sh:299, tests/interop.rs:332, interoperability.md:77 | The claim that both canonical forms are accepted is not checked. | fixed in f45fdd1 |
| I2 | Nit | observed_licences.py:120 | The id check compares two of three licences with themselves. | fixed in f45fdd1 |
| I3 | Nit | interop-licensing.sh:135 | A failed Go build hides the OpenSSL results. | fixed in f45fdd1 |
| I4 | Nit | interop-licensing.sh:261 | The summary does not say why the lcpserver step failed. | fixed in f45fdd1 |
| I5 | Nit | lcpchecker_report.py:29 | `lcpchecker` error text is printed without redaction. | fixed in f45fdd1 |
| I6 | Nit | license_openssl_check.py:123 | The User Key is not derived independently of our code. | fixed in f45fdd1 |

## 04-license-verify

Verdict: approve with minor suggestions.

| # | Sev | Where | Finding | Outcome |
|---|---|---|---|---|
| V1 | Should | crates/lcp-license/tests/verify.rs:719 | The overwritten-licence property asserts nothing: it must assert that no tampered licence is valid. | fixed in 9e186ac |
| V2 | Nit | crates/lcp-license/tests/verify.rs:272 | No test of duplicate members, added members or a nested `signature` through `verify_license`. | fixed in 9e186ac |
| V3 | Nit | crates/lcp-license/src/verify.rs:12, docs/crates/lcp-license-verification.md:27 | Docs say every check runs; revocation does not when the path fails. | fixed in 9e186ac |
| V4 | Nit | crates/lcp-license/src/verify.rs:362 | Both canonical forms are verified even when their bytes are equal. | fixed in 9e186ac |

## 02-license-record-issue

Verdict: request changes (small).

| # | Sev | Where | Finding | Outcome |
|---|---|---|---|---|
| L1 | Should | crates/lcp-license/src/issue.rs:233, :342 | A status URL without `{license_id}` is accepted, so licences share one Status Document. | fixed in 407857c |
| L2 | Should | crates/lcp-license/src/record.rs:101-141 | Fractional renew periods and integers over `i64::MAX` are accepted and the planned store cannot write them. | fixed in 407857c |
| L3 | Nit | crates/lcp-license/src/issue.rs:224 | `now` is `OffsetDateTime`, so `issue` needs a date error. | rejected: the plan and later plans fix the signature; the conversion happens once |
| L4 | Nit | crates/lcp-license/src/issue.rs:283 | The profile gate re-reads `spec()` from the plugin. | rejected: a profile plugin is trusted code loaded by the operator (record 0009) |
| L5 | Nit | crates/lcp-license/src/issue.rs:333 | The forbidden-character rule duplicates `lcp-protocol`'s. | fixed in 407857c |
| L6 | Nit | crates/lcp-license/src/issue.rs:296 | Issuing an already expired loan is not pinned by record or test. | fixed in 407857c |
| L7 | Nit | crates/lcp-license/tests/issue.rs:256, :899 | Line comments. | fixed in 407857c |

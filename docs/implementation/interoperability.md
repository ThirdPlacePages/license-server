# Interoperability

What we check against implementations that are not ours, outside `cargo test`: our publications and RSA signatures against OpenSSL, our decryption against EDRLab's `lcpencrypt` 2.1.0, and our licences and our verifier against OpenSSL and EDRLab's `lcpchecker` and `lcpserver` 2.1.0. `.agents/scripts/interop-lcpencrypt.sh` does the publications and signatures and records the result [at the end](#publication-and-signature-results); [licences](#licences) have their own script.

## Checks

| Check | What must hold |
|---|---|
| ours to OpenSSL, EPUB | `openssl enc -d -aes-256-cbc`, with its check of PKCS#7 padding, and raw Deflate decompression give back the input's bytes for every resource `encryption.xml` lists, and `OriginalLength` is their length. Every other entry is the input's, and nothing else is added but `encryption.xml`. |
| ours to OpenSSL, LCP for PDF | OpenSSL gives back the input PDF from the document of `readingOrder`, and `size` and `originalLength` are its length. |
| `lcpencrypt` to ours, EPUB | `epub::inspect` reports as LCP every entry that `lcpencrypt`'s `encryption.xml` names, which the check also reads by scanning its text, and `epub::decrypt` succeeds. Every entry of the input then has the input's bytes, or is one `lcpencrypt` left clear and changed, with `lcpencrypt`'s bytes. The empty file, which `lcpencrypt` encrypts, decrypts to nothing. |
| `lcpencrypt` to ours, LCP for PDF | `pdf::inspect` reports two pages and one document, and `pdf::decrypt` gives back the input PDF. |
| certificate chain | `openssl verify` accepts a provider certificate of `lcp-test-support` under its root. |
| RSA signature, ours to OpenSSL | `openssl dgst -sha256 -verify` accepts a signature of `SigningCredential::sign`. |
| RSA signature, OpenSSL to ours | `verify_signature` accepts an OpenSSL signature, `SigningCredential` loads the OpenSSL key in PKCS#8 and in PKCS#1, and signs the same message into the same bytes. |

## How it works

1. Our library writes the inputs, a sample EPUB 3 and a two-page PDF from [`lcp-test-support`](../crates/lcp-test-support.md), and protects each under a fresh Content Key. It also writes a throwaway certificate chain and a signature.
2. `lcpencrypt` is built from a clone of `edrlab/lcp-server` in `golang:1.24-trixie`, pinned by digest, the clone mounted read-only, with `CGO_ENABLED=1`.
3. `lcpencrypt` protects the same inputs in a container without a network. It is given a server address that answers nothing: with `-verbose` it still writes the protected file and prints the notification it fails to send, which holds the Content Key ([observed server](observed-lcp-server.md#encryption-tool)).
4. In a container with OpenSSL and Python, built on `debian:trixie-slim` pinned by digest, `.agents/scripts/interop/openssl_check.py` checks our output, and makes an RSA key, certificate and signature with OpenSSL.
5. Our library decrypts what `lcpencrypt` made and checks what OpenSSL made.

Steps 1 and 5 are `#[ignore]`d integration tests (`crates/lcp-publication/tests/interop.rs`, `crates/lcp-crypto/tests/interop_openssl.rs`) that exchange files with the containers through the directory `LCP_INTEROP_DIR` names. That directory is made outside the repository, holds throwaway keys and `lcpencrypt`'s logs with their Content Keys, and is removed when the script ends. Nothing it holds is committed ([record 0016](../decisions/0016-clean-room-and-test-material.md)).

## What it proves

For the publications of step 1 only, and for resource encryption with AES-256-CBC as the basic encryption profile (`http://readium.org/lcp/basic-profile`, LCP §6.3, LCP-6.3-2) names it: OpenSSL decrypts what our library encrypts, and our library decrypts what `lcpencrypt` 2.1.0 encrypts. No profile changes how resources are encrypted (NOTE-PU-2). `lcpencrypt` encrypts the sample's empty file, which we keep clear; a check of its own holds our decryption of it to nothing.

It proves nothing about:

- a reading app: none opens these publications here, which needs a licence and a person;
- EDRLab's tools or server reading our publications: the exchange with `lcpencrypt` goes one way;
- licences: no User Key, `key_check`, encrypted Content Key or licence signature is exchanged with `lcpencrypt` ([licences](#licences) are checked apart);
- production profiles;
- `lcpencrypt` versions other than the one in the table, or publications unlike the two samples;
- which resources are kept clear: that follows the specifications, not `lcpencrypt`.

## Running it

```bash
.agents/scripts/interop-lcpencrypt.sh            # check
.agents/scripts/interop-lcpencrypt.sh --record   # and append the results to the table
```

It needs Docker, `cargo` and the clone, at `$LCP_SERVER_SRC` or `../tpp_drm_refs/lcp-server` beside the main checkout; [testing, Interoperability](../testing.md#interoperability) has the details. `--keep` keeps the work directory and `--clean` also removes the Go module cache volume. It exits with 0 when every check passed, 1 when one failed and 2 when it was not run.

## Licences

`.agents/scripts/interop-licensing.sh` checks the licences that [`lcp-license`](../crates/lcp-license.md) issues against OpenSSL and EDRLab's `lcpchecker` 2.1.0, and [`verify_license`](../crates/lcp-license-verification.md) against the licences EDRLab's `lcpserver` 2.1.0 signs. Every key is throwaway, made at run time.

### Licence checks

| Check | What must hold |
|---|---|
| OpenSSL signature | For a loan, a purchase and a fresh licence of the loan, `openssl dgst -sha256 -verify` accepts the signature over the canonical form that Python's `json` module writes (LCP §5.3; a string with a control character, U+2028 or U+2029 is refused first), and refuses it with one byte changed. |
| OpenSSL chain | `openssl verify` accepts each licence's certificate under the root. |
| OpenSSL values | The User Key is the SHA-256 of the passphrase (LCP §4.2). With it, `openssl enc -d -aes-256-cbc`, with its check of PKCS#7 padding, gives the Content Key from `content_key`, the licence id from `key_check` and each encrypted user field's value; the clear fields are those asked for. |
| CRL verdicts | `openssl verify -crl_check` and `CertificateCheck::check_revocation` agree: not revoked under an empty CRL, revoked under one that lists the provider certificate. |
| `lcpchecker` level 1 | For each of the three licences, it logs that the licence is valid against its schema, that the signature is valid and that the key check passed, and no error but for unreachable URLs. |
| `lcpchecker` controls | It refuses a changed signature byte and a wrong passphrase, and the `lcpchecker` built from the unchanged clone refuses our chain ("certificate signed by unknown authority"). |
| `lcpserver` to ours | For a loan with a tab and a line break in a clear name, a licence without dates and a fresh licence after a registration and a renew, `verify_license`, given the root and the User Key, reports every check passing. The signature verifies in the server's canonical form for the loan and the fresh licence, whose name holds the tab and the line break, and in the specification's for the licence without dates. The Content Key is the one `lcpencrypt` notified, each user field is the one asked for, and the fresh licence has the loan's id. A changed signature byte is reported as invalid. |

### How the licence checks work

1. Our library writes a certificate chain and two CRLs with [`lcp-test-support`](../crates/lcp-test-support.md) and a sample EPUB, then issues and renders the licences in the basic profile, with `allow_test_profile` on.
2. In a container without a network, `.agents/scripts/interop/license_openssl_check.py` runs the OpenSSL checks.
3. `lcpserver`, `lcpencrypt` and `lcpchecker` are built from a clone of `edrlab/lcp-server` in `golang:1.24-trixie`, pinned by digest. Only `go.mod`, `go.sum`, `cmd/` and `pkg/`, without `pkg/test/`, enter the container, so the key pairs the clone ships stay outside it. `lcpchecker` is built twice: as it is, and from a copy in which the file holding EDRLab's test root is replaced by the run's root ([record 0016](../decisions/0016-clean-room-and-test-material.md#go-tools-with-a-throwaway-chain-amendment-2026-12-26)).
4. In containers without a network, `lcpchecker -level 1` checks each licence. `lcpchecker` exits with 0 whatever it finds, so `lcpchecker_report.py` reads its logs.
5. On a private Docker network, with no port published, `lcpserver` signs with the run's provider key, `lcpencrypt` registers the sample EPUB with it, and `observed_licences.py` asks it for licences.
6. Our library checks those licences with `verify_license`.

Steps 1 and 6 are `#[ignore]`d tests (`crates/lcp-license/tests/interop.rs`) over the directory `LCP_INTEROP_DIR` names. It is made outside the repository, holds the throwaway keys, the Content Key and the server's password, and is removed when the script ends. Nothing it holds is committed ([record 0016](../decisions/0016-clean-room-and-test-material.md)).

### What the licence checks prove

For the basic encryption profile (`http://readium.org/lcp/basic-profile`, LCP §6.3), under a throwaway root: OpenSSL verifies and decrypts the licences we issue; `lcpchecker` 2.1.0 accepts them at level 1; and `verify_license` accepts what `lcpserver` 2.1.0 signs, both where the server's escaping differs from the specification's canonical form and where it does not ([record 0010](../decisions/0010-canonical-form-and-signing.md)).

It proves nothing about:

- a reading app: none trusts a throwaway root, and none opens these licences here;
- EDRLab's roots: the `lcpchecker` that accepts our licences embeds ours;
- `lcpchecker`'s levels 2 to 4: the Status Document, the fresh licence, register, renew and return need our Status Document server, which is not built; nor are the publication, status and hint URLs of our licences fetched;
- revocation as `lcpchecker` sees it, which was not observed;
- production profiles;
- versions of the Go tools other than the one in the table.

### Running the licence checks

```bash
.agents/scripts/interop-licensing.sh            # check
.agents/scripts/interop-licensing.sh --record   # and add the results to the table
```

It needs Docker, `cargo` and the clone; [testing, Interoperability](../testing.md#interoperability) has the details. `--keep` keeps the work directory. If the Go tools cannot be built, the OpenSSL checks still run, and the `lcpchecker` and `lcpserver` checks are reported as not run, with the reason. It exits with 0 when every check that ran passed, 1 when one failed and 2 when nothing ran.

### Licence results

Each row is one run with `--record`, of the code of the commit that added the row.

| Date | lcp-server | Go | OpenSSL | OpenSSL signature | OpenSSL chain | OpenSSL values | CRL verdicts | `lcpchecker` level 1 | `lcpchecker` controls | `lcpserver` to ours |
|---|---|---|---|---|---|---|---|---|---|---|
| 2026-12-26 | v2.1.0 `27d193d` | 1.24.13 | 3.5.10 | PASS | PASS | PASS | PASS | PASS | PASS | PASS |

## Publication and signature results

Each row is one run with `--record`, of the code of the commit that added the row.

| Date | lcp-server | Go | OpenSSL | ours to OpenSSL, EPUB | ours to OpenSSL, PDF | `lcpencrypt` to ours, EPUB | `lcpencrypt` to ours, PDF | chain | RSA, ours to OpenSSL | RSA, OpenSSL to ours |
|---|---|---|---|---|---|---|---|---|---|---|
| 2026-12-26 | v2.1.0 `27d193d` | not recorded | 3.5.10 | PASS | PASS | PASS | PASS | PASS | PASS | PASS |
| 2026-12-26 | v2.1.0 `27d193d` | 1.24.13 | 3.5.10 | PASS | PASS | PASS | PASS | PASS | PASS | PASS |
| 2026-12-26 | v2.1.0 `27d193d` | 1.24.13 | 3.5.10 | PASS | PASS | PASS | PASS | PASS | PASS | PASS |

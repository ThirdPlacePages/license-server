# Interoperability

What we check against implementations that are not ours, outside `cargo test`: our publications and RSA signatures against OpenSSL, and our decryption against EDRLab's `lcpencrypt` 2.1.0. One script, `.agents/scripts/interop-lcpencrypt.sh`, does all of it and records the result [below](#results).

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
- licences: no User Key, `key_check`, encrypted Content Key or licence signature is exchanged with `lcpencrypt`;
- production profiles;
- `lcpencrypt` versions other than the one in the table, or publications unlike the two samples;
- which resources are kept clear: that follows the specifications, not `lcpencrypt`.

## Running it

```bash
.agents/scripts/interop-lcpencrypt.sh            # check
.agents/scripts/interop-lcpencrypt.sh --record   # and append the results to the table
```

It needs Docker, `cargo` and the clone, at `$LCP_SERVER_SRC` or `../tpp_drm_refs/lcp-server` beside the main checkout; [testing, Interoperability](../testing.md#interoperability) has the details. `--keep` keeps the work directory and `--clean` also removes the Go module cache volume. It exits with 0 when every check passed, 1 when one failed and 2 when it was not run.

## Results

Each row is one run with `--record`, of the code of the commit that added the row.

| Date | lcp-server | Go | OpenSSL | ours to OpenSSL, EPUB | ours to OpenSSL, PDF | `lcpencrypt` to ours, EPUB | `lcpencrypt` to ours, PDF | chain | RSA, ours to OpenSSL | RSA, OpenSSL to ours |
|---|---|---|---|---|---|---|---|---|---|---|
| 2026-12-26 | v2.1.0 `27d193d` | not recorded | 3.5.10 | PASS | PASS | PASS | PASS | PASS | PASS | PASS |
| 2026-12-26 | v2.1.0 `27d193d` | 1.24.13 | 3.5.10 | PASS | PASS | PASS | PASS | PASS | PASS | PASS |
| 2026-12-26 | v2.1.0 `27d193d` | 1.24.13 | 3.5.10 | PASS | PASS | PASS | PASS | PASS | PASS | PASS |

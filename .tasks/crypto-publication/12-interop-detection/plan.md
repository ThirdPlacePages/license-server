# 12: Format detection, interoperability script and closing the docs

After: 07, 09, 11

## Goal

Add `lcp_publication::inspect::inspect`, which detects an EPUB or an LCP for PDF package and inspects it; add the interoperability script that checks our output with OpenSSL and our decryption against EDRLab's `lcpencrypt` 2.1.0, and our RSA signatures against OpenSSL both ways, all in containers outside `cargo test`; run it and record the result; remove the temporary `dead_code` allowances; and reconcile the docs with the code.

## Acceptance criteria

- AC6: "OpenSSL, run by the interoperability script, decrypts resources of our protected EPUB and PDF to the original bytes, and our code decrypts an EPUB and a PDF protected by `lcpencrypt` 2.1.0. The script records its result."
- AC7: "RSA signatures made by the library verify with OpenSSL and the reverse; ..." Here: both directions, live.
- AC8: "The crates take no HTTP framework, database or async runtime; public items have rustdoc; `docs/` describes them as built."
- Proposal D3: EDRLab's tool is run by a script outside `cargo test`; no file it produces is committed.

## Specification

- Record 0016: the Go tools are built and run in containers outside the repository; no Go output is committed; no `.go` file is opened; without Docker the checks are reported as not run; automated checks use throwaway keys.
- `AGENTS.md`, Compatibility is proven: a claim names the encryption profile and the client or server, and only where a test proves it. What this script proves: resource encryption with AES-256-CBC as the basic profile names it (LCP-6.3-2), which no profile changes (NOTE-PU-2), between our code, OpenSSL and `lcpencrypt` 2.1.0. It proves nothing about a reading app.
- `docs/implementation/observed-lcp-server.md`, How to reproduce, step 1 (build in `golang:1.24-trixie` with `gcc libc6-dev libmupdf-dev`, source read-only, `CGO_ENABLED=1`, `GOFLAGS=-buildvcs=false`) and Encryption tool (`lcpencrypt` writes the protected file into `-storage` named by a UUID and, with `-verbose`, prints the notification it sends, whose `encryption_key` is the Content Key in Base64). Probed for this plan: with `--network none`, `-lcpsv` pointing at an unreachable address and `-verbose`, `lcpencrypt` writes the file and prints the notification before the notification fails; without `-lcpsv` it prints no key.
- Cryptography analysis, AES-256-CBC wire format and OBS-8: OpenSSL's default PKCS#7 check accepts our values (PKCS#7 bytes) and refuses `lcpencrypt`'s random pad bytes, so OpenSSL decrypts our output without `-nopad`, which also checks AC2's "encryption writes PKCS#7 bytes".

## Files

Owns:
- `crates/lcp-publication/src/inspect.rs` (replaces the stub)
- `crates/lcp-publication/src/lib.rs`, `src/epub/mod.rs`, `src/error.rs` (on `PublicationError::from_io`): modify, remove every `allow(dead_code, ..)` of plan decision E5 and nothing else
- Any file of `lcp-publication`'s `src/` where clippy then reports dead code: remove the dead item or report why it is needed
- `crates/lcp-publication/tests/inspect.rs`, `tests/interop.rs`: create
- `crates/lcp-crypto/tests/interop_openssl.rs`: create
- `.agents/scripts/interop-lcpencrypt.sh` (mode 755), `.agents/scripts/interop/openssl_check.py`: create
- `docs/implementation/interoperability.md`: create
- `docs/testing.md`: modify, add `## Interoperability`
- `docs/crates/lcp-publication.md`: modify, fill `## Detecting the format` and reconcile the page with the code
- `docs/crates/lcp-crypto.md`, `docs/crates/lcp-publication-pdf.md`, `docs/crates/lcp-test-support.md`: modify, only to reconcile them with the code
- `README.md`: modify, the crate list (`lcp-crypto`, `lcp-publication`, `lcp-test-support` beside `lcp-protocol`)

Must not touch:
- `Cargo.toml` files and `Cargo.lock`: no new dependency (key files are raw bytes, read with `std::fs`).
- `docs/decisions/**`: record 0018 is section 04's and the 0013 amendment section 08's; a new decision found here is reported.

## Steps

1. `src/inspect.rs`: `#[non_exhaustive] pub enum Inspection { Epub(crate::epub::EpubInspection), Pdf(crate::pdf::PdfInspection) }`; `pub fn inspect<R: Read + Seek>(mut input: R, limits: &Limits) -> Result<Inspection, PublicationError>`: open `zip_read::SafeArchive` on `&mut input`; `META-INF/container.xml` present → EPUB; else `manifest.json` at the root → PDF package; else `Unreadable { UnsupportedPackage }`; drop the archive, `seek(SeekFrom::Start(0))`, call `epub::inspect` or `pdf::inspect`. A raw PDF (not a ZIP) is `Unreadable { NotZip }`.
2. Remove the attributes of plan decision E5 from `src/lib.rs`, `src/epub/mod.rs` and `src/error.rs` (`grep -rn 'allow(dead_code' crates/lcp-publication/src` must then print nothing); run `cargo clippy -p lcp-publication --all-targets -- -D warnings`; resolve each dead-code report by deleting the item (or by using it where its section meant it to be used), and list each in the report.
3. `crates/lcp-crypto/tests/interop_openssl.rs` (header of `docs/testing.md`), two `#[test] #[ignore = "run by .agents/scripts/interop-lcpencrypt.sh"]` functions reading the directory in `LCP_INTEROP_DIR`:
   - `write_signature`: `lcp_test_support::certs::chain()`; write `rsa/ours/root.pem`, `rsa/ours/provider.pem` (certificate PEM), `rsa/ours/message.bin` (`lcp interop message\n`), `rsa/ours/signature.bin` from `SigningCredential::from_pem_or_der(provider PEM, PKCS#8 PEM, now).sign(..)`.
   - `verify_openssl_material`: read `rsa/openssl/cert.pem`, `key-pkcs8.pem`, `key-pkcs1.pem`, `message.bin`, `signature.bin`; `verify_signature(&certificate_der(cert)?, msg, sig)` succeeds; `SigningCredential::from_pem_or_der` succeeds with both key files; its `sign(msg)` equals OpenSSL's signature byte for byte (RSA PKCS#1 v1.5 is deterministic).
4. `crates/lcp-publication/tests/interop.rs`, two ignored tests over `LCP_INTEROP_DIR`:
   - `write_samples`: `input/sample.epub` (`EpubBuilder::epub3().build()`), `input/sample.pdf` (`sample_pdf(2, Some("Interop sample"))`); each protected with a fresh `ContentKey` into `ours/sample.epub` and `ours/sample.lcpdf` (`PdfOptions { title: None, file_name: "sample.pdf", cover: None }`); each key written raw (32 bytes) to `ours/<file>.key`, created with mode `0o600` (`std::os::unix::fs::OpenOptionsExt`, `#[cfg(unix)]`).
   - `decrypt_lcpencrypt_outputs`: for `lcpencrypt/sample.epub` and its `.key`: `epub::inspect` shows `lcp_protected` and every non-obfuscated encrypted entry with `lcp: true`; `epub::decrypt` succeeds; every entry `lcpencrypt` encrypted, decrypted, equals the same entry of `input/sample.epub`; for `lcpencrypt/sample.lcpdf` and its key: `pdf::inspect` reports 2 pages and one document; `pdf::decrypt` equals `input/sample.pdf`. Write one line per check to `rust-lcpencrypt.txt` in the directory (`PASS`/`FAIL` and the check's name, no key material).
5. `.agents/scripts/interop/openssl_check.py`, run with `python3 -I` inside the container, argument the work directory; standard library only (`zipfile`, `zlib`, `xml.etree.ElementTree` on our own output, `subprocess`, `urllib.parse.unquote`): for `ours/sample.epub`: each `EncryptedData` of `META-INF/encryption.xml` → entry bytes → `openssl enc -d -aes-256-cbc -K <key hex> -iv <first 16 bytes hex>` on the rest (default PKCS#7 check, so no `-nopad`) → raw inflate (`zlib.decompress(data, -15)`) when `Method="8"` → equal to the entry of `input/sample.epub` and to `OriginalLength`; every entry not listed is byte-identical to the input's; for `ours/sample.lcpdf`: `manifest.json` → `readingOrder[0].href` → decrypt the same way → equal to `input/sample.pdf`, its length equal to `size` and `originalLength`. Then the RSA checks: `openssl verify -CAfile rsa/ours/root.pem rsa/ours/provider.pem`; `openssl x509 -in rsa/ours/provider.pem -pubkey -noout` and `openssl dgst -sha256 -verify` of `rsa/ours/signature.bin` over `message.bin`; and the reverse material: `openssl req -x509 -newkey rsa:2048 -nodes -keyout rsa/openssl/key-pkcs8.pem -out rsa/openssl/cert.pem -subj /CN=lcp-interop-openssl -days 2`, `openssl rsa -in key-pkcs8.pem -traditional -out key-pkcs1.pem`, `message.bin` = `lcp interop message\n`, `openssl dgst -sha256 -sign key-pkcs8.pem -out signature.bin message.bin`. Print one `PASS`/`FAIL` line per check to standard output and `openssl-checks.txt`; exit non-zero on any failure; never print key material.
6. `.agents/scripts/interop-lcpencrypt.sh` (header comment in the style of `.agents/scripts/new-worktree.sh`; `set -euo pipefail`), options `--record` (append the result row to `docs/implementation/interoperability.md`), `--keep` (keep the work directory) and `--clean` (also remove the `tpp-interop-gomod` volume):
   1. Requires `docker` (`docker info`; else print "not run: Docker unavailable" and exit 2), `cargo`, and the `lcp-server` clone at `${LCP_SERVER_SRC:-<repository root>/../tpp_drm_refs/lcp-server}` (else exit 2 with a message); records `git -C "$LCP_SERVER_SRC" rev-parse HEAD` and `describe --tags`, warning when it is not `v2.1.0` (`27d193dcf5d51d2e9a61073d708ec7cfac1c2db4`).
   2. `WORK=$(mktemp -d "${TMPDIR:-/tmp}/tpp-interop.XXXXXX")` outside the repository; `trap` removes the containers `tpp-interop-build` and `tpp-interop-run` if they exist (by those names only; never any other container, image, network or volume) and, unless `--keep`, the work directory, which holds throwaway keys.
   3. `LCP_INTEROP_DIR="$WORK" cargo test -p lcp-publication --test interop -- --ignored --exact write_samples` and `cargo test -p lcp-crypto --test interop_openssl -- --ignored --exact write_signature`.
   4. Build `lcpencrypt` unless `$WORK/bin/lcpencrypt` exists: `docker run --rm --name tpp-interop-build -v "$LCP_SERVER_SRC":/src:ro -v "$WORK/bin":/out -v tpp-interop-gomod:/go/pkg/mod -e GOFLAGS=-buildvcs=false -e CGO_ENABLED=1 -w /src golang:1.24-trixie bash -c 'apt-get update -qq && apt-get install -y -qq gcc libc6-dev libmupdf-dev >/dev/null && GOCACHE=/tmp/gocache go build -o /out/lcpencrypt ./cmd/lcpencrypt'`.
   5. Runtime image `tpp-interop-runtime`, built if absent with `docker build -t tpp-interop-runtime -` from a Dockerfile on standard input: `FROM debian:trixie-slim`, `apt-get install -y --no-install-recommends openssl python3`.
   6. For `sample.epub` and `sample.pdf`: `docker run --rm --name tpp-interop-run --network none -v "$WORK/bin":/app:ro -v "$WORK/input":/input:ro -v "$WORK/lcpencrypt-out":/storage tpp-interop-runtime /app/lcpencrypt -input /input/<file> -storage /storage -url http://interop.invalid/files -lcpsv http://interop:interop@127.0.0.1:9 -verbose > "$WORK/lcpencrypt-<file>.log" 2>&1 || true` (the notification fails by design); take `encryption_key` from the log (never echo the log), decode it with `base64 -d` into `lcpencrypt/sample.<ext>.key` (mode 600), and move the one new `.epub` or `.lcpdf` file to `lcpencrypt/sample.epub` or `lcpencrypt/sample.lcpdf`. A missing file or key is a `FAIL` with the log's last lines that hold no key (`grep -v encryption_key`).
   7. `docker run --rm --name tpp-interop-run --network none -v "$WORK":/work -v <repository>/.agents/scripts/interop:/scripts:ro tpp-interop-runtime python3 -I /scripts/openssl_check.py /work`.
   8. `LCP_INTEROP_DIR="$WORK" cargo test -p lcp-publication --test interop -- --ignored --exact decrypt_lcpencrypt_outputs` and `cargo test -p lcp-crypto --test interop_openssl -- --ignored --exact verify_openssl_material`.
   9. Summary: one line per check (ours → OpenSSL EPUB, ours → OpenSSL PDF, lcpencrypt → ours EPUB, lcpencrypt → ours PDF, chain → `openssl verify`, RSA ours → OpenSSL, RSA OpenSSL → ours), the `lcp-server` commit, the OpenSSL version in the container (`openssl version`), the date; written to `$WORK/result.md` and standard output; with `--record`, appended as a row to the results table of `docs/implementation/interoperability.md`. Exit 0 only when every check passed.
7. Run the script once with `--record` (Docker is available; build the image and `lcpencrypt` on first run, which needs the network). If a check fails, find whether our code or the sample is wrong by the specification: fix our code within this section's files and say so; otherwise report it with the script's output and do not mark it as passing.
8. `docs/implementation/interoperability.md`: what the script checks and how (steps above, in prose), what it proves and does not (profile, tool and version; no reading app), how to run it, and the results table with the recorded row.
9. `docs/testing.md`, `## Interoperability`: the script, its requirements (Docker, the clone outside the repository, network for the first build), that its tests are `#[ignore]`d and need `LCP_INTEROP_DIR`, and that nothing it writes is committed (record 0016).
10. AC8: run `cargo tree -p lcp-crypto -e normal`, `cargo tree -p lcp-publication -e normal` and `cargo tree -p lcp-test-support -e normal` and confirm no `tokio`, `async-std`, `hyper`, `axum`, `tower`, `reqwest`, `sqlx`, `diesel` or `rusqlite`; put the commands and the result in the report. Check with `cargo doc -p lcp-crypto -p lcp-publication -p lcp-test-support --no-deps` that rustdoc builds without warnings.
11. Reconcile `docs/crates/lcp-crypto.md`, `docs/crates/lcp-publication.md`, `docs/crates/lcp-publication-pdf.md` and `docs/crates/lcp-test-support.md` with the code (names, signatures, defaults); fill `## Detecting the format`; update `README.md`'s crate list and links. No link into `.tasks/`.

## Tests

New:
- `crates/lcp-publication/tests/inspect.rs`: `detects_formats`: a protected and an unprotected `epub3()` give `Inspection::Epub`; a protected PDF package gives `Inspection::Pdf`; `sample_pdf` bytes give `Unreadable { NotZip }`; a ZIP with neither file gives `UnsupportedPackage`; a `RawZip` with `../x` gives `Hostile { EntryName }`.
- `crates/lcp-publication/tests/interop.rs`, `crates/lcp-crypto/tests/interop_openssl.rs`: ignored, run by the script.

Run (affected only):
- `cargo test -p lcp-publication`
- `cargo test -p lcp-crypto`
- `cargo clippy -p lcp-publication --all-targets -- -D warnings` (after step 2)
- `.agents/scripts/interop-lcpencrypt.sh --record`

## Docs

- `docs/implementation/interoperability.md`: created, with the first recorded run.
- `docs/testing.md`: `## Interoperability`.
- `docs/crates/*.md` of this task, `README.md`: reconciled.

## Flags

Public crate API change (`lcp_publication::inspect`). Human-free, but runs Docker and needs the network for the first build of `lcpencrypt` and the runtime image; containers, image and volume are named `tpp-interop-*` and the script touches no other.

## Manual checks

None. Trying a protected publication in a reading app needs a licence (Phase 3) and a person.

## Notes

- Other projects' containers run on this machine: never use `docker rm` with a filter, `docker system prune`, or a name not starting with `tpp-interop-`.
- `lcpencrypt` may rewrite clear entries (the package document, for instance); the comparison of step 4 covers the entries it encrypted, and the report lists any clear entry it changed.
- The key files and logs in `$WORK` are throwaway, but the logs hold a Content Key: they are never printed, copied into the repository or the report.

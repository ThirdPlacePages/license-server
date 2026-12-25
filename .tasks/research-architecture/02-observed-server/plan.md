# 02: Observed server behaviour

After: -

## Goal
Run EDRLab's Go server outside the repository, drive it, check its output with tools it did not write, and record what it does.

## Acceptance criteria
- AC6: A Go server's behaviour is described in our own words under `docs/`, with how it was observed, including `lcpchecker` results for its licences and status documents. The repository holds no code or keys from the Go servers.
- The record settles, by experiment, the wire format of keys and encrypted resources and the canonical form the server signs.

## Specification
Read these to know what to probe; the document records behaviour and does not restate them.
- LCP §2, §3, §4.2, §5.3, §5.4, §6.3; LSD §2, §3.
- XML Encryption 1.1 §5.2 (the IV is encoded with and before the cipher text) and §5.2.1 (padding is N-1 arbitrary bytes and a final byte N, so it need not be PKCS#7): <https://www.w3.org/TR/xmlenc-core1/>.

## Files
Owns:
- `docs/implementation/observed-lcp-server.md`: create

Must not touch:
- every other file under `docs/`

## Steps
Keep your setup and probes as rerunnable scripts in `REFS/work/02-observed-server/`, so that another agent can resume from them.

1. Run `docker ps`. Containers that are already running belong to someone else: never stop, remove or reuse them. Name yours `tpp-obs-*`, publish ports on `127.0.0.1` only, and remove your containers, volumes and networks when done.
2. From `REFS/lcp-server`, read only `README.md`, `LICENSE`, `docs/`, `config-example.yaml`, `config/README.md`, `Dockerfile`, `compose.yaml`, `Makefile`, `go.mod` and `pkg/check/data/cacert-edrlab-test.pem`.
3. Build `lcpserver`, `lcpencrypt` and `lcpchecker` inside a container of the Go version the `Dockerfile` names, with the source mounted read-only and output in `REFS/work/02-observed-server/`. Use the default SQLite build, which needs CGO. `lcpencrypt` needs the system packages the `Dockerfile` installs. Do not run downloaded code outside a container.
4. If version 2.1.0 cannot be built or run without reading `.go` files, stop and report what failed. The orchestrating session asks the product owner how to proceed (AC6).
5. Configure through a file named by `LCPSERVER_CONFIG` (`docs/configuration.md`): SQLite file, profile `http://readium.org/lcp/basic-profile`, provider `https://provider.example`, a hint link, `renew_max_days: 40`, `renew_default_days: 7`. Point `status.fresh_license_link` at a small stub of yours that answers with the licence fetched from the provider API, so that `lcpchecker` checks the fresh licence too. If that cannot be made to work, use `http://mock` and record what is skipped. Use the test certificate and key in `REFS/lcp-server/config/` where they are. Serve the encrypted files over HTTP inside the container network so publication links resolve.
6. Write your own test publications with a script: an EPUB 3 (`mimetype`, `container.xml`, package document, navigation document, NCX, an image with the `cover-image` property, a second image, a stylesheet, two XHTML chapters) and a two-page PDF. No third-party content.
7. Encrypt both with `lcpencrypt`, notifying the server (`docs/encrypt.md`). Record which entries are encrypted and which left clear, the `encryption.xml` structure, whether resources are compressed before encryption (raw Deflate or zlib) and what the `Compression` element says, and the manifest and layout of the PDF package.
8. Generate, through the server's API (`docs/api.md`), a licence without dates and a loan with `start` and `end`, with `print` and `copy` rights and an encrypted user field. Record the request and the licence's members, date formats, links (`type`, `length`, `hash` and whether it is base64 or hex) and rights.
9. Check the wire format with `openssl` or Python, not with the server: user key as the SHA-256 of the passphrase (LCP §4.2); decrypt `key_check`, the content key, one EPUB resource, the PDF and the encrypted user field. Record where the IV is, the values of the padding bytes, and the order of compression and encryption.
10. Signature: remove `signature`, serialise with `json.dumps(doc, sort_keys=True, separators=(",", ":"), ensure_ascii=False)`, and verify `signature.value` with `openssl dgst -sha256 -verify` and the public key of `signature.certificate`. LCP §5.3 rule 2 says members are sorted at every level, but the specification's own example (§5.3.1) leaves the link objects in the order `rel`, `href`, `type`. If the sorted form does not verify, try the served member order, first for objects inside arrays, then everywhere, and record which verifies.
11. Probe the canonical form. Generate licences whose user name holds, in turn: `é`, an emoji, `<`, `>`, `&`, `"`, a backslash, a newline, a tab, U+2028, U+0001 and U+001F. For each, record how the served JSON escapes it and which serialisation verifies: plain as above; with `<`, `>`, `&` or U+2028 written as `\uXXXX`; with short escapes such as `\n`; or with `\uXXXX` escapes for control characters, in upper case and in lower case hex (§5.3 rule 5 asks for upper case, Python writes lower). Record a case that the server rejects.
12. Record the provider certificate's key type and size, issuer, validity and revocation list location (`openssl x509 -text`), the subject and validity of `pkg/check/data/cacert-edrlab-test.pem`, and whether the provider certificate chains to it.
13. Exercise the status document: before registration; return of a licence that no device registered (LSD §3.4); register, register again, register a second device; renew with and without `end` and beyond the maximum; return, then return again; revoke an unused licence and a used one; an expired loan. For each, record the HTTP status, `Content-Type`, problem body, status, events, `potential_rights`, timestamps and link templates. Repeat one failure with `Accept-Language: fr`.
14. After a renew and after a return, fetch a fresh licence (`docs/api.md`) and record what changed: `updated`, `rights.end`, and whether the new signature verifies.
15. Record the provider endpoints you used with their authentication, and which data about users and devices the server keeps (categories only, seen in the database).
16. Generate new licences and run `lcpchecker -verbose -level 4 -passphrase <passphrase>` on one with and one without dates. Record its findings and what it skips.
17. Record what the public build files say about how EDRLab's production library is linked (build tag, expected path, platforms). Never open, copy or inspect the library file or a certificate or key meant for production.
18. Write the document: environment (tag, commit, image, date); how to reproduce, as commands with placeholders for secrets; behaviour by area; `lcpchecker` results; findings, each as a heading `### OBS-<n>: <title>` with what the specification says and what the server does; and what was not observed (reading apps, production profiles, anything skipped). Cite specification sections, not matrix IDs: the matrix is written in parallel.

## Tests
New:
- None: documentation.

Run (affected only):
- Keep every passphrase, user key (hex), content key (base64 and hex) and API password you use, one per line with no empty line, in `REFS/work/02-observed-server/secrets.txt`. Then:

```bash
mkdir -p .test-logs
{ echo "--- secrets"; grep -rlFf /Users/db/dev/tpp_drm_refs/work/02-observed-server/secrets.txt docs
  echo "--- go source"; grep -rlE '^(func|package) ' docs
  echo "--- leftover containers"; docker ps -a --filter name=tpp-obs- --format '{{.Names}}'
  echo "exit $?"; } > .test-logs/02-observed-server-secrets.log 2>&1
```

The log holds the three headings, nothing under them, and `exit 0`.
- The check in `../doc-rules.md`.

## Docs
- `docs/implementation/observed-lcp-server.md`: new.

## Flags
None.

## Manual checks
None.

## Notes
- Observation only: a behaviour of this server is not a requirement, and agreement with it is not compatibility with any reading app.
- Steps 10 and 11 are the most valuable result of the task for later signing code. Do not skip a case silently.

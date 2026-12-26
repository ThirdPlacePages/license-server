# Review: interfaces

## 02-service-publications

Verdict: approve with minor suggestions. All live.

1. Should fix. `lcp-service/src/publications.rs:262`: every error of `Store::add_publication` removes the committed file, an ambiguous one too (connection lost or timeout after the commit), which leaves a row without its file. Remove it only on a definite refusal (`Conflict`, `Invalid`). Fixed in 3b77c44.
2. Should fix. `docs/crates/lcp-store.md:84`, `lcp-store/src/files.rs:7`: a crash between `commit` and the insert, or a failed removal, leaves a file without a row that nothing sweeps; the docs say an abort leaves files in `incoming/` only. State it. Fixed in 3b77c44.
3. Should fix. `publications.rs:264`, `files.rs:281`: the clean-up discards its errors silently. Make the discard deliberate and documented. Fixed in 3b77c44.
4. Should fix. `files.rs:164`: `probe` never hard-links, so on a filesystem without links, or with `incoming/` on another device, start-up and `/ready` pass and every upload fails. Probe through `commit`. Fixed in 3b77c44.
5. Should fix. `lcp-service/tests/publications.rs`: nothing tests that a caller that stops waiting leaves no file without its row (`add_survives_a_dropped_caller`). Fixed in 3b77c44.
6. Nit. `publications.rs:237`: `kind_of` runs after `commit`, so its failure would orphan the file. Compute the kind before. Fixed in 3b77c44.
7. Nit. `publications.rs:403`: a `Path` source that is a directory or a FIFO is opened as it is: 503, or a blocked permit. Require a regular file. Fixed in 3b77c44.
8. Nit. `publications.rs:477`, `files.rs:261`: the output is synced twice. Fixed in 3b77c44.
9. Nit. `lcp-service/src/service.rs:214`: blocking file calls on the async runtime at start-up. Fixed in 3b77c44.
10. Nit. `files.rs:213`: one stale `.part` that cannot be removed stops the server from starting. Skip it. Fixed in 3b77c44.

## 04-service-licences, 05-service-lifecycle

Verdict: approve with minor suggestions. All live.

1. Should fix (04). `lcp-service/src/licences.rs:239`: the licence is committed and only then signed; with no active credential valid now, the operator gets `signing unavailable` for a licence that exists, and a retry without `reference` issues a second one. Refuse before writing. Fixed in 3b77c44.
2. Should fix (04). `licences.rs:405`: a retired credential can sign a new licence when no active one covers now, against record 0025. Fixed in 3b77c44.
3. PO decision (04). `licences.rs:405`: an active step-2 credential beats a retired step-1 one, which changes a licence's bytes and breaks LCP-5.2.1-5 while the retired one would not. Decided: see progress.md. Fixed in 3b77c44.
4. Should fix (05). `lifecycle.rs:299`, `docs/crates/lcp-service.md:78`: after erasure a rendering naming the user can still be in memory (a racing render, or the CLI's own process), though never served. State only that; note the process limit in record 0023. Fixed in 3b77c44.
5. Nit (04). `licences.rs:256`: every issue writes the certificate fingerprint again, repeats included. Fixed in 3b77c44.
6. Nit (05). `lifecycle.rs:98`, `:166`: the time is taken before the read, so a document can derive its status before its own events. Fixed in 3b77c44.
7. Nit (05). `lifecycle.rs:345`: `rotate_keys` has no bound; two instances with different current keys would loop. Fixed in 3b77c44.
8. Should fix (05, test). `tests/maintenance.rs:214`: key rotation is not shown to keep the licence bytes. Fixed in 3b77c44.
9. Nit (04, test). `tests/rotation.rs:162`: active step 2 against retired step 1 is not covered. Fixed in 3b77c44.

## 06-api-reader

Verdict: approve with minor suggestions. All live.

1. Should fix. `lcp-api/src/reader.rs:172`: `ServeFile`'s error is `Infallible`, so its own 500, 416 and 412 answers have empty bodies, not problem documents (record 0026). Use `try_call` and map the statuses; keep `Content-Range` on 416. Fixed in 6f59b81.
2. Should fix. `serve.rs:331`: graceful shutdown waits without a bound, so the service may never be closed. Bound it. Fixed in 6f59b81.
3. Should fix (test). Nothing tests the request timeout or the panic answer. Fixed in 6f59b81.
4. Nit. `middleware.rs:37`: any method token is logged as sent. Log unknown ones as `other`. Fixed in 6f59b81.
5. Nit. `middleware.rs:122`: `len()` on every request, and unbounded growth between prunes. Fixed in 6f59b81.
6. Nit. `middleware.rs:115`: `trusted_proxies` takes exact addresses only. Rejected: exact addresses are documented; ranges are an addition for when a deployment needs them.
7. Nit. `reader.rs:145`: the 302 carries no `Cache-Control`. Fixed in 6f59b81.
8. PO decision. No CORS. Decided: none; record 0026 says it is deliberately absent (see progress.md). Fixed in 6f59b81.

## 01-service-config

Verdict: approve with minor suggestions. All live.

1. Nit. `lcp-service/src/config.rs:501`, `:542`: an error about a key or certificate file does not say which entry; `:548` reports an inverted validity as an unreadable certificate. Fixed in 3b77c44.
2. Nit. `config.rs:465`, `:569`: a FIFO given as certificate or configuration file blocks the start. Fixed in 3b77c44.
3. Nit. `config.rs:610`: an `LCP_SERVER_*` variable creates `[server]`, so `lcp` then asks for server settings. Fixed in 3b77c44.
4. Nit. `config.rs:944`: only identical listener addresses are refused; an unspecified address with the same port overlaps too. Fixed in 3b77c44.
5. Nit. `config.rs:984`: `request_timeout_seconds` has no real ceiling. Fixed in 3b77c44.

## 08-api-admin-publications

Verdict: approve with minor suggestions. All live.

1. Should fix. `lcp-api/src/admin/publications.rs:121`: a stalled upload holds a publication permit for ever, and the wait for a permit has no bound. Fixed in 6f59b81.
2. Should fix (test). Nothing uploads more than the 64 KiB JSON body limit. Fixed in 6f59b81.
3. Nit. `publications.rs:243`: a malformed id becomes 404 by matching the store's field name. Rejected: the tests pin the 404, so a rename of the field cannot pass unnoticed.
4. Nit. `publications.rs:163`, `:234`: query parameters of the `{id}` routes are ignored, against record 0027. Fixed in 6f59b81.
5. Nit. `publications.rs:95`: `Location` repeats the prefix constant. Fixed in 6f59b81.
6. Nit. `publications.rs:57`: a repeated `reference` is found after the whole upload. Fixed in 6f59b81.
7. Nit. `openapi.rs:43`: `json()` ends without a newline and two callers add one. Fixed in 6f59b81.
8. Should fix. `tests/openapi.rs:10`: only the publication routes are checked for security and problem answers (also 09.2). Fixed in 6f59b81.

## 09-api-admin-licences

Verdict: request changes.

1. Should fix. `lcp-api/src/admin/licences.rs:802`: a renew body without a `Content-Type` is ignored, and `docs/crates/lcp-api.md:133` documents it. Fixed in 6f59b81.
2. Should fix (test). As 08.8. Fixed in 6f59b81.
3. PO decision. A repeated Issue ignores every member but the publication and `user.id`. Record 0015 already decides this: keep it, and say in record 0027, the docs and the OpenAPI description that the other members are ignored. Kept, as record 0015 decides; documented in 6f59b81.
4. Nit. `licences.rs:835`, `:856`, `:876`, `:897`: bodies of return, revoke, cancel and erase, and unknown query parameters of `{id}` routes, are accepted and dropped. Fixed in 6f59b81.
5. Nit. `licences.rs:233`, `:357`: the statuses are not enumerated in OpenAPI. Fixed in 6f59b81.
6. Nit. `licences.rs:74`: the request bytes holding the User Key are not zeroised. Fixed in 6f59b81.
7. Nit. `docs/crates/lcp-api.md:125`: rows leave out 413 and 503. Fixed in 6f59b81.
8. Nit. `lcp-service/src/error.rs:211`: "not after the current end" is wrong for the one-hour minimum. Fixed in 3b77c44.

## 10-interop-server, 11-local-setup

Verdict: approve with minor suggestions. All live.

1. Should fix (10). `.agents/scripts/interop-server.sh:100`: a failing step exits with the command's status (101, 125), not the promised 1. Fixed in 92624b1.
2. Should fix (10). `interop-server.sh:109`: a failed image build exits 2, "not run". Fixed in 92624b1.
3. Should fix (10). `interop/server_report.py:81`: an unmatched `info` line of `lcpchecker` is dropped; report it as `INFO`. Fixed in 92624b1.
4. Nit (10). `interop-server.sh:203`: the log check leaves out the User Key and the passphrase. Fixed in 92624b1.
5. Nit (10). `interop-server.sh:204`: `python3` is used on the host and not listed. Fixed in 92624b1.
6. Nit (10). `interop-server.sh:118`: the build container sees the repository's `.dev/`. Fixed in 92624b1.
7. Should fix (11). `.agents/scripts/dev-setup.sh:46`: `--down` removes the PostgreSQL container of another checkout. Fixed in 92624b1.
8. Nit (11). `dev-setup.sh:125`: a checkout path with special characters breaks the SQLite URL. Fixed in 92624b1.
9. Nit (11). `docs/crates/lcp-api.md`: states the ignored renew body as designed; goes with the fix of 09.1. Fixed in 6f59b81.

## 03-cli-offline

Verdict: approve with minor suggestions. All live.

1. Should fix. `lcp-cli/src/offline.rs:155`: a failed removal is reported as a failed write, of "the output" even when the key file is left. Fixed in c8aa67f.
2. Should fix. `lcp-cli/src/keys.rs:109`, `lcp-api/src/serve.rs:429`: the text of `ConfigWarning` is written twice and differs. Give `ConfigWarning` a `Display` in `lcp-service`. Fixed in c8aa67f.
3. Nit. `offline.rs:53`, `:144`: neither the output nor the key file is synced, and a failed summary write leaves both files with exit 1. Fixed in c8aa67f.
4. Nit. `keys.rs:49`: a truncated hex User Key is reported as bad Base64. Fixed in c8aa67f.
5. Nit. `offline.rs:47`: `--title` on an EPUB is silently ignored. Fixed in c8aa67f.
6. Nit. `offline.rs:204`, `:449`: `--cover`, `--root`, `--intermediate` and `--crl` are read without a bound. Fixed in c8aa67f.
7. Nit. `lcp-cli/src/lib.rs:11`: a crate-wide test allow (the other library crates have the same line). Rejected: every library crate has the same line; a change belongs to all of them.
8. Nit (test). `inspect` of a hostile ZIP is barely tested. Fixed in c8aa67f.
9. Nit. `offline.rs:252`: a document is parsed twice. Rejected: `lcp-protocol` parses from bytes only, and a document is at most 1 MiB.
10. Nit. `output.rs:16`: U+200E, U+200F and U+061C are not escaped. Fixed in c8aa67f.

## 07-cli-admin

Verdict: approve with minor suggestions. All live.

1. Should fix. `lcp-cli/src/admin.rs:56`: every "cannot open" of SQLite is reported as a missing file, and the cause is dropped. Fixed in c8aa67f.
2. Should fix. `admin.rs:105`, `lcp-service/src/error.rs:57`: a failed service call loses its cause, so the operator cannot tell why. Keep the source in `Internal` and `Unavailable` without changing their text. Fixed in c8aa67f.
3. Should fix (docs). `docs/crates/lcp-cli.md:146`: "removable kek" covers the live database only; backups still need the key. Fixed in c8aa67f.
4. Nit. `admin.rs:471`: the `--out` licence file is not restricted to its owner. Fixed in c8aa67f.
5. Nit. `admin.rs:651`: clear and absent user fields read alike. Fixed in c8aa67f.
6. Nit. `admin.rs:297`, `:333`, `:609`: free text in `k=v` lines is not quoted. Fixed in c8aa67f.
7. Nit. `admin.rs:328`: `license status` mixes JSON and device lines on standard output. Fixed in c8aa67f.
8. Nit. `admin.rs:503`: a failed removal is reported as a failed write. Fixed in c8aa67f.
9. Nit. `admin.rs:154`: a catch-all arm hides a missing command. Fixed in c8aa67f.
10. Nit (docs). `docs/crates/lcp-cli.md:49`: shell history and user id arguments are not mentioned. Fixed in c8aa67f.

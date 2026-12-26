# lcp-api

The LCP server's HTTP API: the reader-facing routes of LCP and LSD on one listener, the admin API on another.

## Purpose and boundary

- A thin app: each handler takes the request's path segment and raw query, calls one method of `lcp-service`, and formats what it returns. The rules are the service's; this crate holds the HTTP framework (`axum`), the middleware and the logs.
- `lcp_api::serve::run(profiles)` runs the binary with the encryption profiles it registers ([record 0009](../decisions/0009-crate-set-and-production-profile-plugin.md)). The `lcp-api` binary of this repository registers the basic profile, which is for testing only.
- No background task: the rate limiter is pruned by requests.

## The binary

```text
lcp-api [--config <FILE>]
lcp-api openapi
```

- The configuration is the file given, else `LCP_CONFIG`, with the `LCP_` variables over it ([configuration](../operations/configuration.md)). The `[server]` table is required.
- `openapi` prints the OpenAPI document of the admin API.
- Every failure to start ends the process with code 1 and one line `lcp-api: <message>` on standard error, naming the setting or the listener, never a value or a secret: the refusals of the configuration, of the key files, of the service's start (the basic profile without `allow_test_profile`, an unmigrated database, a storage directory that cannot be used), and an address that cannot be listened on.
- `SIGINT` and `SIGTERM` stop both listeners, let the requests in flight finish and close the database.

## Library

`lcp_api::serve`:

- `run(Profiles) -> ExitCode`: the binary.
- `Server::bind(&Config, Profiles)`: opens the service and binds both listeners; `reader_address()` and `admin_address()` give the bound addresses; `run(shutdown)` serves until the future completes.
- `reader_router(Service, &ApiSettings)` and `admin_router(Service, &ApiSettings)`: the routers with their middleware, for tests and for an embedding application. They need `ConnectInfo<SocketAddr>` (`into_make_service_with_connect_info`, or `MockConnectInfo` in tests).
- `init_logging(&LogSettings)`, `log_targets(LogLevel)`, `log_start(&Config, &Readiness)`: the logs below.
- `ServeError`: why the server did not start or stopped.

`lcp_api::openapi::json()` is the OpenAPI document.

## Listeners

- The reader listener at `server.reader_address` serves the reader routes and `/health`. No admin route exists there.
- The admin listener at `server.admin_address`, loopback by default, serves `/health`, `/ready` and the admin API ([record 0015](../decisions/0015-api-access-and-privacy.md)).
- HTTP/1.1 only, without TLS: put a reverse proxy in front of both ([behind a reverse proxy](../operations/configuration.md#behind-a-reverse-proxy)).

## Reader routes

[Record 0026](../decisions/0026-reader-facing-http.md) settles each answer. Every failure is `application/problem+json`; the Status Document, the licence and problems carry `Cache-Control: no-store`.

| Route | Success | Failures |
| --- | --- | --- |
| `GET /lsd/{license_id}` | `200`, the Status Document as `application/vnd.readium.license.status.v1.0+json` | `404 about:blank` for an unknown or malformed id |
| `POST /lsd/{license_id}/register?id=&name=` | `200`, the Status Document | `404 registration`; `400 registration` for a query that breaks a rule, a licence that is not `ready` or `active`, or a device over the cap |
| `PUT /lsd/{license_id}/renew?end=&id=&name=` | `200`, the Status Document | `404 renew`; `400 renew`; `403 renew/date` |
| `PUT /lsd/{license_id}/return?id=&name=` | `200`, the Status Document | `404 return`; `400 return`; `403 return/already` or `return/expired` |
| `GET /licenses/{license_id}` | `200`, the licence as `application/vnd.readium.lcp.license.v1.0+json`, signed now | `404 about:blank`; `503 server` when no credential covers it |
| `GET /publications/{publication_id}` | `200` with the record's media type, `Content-Length`, `HEAD`, `Range` (`206`); or `302` to the operator's storage | `404 about:blank` |
| `GET /health` | `200 {"status":"ok"}` | |

On every reader route:

- `405 about:blank` with `Allow` for another method; `404 about:blank` for a path that names no route.
- `414 about:blank` for a query over 8 KiB; `413 about:blank` for a body over 4 KiB, declared or not. A body is never parsed.
- `429 about:blank` with `Retry-After` over the client's rate, `/health` excepted.
- `503 server` for an answer not ready within `server.request_timeout_seconds`, or a database that cannot be reached; `500 server` for any other failure, a panic included.

## Health and readiness

`GET /ready`, on the admin listener only: `200` when the database answers, files can be written and an active credential has not expired, else `503`.

```json
{"status":"ready","database":"ok","files":"ok","credentials":[{"certificate_sha256":"<hex>","not_after":"2027-12-26T10:00:00Z","days_left":364}]}
```

## Middleware

Reader router, from the outside in: the request log, the panic answer, the rate limit, the size limits, the request timeout, then the route. Admin router: the request log and the panic answer.

## Logging

- Lines go to standard error without ANSI escapes, as text or one JSON object a line (`log.format`). `lcp_api` logs at `log.level`; other crates log warnings and errors only, and the database driver nothing, as it can log the parameters of the database URL.
- One line per request: `method`, `route` (the template, such as `/lsd/{license_id}`, or `unmatched`), `status` and `duration_ms`.
- At the start: both addresses, each [warning](../operations/configuration.md#warnings), the current key-encryption key ID and the retired ones, and each active credential's fingerprint, `not_after` and `days_left`.
- A warning when a licence is signed by a credential valid only at its `updated` time ([record 0010](../decisions/0010-canonical-form-and-signing.md), step 2), and an information line when a retired credential signs it ([record 0025](../decisions/0025-retired-signing-credentials.md)), each with the record `version` and `certificate_sha256`.
- Never a licence id, a path, a query, a header, a body, a key, a token, the database URL or a reader's data.

## Admin API

[Record 0027](../decisions/0027-admin-api-contract.md) is the contract; `crates/lcp-api/openapi.json` describes it in OpenAPI 3.1.

- Authentication: everything under `/admin/v1` needs `Authorization: Bearer <token>` ([record 0015](../decisions/0015-api-access-and-privacy.md)); the server hashes the token and compares it in constant time with each `server.admin_token_sha256`. Any other request is `401 unauthorized` with `WWW-Authenticate: Bearer`, one body for every case, before its body is read. `/health` and `/ready` need no token.
- Middleware of the admin router, from the outside in: the request log, the panic answer, then for `/admin/v1` the token check and the 64 KiB limit of JSON bodies. The upload reads its own body, bounded by the publication limit.
- Problems: `application/problem+json` with `type` under `https://lcp-server.invalid/problems/`: `validation` (400, with `errors: [{field, reason}]`), `unauthorized` (401), `not-found` (404), `conflict` (409), `body-too-large` and `publication-too-large` (413), `publication-rejected` (422), `internal` (500), `unavailable` (503). A detail names a field, a reason or a limit, never a value sent. A path under `/admin/v1` that names no route is `404 not-found`; elsewhere `404 about:blank`; another method `405 about:blank` with `Allow`.

### Publications

| Route | Success | Failures |
| --- | --- | --- |
| `POST /admin/v1/publications?reference=&title=&filename=` | `201`, `Location`, the publication with `encryption` | `400`, `409` for a repeated `reference`, `413`, `422`, `503` |
| `GET /admin/v1/publications/{id}` | `200`, the publication | `404` |
| `GET /admin/v1/publications?after=&limit=` or `?reference=` | `200`, `{items, next}` | `400` |
| `POST /admin/v1/publications/{id}/withdraw` | `200`, the publication; again, unchanged | `404` |

- The body of an upload is the EPUB or PDF file; its format comes from its first bytes, whatever the `Content-Type`. A `Content-Length` over `publication_limits.max_input_bytes` is refused before reading, and a body without one once it passes the limit; the partial file is removed.
- A publication is `{id, reference, kind, title, media_type, size, sha256, created_at, withdrawn_at}`, plus `encryption` (`encrypted_resources`, `clear_resources`, `unlisted_clear_resources`, `number_of_pages`) in the answer to an upload.
- `limit` is 1 to 500, 100 by default; `next` is the last id of a full page.
- A PDF cover is given only with `lcp publication add --cover`.
- A crafted PDF can abort the process ([record 0018](../decisions/0018-publication-processing-details.md)): run the server under a supervisor and add PDFs from untrusted sources with `lcp publication add` ([supervision and PDF uploads](../operations/configuration.md#supervision-and-pdf-uploads)).

```sh
curl --fail-with-body -H "Authorization: Bearer $(cat admin-token)" \
  --data-binary @book.epub "http://127.0.0.1:8081/admin/v1/publications?reference=isbn-978"
```

### OpenAPI

`lcp-api openapi` prints the document, generated from the route declarations. `.agents/scripts/regen-openapi.sh` rewrites the committed snapshot; `tests/openapi.rs` fails while the snapshot differs from the server, and checks that every operation names the `bearer` security and the problem schema.

Tests: `tests/admin_publications.rs`, on both engines, covers the token refusals, upload, get, list, paging and withdraw, the `413` with and without `Content-Length`, hostile ZIPs and text refused `422`, a repeated reference `409`, unknown and malformed ids `404`, and malformed queries refused without echoing them.

### Licences

Filled when built.

## Tests

- `tests/reader.rs`: the flow of a reading app on both engines (status, register, renew, fresh licence against the schemas and verified against the test root, return), the publication download and redirect, problems for wrong methods, unknown ids and unknown routes, and no admin route on the reader listener.
- `tests/logs.rs`: the logs of that flow hold the route templates and no licence id, device value, query or user data. A binary of its own, as the captured logger is the thread's.
- `tests/limits.rs`: `414`, `413` with and without `Content-Length`, the rate limit per address, IPv4-mapped and IPv6 /64 keys, and `X-Forwarded-For` only from a trusted proxy. The unit tests of `middleware.rs` check the forwarding rule, the keys, the pruning interval and that no header bytes panic.
- `tests/listeners.rs`: both listeners over TCP, a `405` with `Allow`, a chunked body refused with `413`, the shutdown.
- `tests/start.rs`: the binary's start-up refusals and that standard error holds no key or database password.

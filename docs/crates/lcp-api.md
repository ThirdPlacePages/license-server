# lcp-api

The LCP server's HTTP API: the reader-facing routes of LCP and LSD on one listener, the admin API on another.

## Purpose and boundary

- A thin app: each handler parses the request, calls one method of `lcp-service`, and formats what it returns. The rules are the service's; this crate holds the HTTP framework (`axum`), the middleware and the logs.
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
- `SIGINT` and `SIGTERM` stop both listeners, let the requests in flight finish for at most `server.request_timeout_seconds`, then close the database; connections still open then end with the process, after a warning.

## Library

`lcp_api::serve`:

- `run(Profiles) -> ExitCode`: the binary.
- `Server::bind(&Config, Profiles)`: opens the service and binds both listeners; `reader_address()` and `admin_address()` give the bound addresses; `run(shutdown)` serves until the future completes, then waits for the requests in flight at most the request timeout and closes the service.
- `reader_router(Service, &ApiSettings)` and `admin_router(Service, &ApiSettings)`: the routers with their middleware, for tests and for an embedding application. They need `ConnectInfo<SocketAddr>` (`into_make_service_with_connect_info`, or `MockConnectInfo` in tests).
- `init_logging(&LogSettings)`, `log_targets(LogLevel)`, `log_start(&Config, &Readiness)`: the logs below.
- `ServeError`: why the server did not start or stopped.

`lcp_api::openapi::document()` is the OpenAPI document of the admin API, `json()` the same as pretty JSON without a final newline; `lcp-api openapi` and the committed snapshot add one.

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
| `GET /licenses/{license_id}` | `200`, the licence in its current state, signed, as `application/vnd.readium.lcp.license.v1.0+json` | `404 about:blank`; `503 server` when no credential covers it |
| `GET /publications/{publication_id}` | `200` with the record's media type, `Content-Length`, `HEAD`, `Range` (`206`), conditional requests (`304`); or `302` to the operator's storage, with `Cache-Control: no-store` | `404 about:blank`; `416 about:blank` with `Content-Range` for a range past the end; `412 about:blank` for a failed `If-Match` or `If-Unmodified-Since`; `500 server` for a stored file that is missing |
| `GET /health` | `200 {"status":"ok"}` | |

On every reader route:

- `405 about:blank` with `Allow` for another method; `404 about:blank` for a path that names no route.
- `414 about:blank` for a query over 8 KiB; `413 about:blank` for a body over 4 KiB, declared or not. A body is never parsed.
- `429 about:blank` with `Retry-After` over the client's rate, `/health` excepted.
- `503 server` for an answer not ready within `server.request_timeout_seconds`, or a database that cannot be reached; `500 server` for any other failure, a panic included.
- No CORS header and no preflight answer: the reading apps are native ([record 0026](../decisions/0026-reader-facing-http.md)).

## Health and readiness

`GET /ready`, on the admin listener only: `200` when the database answers, files can be written and an active credential has not expired, else `503`.

```json
{"status":"ready","database":"ok","files":"ok","credentials":[{"certificate_sha256":"<hex>","not_after":"2027-12-26T10:00:00Z","days_left":364}]}
```

## Middleware

Reader router, from the outside in: the request log, the panic answer, the rate limit, the size limits, the request timeout, then the route. Admin router: the request log and the panic answer.

## Logging

- Lines go to standard error without ANSI escapes, as text or one JSON object a line (`log.format`). `lcp_api` logs at `log.level`; other crates log warnings and errors only, and the database driver nothing, as it can log the parameters of the database URL.
- One line per request: `method` (`other` for a method that is not of RFC 9110 or `PATCH`), `route` (the template, such as `/lsd/{license_id}`, or `unmatched`), `status` and `duration_ms`.
- At the start: both addresses, each [warning](../operations/configuration.md#warnings), the current key-encryption key ID and the retired ones, and each active credential's fingerprint, `not_after` and `days_left`.
- A warning when a licence is signed by a credential valid only at its `updated` time ([record 0010](../decisions/0010-canonical-form-and-signing.md), step 2), and an information line when a retired credential signs it ([record 0025](../decisions/0025-retired-signing-credentials.md)), each with the record `version` and `certificate_sha256`.
- Never a licence id, a path, a query, a header, a body, a key, a token, the database URL or a reader's data.

## Admin API

[Record 0027](../decisions/0027-admin-api-contract.md) is the contract; `crates/lcp-api/openapi.json` describes it in OpenAPI 3.1.

- Authentication: everything under `/admin/v1` needs `Authorization: Bearer <token>` ([record 0015](../decisions/0015-api-access-and-privacy.md)); the server hashes the token and compares it in constant time with each `server.admin_token_sha256`. Any other request is `401 unauthorized` with `WWW-Authenticate: Bearer`, one body for every case, before its body is read. `/health` and `/ready` need no token.
- Middleware of the admin router, from the outside in: the request log, the panic answer, then for `/admin/v1` the token check. JSON bodies are read up to 64 KiB into a buffer zeroised once parsed; the upload reads its own body, bounded by the publication limit.
- A route that takes no query refuses any parameter with `400` ("malformed query"); `withdraw`, `return`, `revoke`, `cancel` and `erase` refuse a non-empty body with `400` on `body`, `413 body-too-large` over 64 KiB.
- Problems: `application/problem+json` with `type` under `https://lcp-server.invalid/problems/`: `validation` (400, with `errors: [{field, reason}]`), `unauthorized` (401), `not-found` (404), `conflict` (409), `body-too-large` and `publication-too-large` (413), `publication-rejected` (422), `internal` (500), `unavailable` (503). A detail names a field, a reason or a limit, never a value sent. A path under `/admin/v1` that names no route is `404 not-found`; elsewhere `404 about:blank`; another method `405 about:blank` with `Allow`.

### Publications

| Route | Success | Failures |
| --- | --- | --- |
| `POST /admin/v1/publications?reference=&title=&filename=` | `201`, `Location`, the publication with `encryption` | `400`, `409` for a repeated `reference`, `413`, `422`, `500`, `503` |
| `GET /admin/v1/publications/{id}` | `200`, the publication | `400` for a query, `404`, `500`, `503` |
| `GET /admin/v1/publications?after=&limit=` or `?reference=` | `200`, `{items, next}` | `400`, `500`, `503` |
| `POST /admin/v1/publications/{id}/withdraw` | `200`, the publication; again, unchanged | `400` for a query or a body, `404`, `413`, `500`, `503` |

- The body of an upload is the EPUB or PDF file; its format comes from its first bytes, whatever the `Content-Type`. A `Content-Length` over `publication_limits.max_input_bytes` is refused before reading, and a body without one once it passes the limit; the partial file is removed. A `reference` that another publication has is `409` before the body is read. An upload waits at most `server.request_timeout_seconds` for one of the `service.max_concurrent_publications` permits (else `503`), and a body that sends nothing for that long is `400` on `body`; the permit and the partial file are released.
- A publication is `{id, reference, kind, title, media_type, size, sha256, created_at, withdrawn_at}`, plus `encryption` (`encrypted_resources`, `clear_resources`, `unlisted_clear_resources`, `number_of_pages`) in the answer to an upload.
- `limit` is 1 to 500, 100 by default; `next` is the last id of a full page.
- A PDF cover is given only with `lcp publication add --cover`.
- A crafted PDF can abort the process ([record 0018](../decisions/0018-publication-processing-details.md)): run the server under a supervisor and add PDFs from untrusted sources with `lcp publication add` ([supervision and PDF uploads](../operations/configuration.md#supervision-and-pdf-uploads)).

```sh
curl --fail-with-body -H "Authorization: Bearer $(cat admin-token)" \
  --data-binary @book.epub "http://127.0.0.1:8081/admin/v1/publications?reference=isbn-978"
```

### OpenAPI

`lcp-api openapi` prints the document, generated from the route declarations. `.agents/scripts/regen-openapi.sh` rewrites the committed snapshot; `tests/openapi.rs` fails while the snapshot differs from the server, checks that every admin route and method is listed, that each names the `bearer` security and the problem schema, and that the licence statuses are enumerated.

Tests: `tests/admin_publications.rs`, on both engines, covers the token refusals, upload, get, list, paging and withdraw, the `413` with and without `Content-Length`, hostile ZIPs and text refused `422`, a repeated reference `409` before the body is read, an EPUB over 64 KiB, a stalled upload dropped with its permit and file, queries and bodies refused on the `{id}` routes, unknown and malformed ids `404`, and malformed queries refused without echoing them.

### Licences

| Route | Success | Failures |
| --- | --- | --- |
| `POST /admin/v1/licenses` | `201`, or `200` for a matching repeat of `reference`; the License Document, `Location` | `400`, `404` for an unknown publication, `409` for a withdrawn publication or a `reference` of another licence, `413`, `500`, `503` |
| `GET /admin/v1/licenses/{id}` | `200`, the licence | `400` for a query, `404`, `500`, `503` |
| `GET /admin/v1/licenses?user=&publication=&status=&after=&limit=` or `?reference=` | `200`, `{items, next}` | `400`, `500`, `503` |
| `GET /admin/v1/licenses/{id}/document` | `200`, the License Document of its current state | `400` for a query, `404`, `500`, `503` |
| `GET /admin/v1/licenses/{id}/status` | `200`, `{status_document, devices: [{id, name, first_registered}]}` | `400` for a query, `404`, `500`, `503` |
| `POST /admin/v1/licenses/{id}/renew` | `200`, the licence | `400` for a query, a body or an `end` refused, `404`, `409`, `413`, `500`, `503` |
| `POST /admin/v1/licenses/{id}/return` | `200`, the licence | `400` for a query or a body, `404`, `409`, `413`, `500`, `503` |
| `POST /admin/v1/licenses/{id}/revoke` | `200`, the licence; again, unchanged | `400` for a query or a body, `404`, `409`, `413`, `500`, `503` |
| `POST /admin/v1/licenses/{id}/cancel` | `200`, the licence | `400` for a query or a body, `404`, `409`, `413`, `500`, `503` |
| `POST /admin/v1/users/{id}/erase` | `200`, `{licences, devices, events, wal_pending}` | `400` for the id, a query or a body, `413`, `500`, `503` |

- An Issue request is JSON: `{publication_id, kind, user_key, text_hint, hint_url, user, rights?, renewal?, reference?}`. `kind` is `purchase` or `loan`; a loan needs `rights.end`. `user_key` is the User Key, 32 bytes as 64 hexadecimal digits or padded Base64; anything else is `400` on `user_key`. `user` is `{id?, name?, email?, clear?}`: `name` and `email` are encrypted unless `clear` lists them, and `clear` may list only fields given. `rights` is `{print?, copy?, start?, end?}`, dates in RFC 3339. `renewal` is `{max_end, period_days}`, `period_days` 1 to 36 500, required for a loan and refused for a purchase. Unknown members, a body that is not JSON or whose `Content-Type` is not `application/json` or a `+json` type, and a value with a control character, U+2028 or U+2029 are `400`; a body over 64 KiB is `413 body-too-large`.
- A repeat of `reference` with the same `publication_id` and `user.id` answers the existing licence with `200`, and every other member of the repeated request is ignored ([record 0015](../decisions/0015-api-access-and-privacy.md)); with another publication or user it is `409`.
- The answer to Issue and to `document` is the License Document as `application/vnd.readium.lcp.license.v1.0+json`, the bytes a reading app gets. A licence is `{id, publication_id, reference?, kind, status, issued, updated?, status_updated, ended_at?, rights, renewal?, user: {id?, name?, email?, encrypted}, devices?, certificate_sha256?, version}`: `status` is the status now, `expired` derived; `name` and `email` appear only when in clear; list items leave out `devices` and `certificate_sha256`.
- `renew` takes an empty body, `null`, or `{end?, beyond_maximum?}`: without `end` the loan's period is added; with `beyond_maximum` the end may pass the maximum, which rises to it. A non-empty body is read as JSON when its `Content-Type` is `application/json`, a `+json` type or absent, and refused `400` ("the body is not JSON") with any other type; an empty body renews by the period whatever its type. An `end` the renewal rule refuses is `400` on `end`.
- A transition the licence's status forbids is `409 conflict`; when an LSD rule refuses it, the detail names the LSD failure type, such as `http://readium.org/license-status-document/error/return/already`. Revoking a revoked licence changes nothing.
- `status` and `user` filter on the status now and on `user.id`; `reference` is alone, and the page holds the licence that has it, or none.
- Erasure removes the user's devices and events from every licence of the user and clears `user.id`, `user.name` and `user.email` ([record 0023](../decisions/0023-purge-and-erasure.md)). An empty id, one over the limit or one with a control character is `400`.
- No body of these routes is logged, and neither is the licence id. A licence signed by a retired credential, or by one valid only at its `updated` time, is logged with its version and certificate fingerprint.

The request holds the User Key, so keep it in a file, never on the command line:

```sh
cat > request.json <<'JSON'
{"publication_id": "PUBLICATION-ID", "kind": "loan", "user_key": "USER-KEY-IN-HEX",
 "text_hint": "Your library card PIN", "hint_url": "https://provider.example/hint/{license_id}",
 "user": {"id": "reader-17", "email": "reader@example.org"},
 "rights": {"print": 10, "copy": 2000, "end": "2027-02-01T00:00:00Z"},
 "renewal": {"max_end": "2027-04-01T00:00:00Z", "period_days": 14},
 "reference": "order-4711"}
JSON
chmod 600 request.json
curl --fail-with-body -H "Authorization: Bearer $(cat admin-token)" \
  -H "Content-Type: application/json" --data @request.json \
  http://127.0.0.1:8081/admin/v1/licenses > licence.lcpl
```

Tests: `tests/admin_licences.rs`, on both engines, covers Issue and its repeat, the conflicts, a name left in clear, the User Key and shape refusals, `413`, reads by id, reference, user, publication and status with paging, the document and the status after a registration, the transitions and their codes, renew bodies with and without `Content-Type`, queries and bodies refused where a route takes none, erasure, and unknown and malformed ids `404`. `tests/full_flow.rs` runs the whole flow with only HTTP calls on both listeners (upload, issue, status, register, renew, fresh licence verified, the publication's `hash` and `length`, return, the refusals after it); `tests/full_flow_logs.rs`, a binary of its own, runs it with the start-up log and finds in the logs the route templates and none of the licence id, Content Key, User Key, passphrase, token, user data, device values or queries. The shared flow is `tests/http_flow/mod.rs`.

## Tests

- `tests/reader.rs`: the flow of a reading app on both engines (status, register, renew, fresh licence against the schemas and verified against the test root, return), the publication download (ranges, `416` and `412` problems) and redirect, problems for wrong methods, unknown ids and unknown routes, and no admin route on the reader listener.
- `tests/logs.rs`: the logs of that flow hold the route templates and no licence id, device value, query or user data. A binary of its own, as the captured logger is the thread's.
- `tests/limits.rs`: `414`, `413` with and without `Content-Length`, the rate limit per address, IPv4-mapped and IPv6 /64 keys, and `X-Forwarded-For` only from a trusted proxy. The unit tests of `middleware.rs` check the forwarding rule, the keys, the pruning interval and the prune far over the threshold, that no header bytes panic, the `503` of the request timeout, the `500` of a panic without its message, and `other` for an unknown method.
- `tests/listeners.rs`: both listeners over TCP, a `405` with `Allow`, a chunked body refused with `413`, the shutdown, and its bound with a connection that never finishes its request.
- `tests/start.rs`: the binary's start-up refusals and that standard error holds no key or database password.

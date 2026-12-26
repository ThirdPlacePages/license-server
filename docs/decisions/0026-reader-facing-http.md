# 0026: Reader-facing HTTP

- Status: Accepted
- Date: 2026-12-26

## Context

LSD fixes the interactions of reading apps and their media types, and records [0014](0014-status-lifecycle.md) and [0015](0015-api-access-and-privacy.md) fix their answers, their limits and who may reach them. They leave to the server how it answers a wrong method, what it caches, how it counts a client for the rate limit, how it serves a publication, where its health and readiness answer, and what it leaves to the reverse proxy. Decided during an unsupervised run in which the product owner role was delegated to the agent; no decision here was taken by the product owner.

Documents that bear on it:

- [LSD analysis](../specifications/lsd-analysis.md): What these apps need, Hostile input, Personal data.
- [Record 0010](0010-canonical-form-and-signing.md): `503` when no credential can sign, the warning of step 2, and the days to expiry.
- [Record 0014](0014-status-lifecycle.md), Requests (OD-70), and [record 0015](0015-api-access-and-privacy.md), Reader-facing access.
- [Record 0024](0024-service-configuration.md): the settings and their defaults.
- [Record 0025](0025-retired-signing-credentials.md): retired signing credentials.

## Decision

### Routes

| Method | Path | Answer |
| --- | --- | --- |
| `GET` | `/lsd/{license_id}` | The Status Document, without authentication (LSD §2.1, LSD-2.1-4) |
| `POST` | `/lsd/{license_id}/register` | Register, query `{?id,name}` (LSD §3.3) |
| `PUT` | `/lsd/{license_id}/renew` | Renew, query `{?end,id,name}` (LSD §3.5) |
| `PUT` | `/lsd/{license_id}/return` | Return, query `{?id,name}` (LSD §3.4) |
| `GET` | `/licenses/{license_id}` | The fresh licence, without authentication (LSD-2.5-8, LSD-2.5-10; record 0015, ARCH-6) |
| `GET` | `/publications/{publication_id}` | The protected publication (LCP-3.5-12; record 0015, ARCH-7) |
| `GET` | `/health` | `200 {"status":"ok"}` |

These are the templates of the links the server writes, so a reading app follows them as given. An interaction succeeds with `200` and the updated Status Document (LSD §3.3 to §3.5). `GET` routes also answer `HEAD`.

### Media types and caching

- The Status Document is served as `application/vnd.readium.license.status.v1.0+json` (LSD-2.1-7), the licence as `application/vnd.readium.lcp.license.v1.0+json` (LCP-3.2-4), whatever the `Accept` header: the apps of the LSD analysis send none that would select another.
- A publication is served with the media type of its record: `application/epub+zip`, or `application/pdf+lcp` (LCP for PDF, Revision 2).
- The Status Document, the licence and every problem carry `Cache-Control: no-store`: each reflects the licence's state now, and an interaction changes it.

### Problems

- Every failure is `application/problem+json` (LSD-3.1-1, LSD-3.1-2, RFC 9457): Thorium reads a problem body only with that type (LSD analysis). Its type, title and status are those of record 0014, or `about:blank` with the reason phrase of the status.
- A path that names no route is `404 about:blank`. A path segment that is not UTF-8 names nothing, and is a `404` too.
- A route asked with another method is `405 about:blank` with the `Allow` header of the methods it takes, and changes nothing (record 0014, OD-70).
- A database that cannot be reached, or no credential that can sign the licence, is `503` with the LSD `server` problem (record 0010); any other failure is `500` with it. A panic is answered as such a `500`, and its message is dropped.

### Size limits

- A query string over 8 KiB is `414 about:blank`; a declared body over 4 KiB, or a `Content-Length` that is not a number, is `413 about:blank`; both are refused before any handler runs (record 0014, OD-70).
- The interactions carry nothing in their body. A body without a declared length is read up to 4 KiB and dropped unread; one longer is `413`. No body is ever parsed.

### Rate limit

- Every reader route, unknown paths and wrong methods included, is counted per client, except `/health`, which a load balancer polls.
- The client is the connection's address. When that address is in `server.trusted_proxies`, the client is the right-most address of the `X-Forwarded-For` values (in order, split on commas) that is not itself a trusted proxy; a value that is not an IP address stops the walk and the connection's address is counted. A header value that is not visible ASCII is ignored. An IPv4-mapped IPv6 address is taken as its IPv4 address, on the connection and in the header (record 0015).
- A client is counted under its IPv4 address, or the /64 of its IPv6 address: one subscriber usually holds a whole /64 and would otherwise get a new bucket per address.
- The defaults are 120 requests a minute with a burst of 60 per client (record 0024). Over the limit, the answer is `429 about:blank` with `Retry-After` in whole seconds, at least 1.
- Counters are in memory and per instance (record 0015). The buckets that are full again are dropped by a request, not a background task (record 0009): once a minute when there are more than 100,000, and at once when one request in 1,024 finds more than twice the larger of 100,000 and what the last prune kept. A flood of new addresses can neither make every request walk the map nor grow it without bound between prunes.

### Publications

- With `service.publication_redirect_base` set, the route answers `302` with `Location: {base}/{file_key}`, the name of the stored file under the operator's storage (record 0015).
- The `302` carries `Cache-Control: no-store`: the route answers only while the licence lets it, and a cached redirect would outlive that.
- Otherwise the server serves the stored file, with `Content-Length`, `HEAD`, `Range` (`206`) and conditional requests. A range that cannot be satisfied is `416 about:blank` with `Content-Range: bytes */{length}` (RFC 9110 §15.5.17), a failed `If-Match` or `If-Unmodified-Since` `412 about:blank`. A stored file that is missing, or cannot be read, is a `500`: the record says it exists.

### Health and readiness

- `/health` answers on both listeners while the process runs.
- `/ready` answers on the admin listener only: it names the certificate fingerprints, their expiry and the state of the database and the file store, which the public listener need not tell. It is `200` when ready and `503` otherwise, with `{"status":"ready"|"not ready","database":"ok"|"failed","files":"ok"|"failed","credentials":[{"certificate_sha256","not_after","days_left"}]}` for each active credential (record 0010).

### Connections and what is left to the proxy

- The server speaks HTTP/1.1 only. TLS, HTTP/2, connection limits and slow clients are the reverse proxy's: the server sets no header-read timeout.
- A reader request that takes over `server.request_timeout_seconds`, 30 by default, is answered `503` with the LSD `server` problem; the timeout covers the answer's head, not a publication being streamed.
- On `SIGINT` or `SIGTERM` both listeners stop accepting and the requests in flight may finish, for at most `server.request_timeout_seconds`. Then the server stops waiting, logs a warning if connections are still open, and closes the service; those connections end with the process.
- No CORS header is sent and no preflight is answered: the reading apps of the LSD analysis are native, not browsers. This stays so until a browser client is in scope.

### Logs

- A request log line holds the method (`other` for one that is not of RFC 9110 or `PATCH`), the route template (`/lsd/{license_id}`, or `unmatched`), the status and the duration; never the path, the query, a header or the body. The licence id is a capability and the query holds device data, so neither is logged (record 0015, OD-60).
- A licence signed under step 2 of record 0010 logs a warning, and one signed by a retired credential an information line (record 0025), each with the record version and the certificate fingerprint, never the licence id.

## Consequences

- A reading app gets the same media types and problem bodies whatever it sends in `Accept`.
- Behind a proxy that is not listed in `server.trusted_proxies`, every reader shares the proxy's bucket.
- With several instances, a client may make the limit's requests at each.
- A slow or idle client holds a connection until the proxy cuts it; an operator who serves the reader listener directly to the internet is exposed to slow clients (risk register).
- An operator learns of a certificate close to expiry from `/ready` and the start-up log.

## Sources

All read on 2026-12-26: the documents linked above (this repository, MIT); [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §2.1, §3, and [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3.2, §3.5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457) (Problem Details) and [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110) §15.5.6 (`405` and `Allow`), §15.5.13 (`412`), §15.5.17 (`416`), §10.2.3 (`Retry-After`); [RFC 6585](https://www.rfc-editor.org/rfc/rfc6585) §4 (`429`).

# 0027: Admin API contract

- Status: Accepted
- Date: 2026-12-26

## Context

The admin API is ours ([record 0008](0008-own-admin-api.md)). [Record 0015](0015-api-access-and-privacy.md) fixes its access (bearer tokens, one role, its own listener) and the rules of Issue and Withdraw, and asks each task that builds a public contract to confirm its names and shapes (OD-62). The [architecture proposal](../architecture/architecture-proposal.md#admin-api) lists the operations, and leaves open the problem types, the paging, how a publication's format and cover are given, and how a refusal of the status lifecycle is answered to an operator. Decided during an unsupervised run in which the product owner role was delegated to the agent; no decision here was taken by the product owner. This record confirms OD-62 for the admin API of this version.

Documents that bear on it:

- [Record 0013](0013-publication-protection.md): the publication limits and their codes; [record 0018](0018-publication-processing-details.md): the stack overflow inside the PDF parser.
- [Record 0014](0014-status-lifecycle.md) and [record 0021](0021-lifecycle-details.md): the transitions and their LSD failure types.
- [Record 0023](0023-purge-and-erasure.md): erasing a user's data.
- [Record 0026](0026-reader-facing-http.md): the routes of the other listener, and what both share.

## Decision

### Access

- Everything under `/admin/v1` needs `Authorization: Bearer <token>`: the scheme in any case, one space, the token. A missing header, another scheme, a malformed header or a token whose SHA-256 is not configured is `401 unauthorized` with `WWW-Authenticate: Bearer` (RFC 6750 §3), the same body in every case, before the request's body is read. Nothing of the header is logged.
- `/health` and `/ready` on the admin listener need no token. A path outside `/admin/v1` that names no route is `404 about:blank`, as on the reader listener; another method on an admin route is `405 about:blank` with `Allow`.

### Problems

Every refusal is `application/problem+json` (RFC 9457 §3.1) with `Cache-Control: no-store`: `type`, `title` (one fixed sentence per type), `status`, `detail` (fixed text that names a field, a reason or a limit, never a value of the request), and for `validation` `errors`, a list of `{field, reason}`. No body holds a secret, a stack trace, a path of the server or SQL text. The types are under `https://lcp-server.invalid/problems/`: `.invalid` never resolves and is no one's domain (RFC 6761 §6.4), and a `type` need not resolve (RFC 9457 §3.1.1).

| Type | Status | When | From `AdminError` |
| --- | --- | --- | --- |
| `validation` | 400 | A malformed query or JSON body (detail "malformed query" or "malformed JSON body", nothing of the parser's message), a value refused, a query parameter or a body sent to a route that takes none, an upload that sends nothing for `server.request_timeout_seconds` | `Invalid { field, reason }` |
| `unauthorized` | 401 | No valid bearer token | |
| `not-found` | 404 | The id names nothing; an id that cannot be stored is not found either | `NotFound` |
| `conflict` | 409 | A repeated publication `reference`, a withdrawn publication, a licence `reference` repeated with another publication or user, a transition the licence's status forbids | `Conflict` |
| `body-too-large` | 413 | A JSON body over 64 KiB | |
| `publication-too-large` | 413 | A publication over `publication_limits.max_input_bytes`, declared or counted | `PublicationTooLarge` |
| `publication-rejected` | 422 | Not an EPUB or a PDF, hostile, over another limit, or unreadable | `PublicationRejected` |
| `internal` | 500 | The server failed | `Internal` |
| `unavailable` | 503 | The database, the files or signing is not available; no permit to process a publication within `server.request_timeout_seconds` | `Unavailable` |

An admin transition that the licence's status forbids, or that an LSD rule refuses (a return of a returned licence, for example), is `409 conflict` whose detail names the LSD failure type, such as `http://readium.org/license-status-document/error/return/already`. An `end` that the renewal rule refuses is `400 validation` on `end`.

### Publications

| Method and path | Request | Answer |
| --- | --- | --- |
| `POST /admin/v1/publications` | The EPUB or PDF as the body; query `reference`, `title`, `filename`, each optional | `201`, `Location: /admin/v1/publications/{id}`, a publication with `encryption` |
| `GET /admin/v1/publications/{id}` | | `200`, a publication |
| `GET /admin/v1/publications` | Query `after`, `limit`; or `reference` alone | `200`, a page |
| `POST /admin/v1/publications/{id}/withdraw` | | `200`, the publication; withdrawing again changes nothing |

- A publication is `{id, reference, kind, title, media_type, size, sha256, created_at, withdrawn_at, encryption?}`: `kind` is `epub` or `pdf`, `size` and `sha256` (lower-case hex) are those of the protected file, times are RFC 3339 in UTC. `encryption`, only in the answer to an upload, is `{encrypted_resources, clear_resources, unlisted_clear_resources, number_of_pages}`.
- The format is detected from the first bytes (`%PDF-`, or `PK\x03\x04` for an EPUB), whatever the `Content-Type` or the file name. Anything else is `422`.
- A `Content-Length` over the limit is refused before the body is read; a body without one is counted as it arrives and refused once it passes the limit. The partial file is removed.
- An upload holds one of `service.max_concurrent_publications` permits while its body is written. It waits for one at most `server.request_timeout_seconds`, else `503`; a body that sends no frame for that long is refused `400` on `body`. Either way the permit and the partial file are released.
- A repeated publication `reference` is `409`: looked up before the body is read, and checked again when the publication is stored. An upload is not idempotent like Issue: a client that lost the answer looks the publication up with `?reference=`.
- The cover of a PDF is given only by `lcp publication add --cover`: the architecture's "query or headers" cannot carry an image, and a second body format is not worth it in this version.

### Licences

| Method and path | Request | Answer |
| --- | --- | --- |
| `POST /admin/v1/licenses` | A licence request (below) | `201`, or `200` with the existing licence on a matching repeat of `reference`; the License Document as `application/vnd.readium.lcp.license.v1.0+json`, `Location: /admin/v1/licenses/{id}` |
| `GET /admin/v1/licenses/{id}` | | `200`, a licence |
| `GET /admin/v1/licenses` | Query `user`, `publication`, `status`, `after`, `limit`; or `reference` alone | `200`, a page |
| `GET /admin/v1/licenses/{id}/document` | | `200`, the License Document, signed now |
| `GET /admin/v1/licenses/{id}/status` | | `200`, `{status_document, devices: [{id, name, first_registered}]}` |
| `POST /admin/v1/licenses/{id}/renew` | No body, or `{end?, beyond_maximum?}` | `200`, a licence |
| `POST /admin/v1/licenses/{id}/return` | | `200`, a licence |
| `POST /admin/v1/licenses/{id}/revoke` | | `200`, a licence; revoking again changes nothing |
| `POST /admin/v1/licenses/{id}/cancel` | | `200`, a licence |
| `POST /admin/v1/users/{id}/erase` | | `200`, `{licences, devices, events, wal_pending}` |

- A repeated `reference` with the same `publication_id` and `user.id` answers the existing licence ([record 0015](0015-api-access-and-privacy.md)): every other member of the repeated request is ignored, so a changed `rights` or `user.name` changes nothing. With another publication or user it is `409`.
- A licence request is `{publication_id, kind, user_key, text_hint, hint_url, user, rights?, renewal?, reference?}`. `kind` is `purchase` or `loan`. `user_key` is 32 bytes as 64 hex digits or Base64 ([record 0012](0012-cryptography-and-keys-at-rest.md)). `user` is `{id?, name?, email?, clear?}`, where `clear` lists `name` or `email` to leave in clear; both are encrypted by default ([record 0015](0015-api-access-and-privacy.md)). `rights` is `{print?, copy?, start?, end?}`. `renewal` is `{max_end, period_days}`, required for a loan and refused for a purchase. Unknown members are refused.
- A licence is `{id, publication_id, reference?, kind, status, issued, updated?, status_updated, ended_at?, rights, renewal?, user: {id?, name?, email?, encrypted}, devices?, certificate_sha256?, version}`; `name` and `email` appear only when in clear. List items leave out `devices` and `certificate_sha256`.
- The body of `renew` is read as JSON with `Content-Type: application/json`, a `+json` type, or none; an empty body or `null` renews by the period; a non-empty body with another `Content-Type` is `400`.
- `revoke` takes no reason: LSD events carry none and nothing stores one.
- Erasure removes a user's data as [record 0023](0023-purge-and-erasure.md) says and answers the counts; `wal_pending` says whether the deleted values may remain in the SQLite WAL file until a checkpoint.

### Paging and bodies

- A page is `{items, next}`. `limit` is 1 to 500, 100 when absent; `next` is the last id when the page is full, to pass as `after`. With `reference`, the page holds the one item that has it, or none, and `after` and `limit` are refused.
- Queries refuse unknown and repeated parameters, and a route that takes no query refuses any parameter. `withdraw`, `return`, `revoke`, `cancel` and `erase` take no body and refuse a non-empty one. A JSON body is at most 64 KiB; an upload has only the publication limit. The Issue body holds a User Key, so the bytes of a JSON body are copied into a buffer that is zeroised once parsed.
- Answers carry `Cache-Control: no-store`.

### The PDF limit

A crafted PDF can overflow the stack inside the PDF parser and abort the whole process ([record 0018](0018-publication-processing-details.md)); isolating the parser is the hardening phase's. Until then the server must run under a supervisor that restarts it, and an operator who takes PDFs from untrusted sources adds them from a separate process with `lcp publication add` rather than through the API. The incoming files that such an abort leaves are swept at the next start.

### OpenAPI

The OpenAPI 3.1 document of `/admin/v1` is generated from the route declarations (`lcp-api openapi`) and committed as `crates/lcp-api/openapi.json`; a test fails while the two differ. The reader routes are the LCP and LSD specifications' and `/health` and `/ready` are documented in `docs/crates/lcp-api.md`.

## Consequences

- An integration branches on the problem `type`, not on the text.
- A client that sends a `Content-Type` other than the file's still has it detected; a mislabelled text file is refused `422`.
- A retried upload makes a second publication unless the client gives a `reference`.
- A hostile PDF uploaded through the API can take the server down until the supervisor restarts it.
- Covers for PDFs need shell access to the server.

## Sources

All read on 2026-12-26: the documents linked above and the [feature matrix](../implementation/feature-matrix.md#server-features-and-extensions) (this repository, MIT); [RFC 9457](https://www.rfc-editor.org/rfc/rfc9457) §3.1, §3.1.1 (Problem Details); [RFC 6750](https://www.rfc-editor.org/rfc/rfc6750) §2.1, §3 (bearer tokens, `WWW-Authenticate`); [RFC 6761](https://www.rfc-editor.org/rfc/rfc6761) §6.4 (`.invalid`); [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §3, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; the [OpenAPI Specification 3.1.0](https://spec.openapis.org/oas/v3.1.0).

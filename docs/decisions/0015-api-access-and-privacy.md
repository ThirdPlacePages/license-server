# 0015: API contracts, access and privacy

- Status: Accepted
- Date: 2026-12-25

## Context

LSD forbids authentication on the Status Document and reading apps add none to the other interactions (LSD-2.1-4, AMB-LSD-13), so the licence id is the only credential on the reader-facing side. The admin API is ours (record [0008](0008-own-admin-api.md)) and must be safe to retry, separable from the public routes and authenticated. Device data travels in query strings and is published in `events` (LSD analysis, Personal data). The architecture review found the licence id logged by default, user names served in clear, one listener for both APIs, no idempotency on Issue and a race on Withdraw. Decided during an unsupervised run in which the product owner role was delegated; each OD takes the recommended option, with the details below that settle the review findings.

Documents that bear on it:

- [Architecture proposal](../architecture/architecture-proposal.md#admin-api) and [Reader-facing side](../architecture/architecture-proposal.md#reader-facing-side).
- [LSD analysis](../specifications/lsd-analysis.md#personal-data) and [AMB-LSD-13](../specifications/lsd-analysis.md#amb-lsd-13-authentication-of-interactions).
- [LCP analysis](../specifications/lcp-analysis.md#decisions-for-the-product-owner): user data and key retrieval.
- [Open decisions](../implementation/open-decisions.md): OD-30, OD-55, OD-56, OD-59, OD-60, OD-62 to OD-65, OD-67.

## Decision

### Admin API contract (OD-30, OD-62, OD-64)

- A licence is issued with an explicit `kind`, `purchase` or `loan`; it decides the links and transitions ([record 0014](0014-status-lifecycle.md)). A purchase has no `rights.end` (LCP-3.6-6) (OD-30, ARCH-14).
- The proposed extensions (the `EXT-` rows of the feature matrix's second table) are the basis; each public contract (names, shapes) is confirmed in the proposal of the task that builds it (OD-62).
- Publications are uploaded through the admin API, encrypted by our server, and served by it at `/publications/{publication_id}`; a base URL of the operator's storage, when set, makes that route redirect there. The Content Key never leaves the server (OD-64, ARCH-7).
- Withdraw (`POST /admin/v1/publications/{id}/withdraw`) means no new licences: it sets `withdrawn_at`; existing licences and the protected file stay served. Issue and Withdraw both lock the publication row in their transaction, and Issue refuses a withdrawn publication with `409`.
- A licence may carry an operator `reference` (order id), unique across licences. An Issue repeating a `reference` returns the existing licence with `200` when its publication and `user.id` match, and `409` otherwise. The unique index settles two concurrent Issues with one `reference`.

### Admin access (OD-65)

- The admin API and the reader-facing routes listen on separate addresses from the settings. The admin address defaults to loopback (`127.0.0.1`).
- Authentication is a bearer token (ARCH-8). Tokens are generated with at least 32 random bytes (`lcp token new` prints one); the settings hold the SHA-256 of each, never the token. The server hashes the presented token and compares in constant time. Several tokens may be configured, for rotation.
- Requests reach the admin listener over TLS, provided by the operator in front of the server.
- One role: a valid token may do everything under `/admin/v1`.

### Reader-facing access (OD-55, OD-56)

- Register, renew and return take no authentication, as reading apps send none (AMB-LSD-13). Protection: random UUID licence ids, per-address rate limits, and a cap on registered devices per licence (a setting; a registration over it is 400 `registration`) (LSD-3.3-8) (OD-55).
- The fresh licence is served by our server at `/licenses/{license_id}` without authentication (OD-56, ARCH-6).
- The licence id is a capability. It is never logged in clear: our request logs record the route template, not the path; the operator documentation asks the same of proxies.
- Rate limits use the connection's address, or the forwarding header only when the connection comes from an address in the trusted-proxy setting. Rate-limit counters are in memory and per instance; the device cap is counted in the database.

### User data in the licence

- `user.id` is the operator's opaque id, in clear (LCP-3.7-2).
- `user.name` and `user.email`, when supplied, are encrypted under the User Key by default and listed in `user.encrypted` (LCP-3.7-5, LCP-3.7-8, LCP-3.7-10); the operator may ask, per licence, for either to stay in clear ([record 0011](0011-license-wire-format.md)).
- Trade-off recorded: whoever holds the licence id reads the clear `user.id`, `text_hint`, rights and dates, but not an encrypted name or e-mail without the passphrase.

### Device data (OD-59, OD-60)

- Registration is offered. Device `id` and `name` are stored as sent and published in `events` with `type`, `id`, `name` and `timestamp` (LSD-2.7-3, LSD-2.7-4, LSD-2.7-5, LSD-2.7-6) (OD-60).
- The query strings of LSD routes are never logged (OD-60).
- Device data, meaning `devices` rows and the events that carry a device's `id` and `name`, is deleted by `lcp purge` once 30 days, an operator setting, have passed since the licence ended: since it became `returned`, `revoked` or `cancelled`, or since its `rights_end` when it expired (OD-59, ARCH-10).

### Other access (OD-63, OD-67)

- No automatic key retrieval: no hashed passphrase in OPDS and no licence link to an authenticated publication entry (NOTE-KR-1, NOTE-KR-2, AMB-LCP-14) (OD-63).
- An experimental profile is built only with a Cargo feature that is off by default, and issued only when a settings switch, off by default, enables it; it is never the default profile and never the first `license` link (OD-67, ARCH-13).

## Consequences

- An integration retrying Issue after a lost response gets the licence already sold, not a second one.
- A withdrawn publication stays downloadable by those who hold a licence.
- The admin listener can be firewalled apart; on loopback it serves only the host it runs on.
- The operator generates, stores and rotates tokens, and provides TLS.
- Anyone holding the licence file can return or renew the loan, or register devices up to the cap.
- With several instances, each enforces its own rate limit.
- A purchase never ends, so its device data stays until deleted on request; after the purge, a revoked licence's Status Document lists no events.
- A proxy in front must keep paths and query strings of LSD routes out of its logs.
- Readers type their passphrase; no reader authentication and no stored User Key is needed.

## Sources

All read on 2026-12-25: the four documents linked above, the [feature matrix](../implementation/feature-matrix.md#server-features-and-extensions) and record [0008](0008-own-admin-api.md) (this repository, MIT); [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §2.1, §2.7, §3.3, and [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3.7, Revision 5, and [Automatic Key Retrieval 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-key-retrieval.md), Revision 3, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

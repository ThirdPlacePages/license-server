# Service, HTTP API and CLI (Phase 5)

## Problem

The libraries protect publications, issue licences and run the status lifecycle, but nobody can use them without writing Rust: there is no server and no command ([`.tasks/drm/idea.md`](../drm/idea.md), Phase 5; [architecture proposal](../../docs/architecture/architecture-proposal.md#admin-api)).

## Goal

An operator runs `lcp-api` or the `lcp` command against PostgreSQL or SQLite, adds a publication, sells or lends it, and a reading app can use the licence and its status links.

## Who and where

| Who | What changes for them |
|---|---|
| Operator | Has a server with an admin API, a CLI and a documented local setup. |
| Operator's platform | Integrates over the admin API, described by OpenAPI. |
| Reading apps | Get licences, status documents, publications and the register, renew and return routes. |
| Embedding application | Can call `lcp-service`, or run the API and CLI with its own encryption profile. |

Surfaces: HTTP API, CLI, crate API, configuration, docs.

## Behaviour

- `lcp-service` holds every use case; `lcp-api` and `lcp-cli` only parse input and format output.
- `lcp-api` serves the admin router and the reader router on separate addresses, with the operations, request shapes, status codes and Problem Details of the architecture proposal (Admin API, Reader-facing side).
- Admin requests need a bearer token; settings hold only token hashes (record [0015](../../docs/decisions/0015-api-access-and-privacy.md)).
- Reader routes are rate limited per client address, honouring a forwarding header only from a trusted proxy, and refuse oversized requests.
- Publications are protected on upload, stored as files, and served at the URL the licence states.
- The CLI has the commands of the architecture proposal (CLI). Secrets are read from files, never from arguments.
- Settings come from a file and environment variables. The server refuses to start on unsafe settings and says which.
- Logs never hold a secret, a licence id or personal data.

## Protocol and compatibility

| Specification section | What it requires here | Verified against |
|---|---|---|
| LCP 1.0 §3.5 links, §7.2 | Media types, `publication` link with length and hash. | Fetch over HTTP and compare. |
| LSD 1.0 §2, §3 | Routes, methods, parameters, media types, problem responses. | Readium schema; EDRLab's `lcpchecker` run against our server. |

## Scope

In:

- `lcp-service`, the file store, `lcp-api`, `lcp-cli`
- Admin API, reader routes, health and readiness, OpenAPI snapshot with `.agents/scripts/regen-openapi.sh` and a drift test
- Configuration, start-up checks, logging
- Local development setup: PostgreSQL in a container or SQLite, throwaway keys made by a script
- Interoperability script extended to drive our server

Out:

- A worker (record [0009](../../docs/decisions/0009-crate-set-and-production-profile-plugin.md)).
- The second profile's links and `?profile=`.
- TLS termination, metrics, container images and deployment: the operator's, or Phase 7.
- Trying a licence in a reading app: needs a person.

## Decisions

| # | Decision | Reason |
|---|---|---|
| D1 | The admin API paths, shapes and codes of the architecture proposal are the contract. | OD-62 asks for confirmation here; the product owner's role is delegated to this run. |
| D2 | The CLI commands of the architecture proposal are the contract. | As D1. |
| D3 | Settings are one TOML file, each value overridable by an `LCP_` environment variable; secrets are file paths. | Environment and file are both asked for by the idea; secrets in files, not in the environment or arguments. |
| D4 | OpenAPI is generated from the code. | Idea, Phase 5. |

## Constraints

- Only `lcp-api` depends on the HTTP framework; only `lcp-store` sees SQL.
- Tests run against PostgreSQL (Testcontainers) and SQLite files.
- Clean room: record 0016. No `.go` file is opened.

## Acceptance criteria

- AC1 Every admin operation works over HTTP and from the CLI through the same service method, on both databases.
- AC2 Over HTTP: issue, fetch status, register, renew, fetch the fresh licence, return; statuses, problem types and schemas are right and the licences verify.
- AC3 Admin routes refuse a missing or wrong token and do not exist on the reader listener.
- AC4 Oversized bodies, queries and publications, hostile publications and excess request rates are refused with the documented codes.
- AC5 The committed OpenAPI document matches the server.
- AC6 `encrypt`, `inspect` and `verify` work without a database; no command takes a secret as an argument.
- AC7 The server refuses the basic profile without `allow_test_profile`, a key file readable by others and a missing key-encryption key.
- AC8 A test reads the logs of a full flow and finds no licence id, User Key, Content Key, token or user data.
- AC9 The local setup in the docs runs from a clean checkout.
- AC10 `lcpchecker` runs against our server; its report is recorded with what passes and fails.

## Open questions

None.

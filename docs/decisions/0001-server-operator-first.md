# 0001: The server operator comes first

- Status: Accepted
- Date: 2026-12-25

## Context

The roadmap asks for a library, a command-line application, an HTTP API and a worker over one core. Decided by the product owner on 2026-12-25: this fixes what the architecture puts first, with the command line and the library using the same core.

Documents that bear on it:

- [Architecture proposal](../architecture/architecture-proposal.md#workspace): crates, admin API and CLI.
- [Estimate](../implementation/estimate.md): the order of the work.

## Decision

The server operator comes first, and the product owner runs the server.

## Consequences

- The CLI and the library use the same core as the server.
- Licensing hosted for other operators, and multi-tenancy, are not designed for: the product owner runs the server for their own use, and the roadmap (§10) defers multi-tenant management.

## Sources

All read on 2026-12-25: the two documents linked above (this repository, MIT) and the roadmap idea (§1, §3, §10).

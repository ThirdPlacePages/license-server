# 0001: The server operator comes first

- Status: Accepted
- Date: 2026-12-25

## Context

The roadmap asks for a library, a command-line application, an HTTP API and a worker over one core. The Phase 0 proposal (decision D2) settles whose needs the architecture puts first.

Documents that bear on it:

- [Architecture proposal](../architecture/architecture-proposal.md#workspace): crates, admin API and CLI.
- [Estimate](../implementation/estimate.md): the order of the work.

## Decision

The server operator comes first, and the product owner runs the server.

## Consequences

- The CLI and the library use the same core as the server.
- Licensing hosted for other operators, and multi-tenancy, are outside the scope of the proposal.

## Sources

All read on 2026-12-25: the two documents linked above (this repository, MIT) and the roadmap idea (§1, §3).

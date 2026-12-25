# 0008: Our own admin API

- Status: Accepted
- Date: 2026-12-25

## Context

Both Go servers have an admin API, which no specification defines and reading apps do not call. Decided by the product owner on 2026-12-25: ours is designed from the specifications and the operator's needs, and reading apps are unaffected.

Documents that bear on it:

- [Architecture proposal](../architecture/architecture-proposal.md#admin-api): the outline of the API.
- [Compatibility matrix](../implementation/compatibility-matrix.md#the-two-go-servers): the APIs of the Go servers.
- [Open decisions](../implementation/open-decisions.md#phase-5-infrastructure-and-interfaces): authentication, publications and the public contracts.

## Decision

The admin API is our own design, drawn from the specifications and the operator's needs.

## Consequences

- Reading apps are unaffected.
- Compatibility with a Go server's admin API is not a goal. Inference: an integration written for one does not carry over.

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT).

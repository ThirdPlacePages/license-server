# 0002: Permanent purchases and loans

- Status: Accepted
- Date: 2026-12-25

## Context

The operator needs to sell publications and to lend them. Decided by the product owner on 2026-12-25: the architecture covers both, because the operator needs both.

Documents that bear on it:

- [LSD analysis](../specifications/lsd-analysis.md#purchases-and-loans): what differs between a purchase and a loan.
- [Architecture proposal](../architecture/architecture-proposal.md#admin-api): licence kinds and lifecycle operations.
- [Open decisions](../implementation/open-decisions.md#phase-4-status-documents): the choices on return, renewal and revocation.

## Decision

The architecture covers both permanent purchases and time-limited loans.

## Consequences

- Inference: a purchase is modelled as a licence with no `rights.end`; LCP-3.6-6 only says that an absent right is unconstrained.
- A loan has an end date, which return and renewal change (LSD-3.4-7, LSD-3.5-10).

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT).

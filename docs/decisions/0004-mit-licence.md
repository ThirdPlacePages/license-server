# 0004: MIT licence

- Status: Accepted
- Date: 2026-12-25

## Context

The software is to be free and open source. The Phase 0 proposal (decision D5) names the licence.

Documents that bear on it:

- [Architecture proposal](../architecture/architecture-proposal.md#third-party-crates): the licences of the candidate crates.
- [Provenance](../implementation/provenance.md): the sources used and their licences.
- [Cryptography analysis](../specifications/cryptography-analysis.md#production-profiles): the open question on linking EDRLab's library.

## Decision

The project is licensed under MIT.

## Consequences

- Dependencies need licences compatible with distributing an MIT-licensed binary.
- Whether EDRLab's terms allow linking its library into such a binary is not established.

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT).

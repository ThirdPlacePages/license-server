# 0005: No EDRLab material in the repository

- Status: Accepted
- Date: 2026-12-25

## Context

Production licences need signed Terms of Use and a confidential certificate, private key and software library from EDRLab, while the software is to be open source. Decided by the product owner on 2026-12-25: keeping the two apart lets the software stay free and open source while production use is certified.

Documents that bear on it:

- [Compatibility matrix](../implementation/compatibility-matrix.md#certification): the steps and fees of a provider.
- [Architecture proposal](../architecture/architecture-proposal.md#production-profile): where the confidential pieces plug in.
- [Open decisions](../implementation/open-decisions.md#phase-2-cryptography-and-publications): the use of the published test certificate and key (OD-11).

## Decision

The repository holds nothing confidential from EDRLab. Whoever runs a production server, the product owner first, signs EDRLab's terms, pays its fees and supplies the confidential pieces from outside the repository.

## Consequences

- No private key, EDRLab's published test key included, enters the repository, its documents or reports.
- Inference: the repository alone makes no production server.

## Sources

All read on 2026-12-25: the three documents linked above (this repository, MIT) and [EDRLab, Become an LCP license provider](https://edrlab.org/?p=9165) (undated page, licence not stated).

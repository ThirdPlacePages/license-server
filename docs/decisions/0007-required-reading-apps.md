# 0007: Required reading apps

- Status: Accepted
- Date: 2026-12-25

## Context

Compatibility with existing clients is the product. Decided by the product owner on 2026-12-25: the clients named below are the product owner's requirement.

Documents that bear on it:

- [Compatibility matrix](../implementation/compatibility-matrix.md#reading-apps): how each is verified and what is needed from EDRLab.
- [Risk register](../implementation/risk-register.md#compatibility): the risks to that proof.

## Decision

These reading apps must work: Thorium desktop, iOS and Android apps built on the Readium toolkits, and e-reader hardware.

## Consequences

- No compatibility with any of them is claimed until a check names the app and the encryption profile.
- iOS and Android apps need a private library from EDRLab.
- E-reader checks need devices, and, by inference of the compatibility matrix, production licences.

## Sources

All read on 2026-12-25: the two documents linked above (this repository, MIT).

# 0025: Retired signing credentials

- Status: Accepted
- Date: 2026-12-26
- Amends [record 0010](0010-canonical-form-and-signing.md), Private key loading and Signing credential.

## Context

A signing credential is checked when it is loaded, and a certificate outside its validity is refused. A licence is signed at its signing time, `updated` else `issued` (record 0010). So once the only certificate valid at that time has expired, the licence can no longer be rendered. A purchase is never updated, so after a rotation and the old certificate's expiry it could never be served again. [Record 0020](0020-issuing-and-rendering-licences.md) left this to the phase that builds the server. Decided during an unsupervised run in which the product owner role was delegated to the agent; no decision here was taken by the product owner.

## Decision

- A signing credential may be marked `retired = true` in the settings.
- A retired credential loads even when its certificate has expired: it is checked at a time inside its validity, with every other check of record 0010.
- The signer is the first of: an active credential valid at `issued` and `updated`, a retired one valid at both, an active one valid at `updated`, a retired one valid at `updated`. A retired credential valid at both is thus preferred over an active one valid at `updated` only: it gives the licence its original bytes and keeps LCP-5.2.1-5, which an active one valid at `updated` only would break. Amended during Review of the interfaces task, in the same unsupervised run.
- It signs only licences whose signing time its validity covers (record 0010).
- New licences are signed with an active credential: with none valid now, issuing is refused before anything is written.
- At least one active credential must be valid at start-up.
- `updated` is never moved to make a licence signable.
- With no configured credential covering a licence, step 3 of record 0010 stands: refuse, with `503` on the reader side.

## Consequences

- A retired private key is protected like an active one, under the same file rule, for as long as licences it covers are served.
- A revoked or compromised certificate is removed from the settings, never retired: our certificate must not be revoked when we sign (LCP-5.2.1-6).
- A licence signed again with a retired credential has the same bytes as before, as rendering is deterministic (record 0010), so reading apps see no change. A licence whose `issued` and `updated` a retired certificate covers stays signed by it, rather than by an active one valid at `updated` only, so its bytes change only when its record does.
- Reading systems check the certificate at the signing time (LCP-5.5.1-4), which the retired certificate's validity covers.

Alternatives rejected:

- Moving `updated` to now and signing under step 2 of record 0010: it changes every affected licence and carries the conflict with LCP-5.2.1-5.
- Storing signed licences: nothing signed is stored (record 0010).

## Sources

All read on 2026-12-26: records [0010](0010-canonical-form-and-signing.md) and [0020](0020-issuing-and-rendering-licences.md) and the [feature matrix](../implementation/feature-matrix.md) (this repository, MIT), for LCP-5.2.1-5, LCP-5.2.1-6 and LCP-5.5.1-4 of [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md), lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

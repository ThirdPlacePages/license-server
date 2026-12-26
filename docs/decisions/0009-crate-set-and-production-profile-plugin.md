# 0009: Crate set, production-profile plug-in and no worker

- Status: Accepted
- Date: 2026-12-25
- Amended: 2026-12-26 by [record 0024](0024-service-configuration.md) (the configuration loader is in `lcp-service`)

## Context

The roadmap lists fifteen crates, a worker and a server that must take EDRLab's confidential production library without holding it. The architecture proposal weighed the crate set (ARCH-1), how the library plugs in (ARCH-2) and whether a worker is needed (ARCH-9). Decided during an unsupervised run in which the product owner role was delegated; each takes the recommended option of the open decisions.

Documents that bear on it:

- [Architecture proposal](../architecture/architecture-proposal.md#workspace): crates, dependency graph, changes from the roadmap's list.
- [Architecture proposal](../architecture/architecture-proposal.md#production-profile): the plug-in options.
- [Open decisions](../implementation/open-decisions.md): OD-3, OD-24, OD-66.
- [Cryptography analysis](../specifications/cryptography-analysis.md#production-profiles): what is public about production profiles; OBS-32 for how the observed server links the library.

## Decision

### Crate set (OD-3, ARCH-1)

- Nine crates: `lcp-crypto`, `lcp-protocol`, `lcp-license`, `lcp-publication`, `lcp-store`, `lcp-service` (libraries), `lcp-api`, `lcp-cli` (apps) and `lcp-test-support` (test helper, not published), with the responsibilities, dependencies and public surfaces of the proposal's crate table.
- Dependencies point inward: `lcp-crypto` and `lcp-protocol` use no crate of ours; only `lcp-store` sees SQL; only `lcp-api` sees Axum.
- The apps own configuration. `lcp-api` and `lcp-cli` parse the configuration file (`toml`) and the environment (`clap`) and build a typed `Settings` value; `lcp-service` receives `Settings` and parses no file or variable.
- `lcp-api` exposes `admin_router(Service)`, `reader_router(Service)` and `run(Profiles)`; `lcp-cli` exposes `run(Profiles)`. `run` parses the configuration, builds the service and serves or runs the command.

### Production profile (OD-24, ARCH-2)

- The repository holds the `UserKeyDerivation` trait and the basic profile only (LCP-6.3-1, NOTE-PU-2).
- EDRLab's library is wrapped by a crate the operator keeps outside the repository, implementing `UserKeyDerivation`. The operator's private workspace depends on `lcp-api`, `lcp-cli` and that crate, registers the profile in a `Profiles` registry, and calls `run(Profiles)` from its own `main` to build the production binaries.
- If the library can be called only from Go, the fallback is a separate process linking it, answering derivation requests over a local socket.
- The choice between the two is confirmed once EDRLab answers the questions on the library's interface, platforms and licence terms. No `unsafe` code, shared-library loading or EDRLab patch script enters the repository.

### Worker (OD-66, ARCH-9)

- No `lcp-worker` binary and no background tasks inside `lcp-api`.
- Expiry is derived on read ([record 0014](0014-status-lifecycle.md)); device-data retention runs as `lcp purge`, scheduled by the operator ([record 0015](0015-api-access-and-privacy.md)); certificate expiry is reported by the readiness endpoint and the start-up log.

## Consequences

- The workspace is created with these boundaries; a later change of boundary moves public APIs.
- The operator builds the production binaries. Inference: the MIT code stays unchanged whatever EDRLab's terms say about linking.
- A feature that needs queued work brings the worker back through its own proposal.
- The operator's scheduler (cron, systemd timer) must run `lcp purge`.

## Sources

All read on 2026-12-25: the four documents linked above (this repository, MIT); `AGENTS.md` (Code); [LCP Profile Upgrade 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md), Revision 1, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

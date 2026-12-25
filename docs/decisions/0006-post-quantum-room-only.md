# 0006: Post-quantum: leave room only

- Status: Accepted
- Date: 2026-12-25

## Context

The roadmap puts post-quantum cryptography in Phase 6. Decided by the product owner on 2026-12-25: the implementation belongs to that phase, so until then nothing more than room for it is designed.

Documents that bear on it:

- [Architecture proposal](../architecture/architecture-proposal.md#future-profiles): where a new profile plugs in.
- [Cryptography analysis](../specifications/cryptography-analysis.md#room-for-a-post-quantum-profile): what LCP leaves open.

## Decision

The architecture only leaves room for a new encryption profile.

## Consequences

- No algorithm or library is surveyed or chosen before Phase 6.
- Inference: no existing reading app would open a licence of a new profile.
- `AGENTS.md` keeps post-quantum profiles experimental, disabled by default and never issued to a legacy reader.

## Sources

All read on 2026-12-25: the two documents linked above and [`AGENTS.md`](../../AGENTS.md) (this repository, MIT).

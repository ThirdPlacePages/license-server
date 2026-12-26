# tpp_drm

An independent implementation, in Rust, of Readium LCP (License Content Protection) and LSD (License Status Document). The goal is to work with the LCP reading apps and publications that already exist; no compatibility with any reading app or server is claimed yet. It is designed as reusable library crates, with a command-line tool and an HTTP API as thin applications on top.

## State

Phase 1: the workspace holds `lcp-protocol` only. The other crates of the [architecture proposal](docs/architecture/architecture-proposal.md) come with the tasks that fill them.

## Layout

| Path | Holds |
|---|---|
| `crates/` | The Rust crates of the workspace. |
| `docs/` | Conventions, testing, crate pages, specification analyses and decision records. |

## Checks

`.agents/scripts/check.sh` checks formatting, runs Clippy and runs the tests across the workspace.

## Documentation

- [Conventions](docs/conventions.md)
- [Testing](docs/testing.md)
- [`lcp-protocol`](docs/crates/lcp-protocol.md)

## Licence

MIT, see [`LICENSE`](LICENSE).

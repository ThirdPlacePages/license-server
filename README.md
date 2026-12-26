# tpp_drm

An independent implementation, in Rust, of Readium LCP (License Content Protection) and LSD (License Status Document). The goal is to work with the LCP reading apps and publications that already exist; no compatibility with any reading app is claimed yet. What has been checked against other implementations, with their versions, is in [interoperability](docs/implementation/interoperability.md). It is designed as reusable library crates, with a command-line tool and an HTTP API as thin applications on top.

## State

Phase 4: the workspace holds these crates. The other crates of the [architecture proposal](docs/architecture/architecture-proposal.md), the command-line tool and the HTTP API among them, come with the tasks that fill them.

| Crate | Holds |
|---|---|
| [`lcp-protocol`](docs/crates/lcp-protocol.md) | License Documents, Status Documents and Problem Details |
| [`lcp-crypto`](docs/crates/lcp-crypto.md) | the basic encryption profile, resource encryption, signing and sealing |
| [`lcp-publication`](docs/crates/lcp-publication.md) | protection, inspection and decryption of EPUB and LCP for PDF |
| [`lcp-license`](docs/crates/lcp-license.md) | the licence record, issuing, rendering and signing licences, and [verifying](docs/crates/lcp-license-verification.md) licences from any server |
| [`lcp-store`](docs/crates/lcp-store.md) | storage of publications, licences, devices and events in PostgreSQL or SQLite, with the status lifecycle, purge and erasure |
| [`lcp-test-support`](docs/crates/lcp-test-support.md) | certificates and publications generated for tests |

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
- [Interoperability](docs/implementation/interoperability.md)
- [Licences](docs/crates/lcp-license.md) and [verifying them](docs/crates/lcp-license-verification.md)
- [Storage](docs/crates/lcp-store.md)

## Licence

MIT, see [`LICENSE`](LICENSE).

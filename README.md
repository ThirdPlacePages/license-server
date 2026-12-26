# tpp_drm

An independent implementation, in Rust, of Readium LCP (License Content Protection) and LSD (License Status Document). The goal is to work with the LCP reading apps and publications that already exist; no compatibility with any reading app is claimed yet. What has been checked against other implementations, with their versions, is in [interoperability](docs/implementation/interoperability.md). It is designed as reusable library crates, with a command-line tool and an HTTP API as thin applications on top.

## State

Phase 5: the libraries, the `lcp` command and the `lcp-api` server are built, on PostgreSQL or SQLite, with these crates of the [architecture proposal](docs/architecture/architecture-proposal.md). The only encryption profile built in is the basic one, which is for testing only. The post-quantum profiles and production hardening are not built.

| Crate | Holds |
|---|---|
| [`lcp-protocol`](docs/crates/lcp-protocol.md) | License Documents, Status Documents and Problem Details |
| [`lcp-crypto`](docs/crates/lcp-crypto.md) | the basic encryption profile, resource encryption, signing and sealing |
| [`lcp-publication`](docs/crates/lcp-publication.md) | protection, inspection and decryption of EPUB and LCP for PDF |
| [`lcp-license`](docs/crates/lcp-license.md) | the licence record, issuing, rendering and signing licences, and [verifying](docs/crates/lcp-license-verification.md) licences from any server |
| [`lcp-store`](docs/crates/lcp-store.md) | storage of publications, licences, devices and events in PostgreSQL or SQLite, with the status lifecycle, purge and erasure |
| [`lcp-service`](docs/crates/lcp-service.md) | the use cases of the server, its settings and its configuration loader |
| [`lcp-api`](docs/crates/lcp-api.md) | the HTTP API, a binary: the reader-facing routes of LCP and LSD, and the admin API |
| [`lcp-cli`](docs/crates/lcp-cli.md) | the `lcp` command |
| [`lcp-test-support`](docs/crates/lcp-test-support.md) | certificates and publications generated for tests |

## Running it

To try the server and the command line on your own machine, with throwaway keys and SQLite or PostgreSQL, follow [local setup](docs/operations/local-setup.md):

```sh
.agents/scripts/dev-setup.sh
cargo run -p lcp-api -- --config .dev/lcp.toml
```

The settings of a deployment are in [configuration](docs/operations/configuration.md).

## Layout

| Path | Holds |
|---|---|
| `crates/` | The Rust crates of the workspace. |
| `docs/` | Conventions, testing, crate and operation pages, specification analyses and decision records. |

## Checks

`.agents/scripts/check.sh` checks formatting, runs Clippy and runs the tests across the workspace.

## Documentation

- [Conventions](docs/conventions.md)
- [Testing](docs/testing.md)
- [Interoperability](docs/implementation/interoperability.md)
- [Local setup](docs/operations/local-setup.md) and [configuration](docs/operations/configuration.md)
- [HTTP API](docs/crates/lcp-api.md), [command line](docs/crates/lcp-cli.md) and [service](docs/crates/lcp-service.md)
- [Licences](docs/crates/lcp-license.md) and [verifying them](docs/crates/lcp-license-verification.md)
- [Storage](docs/crates/lcp-store.md)

## Licence

MIT, see [`LICENSE`](LICENSE).

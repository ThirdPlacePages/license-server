# 0016: Clean room and test material

- Status: Accepted
- Date: 2026-12-25

## Context

`AGENTS.md` asks for a clean-room build from the specifications, with the Go servers used only to observe behaviour, and for throwaway keys in tests. Reading apps validate licences against the root they embed (LCP-5.5.1-1), so no throwaway key can show that a released app opens our licences, and reading apps are partly closed (compatibility matrix). Decided during an unsupervised run in which the product owner role was delegated; each takes the recommended option of the open decisions.

Documents that bear on it:

- [Provenance](../implementation/provenance.md#clean-room-record): what was read so far.
- [Compatibility matrix](../implementation/compatibility-matrix.md#what-a-reading-app-checks) and its [decisions](../implementation/compatibility-matrix.md#decisions-for-the-product-owner).
- [Observation document](../implementation/observed-lcp-server.md): what the Go server's output holds.
- Record [0005](0005-no-edrlab-material-in-repository.md): no EDRLab material in the repository.
- [Open decisions](../implementation/open-decisions.md): OD-1, OD-2, OD-11, OD-12, OD-39, OD-68.

## Decision

### Go source (OD-1)

- No agent that writes or reviews production code opens, searches or quotes a `.go` file of either Go server.
- Behaviour comes from the specifications, the observation document and black-box runs of the Go server in containers outside the repository. What they cannot show stays unknown.
- `AGENTS.md` forbids translating or copying the Go code, not reading it, and is the product owner's to amend; until it states this rule, this record does.

### Fixtures from the Go server (OD-2)

- No file produced by a Go server is committed: no licence, Status Document or protected publication.
- Interoperability tests build and run the Go server outside the repository, in a container, at test time, and compare its output with ours. Without Docker they are reported as not run.
- Expected values in committed tests are written by us, from the specifications and our own throwaway keys.

### EDRLab's published test certificate (OD-11)

- Automated tests, interoperability tests included, use throwaway keys generated at test time by `lcp-test-support` (LCP-5.2.1-1 chains of our own).
- Hand-run reading-app checks may load EDRLab's published test certificate and private key from a path outside the repository. The pair is never committed, logged, copied into a report or placed in a test fixture.
- This is an exception to the throwaway-key rule of `AGENTS.md` (Secrets), limited to hand-run checks. `AGENTS.md` is the product owner's to amend; until it is, this record is the written exception.

### Manual reading-app checks (OD-12)

- Each release that claims compatibility with a reading app has a written checklist, run by hand by the product owner or the operator.
- Each claim names the app and its version, the encryption profile, the certificate used, and the date of the check (`AGENTS.md`, Compatibility is proven).

### Go tools with a throwaway chain (amendment, 2026-12-26)

`lcpchecker` checks the provider certificate against EDRLab's test root, which it embeds at build time. This was learned from the file names in `pkg/check/data/`, the clone's `docs/checker.md` and black-box runs, never from Go source ([provenance](../implementation/provenance.md#the-root-lcpchecker-embeds)). Decided, like the rest, while the product owner role was delegated.

- The interoperability script builds `lcpchecker` from a copy of the clone in which only the data file `pkg/check/data/cacert-edrlab-test.pem` is replaced by the run's throwaway root.
- `lcpserver` signs with the run's throwaway provider certificate and key, named in its configuration file.
- No `.go` file is opened or changed.
- EDRLab's test pair stays limited to hand-run reading-app checks. The script keeps the clone's `config/` and `pkg/test/` folders, where files are named after that pair, out of its containers.

### Human actions (OD-39, OD-68)

- Test-grade reading library for iOS and Android: EDRLab is asked for it before the first release that claims mobile compatibility (OD-39). Not done: no request has been sent.
- E-reader devices: none is bought until an operator has production access; then one current PocketBook and one current tolino (OD-68). Not done.

## Consequences

- Behaviour that black-box runs cannot show stays unknown until the product owner allows reading named source files, which this record does not.
- Interoperability tests need Docker and the Go server built outside the repository.
- Thorium and other apps can be checked by hand against licences signed with EDRLab's test certificate; no automated test proves compatibility with a released app.
- A run of an `lcpchecker` rebuilt with a throwaway root shows nothing about EDRLab's own root.
- No mobile compatibility is claimed until EDRLab supplies the test library; no e-reader compatibility is claimed before production licences.

## Sources

All read on 2026-12-25: the documents and records linked above and `AGENTS.md` (this repository, MIT); [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §5.2.1, §5.5.1, Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause. The amendment rests on the file names and `docs/checker.md` of [edrlab/lcp-server](https://github.com/edrlab/lcp-server) `27d193dcf5d51d2e9a61073d708ec7cfac1c2db4`, BSD 3-Clause, and on runs of its tools, on 2026-12-26.

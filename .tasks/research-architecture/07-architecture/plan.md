# 07: Architecture proposal

After: 03-lcp-analysis, 04-lsd-analysis, 05-cryptography-analysis, 06-publication-analysis

## Goal
Propose the workspace, its dependencies, the cryptographic architecture, our admin API and the storage model, and finish the feature matrix.

## Acceptance criteria
- AC3: `docs/architecture/architecture-proposal.md` shows the proposed crates and their dependencies, the cryptographic architecture, an outline of our own admin API covering sales and lending, and where EDRLab's confidential pieces and future encryption profiles plug in.
- AC1: the feature matrix also lists existing-server behaviour and proposed extensions.

## Specification
- LSD §3 for the reader-facing endpoints.
- LCP §4 and §5 for keys and certificates, §6 for what a profile is.
- Everything else through the four analyses and the matrix.

## Files
Owns:
- `docs/architecture/architecture-proposal.md`: create
- `docs/implementation/feature-matrix.md`: modify

Must not touch:
- `docs/specifications/`: owned by 03 to 06

## Steps
1. Read the proposal's decisions, `AGENTS.md` (Code), `.tasks/drm/idea.md` §3, §5 and §11, the four analyses and the observation document.
2. Crates: start from the idea's list (`lcp-core`, `lcp-protocol`, `lcp-license`, `lcp-status`, `lcp-crypto`, `lcp-crypto-providers`, `lcp-publication`, `lcp-publication-epub`, `lcp-publication-pdf`, `lcp-storage`, `lcp-db`, `lcp-server`; apps `lcp-cli`, `lcp-api`, `lcp-worker`). Keep a crate only with a concrete reason, and say what was merged or dropped and why. Give a table (responsibility, depends on, public surface) and a Mermaid dependency graph in which dependencies point inward.
3. Third-party crates, one table: need (AES-CBC, SHA-256, RSA signing and verification, X.509 and revocation lists, random numbers, zeroising secrets, base64, JSON, canonical JSON, date-time, URI templates, ZIP, Deflate, XML, PDF reading for `numberOfPages`, async runtime, HTTP, database, CLI, OpenAPI, logging, test containers), candidate or "write our own" with the reason (never for a cryptographic primitive), version, licence, last release, open advisories at <https://rustsec.org>, date checked. Read each from the registry or repository, never from memory. Treat any advisory on a signing or cipher crate as a risk and say how it bears on a server.
4. Cryptographic architecture:
   - the smallest profile abstraction that serves the basic profile and an EDRLab production profile;
   - where EDRLab's certificate, private key and library are supplied from outside the repository, giving the options their unknown interface leaves open;
   - content key generation, IVs and the random source;
   - which secrets are stored, how they are protected at rest, and how passphrases and user keys are handled (LCP §4.4);
   - private key loading, certificate validity, expiry and rotation, revocation list handling;
   - zeroising and keeping secrets out of logs and errors;
   - where a future profile plugs in, disabled by default and never issued to a legacy reader.
5. Our admin API, as an outline of resources and operations, covering publications, permanent and loan licences, renew, return, revoke, cancel and status lookup, and the error format. Name authentication options without choosing one.
6. Reader-facing side: the LSD endpoints and how a fresh licence is produced. Lay out the choice between storing user data and asking the operator's system for it.
7. Storage for PostgreSQL and SQLite: main tables, the transaction boundary of each status transition, and the personal data held.
8. Publication processing, the CLI commands and the worker. Propose the worker only for work that needs it. Whether our tools verify licences, and which matrix rows noted `validation` they check, is an open choice.
9. Say which parts are reusable on their own, and whether a clean-room implementation is feasible, with reasons.
10. End with the open architecture choices, each with 2 to 4 options and a recommendation, under `## Decisions for the product owner`.
11. Add to the feature matrix a second table, `## Server features and extensions`, with the same columns: `SRV-<n>` rows for behaviour of the observed server that no specification requires (class `existing-server behaviour`, source an `OBS-` ID) and `EXT-<n>` rows for anything we propose beyond the specifications (class `proposed extension`). `Lines` and `Level` are `-`.
12. Apply the matrix corrections listed in your brief. Never renumber, reuse or delete an ID: a new row takes the next free number of its section, and a row that should not exist keeps its ID with the reason in `Notes` and class `out of scope`. Update the counts.

## Tests
New:
- None: documentation.

Run (affected only):
- Coverage, each line ending `uncovered: []`:

```bash
S=/Users/db/dev/tpp_drm_refs/lcp-specs
C=/Users/db/dev/tpp_drm_refs/work/01-feature-matrix/coverage.py
M=docs/implementation/feature-matrix.md
mkdir -p .test-logs
{ python3 -I $C $S/releases/lcp/latest.md $M LCP
  python3 -I $C $S/releases/lsd/latest.md $M LSD
  python3 -I $C $S/notes/lcp-for-pdf.md $M PDF
  echo "exit $?"; } > .test-logs/07-architecture-coverage.log 2>&1
```

- The check in `../doc-rules.md`.

## Docs
- `docs/architecture/architecture-proposal.md`: new, 400 to 600 lines.
- `docs/implementation/feature-matrix.md`: second table and corrections.

## Flags
Cryptographic design (PO approval).

## Manual checks
None.

## Notes
- Every choice that `AGENTS.md` reserves for the product owner is presented as an open choice, not stated as settled.
- No code, `Cargo.toml` or crate directory: this task creates documents only.

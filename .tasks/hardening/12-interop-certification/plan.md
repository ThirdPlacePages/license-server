# 12: Interoperability matrix and certification requirements

After: 11-security-review

## Goal

Re-run every interoperability script on the final code and record the results; bring the compatibility matrix and the interoperability page up to date with what is proven, by profile and tool; and write the certification requirements from EDRLab's public pages, each mapped to where this implementation stands and the human steps left.

## Acceptance criteria

- AC7: the files under Scope exist and describe the system as built. Here: "Interoperability matrix brought up to date; certification requirements".
- Idea, Phase 7: "Interoperability matrix is complete." "Certification requirements are understood."
- Proposal, Protocol and compatibility: "The existing tests and interoperability scripts stay green." "The published EDRLab certification process is described from public sources; nobody is contacted."
- `AGENTS.md`, Compatibility is proven: every claim names the profile and the client or server, and rests on a test.

## Specification

- `docs/implementation/compatibility-matrix.md` (its Certification part, read from EDRLab's FAQ, provider steps and pricing pages) and `docs/implementation/interoperability.md` as they stand.
- Record 0016 (clean room, no EDRLab material in the repository, throwaway roots for `lcpchecker`; no `.go` file is opened).

## Files

Owns:
- `docs/implementation/interoperability.md`: modify (result rows from `--record` runs, the summary)
- `docs/implementation/compatibility-matrix.md`: modify (Verification by specification section, Test tools, Certification: shortened to a link to the new page)
- `docs/implementation/certification.md`: create
- `docs/implementation/edrlab-questions.md`: modify, mark answered questions with their public source, add new ones
- `docs/testing.md`: modify, under `## Interoperability` only, the scripts' list if one is missing

Must not touch:
- The interoperability scripts and code: a script that fails because of its own defect is reported; a failure in our code is reported with the log line (the orchestrator schedules a fix and re-runs this section's script).
- `README.md` and the root files: 13.

## Steps

1. Read `docs/implementation/{interoperability,compatibility-matrix,edrlab-questions,risk-register,feature-matrix}.md`, `docs/testing.md` (`## Interoperability`), and the header of each script under `.agents/scripts/interop-*.sh` (options, what each needs).
2. Check Docker, the `lcp-server` clone at `$LCP_SERVER_SRC` or `../tpp_drm_refs/lcp-server` (tag `v2.1.0`), then run with `--record`, one at a time: `interop-lcpencrypt.sh`, `interop-licensing.sh`, `interop-server.sh` (interfaces 10), `interop-pq.sh` (post-quantum 08), and any other `interop-*.sh` present on the tip. A script that says "not run" is recorded as not run with its reason. Each result row names the date, commit, the tool and its version, the profile, and pass, fail and warning counts.
3. `interoperability.md`: the summary at the top lists every check, its tool and version, the profile, the last result and date; the per-script sections keep their tables.
4. `compatibility-matrix.md`: in Verification by specification section, each row's evidence column names the test or script that proves it now (unit tests against vectors written from the specification, OpenSSL, `lcpencrypt`, `lcpchecker` against our licences and our server, schemas); nothing for a reading app, since none was tried (Reading apps section unchanged except a sentence saying so, dated); Test tools as run; the Certification part replaced by a short paragraph linking `certification.md`.
5. `certification.md`, from EDRLab's public pages, each fetched again on the day (the FAQ, the provider steps, the pricing and dues pages that `compatibility-matrix.md` cites, and any page they link about certification or robustness), with the date read; no one contacted, no confidential material:
   - Each requirement in a table: the step or rule, what EDRLab asks (quoted briefly or paraphrased), the source, where we stand (built and tested here, with the evidence; not applicable with the reason; or a human step), and the human steps marked `(human: PO)`: sign the LCP agreement, receive the production certificate and whatever EDRLab provides confidentially (it stays outside the repository: record 0005, 0016), integrate it, test with the reading apps EDRLab names, send the licence samples (b1, b2, b3, l1, l2) with their passphrases.
   - How to produce each sample with our CLI or API (commands, statuses through `revoke`, `cancel`, an expired loan), so the owner can make them once production material exists.
   - Open questions (the library and patch script of step 6 for a server not written in Go; Robustness Rules for a server), carried from `edrlab-questions.md`.
   - What this repository cannot claim before certification (no "LCP Certified", no compatibility with a reading app).

## Tests

New: none. The scripts' runs of step 2.

Run (affected only):
- The `interop-*.sh` scripts of step 2, with `--record`

## Docs

- As in steps 3 to 5.

## Flags

Runs Docker and the Go tools in containers (record 0016); needs the network for the first builds. Human steps listed in `certification.md`.

## Manual checks

- (human: PO) Try the licences in the reading apps EDRLab names once production or EDRLab test material is available; expected: as `certification.md` says.

## Notes

- Never open a `.go` file: the scripts build the Go tools from the clone in containers; describe what they print, not their source.
- Public pages may have changed since Phase 0: where they differ from `compatibility-matrix.md`, the new page wins, and the difference is noted with both dates.

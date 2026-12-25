# 08: Compatibility matrix and provenance

After: 07-architecture

## Goal
Say how compatibility will be proven for each kind of reading app, what certification asks, and where everything in these documents came from.

## Acceptance criteria
- AC4: `docs/implementation/compatibility-matrix.md` says, for Thorium desktop, Readium-based iOS apps, Readium-based Android apps and e-reader hardware, how compatibility will be verified, with which profile, and what is blocked on EDRLab.
- AC5: `docs/implementation/provenance.md` records each source used, its licence and how it was used.
- The certification process and the differences between the two Go servers, which Phase 0 of the idea asks for, are documented from public sources.

## Specification
- LCP §5.5 and §6: what a reading app validates.
- <https://edrlab.org/?p=9165>: provider steps and test tools.
- <https://github.com/readium/swift-toolkit/blob/develop/docs/Guides/Readium%20LCP.md> and <https://github.com/readium/kotlin-toolkit/blob/develop/docs/guides/lcp.md>: the toolkits need EDRLab's private library.
- <https://www.edrlab.org/readium-lcp/certified-apps-servers/>: a page titled "LCP adopters". It lists adopters; do not call them certified unless it says so.
- <https://github.com/readium/readium-lcp-server> and <https://github.com/edrlab/lcp-server>: their READMEs and documentation pages only, never their source.

## Files
Owns:
- `docs/implementation/compatibility-matrix.md`: create
- `docs/implementation/provenance.md`: create

Must not touch:
- every other file under `docs/`

## Steps
1. Compatibility matrix, one row per class (Thorium desktop, iOS apps, Android apps, e-reader hardware): profile that can be tested, what is needed from EDRLab, verification method, who runs it, what is blocked, and evidence so far. We have implemented nothing, so no row claims compatibility.
2. Open each source before stating what an app can open. Where only an inference is possible, mark it.
3. Second table: one row per specification section that has `required` rows in the feature matrix, saying what can verify it: specification test vectors, `lcpchecker`, exchange with the observed server in both directions, a reading app, or nothing yet.
4. A section on certification: the steps, test tools and sample material EDRLab asks of a provider, and what it says about fees and confidential deliveries.
5. A section on the two Go servers: the differences their public READMEs and documentation state. Say what was not established.
6. Provenance, one table: source, URL, version or commit, licence, how it was used (specification, observation, client behaviour, fact), and which document used it. Build it from the `## Sources` section of every document under `docs/`, plus the specifications' commit, the observed server's tag and commit, the reading app commits and the Rust crate registry.
7. State the clean-room record: what the documents rest on; which sections of this task reported opening a `.go` file, taken from your brief; and that during the proposal-stage lookup an agent read the Go servers' routing and request handling source to list their endpoints for scoping, and nothing from it was copied into the repository.
8. List any entry under a `## Sources` section whose URL you could not open.

## Tests
New:
- None: documentation.

Run (affected only):
- The check in `../doc-rules.md`.

## Docs
- `docs/implementation/compatibility-matrix.md`: new.
- `docs/implementation/provenance.md`: new.

## Flags
None.

## Manual checks
None.

## Notes
- 300 to 400 lines for both documents together.

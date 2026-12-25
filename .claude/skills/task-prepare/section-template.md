# <NN>: <Section title>

After: <- | NN-name, NN-name>

## Goal
<One or two sentences.>

## Acceptance criteria
- AC<n>: <quoted from the proposal>
- <criteria specific to this section>

## Specification
- <specification, section, URL>: <what it requires here>

"None." when the section has no protocol behaviour.

## Files
Owns:
- `<path>`: create | modify | delete

Must not touch:
- `<path>`: owned by <NN>

## Steps
1. <A concrete step naming real paths and symbols (or the ones it creates), and the existing code whose pattern to follow.>

## Tests
New:
- `<test function or file>`: <what it proves>

Run (affected only):
- `cargo test -p <crate>`

## Docs
- `docs/<file>.md`: <what changes>

## Flags
<Any of: database migration; HTTP contract change (regenerate the OpenAPI snapshot); public crate API change; new dependency; cryptographic design (PO approval); human steps. "None." when there are none.>

## Manual checks
<Steps a person runs after merge that tests cannot cover, such as opening a publication in a reading app, each with its expected result, and who runs it. "None." when there are none.>

## Notes
<Hotspots, gotchas, issues this closes (`Closes #n`). Omit the section when empty.>

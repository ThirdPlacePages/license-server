# Review checklist

Attack the diff with this list. Read [principles.md](principles.md) (P1 to P5, house style, and **Known decisions**: do not re-flag those) and each lens the diff touches:

* [protocol.md](protocol.md): LCP and LSD documents, publication processing, and any parsing of outside input;
* [crypto.md](crypto.md): encryption, signatures, keys, passphrases, certificates;
* [api.md](api.md): HTTP API, CLI, worker and their configuration;
* [data.md](data.md): storage, transactions, migrations, licence and status state.

The lenses rank severity as Critical and High (report as `Blocker`), Medium (`Should fix`) and Low (`Nit`). Cite an item's check ID in a finding that rests on it.

## Intent
- Does the section do what its section plan says, and meet each acceptance criterion it claims? Is anything built that the plan does not ask for?
- Is it the simplest solution and appropriately scoped? Flag a diff that bundles separable changes.
- Would another engineer understand it without the author?

## Correctness
Logic, edge cases, races, cancellation, error handling, state consistency.

## Security
Hostile input; authentication and authorization; IDOR; information leakage; secrets and personal data in logs, errors or `Debug` output.

## Protocol (priority 1)
- Each protocol behaviour traces to a specification section that says what the code does. Invented behaviour is a `Blocker`.
- Each compatibility claim has a test against something our code did not produce.
- Code translated or copied from a reference implementation is a `Blocker`.

## Rust
- No reachable panic: `unwrap`, `expect`, `panic!`, `unreachable!`, unchecked indexing or slicing, integer overflow, lossy `as` casts on outside values.
- `unsafe` needs a reason a safe API cannot meet.
- Blocking and CPU-heavy work (encrypting a publication) stays off the async runtime's worker threads. No lock or database transaction is held across an `.await` on unrelated I/O.
- Errors are typed, keep their cause, and are not swallowed.

## Simplicity
Challenge every abstraction and prefer deletion. Can two types become one? Does a new helper duplicate one that exists, or something `std` or a current dependency already does?

## Maintainability and style
- The code reads like its neighbours, and the public API is as small as its callers need.
- **Comments are a defect unless truly unavoidable**; rustdoc belongs on the public items of library crates and nowhere else (`AGENTS.md`).

## Dependencies
A new dependency is justified, maintained, licence-compatible and free of open advisories, with only the features needed. Library crates stay free of application dependencies.

## Performance
Raise only obvious concerns, with evidence.

## Tests
- Do the tests prove the claims in the plan and the acceptance criteria? Does new behaviour have tests, and the fixed bug a regression test? Look for happy-path-only suites, and a test that cannot fail.
- Storage tests use the real database engine, never an in-memory fake or a mocked repository.
- The known flaky tests in `docs/testing.md` are not findings.

## Research and specification documents
- Every claim cites its source: a specification section, a URL, or observed behaviour with how it was observed. Open the decisive sources and check they say it.
- Fact, inference and open question are told apart. Reference implementations are described in our words, without their code.

## Docs
Docs are updated in the same change when behaviour changed, describe the system as built, and never link into `.tasks/`.

## Design
Ignore the implementation and design the section from scratch. Is there a dramatically simpler design, existing code that already solves it, or a maintained crate that makes it unnecessary? Name the risks: technical debt, hidden assumptions, data migration, operations, and what the next section will trip over.

## Not findings
- Backwards compatibility with our own earlier APIs, schema or data: nothing is released. Compatibility with the specifications and existing clients is a finding.
- Decisions recorded in the proposal, the plan, `docs/decisions/` or `principles.md` Known decisions, unless the implementation of them is broken.

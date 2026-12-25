# Review principles

These apply to every review. The lenses build on them. When the repo does something else on purpose (see **Known decisions**), respect it and note the trade-off instead of flagging it.

## P1: Outside input is hostile
Publications, licences, status documents, requests and configuration are parsed once, at the boundary, into validated types. Code past the boundary takes those types, not raw strings, bytes or JSON values. Parsing is bounded in size and depth and never panics.

## P2: Secrets are types
Keys and passphrases live in types that redact `Debug`, do not implement `Display` or `Serialize` (unless serialising is the wire format), and zeroise on drop where practical. A bare `String` or `Vec<u8>` holding a secret is a finding.

## P3: Make invalid states unrepresentable
Licence and status states are enums with explicit transitions. Identifiers of different things are different types. Prefer this to re-checking a condition in every caller.

## P4: Each layer does its own job

| Layer | Owns |
|---|---|
| Apps (API, CLI, worker) | authentication, input shape, mapping results to responses and exit codes, rate limiting, configuration |
| Services | authorization, business rules, lifecycle transitions, the transaction boundary |
| Domain, protocol, cryptography | the specification: types, validation, serialisation, signatures, encryption; no I/O beyond what the caller passes in |
| Storage | queries, constraints, concurrency |

A layer does not rely on a check it cannot see: a service is reachable from the API, the CLI and the worker.

## P5: The database is the last line of defence
Uniqueness and "one X per Y" rules are constraints. A state change is conditional on the state it expects. A check followed by a write, with nothing in the database to stop a concurrent one, is a race.

## House style for fix sketches

A fix sketch looks like code already in the repo, or the implementer has to rewrite it:

- `Result` with the crate's own error type and `?`; no `unwrap` or `expect`.
- Newtypes and enums over bare strings, integers and booleans.
- No traits or generics with a single implementation and no second caller in sight.
- No comments; rustdoc on new public items of library crates.

## Known decisions: do not re-flag these as findings

- The legacy profile uses the algorithms the specification mandates. A mandated algorithm is a finding only where it is used outside that profile.
- Post-quantum cryptography is a separate, explicitly versioned, experimental capability, disabled by default.
- PDF support may follow EPUB. Language bindings, a GUI, multi-tenancy, custom post-quantum licence formats and further database backends are deferred: do not ask for them.
- Domain operations are synchronous where practical, and async starts at I/O boundaries.

Add a decision here when the PO settles one that reviewers keep raising.

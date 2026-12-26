# lcp-protocol

`lcp-protocol` is the library for License Documents, Status Documents and Problem Details: strict parsing, validation, serialisation and the canonical form of LCP §5.3. It takes no HTTP framework, database or async runtime, emits no logs and uses no other crate of this workspace ([architecture proposal, Crates](../architecture/architecture-proposal.md#crates)).

## Modules

### json

Strict, bounded parsing of bytes into our own value tree ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md)). `parse(input, limits)` returns a `Value` or a `JsonError`.

**How it is built.** An input longer than `Limits::max_bytes` (default 1 MiB) is refused first, then the whole input is checked to be UTF-8. `serde_json` then reads it: it refuses any breach of the RFC 8259 grammar, a byte-order mark and lone surrogate escapes (all as `Syntax`), and tells a truncated input apart. Data after the value is checked separately. Our visitor builds the tree and enforces what `serde_json` does not:

- Each array or object adds one level of depth. The limit is `Limits::max_depth` (default 32), never above `MAX_DEPTH_CEILING` (100), which is below `serde_json`'s own recursion limit.
- Member names are unique within an object. They are compared after escapes are decoded, so `"a"` and `"\u0061"` are one name.
- The path to a value is borrowed down the recursion, and a `JsonPointer` is built only for an error.

`serde_json::Value` is not used, as it keeps the last of duplicate members. `serde_json`'s `arbitrary_precision` feature must stay off: it hands numbers to a visitor as objects.

**Errors.** `TooLarge`, `TooDeep`, `InvalidUtf8` (with the byte offset), `Truncated`, `Syntax` and `TrailingData` (with line and column) and `DuplicateMember` (with a `JsonPointer`). No message holds a value from the input or `serde_json`'s own text.

**The tree.** `Object` keeps its members in document order. `Number` holds integers within the `u64` and `i64` ranges exactly. Anything else (a fraction, an exponent, `-0`, a larger integer) is only marked as not an integer: its literal is not kept. `Array` and `Object` have no public way to add to them, so no caller can build a tree deeper than the parser allows, and code that recurses over a tree is safe.

**Pointers.** A `JsonPointer` displays as RFC 6901 (`/links/0/length`, `~0` for `~`, `~1` for `/`). Member names come from the input, so characters outside U+0020 to U+007E display as `\u{XXXX}` and a name is cut after 64 characters, followed by `...`.

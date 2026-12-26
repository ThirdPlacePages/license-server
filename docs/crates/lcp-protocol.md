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

### canonical

The canonical form of LCP §5.3, the bytes a License Document's signature covers ([record 0010](../decisions/0010-canonical-form-and-signing.md), [record 0017](../decisions/0017-reading-and-canonicalising-documents.md)). `canonical_bytes(value, form)` returns them for a value tree. Removing the `signature` member (rule 1) is the caller's.

**Rules.** Members are ordered by name, by Unicode code point, at every level, inside arrays too. Arrays keep their order. Integers are written in decimal. Strings are UTF-8 without normalisation. There is no whitespace between tokens.

**The two forms** differ only in how strings, member names included, are escaped. Both write `"` and `\` as `\"` and `\\`, and every character not named here raw.

| `CanonicalForm` | Source | U+0008, U+0009, U+000A, U+000C, U+000D | Other U+0000 to U+001F | U+2028, U+2029 |
|---|---|---|---|---|
| `Specification` | LCP §5.3 rule 5, read literally | `\u00XX`, upper-case hex | `\u00XX`, upper-case hex | raw |
| `ObservedServer` | what the observed server signs ([OBS-14](../implementation/observed-lcp-server.md)) | `\b`, `\t`, `\n`, `\f`, `\r` | `\u00xx`, lower-case hex | `\u2028`, `\u2029` |

A string free of U+0000 to U+001F, U+2028 and U+2029 has the same bytes in both. `CanonicalForm::ALL` lists both for a verifier to try.

**The reading neither produces.** OBS-14 names a second reading of rule 5: the two-character escapes where JSON has them, upper-case hex for the other control characters, U+2028 and U+2029 raw. A License Document signed that way does not verify when its signed strings hold both:

- U+0008, U+0009, U+000A, U+000C or U+000D, and
- U+2028, U+2029, or one of U+000B, U+000E, U+000F, U+001A to U+001F.

With only one of the two groups, one of the forms gives the same bytes. No producer of that reading is known ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md)).

**Refusals.** A number that is not an integer (a fraction, an exponent, `-0`, or an integer beyond the `u64` and `i64` ranges) is `CanonicalError::UnsupportedNumber`, with the pointer of the first one in canonical order. No string is refused: a document we did not create may hold any character, and the two forms exist to verify it.

**Compact JSON.** `Value::to_json_bytes` is the same writer for serialising a document: it keeps member order, escapes as `ObservedServer` and cannot fail. A number that is not an integer is written from its `f64` value (`1E2` as `100.0`), so its text can differ from the input's. The output reads back to an equal tree, but it can be longer than the input it came from, so reading it back may need a larger `Limits::max_bytes`.

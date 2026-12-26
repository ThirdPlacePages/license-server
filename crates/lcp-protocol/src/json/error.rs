use super::pointer::JsonPointer;

/// Why [`parse`](super::parse) refused an input. No message holds a value from the input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum JsonError {
    /// The input is longer than [`Limits::max_bytes`](super::Limits::max_bytes).
    #[error("the input is larger than {limit} bytes")]
    TooLarge {
        /// The size limit that applied.
        limit: usize,
    },
    /// Arrays and objects are nested deeper than allowed.
    #[error("the input nests deeper than {limit} levels")]
    TooDeep {
        /// The depth limit that applied.
        limit: usize,
    },
    /// The input is not UTF-8.
    #[error("the input is not valid UTF-8 at byte {offset}")]
    InvalidUtf8 {
        /// The number of valid bytes before the first invalid one.
        offset: usize,
    },
    /// The input ends before the value does, or holds no value.
    #[error("the input ends inside a JSON value")]
    Truncated,
    /// Any other breach of RFC 8259, lone surrogate escapes included, as serde_json reports it.
    #[error("invalid JSON at line {line}, column {column}")]
    Syntax {
        /// The line of the breach, counted from 1.
        line: usize,
        /// The column of the breach, in bytes.
        column: usize,
    },
    /// Something other than whitespace follows the value.
    #[error("data after the JSON value at line {line}, column {column}")]
    TrailingData {
        /// The line where the extra data starts, counted from 1.
        line: usize,
        /// The column where the extra data starts, in bytes.
        column: usize,
    },
    /// An object holds two members of the same name, escapes decoded.
    #[error("duplicate member name at \"{path}\"")]
    DuplicateMember {
        /// The member that is repeated.
        path: JsonPointer,
    },
}

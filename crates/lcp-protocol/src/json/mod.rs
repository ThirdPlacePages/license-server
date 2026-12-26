//! Strict, bounded JSON parsing.
//!
//! [`parse`] turns bytes into our own [`Value`] tree, which keeps object members in document
//! order and integers exactly, or refuses them with a typed [`JsonError`].
//!
//! `serde_json` reads the input and refuses any breach of the RFC 8259 grammar, a byte-order mark
//! and lone surrogate escapes. This module adds what `serde_json` does not do:
//!
//! - a size limit and a UTF-8 check before the input is read;
//! - a depth limit ([`Limits`], never above [`MAX_DEPTH_CEILING`]);
//! - refusal of duplicate member names;
//! - numbers that are not integers marked as such, without their literal.
//!
//! The limits and these choices are recorded in decision record 0017
//! (`docs/decisions/0017-reading-and-canonicalising-documents.md`).

mod error;
mod parse;
mod pointer;
mod value;
mod write;

pub use error::JsonError;
pub use parse::{Limits, MAX_DEPTH_CEILING, parse};
pub use pointer::JsonPointer;
pub(crate) use value::NumberKind;
pub use value::{Array, JsonType, Number, Object, Value};

//! Why a document could not be built.
//!
//! The builders refuse what decision records 0010 and 0011 (`docs/decisions/`) do not let us
//! write. No message holds a value given to a builder.

use std::fmt;

use crate::link::LinkRelation;
use crate::violation::ProtocolError;

/// A field of a document being built.
///
/// It displays as the path with its array position filled in: `links[2].href`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Field {
    /// The dotted path of the member, with `[]` for an array, such as `links[].href`.
    pub name: &'static str,
    /// The position in that array.
    pub index: Option<usize>,
}

impl fmt::Display for Field {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (self.index, self.name.split_once("[]")) {
            (Some(index), Some((array, member))) => write!(f, "{array}[{index}]{member}"),
            _ => f.write_str(self.name),
        }
    }
}

/// Why a builder refused its input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum BuildError {
    /// A string holds U+0000 to U+001F, U+2028 or U+2029 (record 0010).
    #[error("{field} holds a control character, U+2028 or U+2029")]
    ForbiddenCharacter {
        /// The string.
        field: Field,
    },
    /// A value that must not be empty is.
    #[error("{field} is empty")]
    Empty {
        /// The empty value.
        field: Field,
    },
    /// A value is not an RFC 3986 URI with a scheme.
    #[error("{field} is not a URI")]
    NotUri {
        /// The value.
        field: Field,
    },
    /// A templated value is not an RFC 6570 URI Template.
    #[error("{field} is not a URI Template")]
    NotUriTemplate {
        /// The value.
        field: Field,
    },
    /// A link is templated where the document allows no template.
    #[error("{field} is templated where no template is allowed")]
    Templated {
        /// The `href` of the link.
        field: Field,
    },
    /// A link the document must hold is absent.
    #[error("no link with the relation {rel}")]
    MissingLink {
        /// The relation that no link has.
        rel: LinkRelation,
    },
    /// Two links are identical.
    #[error("link {index} repeats an earlier link")]
    DuplicateLink {
        /// The position of the later one.
        index: usize,
    },
    /// A date falls outside the years 0000 to 9999 once in UTC.
    #[error("the date is outside the years 0000 to 9999")]
    DateOutOfRange,
    /// What the builder wrote was refused by the crate's own reader: a defect of the builder.
    #[error("the built document does not read back: {0}")]
    NotReadable(ProtocolError),
}

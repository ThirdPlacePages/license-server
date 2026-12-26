//! What is wrong with a License or Status Document, and why one is refused.
//!
//! An *error* refuses the document: [`ProtocolError::Invalid`] holds them all. A *warning* keeps
//! it: the document records it. Which breach is which is recorded in decision record 0017
//! (`docs/decisions/0017-reading-and-canonicalising-documents.md`).

use std::fmt;

use crate::json::{JsonError, JsonPointer, JsonType};

/// The most errors, and the most warnings, kept for one document.
pub const MAX_VIOLATIONS: usize = 100;

/// One breach of a rule. Its message holds no value from the input.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// The member at fault, or where the missing one belongs.
    pub path: JsonPointer,
    /// What is wrong with it.
    pub kind: ViolationKind,
    /// Feature-matrix ID of the rule broken, such as "LCP-3.5-8" or "LSD-schema-2".
    pub requirement: &'static str,
}

impl fmt::Display for Violation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "\"{}\": {} ({})", self.path, self.kind, self.requirement)
    }
}

/// The ways a document can break a rule.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ViolationKind {
    /// A required member is absent.
    #[error("required member is missing")]
    MissingMember,
    /// A value is not of the JSON type its member takes.
    #[error("expected {expected}")]
    WrongType {
        /// The type the member takes.
        expected: JsonType,
    },
    /// A link's `rel` is neither a string nor a non-empty array of strings.
    #[error("expected a string or a non-empty array of strings")]
    RelNotStrings,
    /// A number is not an integer.
    #[error("not an integer")]
    NotInteger,
    /// A number is outside the range its member takes.
    #[error("number out of range")]
    OutOfRange,
    /// A date is not an RFC 3339 `date-time`.
    #[error("not an RFC 3339 date-time")]
    NotRfc3339,
    /// Key material is not in standard padded Base64.
    #[error("not standard padded Base64")]
    NotBase64,
    /// A value is not one of those its member allows.
    #[error("value not allowed here")]
    UnknownValue,
    /// A required link is absent.
    #[error("no link with the relation {rel}")]
    MissingLink {
        /// The relation that no link has.
        rel: &'static str,
    },
    /// Warning: a value is not a URI where one is expected.
    #[error("not a URI")]
    NotUri,
    /// Warning: a templated `href` is not a URI Template.
    #[error("not a URI Template")]
    NotUriTemplate,
    /// Warning: a link's `length` is not a non-negative integer.
    #[error("not a non-negative integer")]
    InvalidLength,
    /// Warning: a link's `hash` is not 32 bytes in Base64 or hex.
    #[error("not a SHA-256 in Base64 or hex")]
    InvalidHash,
    /// Warning: a `print` or `copy` right is negative.
    #[error("negative, read as unconstrained")]
    NegativeRight,
    /// Warning: an object holds a member it must not.
    #[error("member not allowed here, ignored")]
    ExtraMember,
    /// Warning: a link is identical to an earlier one.
    #[error("link repeats an earlier link")]
    DuplicateLink,
    /// Warning: a link is templated where it should not be.
    #[error("templated where the specification expects no template")]
    TemplatedLink,
}

/// The errors of a refused document, or the warnings of a kept one, in the order found.
///
/// Only the first [`MAX_VIOLATIONS`] are kept; the others are counted.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Violations {
    list: Vec<Violation>,
    omitted: usize,
}

impl Violations {
    /// Iterates over the violations kept.
    pub fn iter(&self) -> std::slice::Iter<'_, Violation> {
        self.list.iter()
    }

    /// The number of violations kept.
    pub fn len(&self) -> usize {
        self.list.len()
    }

    /// Whether there is no violation.
    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }

    /// Violations found beyond [`MAX_VIOLATIONS`], counted but not kept.
    pub fn omitted(&self) -> usize {
        self.omitted
    }

    /// Keeps the first [`MAX_VIOLATIONS`] and counts the rest.
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "used by the Status Document reader of the next section"
        )
    )]
    pub(crate) fn push(&mut self, violation: Violation) {
        if self.list.len() < MAX_VIOLATIONS {
            self.list.push(violation);
        } else {
            self.omitted += 1;
        }
    }
}

impl fmt::Display for Violations {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let count = self.list.len() + self.omitted;
        write!(f, "the document breaks {count} rule(s)")?;
        if let Some(first) = self.list.first() {
            write!(f, ", first {first}")?;
        }
        Ok(())
    }
}

/// Why a document could not be read. No message holds a value from the input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ProtocolError {
    /// The input is not JSON within the limits.
    #[error(transparent)]
    Json(#[from] JsonError),
    /// The input is JSON, but breaks rules that refuse the document.
    #[error("{0}")]
    Invalid(Violations),
}

#[cfg(test)]
mod tests {
    use super::*;

    fn violation(index: usize) -> Violation {
        Violation {
            path: JsonPointer::root().member("links").index(index),
            kind: ViolationKind::WrongType {
                expected: JsonType::Object,
            },
            requirement: "LCP-3.5-1",
        }
    }

    #[test]
    fn names_the_member_and_the_requirement() {
        assert_eq!(
            violation(0).to_string(),
            r#""/links/0": expected object (LCP-3.5-1)"#
        );
    }

    #[test]
    fn keeps_the_first_violations_and_counts_the_rest() {
        let mut violations = Violations::default();
        assert!(violations.is_empty());
        for index in 0..MAX_VIOLATIONS + 5 {
            violations.push(violation(index));
        }
        assert_eq!(violations.len(), 100);
        assert_eq!(violations.omitted(), 5);
        assert!(!violations.is_empty());
        assert!(violations.iter().cloned().eq((0..100).map(violation)));
        assert_eq!(
            violations.to_string(),
            r#"the document breaks 105 rule(s), first "/links/0": expected object (LCP-3.5-1)"#
        );
        assert_eq!(
            ProtocolError::Invalid(violations.clone()).to_string(),
            violations.to_string()
        );
    }

    #[test]
    fn displays_an_empty_list() {
        assert_eq!(
            Violations::default().to_string(),
            "the document breaks 0 rule(s)"
        );
    }

    #[test]
    fn carries_the_json_error() {
        let error = ProtocolError::from(JsonError::Truncated);
        assert_eq!(error, ProtocolError::Json(JsonError::Truncated));
        assert_eq!(error.to_string(), JsonError::Truncated.to_string());
    }
}

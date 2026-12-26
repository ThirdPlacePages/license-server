//! The canonical form of LCP §5.3: the bytes a License Document's signature covers.
//!
//! [`canonical_bytes`] writes a value tree with:
//!
//! - object members ordered by name, by Unicode code point, at every level, inside arrays too
//!   (rule 2);
//! - array elements in their order (rule 3);
//! - integers in decimal, and every other number refused (rule 4; decision records 0010 and 0017);
//! - strings, names included, as UTF-8 without normalisation, escaped as the [`CanonicalForm`]
//!   says (rule 5);
//! - no whitespace between tokens (rule 6).
//!
//! Rule 1, removing the `signature` member, is the caller's: the tree is written as it is
//! (`LicenseDocument::canonical_bytes` removes it).
//!
//! # The two forms
//!
//! [`CanonicalForm::Specification`] reads rule 5 literally. [`CanonicalForm::ObservedServer`] is
//! what the observed server signs (OBS-14, `docs/implementation/observed-lcp-server.md`). Record
//! 0010 asks for both, so that a signature can be checked against either. Strings without U+0000
//! to U+001F, U+2028 and U+2029 have the same bytes in both.
//!
//! OBS-14 names a second reading of rule 5, which neither form produces: the two-character escapes
//! where JSON has them, upper-case hex for the other control characters, U+2028 and U+2029 raw. A
//! License Document signed that way does not verify when its signed strings hold both one of
//! U+0008, U+0009, U+000A, U+000C or U+000D, and one of U+2028, U+2029, U+000B, U+000E, U+000F or
//! U+001A to U+001F. With only one of the two groups, one of the forms gives the same bytes
//! (record 0017, `docs/decisions/0017-reading-and-canonicalising-documents.md`).

use crate::json::{JsonPointer, Value};

/// Whether a string may go into a document we sign: it holds none of U+0000 to U+001F, U+2028 and
/// U+2029, so both [`CanonicalForm`]s write the same bytes for it (decision record 0010,
/// `docs/decisions/0010-canonical-form-and-signing.md`). The builders of this crate refuse every
/// other string.
pub fn is_signable(value: &str) -> bool {
    !value.contains(|c| matches!(c, '\0'..='\u{1F}' | '\u{2028}' | '\u{2029}'))
}

/// How strings are escaped in the canonical form; everything else is the same in both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CanonicalForm {
    /// LCP §5.3 rule 5 read literally: `\"`, `\\`, and every U+0000..=U+001F as `\u00XX` with
    /// upper-case hex; nothing else escaped.
    Specification,
    /// What the observed server signs (OBS-14): `\"`, `\\`, `\b \t \n \f \r`, other
    /// U+0000..=U+001F as `\u00xx` with lower-case hex, U+2028 as `\u2028`, U+2029 as `\u2029`.
    ObservedServer,
}

impl CanonicalForm {
    /// Both forms, for a verifier that tries each.
    pub const ALL: [CanonicalForm; 2] = [Self::Specification, Self::ObservedServer];
}

/// Why a value has no canonical form. No message holds a value from the input.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum CanonicalError {
    /// A number that is not an integer (records 0010 and 0017).
    #[error("number at \"{path}\" has no canonical form")]
    UnsupportedNumber {
        /// The first such number, in canonical order.
        path: JsonPointer,
    },
}

/// The canonical form of `value`, or [`CanonicalError::UnsupportedNumber`] if it holds a number
/// that is not an integer.
///
/// The `signature` member of a License Document must already be left out. No string is refused: a
/// document we did not create may hold any character its signer signed.
pub fn canonical_bytes(value: &Value, form: CanonicalForm) -> Result<Vec<u8>, CanonicalError> {
    value
        .to_canonical_bytes(form)
        .map_err(|path| CanonicalError::UnsupportedNumber { path })
}

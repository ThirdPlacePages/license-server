//! Typed reading of object members, collecting errors and warnings for the document readers.

use time::OffsetDateTime;

use crate::encoding::decode_base64;
use crate::json::{JsonPointer, JsonType, Object, Value};
use crate::text::is_uri;
use crate::timestamp::parse_rfc3339;
use crate::violation::{ProtocolError, Violation, ViolationKind, Violations};

/// Whether the absence of a member is an error.
#[derive(Clone, Copy)]
pub(crate) enum Presence {
    Required,
    Optional,
}

/// The errors and warnings of one document, filled while its members are read.
///
/// Every reading method takes the object, the pointer to it, the member's name and the
/// requirement its errors name. It returns `None` for a member that is absent or of another JSON
/// type; the latter is an error whether the member is required or not.
pub(crate) struct Checker {
    errors: Violations,
    warnings: Violations,
}

impl Checker {
    pub(crate) fn new() -> Self {
        Self {
            errors: Violations::default(),
            warnings: Violations::default(),
        }
    }

    pub(crate) fn error(
        &mut self,
        path: JsonPointer,
        kind: ViolationKind,
        requirement: &'static str,
    ) {
        self.errors.push(Violation {
            path,
            kind,
            requirement,
        });
    }

    pub(crate) fn warn(
        &mut self,
        path: JsonPointer,
        kind: ViolationKind,
        requirement: &'static str,
    ) {
        self.warnings.push(Violation {
            path,
            kind,
            requirement,
        });
    }

    /// The errors recorded so far, those not kept included.
    pub(crate) fn error_count(&self) -> usize {
        self.errors.len() + self.errors.omitted()
    }

    pub(crate) fn object<'a>(
        &mut self,
        parent: &'a Object,
        at: &JsonPointer,
        name: &str,
        presence: Presence,
        requirement: &'static str,
    ) -> Option<&'a Object> {
        let value = self.member(parent, at, name, presence, requirement)?;
        self.typed(value.as_object(), JsonType::Object, at, name, requirement)
    }

    pub(crate) fn array<'a>(
        &mut self,
        parent: &'a Object,
        at: &JsonPointer,
        name: &str,
        presence: Presence,
        requirement: &'static str,
    ) -> Option<&'a [Value]> {
        let value = self.member(parent, at, name, presence, requirement)?;
        self.typed(value.as_array(), JsonType::Array, at, name, requirement)
    }

    pub(crate) fn string<'a>(
        &mut self,
        parent: &'a Object,
        at: &JsonPointer,
        name: &str,
        presence: Presence,
        requirement: &'static str,
    ) -> Option<&'a str> {
        let value = self.member(parent, at, name, presence, requirement)?;
        self.typed(value.as_str(), JsonType::String, at, name, requirement)
    }

    /// An optional boolean.
    pub(crate) fn boolean(
        &mut self,
        parent: &Object,
        at: &JsonPointer,
        name: &str,
        requirement: &'static str,
    ) -> Option<bool> {
        let value = self.member(parent, at, name, Presence::Optional, requirement)?;
        self.typed(value.as_bool(), JsonType::Bool, at, name, requirement)
    }

    /// A string read as RFC 3339; `NotRfc3339` errors carry `format_requirement`.
    pub(crate) fn datetime(
        &mut self,
        parent: &Object,
        at: &JsonPointer,
        name: &str,
        presence: Presence,
        requirement: &'static str,
        format_requirement: &'static str,
    ) -> Option<OffsetDateTime> {
        let text = self.string(parent, at, name, presence, requirement)?;
        let datetime = parse_rfc3339(text);
        if datetime.is_none() {
            self.error(
                at.member(name),
                ViolationKind::NotRfc3339,
                format_requirement,
            );
        }
        datetime
    }

    /// A required string; one that is not a URI gives a `NotUri` warning.
    pub(crate) fn uri<'a>(
        &mut self,
        parent: &'a Object,
        at: &JsonPointer,
        name: &str,
        requirement: &'static str,
    ) -> Option<&'a str> {
        let text = self.string(parent, at, name, Presence::Required, requirement)?;
        if !is_uri(text) {
            self.warn(at.member(name), ViolationKind::NotUri, requirement);
        }
        Some(text)
    }

    /// A required string of standard padded Base64, decoded.
    pub(crate) fn base64(
        &mut self,
        parent: &Object,
        at: &JsonPointer,
        name: &str,
        requirement: &'static str,
    ) -> Option<Vec<u8>> {
        let text = self.string(parent, at, name, Presence::Required, requirement)?;
        let bytes = decode_base64(text);
        if bytes.is_none() {
            self.error(at.member(name), ViolationKind::NotBase64, requirement);
        }
        bytes
    }

    /// An optional `print` or `copy` right: an integer (LCP-schema-7), a negative one read as
    /// unconstrained with a warning (LCP-3.6-8).
    pub(crate) fn right(
        &mut self,
        parent: &Object,
        at: &JsonPointer,
        name: &str,
        requirement: &'static str,
    ) -> Option<u64> {
        let value = self.member(parent, at, name, Presence::Optional, requirement)?;
        let number = self.typed(value.as_number(), JsonType::Number, at, name, requirement)?;
        if !number.is_integer() {
            self.error(at.member(name), ViolationKind::NotInteger, "LCP-schema-7");
            return None;
        }
        let right = number.as_u64();
        if right.is_none() {
            self.warn(at.member(name), ViolationKind::NegativeRight, "LCP-3.6-8");
        }
        right
    }

    /// Warns `ExtraMember` for each member of `object`, found at `at`, that `allowed` does not
    /// name.
    pub(crate) fn extra_members(
        &mut self,
        object: &Object,
        at: &JsonPointer,
        allowed: &[&str],
        requirement: &'static str,
    ) {
        for (name, _) in object.iter().filter(|(name, _)| !allowed.contains(name)) {
            self.warn(at.member(name), ViolationKind::ExtraMember, requirement);
        }
    }

    /// The warnings if no error was recorded, else the errors.
    pub(crate) fn finish(self) -> Result<Violations, ProtocolError> {
        if self.errors.is_empty() {
            Ok(self.warnings)
        } else {
            Err(ProtocolError::Invalid(self.errors))
        }
    }

    fn member<'a>(
        &mut self,
        parent: &'a Object,
        at: &JsonPointer,
        name: &str,
        presence: Presence,
        requirement: &'static str,
    ) -> Option<&'a Value> {
        let value = parent.get(name);
        if value.is_none() && matches!(presence, Presence::Required) {
            self.error(at.member(name), ViolationKind::MissingMember, requirement);
        }
        value
    }

    fn typed<T>(
        &mut self,
        read: Option<T>,
        expected: JsonType,
        at: &JsonPointer,
        name: &str,
        requirement: &'static str,
    ) -> Option<T> {
        if read.is_none() {
            let kind = ViolationKind::WrongType { expected };
            self.error(at.member(name), kind, requirement);
        }
        read
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::json::{Limits, parse};

    const DOCUMENT: &str = r#"{"object":{},"array":[1],"string":"s","boolean":true,
        "date":"2016-08-05T00:00:00Z","space":"2016-08-05 00:00:00Z","null":null}"#;

    fn document() -> Value {
        parse(DOCUMENT.as_bytes(), Limits::DEFAULT).unwrap()
    }

    fn errors(checker: Checker) -> Vec<(String, ViolationKind, &'static str)> {
        let Err(ProtocolError::Invalid(errors)) = checker.finish() else {
            return Vec::new();
        };
        errors
            .iter()
            .map(|error| {
                (
                    error.path.to_string(),
                    error.kind.clone(),
                    error.requirement,
                )
            })
            .collect()
    }

    fn missing(name: &str) -> (String, ViolationKind, &'static str) {
        (format!("/{name}"), ViolationKind::MissingMember, "R")
    }

    fn wrong(name: &str, expected: JsonType) -> (String, ViolationKind, &'static str) {
        (
            format!("/{name}"),
            ViolationKind::WrongType { expected },
            "R",
        )
    }

    /// Reads a present, an absent optional, an absent required and two wrong-typed members.
    fn check_method<T>(
        right: &str,
        expected: JsonType,
        read: impl Fn(&mut Checker, &Object, &str, Presence) -> Option<T>,
    ) {
        let document = document();
        let document = document.as_object().unwrap();
        let mut checker = Checker::new();
        assert!(read(&mut checker, document, right, Presence::Required).is_some());
        assert!(read(&mut checker, document, right, Presence::Optional).is_some());
        assert!(read(&mut checker, document, "absent", Presence::Optional).is_none());
        assert_eq!(checker.error_count(), 0);

        assert!(read(&mut checker, document, "absent", Presence::Required).is_none());
        assert!(read(&mut checker, document, "null", Presence::Required).is_none());
        assert!(read(&mut checker, document, "null", Presence::Optional).is_none());
        assert_eq!(
            errors(checker),
            [
                missing("absent"),
                wrong("null", expected),
                wrong("null", expected)
            ]
        );
    }

    #[test]
    fn reads_objects() {
        check_method(
            "object",
            JsonType::Object,
            |checker, parent, name, presence| {
                checker
                    .object(parent, &JsonPointer::root(), name, presence, "R")
                    .cloned()
            },
        );
    }

    #[test]
    fn reads_arrays() {
        check_method(
            "array",
            JsonType::Array,
            |checker, parent, name, presence| {
                checker
                    .array(parent, &JsonPointer::root(), name, presence, "R")
                    .map(<[Value]>::to_vec)
            },
        );
    }

    #[test]
    fn reads_strings() {
        check_method(
            "string",
            JsonType::String,
            |checker, parent, name, presence| {
                checker
                    .string(parent, &JsonPointer::root(), name, presence, "R")
                    .map(str::to_owned)
            },
        );
    }

    #[test]
    fn reads_optional_booleans() {
        let document = document();
        let document = document.as_object().unwrap();
        let root = JsonPointer::root();
        let mut checker = Checker::new();
        assert_eq!(checker.boolean(document, &root, "boolean", "R"), Some(true));
        assert_eq!(checker.boolean(document, &root, "absent", "R"), None);
        assert_eq!(checker.error_count(), 0);
        assert_eq!(checker.boolean(document, &root, "string", "R"), None);
        assert_eq!(errors(checker), [wrong("string", JsonType::Bool)]);
    }

    #[test]
    fn reads_date_times() {
        let document = document();
        let document = document.as_object().unwrap();
        let root = JsonPointer::root();
        let mut checker = Checker::new();
        let mut read = |name, presence| {
            checker
                .datetime(document, &root, name, presence, "R", "format")
                .map(OffsetDateTime::unix_timestamp)
        };
        assert_eq!(read("date", Presence::Required), Some(1_470_355_200));
        assert_eq!(read("absent", Presence::Optional), None);
        assert_eq!(read("absent", Presence::Required), None);
        assert_eq!(read("boolean", Presence::Optional), None);
        assert_eq!(read("space", Presence::Optional), None);
        assert_eq!(
            errors(checker),
            [
                missing("absent"),
                wrong("boolean", JsonType::String),
                ("/space".to_owned(), ViolationKind::NotRfc3339, "format"),
            ]
        );
    }

    #[test]
    fn finishes_with_the_warnings_of_a_document_without_errors() {
        let mut checker = Checker::new();
        checker.warn(JsonPointer::root(), ViolationKind::NotUri, "R");
        let warnings = checker.finish().unwrap();
        assert_eq!(warnings.len(), 1);
        assert_eq!(Checker::new().finish().unwrap(), Violations::default());
    }

    #[test]
    fn finishes_with_the_errors_alone() {
        let mut checker = Checker::new();
        checker.warn(JsonPointer::root(), ViolationKind::NotUri, "W");
        checker.error(JsonPointer::root(), ViolationKind::UnknownValue, "R");
        assert_eq!(
            errors(checker),
            [(String::new(), ViolationKind::UnknownValue, "R")]
        );
    }

    #[test]
    fn counts_the_errors_it_does_not_keep() {
        let mut checker = Checker::new();
        for _ in 0..103 {
            checker.error(JsonPointer::root(), ViolationKind::UnknownValue, "R");
            checker.warn(JsonPointer::root(), ViolationKind::NotUri, "R");
        }
        assert_eq!(checker.error_count(), 103);
        let Err(ProtocolError::Invalid(errors)) = checker.finish() else {
            panic!("errors were recorded");
        };
        assert_eq!((errors.len(), errors.omitted()), (100, 3));
    }
}

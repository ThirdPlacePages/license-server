//! Checks of the text formats the Readium JSON schemas name.

use iri_string::template::UriTemplateStr;
use iri_string::types::UriStr;

use crate::build_error::{BuildError, Field};

/// Refuses a string we would sign that holds U+0000 to U+001F, U+2028 or U+2029 (decision record
/// 0010).
pub(crate) fn check_text(value: &str, field: Field) -> Result<(), BuildError> {
    let forbidden = |c| matches!(c, '\0'..='\u{1F}' | '\u{2028}' | '\u{2029}');
    if value.contains(forbidden) {
        return Err(BuildError::ForbiddenCharacter { field });
    }
    Ok(())
}

/// Whether `s` is an RFC 3986 URI, scheme included: the `uri` format of JSON Schema.
pub(crate) fn is_uri(s: &str) -> bool {
    UriStr::new(s).is_ok()
}

/// Whether `s` is an RFC 6570 URI Template.
pub(crate) fn is_uri_template(s: &str) -> bool {
    // iri-string 0.7.16 panics on a `%` followed by a multi-byte character, so every `%` is
    // checked first; a template holds none outside a percent-encoded octet.
    let percent_encoded = s.split('%').skip(1).all(|rest| {
        matches!(rest.as_bytes(), [a, b, ..] if a.is_ascii_hexdigit() && b.is_ascii_hexdigit())
    });
    percent_encoded && UriTemplateStr::new(s).is_ok()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn recognises_uris() {
        for uri in [
            "https://www.example.com/file.epub",
            "mailto:support@example.org",
            "tel:1800836482",
        ] {
            assert!(is_uri(uri), "{uri}");
        }
        for other in [
            "",
            "relative/path",
            "https://ex.org/a b",
            "https://ex.org/{id}",
            "https://ex.org/é",
        ] {
            assert!(!is_uri(other), "{other}");
        }
    }

    #[test]
    fn recognises_uri_templates() {
        assert!(is_uri_template("https://example.org/l/register{?id,name}"));
        for other in [
            "https://ex.org/{bad",
            "https://ex.org/bad}",
            "https://ex.org/{}",
            "https://ex.org/a b",
        ] {
            assert!(!is_uri_template(other), "{other}");
        }
    }

    #[test]
    fn refuses_a_bad_percent_sign_without_panicking() {
        for other in [
            "%",
            "%2",
            "%€",
            "%𞹇",
            "%2é",
            "%é2",
            "{%€}",
            "{a%€}",
            "{?a,%€}",
            "{a:%€}",
            "https://ex.org/%€{id}",
            "https://ex.org/{id}%",
        ] {
            assert!(!is_uri_template(other), "{other}");
            assert!(!is_uri(other), "{other}");
        }
        assert!(is_uri_template("https://ex.org/%C3%A9{id}"));
    }

    proptest! {
        #[test]
        fn neither_check_panics(s in "(%|\\{|\\}|\\?|:|\\*|,|\\.|#|/|\\[|\\]|@|[0-9a-fA-F]|[a-z]| |é|€|𞹇|\\PC){0,24}") {
            is_uri(&s);
            is_uri_template(&s);
        }
    }
}

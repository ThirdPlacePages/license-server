//! Checks of the text formats the Readium JSON schemas name.

use iri_string::template::UriTemplateStr;
use iri_string::types::UriStr;

/// Whether `s` is an RFC 3986 URI, scheme included: the `uri` format of JSON Schema.
pub(crate) fn is_uri(s: &str) -> bool {
    UriStr::new(s).is_ok()
}

/// Whether `s` is an RFC 6570 URI Template.
pub(crate) fn is_uri_template(s: &str) -> bool {
    UriTemplateStr::new(s).is_ok()
}

#[cfg(test)]
mod tests {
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
}

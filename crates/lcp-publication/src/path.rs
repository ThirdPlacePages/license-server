//! Resolving references inside the container (OCF 3.3; record 0018,
//! decision 2; publication analysis, Hostile input).
//!
//! A reference is a relative URL. It is percent-decoded and resolved against
//! a directory of the container into an entry name, and refused when it could
//! name anything outside the container or anything other than one entry.

use percent_encoding::{AsciiSet, NON_ALPHANUMERIC, percent_decode_str, utf8_percent_encode};

use crate::error::{Hostile, PublicationError};

/// What a reference names.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Reference {
    /// The name of an entry in the container.
    Local(String),
    /// A URL with a scheme, left alone and never fetched.
    Remote,
}

/// The bytes [`encode`] leaves as they are: RFC 3986 unreserved characters,
/// sub-delimiters, `@` and `/`.
const PATH_KEEP: &AsciiSet = &NON_ALPHANUMERIC
    .remove(b'-')
    .remove(b'.')
    .remove(b'_')
    .remove(b'~')
    .remove(b'!')
    .remove(b'$')
    .remove(b'&')
    .remove(b'\'')
    .remove(b'(')
    .remove(b')')
    .remove(b'*')
    .remove(b'+')
    .remove(b',')
    .remove(b';')
    .remove(b'=')
    .remove(b'@')
    .remove(b'/');

/// The directory of `path`, with its trailing `/`: `"OEBPS/package.opf"`
/// gives `"OEBPS/"`, `"a.opf"` gives `""`.
pub(crate) fn directory_of(path: &str) -> &str {
    match path.rfind('/') {
        Some(at) => path.split_at(at.saturating_add(1)).0,
        None => "",
    }
}

/// Whether `reference` starts with a scheme followed by `:` (RFC 3986 §3.1).
fn has_scheme(reference: &str) -> bool {
    let Some((scheme, _)) = reference.split_once(':') else {
        return false;
    };
    let mut chars = scheme.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

/// Whether every `%` of `reference` is followed by two hexadecimal digits.
fn valid_escapes(reference: &str) -> bool {
    let bytes = reference.as_bytes();
    bytes.iter().enumerate().all(|(at, &byte)| {
        byte != b'%'
            || matches!(
                (bytes.get(at.saturating_add(1)), bytes.get(at.saturating_add(2))),
                (Some(a), Some(b)) if a.is_ascii_hexdigit() && b.is_ascii_hexdigit()
            )
    })
}

/// Resolves `reference`, a relative URL, against `base_dir`, a directory of
/// the container as [`directory_of`] gives it, into the entry name it means.
///
/// Leading and trailing ASCII whitespace is trimmed first, as WHATWG URL
/// parsing does; a tab, CR or LF left inside is [`Hostile::Reference`], since
/// such a parser removes it and names another entry.
///
/// A reference with a scheme is [`Reference::Remote`] when `allow_remote`,
/// and refused otherwise. A reference that is absolute-path or network-path,
/// has an invalid percent escape, holds a NUL or a backslash or is not UTF-8
/// once decoded, leaves the root or has an empty segment is
/// [`Hostile::Reference`]; one with a query or a fragment is
/// [`Hostile::ReferenceQueryOrFragment`].
pub(crate) fn resolve(
    base_dir: &str,
    reference: &str,
    allow_remote: bool,
    entry: Option<usize>,
) -> Result<Reference, PublicationError> {
    let refuse = |kind| Err(PublicationError::Hostile { kind, entry });
    let reference = reference.trim_ascii();
    if reference.contains(['\t', '\r', '\n']) {
        return refuse(Hostile::Reference);
    }
    if has_scheme(reference) {
        return if allow_remote {
            Ok(Reference::Remote)
        } else {
            refuse(Hostile::Reference)
        };
    }
    if reference.starts_with('/') {
        return refuse(Hostile::Reference);
    }
    if reference.contains(['?', '#']) {
        return refuse(Hostile::ReferenceQueryOrFragment);
    }
    if !valid_escapes(reference) {
        return refuse(Hostile::Reference);
    }
    let Ok(decoded) = percent_decode_str(reference).decode_utf8() else {
        return refuse(Hostile::Reference);
    };
    if decoded.contains(['\0', '\\']) {
        return refuse(Hostile::Reference);
    }

    let joined = format!("{base_dir}{decoded}");
    let mut segments: Vec<&str> = Vec::new();
    for segment in joined.split('/') {
        match segment {
            "" => return refuse(Hostile::Reference),
            "." => {}
            ".." => {
                if segments.pop().is_none() {
                    return refuse(Hostile::Reference);
                }
            }
            other => segments.push(other),
        }
    }
    let names_directory = joined
        .rsplit('/')
        .next()
        .is_some_and(|last| matches!(last, "." | ".."));
    if segments.is_empty() || names_directory {
        return refuse(Hostile::Reference);
    }
    Ok(Reference::Local(segments.join("/")))
}

/// `path`, an entry name, as a percent-encoded relative URL from the root, for
/// `CipherReference/@URI` (XML Encryption §3.3.1): every byte but ASCII
/// letters and digits, `-._~`, `!$&'()*+,;=`, `@` and `/` is escaped, so a `%`
/// becomes `%25` and a space `%20`.
pub(crate) fn encode(path: &str) -> String {
    utf8_percent_encode(path, PATH_KEEP).to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn local(base: &str, reference: &str) -> String {
        match resolve(base, reference, false, Some(1)) {
            Ok(Reference::Local(name)) => name,
            other => panic!("{reference}: {other:?}"),
        }
    }

    fn refused(base: &str, reference: &str, allow_remote: bool) -> Hostile {
        match resolve(base, reference, allow_remote, Some(4)) {
            Err(PublicationError::Hostile {
                kind,
                entry: Some(4),
            }) => kind,
            other => panic!("{reference}: {other:?}"),
        }
    }

    #[test]
    fn directories() {
        assert_eq!(directory_of("OEBPS/package.opf"), "OEBPS/");
        assert_eq!(directory_of("a/b/c.opf"), "a/b/");
        assert_eq!(directory_of("a.opf"), "");
    }

    #[test]
    fn resolves_relative_references() {
        assert_eq!(local("OEBPS/", "text/c.xhtml"), "OEBPS/text/c.xhtml");
        assert_eq!(
            local("OEBPS/text/", "../images/a.png"),
            "OEBPS/images/a.png"
        );
        assert_eq!(
            local("OEBPS/", "chapitre%203%20%C3%A9.xhtml"),
            "OEBPS/chapitre 3 é.xhtml"
        );
        assert_eq!(local("OEBPS/", "%2e%2e/x"), "x");
        assert_eq!(local("OEBPS/", "./a"), "OEBPS/a");
        assert_eq!(
            local("", "META-INF/container.xml"),
            "META-INF/container.xml"
        );
        assert_eq!(local("", "100%25.xhtml"), "100%.xhtml");
    }

    #[test]
    fn refuses_hostile_references() {
        for reference in [
            "../../x",
            "%2e%2e/%2e%2e/x",
            "/etc/passwd",
            "//host/x",
            "a%5Cb",
            "a\\b",
            "a%00b",
            "a%zz",
            "a%2",
            "a%",
            "a//b",
            "",
            ".",
            "..",
            "dir/",
            "a%2F%2Fb",
            "%FF",
        ] {
            assert_eq!(
                refused("OEBPS/", reference, true),
                Hostile::Reference,
                "{reference}"
            );
        }
        for reference in ["a.xhtml?x=1", "a.xhtml#f", "?", "#"] {
            assert_eq!(
                refused("OEBPS/", reference, false),
                Hostile::ReferenceQueryOrFragment,
                "{reference}"
            );
        }
        for remote in ["http://example.org/a.mp3", "C:/x", "c:x", "a+b-c.d:e"] {
            assert_eq!(
                resolve("OEBPS/", remote, true, None).ok(),
                Some(Reference::Remote),
                "{remote}"
            );
            assert_eq!(refused("OEBPS/", remote, false), Hostile::Reference);
        }
        assert_eq!(local("OEBPS/", "1a:b"), "OEBPS/1a:b");
    }

    #[test]
    fn trims_whitespace_around_a_reference() {
        for reference in [" a.xhtml", "a.xhtml ", "\t\r\n\u{c} a.xhtml \u{c}\n\r\t"] {
            assert_eq!(local("OEBPS/", reference), "OEBPS/a.xhtml", "{reference:?}");
        }
        assert_eq!(local("OEBPS/", "a b.xhtml"), "OEBPS/a b.xhtml");
        assert_eq!(local("OEBPS/", "%20a.xhtml%20"), "OEBPS/ a.xhtml ");
        assert_eq!(
            resolve("OEBPS/", " http://example.org/a ", true, None).ok(),
            Some(Reference::Remote)
        );
        for reference in [
            "a\tb.xhtml",
            "a\nb.xhtml",
            "a\rb.xhtml",
            "a.xh\r\ntml",
            ".\t./x",
            "ht\ttp://example.org/a",
            " /etc/passwd",
            "\t\r\n ",
        ] {
            assert_eq!(
                refused("OEBPS/", reference, true),
                Hostile::Reference,
                "{reference:?}"
            );
        }
    }

    #[test]
    fn encodes_references() {
        assert_eq!(
            encode("OEBPS/text/chapitre 3 é.xhtml"),
            "OEBPS/text/chapitre%203%20%C3%A9.xhtml"
        );
        assert_eq!(encode("100%.xhtml"), "100%25.xhtml");
        assert_eq!(encode("a:b"), "a%3Ab");
        assert_eq!(encode("a-b_c.d~e!$&'()*+,;=@f"), "a-b_c.d~e!$&'()*+,;=@f");
        assert_eq!(
            encode("OEBPS/image (1)+a,b.png"),
            "OEBPS/image%20(1)+a,b.png"
        );
        for path in [
            "OEBPS/text/chapitre 3 é.xhtml",
            "100%.xhtml",
            "a:b",
            "a?b#c",
            "日本/語.xhtml",
            "x[1]{2}|^`\"<>.png",
            "a+b;c,d=e&f'g(h).xhtml",
            " spaced .xhtml ",
            "tab\tline\n.xhtml",
        ] {
            assert_eq!(
                resolve("", &encode(path), false, None).ok(),
                Some(Reference::Local(path.to_owned())),
                "{path}"
            );
        }
    }
}

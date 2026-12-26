//! The Link Object of LCP §3.5 and LSD §2.5, held by License and Status Documents.

use std::collections::HashSet;
use std::fmt;

use crate::build_error::{BuildError, Field};
use crate::canonical::{CanonicalForm, canonical_bytes};
use crate::encoding::{decode_sha256, encode_base64};
use crate::extract::{Checker, Presence};
use crate::json::{JsonPointer, JsonType, Number, NumberKind, Object, Value};
use crate::text::{check_text, is_uri, is_uri_template};
use crate::violation::ViolationKind;

/// A Link Object read from a document.
///
/// `rel` is read as a string or an array of strings, and `hash` as Base64 or hex (decision record
/// 0011). Members the specifications do not define stay in the document's value tree only. An
/// `href` can name a licence, so [`Debug`](fmt::Debug) leaves it and the title out.
#[derive(Clone, PartialEq, Eq)]
pub struct Link {
    href: String,
    rel: Vec<String>,
    title: Option<String>,
    media_type: Option<String>,
    templated: bool,
    profile: Option<String>,
    length: Option<u64>,
    hash: Option<[u8; 32]>,
}

impl Link {
    /// The URI of the resource, or a URI Template if [`templated`](Self::templated).
    pub fn href(&self) -> &str {
        &self.href
    }

    /// The relations of the link to the document: always at least one.
    pub fn rel(&self) -> &[String] {
        &self.rel
    }

    /// Whether `rel` is one of the link's relations.
    pub fn has_rel(&self, rel: &str) -> bool {
        self.rel.iter().any(|own| own == rel)
    }

    /// The title.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The expected media type of the resource, the `type` member.
    pub fn media_type(&self) -> Option<&str> {
        self.media_type.as_deref()
    }

    /// Whether `href` is a URI Template; false when the member is absent.
    pub fn templated(&self) -> bool {
        self.templated
    }

    /// The URI of the profile that identifies the resource.
    pub fn profile(&self) -> Option<&str> {
        self.profile.as_deref()
    }

    /// The length of the resource in bytes; `None` when absent or invalid.
    pub fn length(&self) -> Option<u64> {
        self.length
    }

    /// The SHA-256 of the resource; `None` when absent or invalid.
    pub fn hash(&self) -> Option<&[u8; 32]> {
        self.hash.as_ref()
    }
}

impl fmt::Debug for Link {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Link")
            .field("rel", &self.rel)
            .field("media_type", &self.media_type)
            .field("templated", &self.templated)
            .field("profile", &self.profile)
            .field("length", &self.length)
            .field("hash", &self.hash)
            .finish_non_exhaustive()
    }
}

/// The relation of a link a builder writes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum LinkRelation {
    /// `hint`: where the user finds help with the passphrase (LCP §3.5).
    Hint,
    /// `publication`: where the publication is downloaded (LCP §3.5).
    Publication,
    /// `self`: the identifier of the document (LCP §3.5).
    SelfLink,
    /// `support`: help for the user (LCP §3.5).
    Support,
    /// `status`: the Status Document of a licence (LSD §4.2).
    Status,
    /// `license`: the License Document of a status (LSD §2.5).
    License,
    /// `register`: where a device registers (LSD §3.3).
    Register,
    /// `return`: where a publication is returned (LSD §3.4).
    Return,
    /// `renew`: where a licence is renewed (LSD §3.5).
    Renew,
}

impl LinkRelation {
    /// The value of `rel`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hint => "hint",
            Self::Publication => "publication",
            Self::SelfLink => "self",
            Self::Support => "support",
            Self::Status => "status",
            Self::License => "license",
            Self::Register => "register",
            Self::Return => "return",
            Self::Renew => "renew",
        }
    }
}

impl fmt::Display for LinkRelation {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// A Link Object for a builder to write: one relation, and only the members of LCP §3.5. LSD §2.5
/// has no `length` and no `hash`, so the Status Document builder refuses them.
///
/// An `href` can name a licence, so [`Debug`](fmt::Debug) leaves it and the title out.
#[derive(Clone, PartialEq, Eq)]
pub struct NewLink {
    /// The relation of the link to the document.
    pub rel: LinkRelation,
    /// The URI of the resource, or a URI Template if `templated`.
    pub href: String,
    /// The expected media type of the resource, the `type` member.
    pub media_type: Option<String>,
    /// The title.
    pub title: Option<String>,
    /// The URI of the profile that identifies the resource.
    pub profile: Option<String>,
    /// Whether `href` is a URI Template.
    pub templated: bool,
    /// The length of the resource in bytes; License Documents only.
    pub length: Option<u64>,
    /// The SHA-256 of the resource; License Documents only.
    pub hash: Option<[u8; 32]>,
}

impl NewLink {
    /// A link that is not templated and has no optional member.
    pub fn new(rel: LinkRelation, href: impl Into<String>) -> Self {
        Self {
            rel,
            href: href.into(),
            media_type: None,
            title: None,
            profile: None,
            templated: false,
            length: None,
            hash: None,
        }
    }
}

impl fmt::Debug for NewLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewLink")
            .field("rel", &self.rel)
            .field("media_type", &self.media_type)
            .field("templated", &self.templated)
            .field("profile", &self.profile)
            .field("length", &self.length)
            .field("hash", &self.hash)
            .finish_non_exhaustive()
    }
}

pub(crate) fn write_link(
    link: &NewLink,
    index: usize,
    allow_templated: bool,
) -> Result<Value, BuildError> {
    let field = |name| Field {
        name,
        index: Some(index),
    };
    let texts = [
        ("links[].href", Some(link.href.as_str())),
        ("links[].type", link.media_type.as_deref()),
        ("links[].title", link.title.as_deref()),
        ("links[].profile", link.profile.as_deref()),
    ];
    for (name, text) in texts {
        if let Some(text) = text {
            check_text(text, field(name))?;
        }
    }
    if link.media_type.as_deref() == Some("") {
        let field = field("links[].type");
        return Err(BuildError::Empty { field });
    }
    let href = field("links[].href");
    if link.templated && !allow_templated {
        return Err(BuildError::Templated { field: href });
    }
    // An empty string is a valid URI Template, but it names no resource.
    if link.templated && link.href.is_empty() {
        return Err(BuildError::Empty { field: href });
    }
    if link.templated && !is_uri_template(&link.href) {
        return Err(BuildError::NotUriTemplate { field: href });
    }
    if !link.templated && !is_uri(&link.href) {
        return Err(BuildError::NotUri { field: href });
    }
    if link
        .profile
        .as_deref()
        .is_some_and(|profile| !is_uri(profile))
    {
        return Err(BuildError::NotUri {
            field: field("links[].profile"),
        });
    }

    let string = |text: &str| Value::String(text.to_owned());
    Ok(Value::Object(object([
        Some(("rel", string(link.rel.as_str()))),
        Some(("href", string(&link.href))),
        link.media_type.as_deref().map(|v| ("type", string(v))),
        link.title.as_deref().map(|v| ("title", string(v))),
        link.profile.as_deref().map(|v| ("profile", string(v))),
        link.templated.then_some(("templated", Value::Bool(true))),
        link.length.map(|v| ("length", integer(v))),
        link.hash
            .map(|hash| ("hash", Value::String(encode_base64(&hash)))),
    ])))
}

pub(crate) fn object<const N: usize>(members: [Option<(&str, Value)>; N]) -> Object {
    Object {
        members: members
            .into_iter()
            .flatten()
            .map(|(name, value)| (name.to_owned(), value))
            .collect(),
    }
}

pub(crate) fn integer(value: u64) -> Value {
    Value::Number(Number(NumberKind::Unsigned(value)))
}

pub(crate) fn check_distinct(links: &[Value]) -> Result<(), BuildError> {
    let mut seen = HashSet::new();
    for (index, link) in links.iter().enumerate() {
        let bytes = canonical_bytes(link, CanonicalForm::Specification)
            .map_err(BuildError::NoCanonicalForm)?;
        if !seen.insert(bytes) {
            return Err(BuildError::DuplicateLink { index });
        }
    }
    Ok(())
}

pub(crate) struct LinkRules {
    pub(crate) element: &'static str,
    pub(crate) href: &'static str,
    pub(crate) rel: &'static str,
    pub(crate) title: &'static str,
    pub(crate) media_type: &'static str,
    pub(crate) templated: &'static str,
    pub(crate) profile: &'static str,
    pub(crate) duplicate: &'static str,
}

pub(crate) fn read_links(
    checker: &mut Checker,
    links: &[Value],
    at: &JsonPointer,
    rules: &LinkRules,
) -> Vec<Link> {
    let mut read = Vec::new();
    let mut seen = HashSet::new();
    for (index, value) in links.iter().enumerate() {
        let at = at.index(index);
        // An element without a canonical form is not compared.
        if let Ok(bytes) = canonical_bytes(value, CanonicalForm::Specification)
            && !seen.insert(bytes)
        {
            checker.warn(at.clone(), ViolationKind::DuplicateLink, rules.duplicate);
        }
        read.extend(read_link(checker, value, &at, rules));
    }
    read
}

fn read_link(
    checker: &mut Checker,
    value: &Value,
    at: &JsonPointer,
    rules: &LinkRules,
) -> Option<Link> {
    let Some(link) = value.as_object() else {
        let kind = ViolationKind::WrongType {
            expected: JsonType::Object,
        };
        checker.error(at.clone(), kind, rules.element);
        return None;
    };
    let errors = checker.error_count();

    let href = checker.string(link, at, "href", Presence::Required, rules.href);
    let rel = read_rel(checker, link, at, rules.rel);
    let title = checker.string(link, at, "title", Presence::Optional, rules.title);
    let media_type = checker.string(link, at, "type", Presence::Optional, rules.media_type);
    let templated = checker
        .boolean(link, at, "templated", rules.templated)
        .unwrap_or(false);
    let profile = checker.string(link, at, "profile", Presence::Optional, rules.profile);

    if let Some(href) = href {
        if templated && !is_uri_template(href) {
            let kind = ViolationKind::NotUriTemplate;
            checker.warn(at.member("href"), kind, "LCP-schema-11");
        } else if !templated && !is_uri(href) {
            checker.warn(at.member("href"), ViolationKind::NotUri, "LCP-schema-11");
        }
    }
    if profile.is_some_and(|profile| !is_uri(profile)) {
        checker.warn(at.member("profile"), ViolationKind::NotUri, "LCP-schema-12");
    }
    let length = read_length(checker, link, at);
    let hash = read_hash(checker, link, at);

    if checker.error_count() != errors {
        return None;
    }
    Some(Link {
        href: href?.to_owned(),
        rel: rel?,
        title: title.map(str::to_owned),
        media_type: media_type.map(str::to_owned),
        templated,
        profile: profile.map(str::to_owned),
        length,
        hash,
    })
}

fn read_rel(
    checker: &mut Checker,
    link: &Object,
    at: &JsonPointer,
    requirement: &'static str,
) -> Option<Vec<String>> {
    let Some(value) = link.get("rel") else {
        checker.error(at.member("rel"), ViolationKind::MissingMember, requirement);
        return None;
    };
    let rel = match value {
        Value::String(rel) => Some(vec![rel.clone()]),
        Value::Array(items) if !items.is_empty() => items
            .iter()
            .map(|item| item.as_str().map(str::to_owned))
            .collect(),
        _ => None,
    };
    if rel.is_none() {
        checker.error(at.member("rel"), ViolationKind::RelNotStrings, requirement);
    }
    rel
}

fn read_length(checker: &mut Checker, link: &Object, at: &JsonPointer) -> Option<u64> {
    let length = link.get("length")?.as_number().and_then(Number::as_u64);
    if length.is_none() {
        let kind = ViolationKind::InvalidLength;
        checker.warn(at.member("length"), kind, "LCP-3.5-8");
    }
    length
}

fn read_hash(checker: &mut Checker, link: &Object, at: &JsonPointer) -> Option<[u8; 32]> {
    let hash = link.get("hash")?.as_str().and_then(decode_sha256);
    if hash.is_none() {
        checker.warn(at.member("hash"), ViolationKind::InvalidHash, "LCP-3.5-9");
    }
    hash
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;
    use crate::json::{Limits, parse};
    use crate::violation::{ProtocolError, Violations};

    const RULES: LinkRules = LinkRules {
        element: "element",
        href: "href",
        rel: "rel",
        title: "title",
        media_type: "type",
        templated: "templated",
        profile: "profile",
        duplicate: "duplicate",
    };

    const HASH_BASE64: &str = "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=";
    const HASH_HEX: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

    type Found = (String, &'static str, ViolationKind);

    fn read(links: &str) -> (Vec<Link>, Result<Violations, ProtocolError>) {
        let value = parse(links.as_bytes(), Limits::DEFAULT).unwrap();
        let mut checker = Checker::new();
        let at = JsonPointer::root().member("links");
        let links = read_links(&mut checker, value.as_array().unwrap(), &at, &RULES);
        (links, checker.finish())
    }

    fn found(violations: &Violations) -> Vec<Found> {
        let mut found: Vec<Found> = violations
            .iter()
            .map(|violation| {
                (
                    violation.path.to_string(),
                    violation.requirement,
                    violation.kind.clone(),
                )
            })
            .collect();
        found.sort_by(|a, b| (&a.0, a.1).cmp(&(&b.0, b.1)));
        found
    }

    fn at(path: &str, requirement: &'static str, kind: ViolationKind) -> Found {
        (path.to_owned(), requirement, kind)
    }

    fn accepted(links: &str) -> (Vec<Link>, Vec<Found>) {
        let (links, result) = read(links);
        (links, found(&result.unwrap()))
    }

    fn refused(links: &str) -> Vec<Found> {
        let (links, result) = read(links);
        assert_eq!(links, []);
        let Err(ProtocolError::Invalid(errors)) = result else {
            panic!("no error");
        };
        found(&errors)
    }

    #[test]
    fn reads_every_member() {
        let (links, warnings) = accepted(&format!(
            r#"[{{"href":"https://example.org/book{{?id}}","rel":"publication","title":"Book",
                "type":"application/epub+zip","templated":true,
                "profile":"http://readium.org/lcp/basic-profile","length":264929,
                "hash":"{HASH_BASE64}","extension":{{"a":1}}}}]"#
        ));
        assert_eq!(warnings, []);
        let [link] = links.as_slice() else {
            panic!("one link");
        };
        assert_eq!(link.href(), "https://example.org/book{?id}");
        assert_eq!(link.rel(), ["publication"]);
        assert!(link.has_rel("publication"));
        assert!(!link.has_rel("hint"));
        assert_eq!(link.title(), Some("Book"));
        assert_eq!(link.media_type(), Some("application/epub+zip"));
        assert!(link.templated());
        assert_eq!(link.profile(), Some("http://readium.org/lcp/basic-profile"));
        assert_eq!(link.length(), Some(264_929));
        assert_eq!(link.hash(), decode_sha256(HASH_HEX).as_ref());
        assert!(link.hash().is_some());
    }

    #[test]
    fn reads_a_link_with_only_the_required_members() {
        let (links, warnings) =
            accepted(r#"[{"href":"https://example.org/","rel":"hint","unknown":null}]"#);
        assert_eq!(warnings, []);
        let [link] = links.as_slice() else {
            panic!("one link");
        };
        assert_eq!(link.title(), None);
        assert_eq!(link.media_type(), None);
        assert!(!link.templated());
        assert_eq!(link.profile(), None);
        assert_eq!(link.length(), None);
        assert_eq!(link.hash(), None);
    }

    #[test]
    fn reads_rel_string_or_array() {
        let (links, warnings) =
            accepted(r#"[{"href":"https://example.org/","rel":["license","self"]}]"#);
        assert_eq!(warnings, []);
        assert!(
            links
                .iter()
                .all(|link| link.has_rel("license") && link.has_rel("self"))
        );
        assert_eq!(links.len(), 1);

        for rel in ["[]", "[1]", r#"["self",null]"#, "1", "null", "{}", "true"] {
            let errors = refused(&format!(
                r#"[{{"href":"https://example.org/","rel":{rel}}}]"#
            ));
            let expected = at("/links/0/rel", "rel", ViolationKind::RelNotStrings);
            assert_eq!(errors, [expected], "{rel}");
        }
    }

    #[test]
    fn requires_href_and_rel() {
        assert_eq!(
            refused("[{}]"),
            [
                at("/links/0/href", "href", ViolationKind::MissingMember),
                at("/links/0/rel", "rel", ViolationKind::MissingMember),
            ]
        );
    }

    #[test]
    fn reads_hash_and_length() {
        let link = |member: &str| format!(r#"[{{"href":"a:b","rel":"r",{member}}}]"#);

        let upper = HASH_HEX.to_uppercase();
        for hash in [HASH_BASE64, HASH_HEX, upper.as_str()] {
            let (links, warnings) = accepted(&link(&format!(r#""hash":"{hash}""#)));
            assert_eq!(warnings, []);
            assert_eq!(links[0].hash(), decode_sha256(HASH_HEX).as_ref(), "{hash}");
        }
        for (length, value) in [("0", 0), ("18446744073709551615", u64::MAX)] {
            let (links, warnings) = accepted(&link(&format!(r#""length":{length}"#)));
            assert_eq!(warnings, []);
            assert_eq!(links[0].length(), Some(value));
        }

        for length in [
            r#""264929""#,
            "-1",
            "1.5",
            "true",
            "null",
            "[]",
            "{}",
            "-0",
            "1e3",
            "18446744073709551616",
        ] {
            let (links, warnings) = accepted(&link(&format!(r#""length":{length}"#)));
            let expected = at("/links/0/length", "LCP-3.5-8", ViolationKind::InvalidLength);
            assert_eq!(warnings, [expected], "{length}");
            assert_eq!(links[0].length(), None, "{length}");
        }

        let short = format!(r#""{}""#, &HASH_BASE64[..43]);
        for hash in [short.as_str(), "1", "true", "null", "[]", "{}", r#""""#] {
            let (links, warnings) = accepted(&link(&format!(r#""hash":{hash}"#)));
            let expected = at("/links/0/hash", "LCP-3.5-9", ViolationKind::InvalidHash);
            assert_eq!(warnings, [expected], "{hash}");
            assert_eq!(links[0].hash(), None, "{hash}");
        }
    }

    #[test]
    fn warns_on_formats() {
        let (links, warnings) = accepted(
            r#"[{"href":"relative/path","rel":"a"},
                {"href":"https://ex.org/{bad","rel":"b","templated":true},
                {"href":"https://ex.org/{?id}","rel":"c"},
                {"href":"https://ex.org/","rel":"d","profile":"basic"}]"#,
        );
        assert_eq!(links.len(), 4);
        assert_eq!(
            warnings,
            [
                at("/links/0/href", "LCP-schema-11", ViolationKind::NotUri),
                at(
                    "/links/1/href",
                    "LCP-schema-11",
                    ViolationKind::NotUriTemplate
                ),
                at("/links/2/href", "LCP-schema-11", ViolationKind::NotUri),
                at("/links/3/profile", "LCP-schema-12", ViolationKind::NotUri),
            ]
        );
        assert_eq!(links[3].profile(), Some("basic"));
    }

    #[test]
    fn warns_on_identical_links_and_keeps_them() {
        let (links, warnings) = accepted(
            r#"[{"href":"a:b","rel":"r","x":{"p":1,"q":2}},
                {"href":"a:b","rel":["r"]},
                {"x":{"q":2,"p":1},"rel":"r","href":"a:b"},
                {"href":"a:b","rel":"r","x":{"p":1,"q":2}}]"#,
        );
        assert_eq!(links.len(), 4);
        assert_eq!(
            warnings,
            [
                at("/links/2", "duplicate", ViolationKind::DuplicateLink),
                at("/links/3", "duplicate", ViolationKind::DuplicateLink),
            ]
        );
    }

    #[test]
    fn does_not_compare_links_without_a_canonical_form() {
        let (links, warnings) = accepted(
            r#"[{"href":"a:b","rel":"r","x":1.5},
                {"href":"a:b","rel":"r","x":1.5}]"#,
        );
        assert_eq!(links.len(), 2);
        assert_eq!(warnings, []);
    }

    #[test]
    fn refuses_wrong_types() {
        const OTHERS: [(&str, JsonType); 6] = [
            ("null", JsonType::Null),
            ("true", JsonType::Bool),
            ("1", JsonType::Number),
            (r#""s""#, JsonType::String),
            ("[]", JsonType::Array),
            ("{}", JsonType::Object),
        ];
        for (member, requirement, expected) in [
            ("href", "href", JsonType::String),
            ("title", "title", JsonType::String),
            ("type", "type", JsonType::String),
            ("templated", "templated", JsonType::Bool),
            ("profile", "profile", JsonType::String),
        ] {
            for (value, _) in OTHERS.iter().filter(|(_, json)| *json != expected) {
                let href = if member == "href" {
                    ""
                } else {
                    r#""href":"a:b","#
                };
                let errors = refused(&format!(r#"[{{{href}"rel":"r","{member}":{value}}}]"#));
                let path = format!("/links/0/{member}");
                let expected = at(&path, requirement, ViolationKind::WrongType { expected });
                assert_eq!(errors, [expected], "{member}: {value}");
            }
        }
        for (value, _) in OTHERS.iter().filter(|(_, json)| *json != JsonType::Object) {
            let errors = refused(&format!("[{value}]"));
            let kind = ViolationKind::WrongType {
                expected: JsonType::Object,
            };
            assert_eq!(errors, [at("/links/0", "element", kind)], "{value}");
        }
    }

    #[test]
    fn leaves_out_only_the_links_with_an_error() {
        let (links, result) = read(
            r#"[{"href":"a:first","rel":"r"},
                {"href":"a:second","rel":"r","title":1},
                {"href":"a:third","rel":"r","length":-1}]"#,
        );
        let hrefs: Vec<&str> = links.iter().map(Link::href).collect();
        assert_eq!(hrefs, ["a:first", "a:third"]);
        assert!(result.is_err());
    }

    #[test]
    fn leaves_out_a_link_whose_error_is_not_kept() {
        let others = "0,".repeat(100);
        let (links, result) = read(&format!(
            r#"[{others}{{"href":"a:b","rel":"r","title":1}}]"#
        ));
        assert_eq!(links, []);
        let Err(ProtocolError::Invalid(errors)) = result else {
            panic!("no error");
        };
        assert_eq!((errors.len(), errors.omitted()), (100, 1));
    }

    #[test]
    fn messages_never_echo_values() {
        let (_, result) = read(
            r#"[{"href":"a:b","rel":"r","title":["SECRET-1234"]},
                {"href":"SECRET-1234","rel":{"SECRET-1234":1},"length":"SECRET-1234"}]"#,
        );
        let Err(error) = result else {
            panic!("no error");
        };
        assert!(!error.to_string().contains("SECRET"));
        let ProtocolError::Invalid(errors) = error else {
            panic!("no violation");
        };
        assert_eq!(errors.len(), 2);
        for violation in errors.iter() {
            assert!(!violation.to_string().contains("SECRET"));
        }
    }

    #[test]
    fn writes_every_member_in_order() {
        let link = NewLink {
            media_type: Some("application/epub+zip".to_owned()),
            title: Some("Book".to_owned()),
            profile: Some("http://readium.org/lcp/basic-profile".to_owned()),
            templated: true,
            length: Some(u64::MAX),
            hash: decode_sha256(HASH_HEX),
            ..NewLink::new(
                LinkRelation::Register,
                "https://example.org/register{?id,name}",
            )
        };
        let written = write_link(&link, 0, true).unwrap();
        assert_eq!(
            String::from_utf8(written.to_json_bytes()).unwrap(),
            format!(
                r#"{{"rel":"register","href":"https://example.org/register{{?id,name}}","type":"application/epub+zip","title":"Book","profile":"http://readium.org/lcp/basic-profile","templated":true,"length":18446744073709551615,"hash":"{HASH_BASE64}"}}"#
            )
        );
        let bare = write_link(&NewLink::new(LinkRelation::SelfLink, "a:b"), 0, false).unwrap();
        assert_eq!(bare.to_json_bytes(), br#"{"rel":"self","href":"a:b"}"#);
    }

    #[test]
    fn refuses_a_bad_template_without_panicking() {
        let field = Field {
            name: "links[].href",
            index: Some(3),
        };
        for href in [
            "https://ex.org/{bad",
            "https://ex.org/%€{id}",
            "{%€}",
            "{?a,%€}",
        ] {
            let link = NewLink {
                templated: true,
                ..NewLink::new(LinkRelation::Renew, href)
            };
            assert_eq!(
                write_link(&link, 3, true),
                Err(BuildError::NotUriTemplate { field }),
                "{href}"
            );
            assert_eq!(
                write_link(&link, 3, false),
                Err(BuildError::Templated { field }),
                "{href}"
            );
        }
    }

    #[test]
    fn refuses_to_compare_a_link_without_a_canonical_form() {
        let links = parse(br#"[{"x":1.5}]"#, Limits::DEFAULT).unwrap();
        assert!(matches!(
            check_distinct(links.as_array().unwrap()),
            Err(BuildError::NoCanonicalForm(_))
        ));
    }

    #[test]
    fn names_each_relation() {
        use LinkRelation::*;
        let relations = [
            Hint,
            Publication,
            SelfLink,
            Support,
            Status,
            License,
            Register,
            Return,
            Renew,
        ];
        assert_eq!(
            relations.map(|rel| rel.to_string()),
            [
                "hint",
                "publication",
                "self",
                "support",
                "status",
                "license",
                "register",
                "return",
                "renew",
            ]
        );
    }

    proptest! {
        #[test]
        fn no_string_value_refuses_a_link_or_panics(
            text in r"\PC{0,80}|[a-z:/{}%?#=+,0-9A-F]{0,90}",
            templated: bool,
        ) {
            let text = serde_json::to_string(&text).unwrap();
            let (links, result) = read(&format!(
                r#"[{{"href":{text},"rel":{text},"title":{text},"type":{text},"profile":{text},
                    "length":{text},"hash":{text},"templated":{templated}}}]"#
            ));
            prop_assert_eq!(links.len(), 1);
            prop_assert!(result.is_ok());
        }
    }

    #[test]
    fn refuses_to_write_an_empty_templated_href() {
        let link = NewLink {
            href: String::new(),
            templated: true,
            ..NewLink::new(LinkRelation::Status, String::new())
        };
        assert!(matches!(
            write_link(&link, 0, true),
            Err(BuildError::Empty { .. })
        ));
    }
}

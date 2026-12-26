//! Building License Documents: agreement with the Readium licence schema, reading back, the
//! canonical form, the timestamps and every value the builder refuses (decision records 0010 and
//! 0011).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::{license_schema, schema_valid};
use lcp_protocol::build_error::{BuildError, Field};
use lcp_protocol::canonical::CanonicalForm;
use lcp_protocol::json::{Limits, Number, Object, Value};
use lcp_protocol::license::{
    LicenseDocument, NewEncryption, NewLicense, NewRights, NewSignature, NewUser, UserValue,
    parse_license,
};
use lcp_protocol::link::{LinkRelation, NewLink};
use lcp_protocol::timestamp::Timestamp;
use proptest::prelude::*;
use time::format_description::well_known::Rfc3339;
use time::{Date, Month, OffsetDateTime, UtcOffset};

const HASH: [u8; 32] = [
    0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f, 0xb9, 0x24,
    0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b, 0x78, 0x52, 0xb8, 0x55,
];
const HASH_BASE64: &str = "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=";

const CONTENT_KEY: &[u8] = b"throwaway content key bytes";
const KEY_CHECK: &[u8] = b"throwaway key check bytes";
const EMAIL: &[u8] = b"throwaway email ciphertext";
const CERTIFICATE: &[u8] = b"throwaway certificate";
const SIGNATURE: &[u8] = b"throwaway signature";

const FORBIDDEN: [char; 5] = ['\u{0}', '\u{A}', '\u{1F}', '\u{2028}', '\u{2029}'];

type Set = fn(&mut NewLicense, String);

const URI_FIELDS: [(&str, Option<usize>, Set); 6] = [
    ("provider", None, |l, v| l.provider = v),
    ("encryption.profile", None, |l, v| l.encryption.profile = v),
    ("encryption.content_key.algorithm", None, |l, v| {
        l.encryption.content_key_algorithm = v;
    }),
    ("encryption.user_key.algorithm", None, |l, v| {
        l.encryption.user_key_algorithm = v;
    }),
    ("links[].href", Some(0), |l, v| l.links[0].href = v),
    ("links[].profile", Some(2), |l, v| {
        l.links[2].profile = Some(v);
    }),
];

const TEXT_FIELDS: [(&str, Option<usize>, Set); 7] = [
    ("id", None, |l, v| l.id = v),
    ("encryption.user_key.text_hint", None, |l, v| {
        l.encryption.text_hint = v;
    }),
    ("links[].type", Some(1), |l, v| {
        l.links[1].media_type = Some(v);
    }),
    ("links[].title", Some(1), |l, v| l.links[1].title = Some(v)),
    ("user.id", None, |l, v| l.user.id = Some(v)),
    ("user.email", None, |l, v| {
        l.user.email = Some(UserValue::Clear(v));
    }),
    ("user.name", None, |l, v| {
        l.user.name = Some(UserValue::Clear(v));
    }),
];

fn datetime(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).unwrap()
}

fn timestamp(text: &str) -> Timestamp {
    Timestamp::from_datetime(datetime(text)).unwrap()
}

fn sample() -> NewLicense {
    NewLicense {
        id: "ef15e740-697f-11e3-949a-0800200c9a66".to_owned(),
        issued: timestamp("2026-01-02T03:04:05Z"),
        updated: Some(timestamp("2026-02-03T04:05:06Z")),
        provider: "https://provider.example.org".to_owned(),
        encryption: NewEncryption {
            profile: "http://readium.org/lcp/basic-profile".to_owned(),
            content_key: CONTENT_KEY.to_vec(),
            content_key_algorithm: "http://www.w3.org/2001/04/xmlenc#aes256-cbc".to_owned(),
            text_hint: "Enter your email address".to_owned(),
            user_key_algorithm: "http://www.w3.org/2001/04/xmlenc#sha256".to_owned(),
            key_check: KEY_CHECK.to_vec(),
        },
        links: vec![
            NewLink {
                media_type: Some("text/html".to_owned()),
                ..NewLink::new(LinkRelation::Hint, "https://provider.example.org/hint")
            },
            NewLink {
                media_type: Some("application/epub+zip".to_owned()),
                title: Some("Book".to_owned()),
                length: Some(264_929),
                hash: Some(HASH),
                ..NewLink::new(
                    LinkRelation::Publication,
                    "https://provider.example.org/book.epub",
                )
            },
            NewLink {
                media_type: Some("application/vnd.readium.license.status.v1.0+json".to_owned()),
                profile: Some("https://provider.example.org/profile".to_owned()),
                ..NewLink::new(LinkRelation::Status, "https://provider.example.org/status")
            },
        ],
        rights: NewRights {
            print: Some(10),
            copy: Some(2000),
            start: Some(timestamp("2026-01-02T03:04:05Z")),
            end: Some(timestamp("2026-03-04T05:06:07Z")),
        },
        user: NewUser {
            id: Some("user-1".to_owned()),
            email: Some(UserValue::Encrypted(EMAIL.to_vec())),
            name: Some(UserValue::Clear("Zoë Ångström".to_owned())),
        },
    }
}

fn signature() -> NewSignature {
    NewSignature {
        algorithm: "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256".to_owned(),
        certificate: CERTIFICATE.to_vec(),
        value: SIGNATURE.to_vec(),
    }
}

fn sign(license: NewLicense) -> LicenseDocument {
    license
        .build()
        .unwrap()
        .with_signature(signature())
        .unwrap()
}

fn refused(change: impl FnOnce(&mut NewLicense)) -> BuildError {
    let mut license = sample();
    change(&mut license);
    license.build().unwrap_err()
}

fn refused_signature(change: impl FnOnce(&mut NewSignature)) -> BuildError {
    let mut signature = signature();
    change(&mut signature);
    sample()
        .build()
        .unwrap()
        .with_signature(signature)
        .unwrap_err()
}

fn written(change: impl FnOnce(&mut NewLicense)) -> Object {
    let mut license = sample();
    change(&mut license);
    license.build().unwrap().as_json().clone()
}

fn object<'a>(parent: &'a Object, name: &str) -> &'a Object {
    parent.get(name).and_then(Value::as_object).unwrap()
}

fn field(name: &'static str, index: Option<usize>) -> Field {
    Field { name, index }
}

fn assert_ascii_names(value: &Value) {
    match value {
        Value::Object(object) => {
            for (name, member) in object.iter() {
                assert!(name.is_ascii(), "{name}");
                assert_ascii_names(member);
            }
        }
        Value::Array(array) => array.iter().for_each(assert_ascii_names),
        _ => {}
    }
}

#[test]
fn built_license_validates_against_schema() {
    let mut bare = sample();
    bare.rights = NewRights::default();
    bare.user = NewUser::default();
    let mut not_updated = sample();
    not_updated.updated = None;
    let mut extreme = sample();
    extreme.issued = timestamp("0000-01-01T00:00:00Z");
    extreme.updated = Some(timestamp("9999-12-31T23:59:59Z"));
    extreme.rights.print = Some(u64::MAX);
    extreme.rights.copy = Some(0);
    extreme.links[1].length = Some(u64::MAX);

    let validator = license_schema();
    for license in [sample(), bare, not_updated, extreme] {
        let document = sign(license);
        assert!(document.warnings().is_empty());
        assert!(schema_valid(&validator, &document.to_json_bytes()));
    }
}

#[test]
fn built_license_reads_back_without_warnings() {
    let document = sign(sample());
    assert!(document.warnings().is_empty());
    let read = parse_license(&document.to_json_bytes(), Limits::DEFAULT).unwrap();
    assert_eq!(read, document);

    assert_eq!(document.id(), "ef15e740-697f-11e3-949a-0800200c9a66");
    assert_eq!(document.issued(), datetime("2026-01-02T03:04:05Z"));
    assert_eq!(
        document.issued(),
        timestamp("2026-01-02T03:04:05Z").as_datetime()
    );
    assert_eq!(document.updated(), Some(datetime("2026-02-03T04:05:06Z")));
    assert_eq!(document.provider(), "https://provider.example.org");

    let input = sample().encryption;
    let encryption = document.encryption();
    assert_eq!(encryption.profile(), input.profile);
    assert_eq!(encryption.content_key().encrypted_value(), CONTENT_KEY);
    assert_eq!(
        encryption.content_key().algorithm(),
        input.content_key_algorithm
    );
    assert_eq!(encryption.user_key().text_hint(), input.text_hint);
    assert_eq!(encryption.user_key().algorithm(), input.user_key_algorithm);
    assert_eq!(encryption.user_key().key_check(), KEY_CHECK);

    let links = sample().links;
    assert_eq!(document.links().len(), links.len());
    for (link, input) in document.links().iter().zip(&links) {
        assert_eq!(link.rel(), [input.rel.as_str()]);
        assert_eq!(link.href(), input.href);
        assert_eq!(link.media_type(), input.media_type.as_deref());
        assert_eq!(link.title(), input.title.as_deref());
        assert_eq!(link.profile(), input.profile.as_deref());
        assert!(!link.templated());
        assert_eq!(link.length(), input.length);
        assert_eq!(link.hash(), input.hash.as_ref());
    }

    let rights = document.rights().unwrap();
    assert_eq!(rights.print(), Some(10));
    assert_eq!(rights.copy(), Some(2000));
    assert_eq!(rights.start(), Some(datetime("2026-01-02T03:04:05Z")));
    assert_eq!(rights.end(), Some(datetime("2026-03-04T05:06:07Z")));

    let user = document.user().unwrap();
    assert_eq!(user.id(), Some("user-1"));
    assert_eq!(user.email(), Some("dGhyb3dhd2F5IGVtYWlsIGNpcGhlcnRleHQ="));
    assert_eq!(user.name(), Some("Zoë Ångström"));
    assert_eq!(user.encrypted(), ["email"]);
    assert!(user.is_encrypted("email"));
    assert!(!user.is_encrypted("name"));

    let input = signature();
    assert_eq!(document.signature().algorithm(), input.algorithm);
    assert_eq!(document.signature().certificate(), CERTIFICATE);
    assert_eq!(document.signature().value(), SIGNATURE);
}

#[test]
fn canonical_bytes_match_hand_written_vector() {
    let expected = concat!(
        r#"{"encryption":{"#,
        r#""content_key":{"algorithm":"http://www.w3.org/2001/04/xmlenc#aes256-cbc","#,
        r#""encrypted_value":"dGhyb3dhd2F5IGNvbnRlbnQga2V5IGJ5dGVz"},"#,
        r#""profile":"http://readium.org/lcp/basic-profile","#,
        r#""user_key":{"algorithm":"http://www.w3.org/2001/04/xmlenc#sha256","#,
        r#""key_check":"dGhyb3dhd2F5IGtleSBjaGVjayBieXRlcw==","#,
        r#""text_hint":"Enter your email address"}},"#,
        r#""id":"ef15e740-697f-11e3-949a-0800200c9a66","#,
        r#""issued":"2026-01-02T03:04:05Z","#,
        r#""links":["#,
        r#"{"href":"https://provider.example.org/hint","rel":"hint","type":"text/html"},"#,
        r#"{"hash":"47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=","#,
        r#""href":"https://provider.example.org/book.epub","length":264929,"#,
        r#""rel":"publication","title":"Book","type":"application/epub+zip"},"#,
        r#"{"href":"https://provider.example.org/status","#,
        r#""profile":"https://provider.example.org/profile","rel":"status","#,
        r#""type":"application/vnd.readium.license.status.v1.0+json"}],"#,
        r#""provider":"https://provider.example.org","#,
        r#""rights":{"copy":2000,"end":"2026-03-04T05:06:07Z","print":10,"#,
        r#""start":"2026-01-02T03:04:05Z"},"#,
        r#""updated":"2026-02-03T04:05:06Z","#,
        r#""user":{"email":"dGhyb3dhd2F5IGVtYWlsIGNpcGhlcnRleHQ=","encrypted":["email"],"#,
        r#""id":"user-1","name":"Zoë Ångström"}}"#,
    );
    let unsigned = sample().build().unwrap();
    for form in CanonicalForm::ALL {
        let bytes = unsigned.canonical_bytes(form).unwrap();
        assert_eq!(String::from_utf8(bytes).unwrap(), expected, "{form:?}");
    }
}

#[test]
fn signed_canonical_form_equals_unsigned() {
    let unsigned = sample().build().unwrap();
    let document = unsigned.clone().with_signature(signature()).unwrap();
    assert!(document.as_json().get("signature").is_some());
    assert!(unsigned.as_json().get("signature").is_none());
    for form in CanonicalForm::ALL {
        assert_eq!(
            document.canonical_bytes(form).unwrap(),
            unsigned.canonical_bytes(form).unwrap(),
            "{form:?}"
        );
    }
}

#[test]
fn refuses_forbidden_characters() {
    for (name, index, set) in URI_FIELDS.into_iter().chain(TEXT_FIELDS) {
        for forbidden in FORBIDDEN {
            let error = refused(|license| set(license, format!("a:b{forbidden}c")));
            let expected = BuildError::ForbiddenCharacter {
                field: field(name, index),
            };
            assert_eq!(error, expected, "{name} {forbidden:?}");
        }
    }
    for forbidden in FORBIDDEN {
        let error = refused_signature(|signature| signature.algorithm.push(forbidden));
        let expected = BuildError::ForbiddenCharacter {
            field: field("signature.algorithm", None),
        };
        assert_eq!(error, expected, "{forbidden:?}");
    }
}

#[test]
fn accepts_every_other_character() {
    let text = "a\u{7F}é\u{1F600}<>&\"\\";
    for (name, _, set) in TEXT_FIELDS {
        let mut license = sample();
        set(&mut license, text.to_owned());
        let document = sign(license);
        assert!(document.warnings().is_empty(), "{name}");
        let read = parse_license(&document.to_json_bytes(), Limits::DEFAULT).unwrap();
        assert_eq!(read, document, "{name}");
    }
}

#[test]
fn refuses_non_uris() {
    for value in [
        "",
        "basic",
        "relative/path",
        "https://ex.org/a b",
        "https://ex.org/é",
        "%€",
        "https://ex.org/%€",
        "https://ex.org/{%€}",
    ] {
        for (name, index, set) in URI_FIELDS {
            let error = refused(|license| set(license, value.to_owned()));
            let expected = BuildError::NotUri {
                field: field(name, index),
            };
            assert_eq!(error, expected, "{name} {value}");
        }
        let error = refused_signature(|signature| value.clone_into(&mut signature.algorithm));
        let expected = BuildError::NotUri {
            field: field("signature.algorithm", None),
        };
        assert_eq!(error, expected, "{value}");
    }
}

#[test]
fn refuses_templated_links() {
    for href in [
        "https://provider.example.org/hint{?id}",
        "https://provider.example.org/hint",
        "{%€}",
        "https://ex.org/%€{id}",
    ] {
        let error = refused(|license| {
            href.clone_into(&mut license.links[0].href);
            license.links[0].templated = true;
        });
        let expected = BuildError::Templated {
            field: field("links[].href", Some(0)),
        };
        assert_eq!(error, expected, "{href}");
        assert_eq!(
            error.to_string(),
            "links[0].href is templated where no template is allowed"
        );
    }
}

#[test]
fn requires_hint_and_publication() {
    let missing = |rel| BuildError::MissingLink { rel };
    assert_eq!(
        refused(|license| {
            license.links.remove(0);
        }),
        missing(LinkRelation::Hint)
    );
    assert_eq!(
        refused(|license| {
            license.links.remove(1);
        }),
        missing(LinkRelation::Publication)
    );
    assert_eq!(
        refused(|license| license.links.clear()),
        missing(LinkRelation::Hint)
    );
    assert_eq!(
        refused(|license| license.links.push(license.links[0].clone())),
        BuildError::DuplicateLink { index: 3 }
    );

    let mut license = sample();
    let mut other = license.links[0].clone();
    other.title = Some("Another".to_owned());
    license.links.push(other);
    assert!(sign(license).warnings().is_empty());
}

#[test]
fn refuses_empty_values() {
    let empty = |name| BuildError::Empty {
        field: field(name, None),
    };
    assert_eq!(refused(|license| license.id.clear()), empty("id"));
    assert_eq!(
        refused(|license| license.encryption.content_key.clear()),
        empty("encryption.content_key.encrypted_value")
    );
    assert_eq!(
        refused(|license| license.encryption.key_check.clear()),
        empty("encryption.user_key.key_check")
    );
    assert_eq!(
        refused(|license| license.user.email = Some(UserValue::Encrypted(Vec::new()))),
        empty("user.email")
    );
    assert_eq!(
        refused(|license| license.user.name = Some(UserValue::Encrypted(Vec::new()))),
        empty("user.name")
    );
    assert_eq!(
        refused_signature(|signature| signature.certificate.clear()),
        empty("signature.certificate")
    );
    assert_eq!(
        refused_signature(|signature| signature.value.clear()),
        empty("signature.value")
    );
}

#[test]
fn errors_never_echo_values() {
    for (_, _, set) in URI_FIELDS.into_iter().chain(TEXT_FIELDS) {
        let error = refused(|license| set(license, "SECRET-1234\n".to_owned()));
        assert!(!error.to_string().contains("SECRET"), "{error}");
    }
    let error = refused(|license| "SECRET-1234".clone_into(&mut license.provider));
    assert_eq!(error.to_string(), "provider is not a URI");
}

#[test]
fn timestamps_are_utc_seconds() {
    for (input, written) in [
        ("2013-11-04T01:08:15.9+01:00", "2013-11-04T00:08:15Z"),
        ("2013-11-04T23:30:00-01:00", "2013-11-05T00:30:00Z"),
        ("0000-01-01T00:00:00Z", "0000-01-01T00:00:00Z"),
        ("0000-01-01T01:00:00+01:00", "0000-01-01T00:00:00Z"),
        ("9999-12-31T23:59:59.999999999Z", "9999-12-31T23:59:59Z"),
    ] {
        assert_eq!(timestamp(input).to_string(), written, "{input}");
        assert_eq!(timestamp(input).as_datetime(), datetime(written), "{input}");
        assert_eq!(timestamp(input).as_datetime().offset(), UtcOffset::UTC);
    }

    let date = |year, month, day| Date::from_calendar_date(year, month, day).unwrap();
    let hour = UtcOffset::from_hms(1, 0, 0).unwrap();
    for value in [
        date(-1, Month::December, 31).midnight().assume_utc(),
        datetime("0000-01-01T00:00:00+00:01"),
        datetime("9999-12-31T23:59:59-00:01"),
        date(-9999, Month::January, 1)
            .midnight()
            .assume_offset(hour),
        date(9999, Month::December, 31)
            .with_hms(23, 30, 0)
            .unwrap()
            .assume_offset(-hour),
    ] {
        assert_eq!(
            Timestamp::from_datetime(value),
            Err(BuildError::DateOutOfRange),
            "{value:?}"
        );
    }
}

#[test]
fn writes_hash_as_base64_and_length_as_integer() {
    let tree = sample().build().unwrap();
    let links = tree
        .as_json()
        .get("links")
        .and_then(Value::as_array)
        .unwrap();
    let link = links[1].as_object().unwrap();
    let hash = link.get("hash").and_then(Value::as_str).unwrap();
    assert_eq!(hash, HASH_BASE64);
    assert_eq!(hash.len(), 44);
    let length = link.get("length").and_then(Value::as_number);
    assert_eq!(length.and_then(Number::as_u64), Some(264_929));
}

#[test]
fn writes_no_unlimited_rights_and_no_empty_objects() {
    let json = written(|license| license.rights.print = None);
    let rights = object(&json, "rights");
    assert!(rights.get("print").is_none());
    assert_eq!(rights.len(), 3);

    let json = written(|license| license.rights.print = Some(0));
    let print = object(&json, "rights")
        .get("print")
        .and_then(Value::as_number);
    assert_eq!(print.and_then(Number::as_u64), Some(0));

    let json = written(|license| {
        license.rights = NewRights::default();
        license.user = NewUser::default();
        license.updated = None;
    });
    for name in ["rights", "user", "updated", "signature"] {
        assert!(json.get(name).is_none(), "{name}");
    }

    let json = written(|license| {
        license.user = NewUser {
            id: Some("user-1".to_owned()),
            ..NewUser::default()
        };
    });
    let names: Vec<&str> = object(&json, "user").iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["id"]);

    let json = written(|license| {
        license.user.id = None;
        license.user.email = None;
    });
    let names: Vec<&str> = object(&json, "user").iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["name"]);
}

#[test]
fn lists_every_encrypted_field() {
    let mut license = sample();
    license.user.name = Some(UserValue::Encrypted(EMAIL.to_vec()));
    let document = sign(license);
    assert_eq!(document.user().unwrap().encrypted(), ["email", "name"]);
}

#[test]
fn member_names_are_ascii() {
    assert_ascii_names(&Value::Object(sign(sample()).as_json().clone()));
}

fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        r"\PC{0,16}",
        r"[a-z0-9:/?#\[\]@!$&'()*+,;=%{}.~_ é€-]{0,24}",
        r"(http|https|urn|mailto|tel|a):(//)?[a-zA-Z0-9:/?#\[\]@!$&'()*+,;=%.~_-]{0,24}",
        "\\PC{0,4}[\u{0}-\u{1F}\u{2028}\u{2029}]\\PC{0,4}",
    ]
}

proptest! {
    #[test]
    fn whatever_the_builder_accepts_reads_back(
        position in 0..URI_FIELDS.len() + TEXT_FIELDS.len(),
        value in text(),
    ) {
        let (_, _, set) = URI_FIELDS.into_iter().chain(TEXT_FIELDS).nth(position).unwrap();
        let mut license = sample();
        set(&mut license, value);
        match license.build().and_then(|unsigned| unsigned.with_signature(signature())) {
            Ok(document) => {
                prop_assert!(document.warnings().is_empty());
                prop_assert!(schema_valid(&license_schema(), &document.to_json_bytes()));
            }
            Err(error) => prop_assert!(!matches!(error, BuildError::NotReadable(_)), "{error}"),
        }
    }
}

#[test]
fn refuses_an_empty_link_type() {
    for index in 0..sample().links.len() {
        let error = refused(|license| license.links[index].media_type = Some(String::new()));
        let expected = BuildError::Empty {
            field: field("links[].type", Some(index)),
        };
        assert_eq!(error, expected, "{index}");
    }
}

#[test]
fn debug_leaves_out_the_licence_id_and_the_user() {
    let mut license = sample();
    license.id = "SECRET-licence".to_owned();
    license.links[2].href = "https://provider.example.org/status/SECRET-licence".to_owned();
    license.links[1].title = Some("SECRET-title".to_owned());
    license.encryption.text_hint = "SECRET-hint".to_owned();
    license.user = NewUser {
        id: Some("SECRET-user".to_owned()),
        email: Some(UserValue::Clear("SECRET-email".to_owned())),
        name: Some(UserValue::Clear("SECRET-name".to_owned())),
    };
    let unsigned = license.clone().build().unwrap();
    let document = sign(license.clone());
    for shown in [
        format!("{license:?}"),
        format!("{license:#?}"),
        format!("{:?}", license.user),
        format!("{:?}", license.user.email),
        format!("{:?}", license.links),
        format!("{unsigned:?}"),
        format!("{document:?}"),
        format!("{document:#?}"),
        format!("{:?}", document.user()),
        format!("{:?}", document.links()),
    ] {
        assert!(!shown.contains("SECRET"), "{shown}");
    }
    assert_eq!(
        format!("{:?}", UserValue::Encrypted(EMAIL.to_vec())),
        "Encrypted(..)"
    );
}

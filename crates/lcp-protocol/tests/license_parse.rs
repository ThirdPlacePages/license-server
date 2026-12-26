//! Reading License Documents: the LCP examples, a complete licence, the observed server's shape,
//! every member rule, hostile input, the canonical form and agreement with the Readium licence
//! schema.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use common::{fixture, license_schema, proper_prefixes, schema_valid};
use lcp_protocol::canonical::{CanonicalError, CanonicalForm};
use lcp_protocol::json::{self, JsonError, JsonPointer, JsonType, Limits, Value};
use lcp_protocol::license::{LICENSE_MEDIA_TYPE, LicenseDocument, parse_license};
use lcp_protocol::link::Link;
use lcp_protocol::violation::{ProtocolError, ViolationKind, Violations};
use proptest::prelude::*;
use serde_json::json;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const EXAMPLE_2: &str = "readium/examples/lcp-3.4-example-2.json";
const EXAMPLE_3: &str = "readium/examples/lcp-3.5-example-3.json";
const EXAMPLE_4: &str = "readium/examples/lcp-3.6-example-4.json";
const EXAMPLE_5: &str = "readium/examples/lcp-3.7-example-5.json";
const EXAMPLE_6: &str = "readium/examples/lcp-3.8-example-6.json";
const EXAMPLE_5_3_1: [&str; 3] = [
    "readium/examples/lcp-5.3.1-document.json",
    "readium/examples/lcp-5.3.1-sorted.json",
    "readium/examples/lcp-5.3.1-canonical.json",
];
const EXAMPLE_5_4_1: &str = "readium/examples/lcp-5.4.1-license.json";

const FULL: &str = "hand/license-full.json";
const OBSERVED: &str = "hand/license-observed-shape.json";
const EXTENSIONS: &str = "hand/license-extensions.json";

const TWEET: &str = "/rights/https:~1~1www.imaginaryebookretailer.com~1lcp~1rights~1tweet";
const EXAMPLE_3_HASH: &str = "8b752f93e5e73a3efff1c706c1c2e267dffc6ec01c382cbe2a6ca9bd57cc8378";
const EMPTY_SHA256: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

type Found = (String, &'static str, ViolationKind);

fn at(path: &str, requirement: &'static str, kind: ViolationKind) -> Found {
    (path.to_owned(), requirement, kind)
}

fn wrong(path: &str, requirement: &'static str, expected: JsonType) -> Found {
    at(path, requirement, ViolationKind::WrongType { expected })
}

fn missing(path: &str, requirement: &'static str) -> Found {
    at(path, requirement, ViolationKind::MissingMember)
}

fn missing_link(rel: &'static str, requirement: &'static str) -> Found {
    at("/links", requirement, ViolationKind::MissingLink { rel })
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

fn parse(input: &[u8]) -> Result<LicenseDocument, ProtocolError> {
    parse_license(input, Limits::DEFAULT)
}

fn read(path: &str) -> LicenseDocument {
    parse(&fixture(path)).unwrap()
}

fn errors(input: &[u8]) -> Violations {
    let Err(ProtocolError::Invalid(errors)) = parse(input) else {
        panic!("not refused for its members");
    };
    errors
}

fn refused(document: &serde_json::Value) -> Vec<Found> {
    found(&errors(&serde_json::to_vec(document).unwrap()))
}

fn accepted(document: &serde_json::Value) -> LicenseDocument {
    parse(&serde_json::to_vec(document).unwrap()).unwrap()
}

fn full() -> serde_json::Value {
    serde_json::from_slice(&fixture(FULL)).unwrap()
}

fn with(pointer: &str, value: serde_json::Value) -> serde_json::Value {
    let mut document = full();
    *document.pointer_mut(pointer).unwrap() = value;
    document
}

fn adding(parent: &str, name: &str, value: serde_json::Value) -> serde_json::Value {
    let mut document = full();
    let parent = document.pointer_mut(parent).unwrap();
    parent
        .as_object_mut()
        .unwrap()
        .insert(name.to_owned(), value);
    document
}

fn without(parent: &str, name: &str) -> serde_json::Value {
    let mut document = full();
    let parent = document.pointer_mut(parent).unwrap();
    parent.as_object_mut().unwrap().remove(name).unwrap();
    document
}

fn with_literal(pointer: &str, literal: &str) -> Vec<u8> {
    let document = serde_json::to_string(&with(pointer, json!("@literal@"))).unwrap();
    document.replace(r#""@literal@""#, literal).into_bytes()
}

fn utc(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).unwrap()
}

fn example_errors(path: &str) -> Vec<Found> {
    let encryption = || wrong("/encryption", "LCP-3.4-1", JsonType::Object);
    let links = || wrong("/links", "LCP-schema-3", JsonType::Array);
    let rights = || wrong("/rights", "LCP-3.6-1", JsonType::Object);
    let user = || wrong("/user", "LCP-3.7-1", JsonType::Object);
    let signature = || wrong("/signature", "LCP-3.8-1", JsonType::Object);
    let publication = || missing_link("publication", "LCP-3.5-12");
    match path {
        EXAMPLE_2 => vec![links(), rights(), signature()],
        EXAMPLE_3 => vec![encryption(), rights(), signature()],
        EXAMPLE_4 => vec![encryption(), links(), signature()],
        EXAMPLE_5 => vec![encryption(), links(), rights(), signature()],
        EXAMPLE_6 => vec![encryption(), links(), rights(), user()],
        EXAMPLE_5_4_1 => vec![publication(), missing("/provider", "LCP-3.3-3")],
        path if EXAMPLE_5_3_1.contains(&path) => {
            vec![publication(), missing("/signature", "LCP-3.8-1")]
        }
        _ => panic!("no such example"),
    }
}

fn assert_names_its_rules(path: &str) {
    assert_eq!(
        found(&errors(&fixture(path))),
        example_errors(path),
        "{path}"
    );
}

#[test]
fn example_2_names_its_rules() {
    assert_names_its_rules(EXAMPLE_2);
}

#[test]
fn example_3_names_its_rules() {
    assert_names_its_rules(EXAMPLE_3);
}

#[test]
fn example_4_names_its_rules() {
    assert_names_its_rules(EXAMPLE_4);
}

#[test]
fn example_5_names_its_rules() {
    assert_names_its_rules(EXAMPLE_5);
}

#[test]
fn example_6_names_its_rules() {
    assert_names_its_rules(EXAMPLE_6);
}

#[test]
fn example_5_3_1_names_its_rules() {
    for path in EXAMPLE_5_3_1 {
        assert_names_its_rules(path);
    }
}

#[test]
fn example_5_4_1_names_its_rules() {
    assert_names_its_rules(EXAMPLE_5_4_1);
}

#[test]
fn reads_a_complete_license() {
    let document = read(FULL);
    assert_eq!(found(document.warnings()), []);
    assert_eq!(document.id(), "ef15e740-697f-11e3-949a-0800200c9a66");
    assert_eq!(document.issued(), utc("2013-11-04T00:08:15Z"));
    assert_eq!(document.updated(), Some(utc("2014-02-21T08:44:17Z")));
    assert_eq!(
        document.provider(),
        "https://www.imaginaryebookretailer.com"
    );

    let encryption = document.encryption();
    assert_eq!(encryption.profile(), "http://readium.org/lcp/basic-profile");
    assert_eq!(
        encryption.content_key().algorithm(),
        "http://www.w3.org/2001/04/xmlenc#aes256-cbc"
    );
    assert_eq!(
        hex::encode(encryption.content_key().encrypted_value()),
        concat!(
            "fe4f11a57a9fe04d9612e9c2a7be84f0f8e14b4e75357c005de4c3d62a1acd8c",
            "42446bc72c0724fca4377028792710e608ad2744bc80c6cd57d1a037cf9e5ba1",
        )
    );
    let user_key = encryption.user_key();
    assert_eq!(user_key.text_hint(), "Enter your email address");
    assert_eq!(
        user_key.algorithm(),
        "http://www.w3.org/2001/04/xmlenc#sha256"
    );
    assert_eq!(
        hex::encode(user_key.key_check()),
        concat!(
            "8c91235038a91cadce8c6b7a905abb75c38b66e89c405518c10f9362400858a9",
            "ba5efea4a4716117b2ce9142bf3b0c30",
        )
    );

    let [hint, publication, status] = document.links() else {
        panic!("three links");
    };
    assert_eq!(hint.rel(), ["hint"]);
    assert_eq!(
        hint.href(),
        "https://www.imaginaryebookretailer.com/lcp/hint"
    );
    assert_eq!(hint.media_type(), Some("text/html"));
    assert_eq!(publication.rel(), ["publication"]);
    assert_eq!(publication.href(), "https://www.example.com/file.epub");
    assert_eq!(publication.media_type(), Some("application/epub+zip"));
    assert_eq!(publication.length(), Some(264_929));
    assert_eq!(
        publication.hash().map(hex::encode).as_deref(),
        Some(EXAMPLE_3_HASH)
    );
    assert_eq!(status.rel(), ["status"]);
    assert_eq!(status.title(), Some("License status"));
    assert_eq!(
        status.profile(),
        Some("http://readium.org/lcp/basic-profile")
    );
    assert!(!status.templated());

    let rights = document.rights().unwrap();
    assert_eq!(rights.print(), Some(10));
    assert_eq!(rights.copy(), Some(10_000));
    assert_eq!(rights.start(), Some(utc("2013-11-04T00:08:15Z")));
    assert_eq!(rights.end(), Some(utc("2013-11-25T00:08:15Z")));

    let user = document.user().unwrap();
    assert_eq!(user.id(), Some("d9f298a7-7f34-49e7-8aae-4378ecb1d597"));
    assert_eq!(
        user.email(),
        Some("AAECAwQFBgcICQoLDA0ODxAREhMUFRYXGBkaGxwdHh8gISIjJCUmJygpKissLS4v")
    );
    assert_eq!(user.name(), Some("Test Reader"));
    assert_eq!(user.encrypted(), ["email"]);
    assert!(user.is_encrypted("email"));
    assert!(!user.is_encrypted("name"));

    let signature = document.signature();
    assert_eq!(
        signature.algorithm(),
        "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256"
    );
    assert_eq!(signature.certificate().len(), 790);
    assert!(
        signature
            .certificate()
            .starts_with(&[0x30, 0x82, 0x03, 0x12])
    );
    assert_eq!(signature.value().len(), 256);
    assert!(signature.value().starts_with(&[0xab, 0xfd, 0xc8, 0x22]));
    let written = full();
    assert_eq!(
        json!(STANDARD.encode(signature.certificate())),
        written["signature"]["certificate"]
    );
    assert_eq!(
        json!(STANDARD.encode(signature.value())),
        written["signature"]["value"]
    );

    assert_eq!(
        LICENSE_MEDIA_TYPE,
        "application/vnd.readium.lcp.license.v1.0+json"
    );
}

#[test]
fn reads_the_observed_server_shape() {
    let document = read(OBSERVED);
    assert_eq!(found(document.warnings()), []);
    let names: Vec<&str> = document.as_json().iter().map(|(name, _)| name).collect();
    assert_eq!(
        names,
        [
            "provider",
            "id",
            "issued",
            "updated",
            "encryption",
            "links",
            "user",
            "rights",
            "signature"
        ]
    );
    assert_eq!(document.issued(), utc("2026-12-25T21:34:49.152494796Z"));
    assert_eq!(document.updated(), Some(utc("2026-12-25T21:37:41Z")));

    let rels: Vec<&[String]> = document.links().iter().map(Link::rel).collect();
    assert_eq!(rels, [["publication"], ["status"], ["hint"]]);
    let publication = &document.links()[0];
    assert_eq!(publication.title(), Some("A Sample Publication"));
    assert_eq!(publication.media_type(), Some("application/epub+zip"));
    assert_eq!(publication.length(), Some(4821));
    assert_eq!(
        publication.hash().map(hex::encode).as_deref(),
        Some(EMPTY_SHA256)
    );

    let rights = document.rights().unwrap();
    assert_eq!((rights.print(), rights.copy()), (None, None));
    assert_eq!((rights.start(), rights.end()), (None, None));

    let user = document.user().unwrap();
    assert_eq!(user.encrypted(), ["email", "name"]);
    assert!(user.is_encrypted("email") && user.is_encrypted("name"));
    assert_eq!(
        user.name(),
        Some("EBESExQVFhcYGRobHB0eHyAhIiMkJSYnKCkqKywtLi8=")
    );
}

#[test]
fn canonical_form_of_the_observed_server_shape() {
    let expected = concat!(
        r#"{"encryption":{"content_key":{"algorithm":"http://www.w3.org/2001/04/xmlenc#aes256-cbc","#,
        r#""encrypted_value":"QEFCQ0RFRkdISUpLTE1OT1BRUlNUVVZXWFlaW1xdXl9gYWJjZGVmZ2hpamtsbW5vcHFyc3R1dnd4eXp7fH1+fw=="},"#,
        r#""profile":"http://readium.org/lcp/basic-profile","#,
        r#""user_key":{"algorithm":"http://www.w3.org/2001/04/xmlenc#sha256","#,
        r#""key_check":"gIGCg4SFhoeIiYqLjI2Oj5CRkpOUlZaXmJmam5ydnp+goaKjpKWmp6ipqqusra6vsLGys7S1tre4ubq7vL2+vw==","#,
        r#""text_hint":"The passphrase you chose at the library"}},"#,
        r#""id":"6f1c2a9e-3b7d-4c15-9a0e-8d2f4b6a1c33","#,
        r#""issued":"2026-12-25T21:34:49.152494796Z","#,
        r#""links":[{"hash":"e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855","#,
        r#""href":"https://example.org/publications/2b9d7c41","length":4821,"rel":"publication","#,
        r#""title":"A Sample Publication","type":"application/epub+zip"},"#,
        r#"{"href":"https://example.org/status/6f1c2a9e-3b7d-4c15-9a0e-8d2f4b6a1c33","rel":"status","#,
        r#""type":"application/vnd.readium.license.status.v1.0+json"},"#,
        r#"{"href":"https://example.org/hint/6f1c2a9e-3b7d-4c15-9a0e-8d2f4b6a1c33","rel":"hint","#,
        r#""type":"text/html"}],"#,
        r#""provider":"https://example.org","#,
        r#""rights":{},"#,
        r#""updated":"2026-12-25T21:37:41Z","#,
        r#""user":{"email":"wMHCw8TFxsfIycrLzM3Oz9DR0tPU1dbX2Nna29zd3t/g4eLj5OXm5+jp6uvs7e7v","#,
        r#""encrypted":["email","name"],"id":"user-0001","#,
        r#""name":"EBESExQVFhcYGRobHB0eHyAhIiMkJSYnKCkqKywtLi8="}}"#,
    );
    let document = read(OBSERVED);
    for form in CanonicalForm::ALL {
        let canonical = document.canonical_bytes(form).unwrap();
        assert_eq!(String::from_utf8(canonical).unwrap(), expected, "{form:?}");
    }
}

#[test]
fn debug_leaves_out_the_licence_id_and_the_user() {
    let mut license = full();
    license["id"] = json!("SECRET-licence");
    license["user"]["id"] = json!("SECRET-user");
    license["user"]["email"] = json!("SECRET-email");
    license["user"]["name"] = json!("SECRET-name");
    license["encryption"]["user_key"]["text_hint"] = json!("SECRET-hint");
    license["links"][2]["href"] = json!("https://example.org/status/SECRET-licence");
    license["links"][2]["title"] = json!("SECRET-title");
    let document = accepted(&license);
    for shown in [
        format!("{document:?}"),
        format!("{document:#?}"),
        format!("{:?}", document.user()),
        format!("{:?}", document.links()),
    ] {
        assert!(!shown.contains("SECRET"), "{shown}");
    }
    assert!(format!("{document:?}").starts_with("LicenseDocument { issued: "));
}

#[test]
fn reads_record_0011_leniencies() {
    let length = accepted(&with("/links/1/length", json!("264929")));
    let expected = at("/links/1/length", "LCP-3.5-8", ViolationKind::InvalidLength);
    assert_eq!(found(length.warnings()), [expected]);
    assert_eq!(length.links()[1].length(), None);

    let hex_hash = accepted(&with("/links/1/hash", json!(EXAMPLE_3_HASH)));
    assert_eq!(found(hex_hash.warnings()), []);
    assert_eq!(hex_hash.links()[1].hash(), read(FULL).links()[1].hash());
    assert!(hex_hash.links()[1].hash().is_some());

    let rel_array = accepted(&with("/links/1/rel", json!(["publication"])));
    assert_eq!(found(rel_array.warnings()), []);
    assert_eq!(rel_array.links()[1].rel(), ["publication"]);

    for negative in [json!(-1), json!(i64::MIN)] {
        for right in ["print", "copy"] {
            let path = format!("/rights/{right}");
            let document = accepted(&with(&path, negative.clone()));
            let expected = at(&path, "LCP-3.6-8", ViolationKind::NegativeRight);
            assert_eq!(found(document.warnings()), [expected], "{path}");
            let rights = document.rights().unwrap();
            let read = if right == "print" {
                rights.print()
            } else {
                rights.copy()
            };
            assert_eq!(read, None, "{path}");
        }
    }

    for (parent, requirement) in [
        ("/encryption/user_key", "LCP-schema-5"),
        ("/signature", "LCP-schema-6"),
    ] {
        let document = accepted(&adding(parent, "extra", json!({ "a": 1 })));
        let path = format!("{parent}/extra");
        let expected = at(&path, requirement, ViolationKind::ExtraMember);
        assert_eq!(found(document.warnings()), [expected], "{path}");
    }

    assert_eq!(
        refused(&with("/links", json!({}))),
        [wrong("/links", "LCP-schema-3", JsonType::Array)]
    );
}

#[test]
fn keeps_unknown_members_silently() {
    for parent in [
        "",
        "/encryption",
        "/encryption/content_key",
        "/links/0",
        "/rights",
        "/user",
    ] {
        let document = accepted(&adding(parent, "unknown", json!({ "a": [1.5] })));
        assert_eq!(found(document.warnings()), [], "{parent}");
    }
    let bytes = fixture(EXTENSIONS);
    assert_eq!(
        Value::Object(parse(&bytes).unwrap().as_json().clone()),
        json::parse(&bytes, Limits::DEFAULT).unwrap()
    );
}

#[test]
fn requires_only_the_required_members() {
    for (parent, name, requirement) in [
        ("", "id", "LCP-3.3-1"),
        ("", "issued", "LCP-3.3-2"),
        ("", "provider", "LCP-3.3-3"),
        ("", "encryption", "LCP-3.4-1"),
        ("/encryption", "profile", "LCP-3.4-2"),
        ("/encryption", "content_key", "LCP-3.4-3"),
        ("/encryption/content_key", "encrypted_value", "LCP-3.4-5"),
        ("/encryption/content_key", "algorithm", "LCP-3.4-6"),
        ("/encryption", "user_key", "LCP-3.4-4"),
        ("/encryption/user_key", "text_hint", "LCP-3.4-8"),
        ("/encryption/user_key", "algorithm", "LCP-3.4-9"),
        ("/encryption/user_key", "key_check", "LCP-3.4-11"),
        ("", "links", "LCP-3.5-1"),
        ("/links/2", "href", "LCP-3.5-2"),
        ("/links/2", "rel", "LCP-3.5-3"),
        ("", "signature", "LCP-3.8-1"),
        ("/signature", "algorithm", "LCP-3.8-2"),
        ("/signature", "certificate", "LCP-3.8-4"),
        ("/signature", "value", "LCP-3.8-5"),
    ] {
        let path = format!("{parent}/{name}");
        assert_eq!(
            refused(&without(parent, name)),
            [missing(&path, requirement)],
            "{path}"
        );
    }
    for (parent, name) in [
        ("", "updated"),
        ("", "rights"),
        ("/rights", "print"),
        ("/rights", "copy"),
        ("/rights", "start"),
        ("/rights", "end"),
        ("", "user"),
        ("/user", "id"),
        ("/user", "email"),
        ("/user", "name"),
        ("/user", "encrypted"),
    ] {
        let document = accepted(&without(parent, name));
        assert_eq!(found(document.warnings()), [], "{parent}/{name}");
    }
    assert_eq!(accepted(&without("", "updated")).updated(), None);
    assert_eq!(accepted(&without("", "rights")).rights(), None);
    assert_eq!(accepted(&without("", "user")).user(), None);
    let user = accepted(&without("/user", "encrypted"));
    assert!(user.user().unwrap().encrypted().is_empty());
}

#[test]
fn refuses_wrong_types() {
    let others = [
        (json!(null), JsonType::Null),
        (json!(true), JsonType::Bool),
        (json!(1), JsonType::Number),
        (json!("s"), JsonType::String),
        (json!([]), JsonType::Array),
        (json!({}), JsonType::Object),
    ];
    assert_eq!(found(accepted(&full()).warnings()), []);

    for (pointer, takes, requirement) in [
        ("/id", JsonType::String, "LCP-3.3-1"),
        ("/issued", JsonType::String, "LCP-3.3-2"),
        ("/provider", JsonType::String, "LCP-3.3-3"),
        ("/updated", JsonType::String, "LCP-3.3-4"),
        ("/encryption", JsonType::Object, "LCP-3.4-1"),
        ("/encryption/profile", JsonType::String, "LCP-3.4-2"),
        ("/encryption/content_key", JsonType::Object, "LCP-3.4-3"),
        (
            "/encryption/content_key/encrypted_value",
            JsonType::String,
            "LCP-3.4-5",
        ),
        (
            "/encryption/content_key/algorithm",
            JsonType::String,
            "LCP-3.4-6",
        ),
        ("/encryption/user_key", JsonType::Object, "LCP-3.4-4"),
        (
            "/encryption/user_key/text_hint",
            JsonType::String,
            "LCP-3.4-8",
        ),
        (
            "/encryption/user_key/algorithm",
            JsonType::String,
            "LCP-3.4-9",
        ),
        (
            "/encryption/user_key/key_check",
            JsonType::String,
            "LCP-3.4-11",
        ),
        ("/links", JsonType::Array, "LCP-schema-3"),
        ("/links/2", JsonType::Object, "LCP-3.5-1"),
        ("/links/2/href", JsonType::String, "LCP-3.5-2"),
        ("/links/2/title", JsonType::String, "LCP-3.5-4"),
        ("/links/2/type", JsonType::String, "LCP-3.5-5"),
        ("/links/2/templated", JsonType::Bool, "LCP-3.5-6"),
        ("/links/2/profile", JsonType::String, "LCP-3.5-7"),
        ("/rights", JsonType::Object, "LCP-3.6-1"),
        ("/rights/print", JsonType::Number, "LCP-3.6-2"),
        ("/rights/copy", JsonType::Number, "LCP-3.6-3"),
        ("/rights/start", JsonType::String, "LCP-3.6-4"),
        ("/rights/end", JsonType::String, "LCP-3.6-5"),
        ("/user", JsonType::Object, "LCP-3.7-1"),
        ("/user/id", JsonType::String, "LCP-3.7-2"),
        ("/user/email", JsonType::String, "LCP-3.7-3"),
        ("/user/name", JsonType::String, "LCP-3.7-4"),
        ("/user/encrypted", JsonType::Array, "LCP-3.7-5"),
        ("/user/encrypted/0", JsonType::String, "LCP-3.7-5"),
        ("/signature", JsonType::Object, "LCP-3.8-1"),
        ("/signature/algorithm", JsonType::String, "LCP-3.8-2"),
        ("/signature/certificate", JsonType::String, "LCP-3.8-4"),
        ("/signature/value", JsonType::String, "LCP-3.8-5"),
    ] {
        for (value, _) in others.iter().filter(|(_, json)| *json != takes) {
            let errors = refused(&with(pointer, value.clone()));
            let expected = wrong(pointer, requirement, takes);
            assert_eq!(errors, [expected], "{pointer}: {value}");
        }
    }
    for (value, json) in &others {
        if *json != JsonType::String {
            let expected = at("/links/2/rel", "LCP-3.5-3", ViolationKind::RelNotStrings);
            let errors = refused(&with("/links/2/rel", value.clone()));
            assert_eq!(errors, [expected], "{value}");
        }
        if *json != JsonType::Object {
            let expected = wrong("", "LCP-schema-1", JsonType::Object);
            assert_eq!(refused(value), [expected], "{value}");
        }
    }
}

#[test]
fn refuses_rights_that_are_not_integers() {
    for literal in [
        "1.5",
        "1E2",
        "-0",
        "-1.5",
        "18446744073709551616",
        "-9223372036854775809",
    ] {
        for right in ["print", "copy"] {
            let path = format!("/rights/{right}");
            let expected = at(&path, "LCP-5.3-6", ViolationKind::NotInteger);
            let errors = found(&errors(&with_literal(&path, literal)));
            assert_eq!(errors, [expected], "{path}: {literal}");
        }
    }
    let document = accepted(&with("/rights/print", json!(u64::MAX)));
    assert_eq!(document.rights().unwrap().print(), Some(u64::MAX));
    let document = accepted(&with("/rights/copy", json!(0)));
    assert_eq!(document.rights().unwrap().copy(), Some(0));
}

#[test]
fn refuses_bad_base64_and_dates() {
    for (pointer, requirement) in [
        ("/encryption/content_key/encrypted_value", "LCP-3.4-5"),
        ("/encryption/user_key/key_check", "LCP-3.4-11"),
        ("/signature/certificate", "LCP-3.8-4"),
        ("/signature/value", "LCP-3.8-5"),
    ] {
        for text in ["not base64!", "Y2s", "Y2t=", "-_8=", "Y2s=\n", "Y2s= "] {
            let expected = at(pointer, requirement, ViolationKind::NotBase64);
            let errors = refused(&with(pointer, json!(text)));
            assert_eq!(errors, [expected], "{pointer}: {text:?}");
        }
    }
    for date in [
        "",
        "2016-08-05",
        "2016-08-05 00:00:00Z",
        "2016-08-05_00:00:00Z",
        "2016-08-05T00:00:60Z",
        "2016-12-31T23:59:60Z",
        "2016-08-05T24:00:00Z",
        "2016-08-05T00:00:00",
        "2016-08-05T00:00Z",
        "2016-02-30T00:00:00Z",
        "2016-08-05T00:00:00.Z",
        "2016-08-05T00:00:00+24:00",
        "2016-08-05T00:00:00+00:60",
        "2016-08-05T00:00:00+0100",
        "2016-08-05T00:00:00Z ",
        "+2016-08-05T00:00:00Z",
        "2016-08-05é00:00:00Z",
        "2016-08-05T00:00:é0Z",
    ] {
        let expected = at("/issued", "LCP-schema-2", ViolationKind::NotRfc3339);
        assert_eq!(refused(&with("/issued", json!(date))), [expected], "{date}");
    }
    for pointer in ["/updated", "/rights/start", "/rights/end"] {
        let expected = at(pointer, "LCP-schema-2", ViolationKind::NotRfc3339);
        let errors = refused(&with(pointer, json!("2016-08-05")));
        assert_eq!(errors, [expected], "{pointer}");
    }
}

#[test]
fn reports_every_broken_rule() {
    let document = json!({ "links": [], "rights": { "print": "1" }, "user": { "encrypted": [1] } });
    assert_eq!(
        refused(&document),
        [
            missing("/encryption", "LCP-3.4-1"),
            missing("/id", "LCP-3.3-1"),
            missing("/issued", "LCP-3.3-2"),
            missing_link("hint", "LCP-3.5-11"),
            missing_link("publication", "LCP-3.5-12"),
            missing("/provider", "LCP-3.3-3"),
            wrong("/rights/print", "LCP-3.6-2", JsonType::Number),
            missing("/signature", "LCP-3.8-1"),
            wrong("/user/encrypted/0", "LCP-3.7-5", JsonType::String),
        ]
    );
}

#[test]
fn finds_the_required_links_by_any_of_their_relations() {
    let link = |rel: serde_json::Value, templated: bool| json!({ "rel": rel, "href": "https://example.org/l", "templated": templated });
    let document = accepted(&with(
        "/links",
        json!([
            link(json!(["self", "hint"]), false),
            link(json!("publication"), false),
        ]),
    ));
    assert_eq!(found(document.warnings()), []);

    assert_eq!(
        refused(&with("/links", json!([link(json!("publication"), false)]))),
        [missing_link("hint", "LCP-3.5-11")]
    );
    assert_eq!(
        refused(&with("/links", json!([link(json!(["hint"]), false)]))),
        [missing_link("publication", "LCP-3.5-12")]
    );
    assert_eq!(
        refused(&with("/links/0/href", json!(1))),
        [wrong("/links/0/href", "LCP-3.5-2", JsonType::String)]
    );
}

#[test]
fn warns_when_no_required_link_has_a_uri() {
    let link = |rel: &str, templated: bool| json!({ "rel": rel, "href": "https://example.org/l{?id}", "templated": templated });
    let templated = |requirement| at("/links", requirement, ViolationKind::TemplatedLink);

    let both = accepted(&with(
        "/links",
        json!([link("hint", true), link("publication", true)]),
    ));
    assert_eq!(
        found(both.warnings()),
        [templated("LCP-schema-8"), templated("LCP-schema-9")]
    );

    let one_of_each = accepted(&with(
        "/links",
        json!([
            link("hint", true),
            { "rel": "hint", "href": "https://example.org/h" },
            link("publication", true),
            { "rel": "publication", "href": "https://example.org/p" },
        ]),
    ));
    assert_eq!(found(one_of_each.warnings()), []);

    let plain_uris = accepted(&with(
        "/links",
        json!([
            { "rel": "hint", "href": "https://example.org/h", "templated": true },
            { "rel": "publication", "href": "https://example.org/p", "templated": true },
        ]),
    ));
    assert_eq!(found(plain_uris.warnings()), []);
}

#[test]
fn refuses_hostile_input() {
    let refusal = |input: &[u8]| {
        let Err(ProtocolError::Json(error)) = parse(input) else {
            panic!("not refused as JSON");
        };
        error
    };
    let complete = String::from_utf8(fixture(FULL)).unwrap();

    let mut large = complete.clone().into_bytes();
    large.resize(1_048_576, b' ');
    assert!(parse(&large).is_ok());
    large.push(b' ');
    assert_eq!(refusal(&large), JsonError::TooLarge { limit: 1_048_576 });

    // The licence and `rights` are two levels; 31 arrays make 33.
    let nested = |arrays: usize| with_literal(TWEET, &("[".repeat(arrays) + &"]".repeat(arrays)));
    assert!(parse(&nested(30)).is_ok());
    assert_eq!(refusal(&nested(31)), JsonError::TooDeep { limit: 32 });

    let duplicate = complete.replacen(r#""key_check":"#, r#""key_check":"","key_check":"#, 1);
    let path = JsonPointer::root()
        .member("encryption")
        .member("user_key")
        .member("key_check");
    assert_eq!(
        refusal(duplicate.as_bytes()),
        JsonError::DuplicateMember { path }
    );

    let mut not_utf8 = complete.clone().into_bytes();
    let hint = complete.find("Enter your email address").unwrap();
    not_utf8[hint] = 0xFF;
    assert_eq!(refusal(&not_utf8), JsonError::InvalidUtf8 { offset: hint });

    let surrogate = complete.replacen("Test Reader", r"\ud800", 1);
    assert_ne!(surrogate, complete);
    assert!(matches!(
        refusal(surrogate.as_bytes()),
        JsonError::Syntax { .. }
    ));

    for prefix in proper_prefixes(complete.as_bytes()) {
        assert!(
            matches!(parse(prefix), Err(ProtocolError::Json(_))),
            "{}",
            prefix.len()
        );
    }
}

#[test]
fn survives_a_percent_sign_before_a_multibyte_character() {
    for text in ["https://ex.org/%€", "https://ex.org/{%€}", "a:%𞹇", "%é2"] {
        let mut document = full();
        for pointer in [
            "/provider",
            "/encryption/profile",
            "/encryption/content_key/algorithm",
            "/encryption/user_key/algorithm",
            "/signature/algorithm",
            "/links/0/href",
            "/links/1/href",
            "/links/2/profile",
        ] {
            *document.pointer_mut(pointer).unwrap() = json!(text);
        }
        document["links"][1]["templated"] = json!(true);

        let not_uri = |path, requirement| at(path, requirement, ViolationKind::NotUri);
        assert_eq!(
            found(accepted(&document).warnings()),
            [
                not_uri("/encryption/content_key/algorithm", "LCP-3.4-6"),
                not_uri("/encryption/profile", "LCP-3.4-2"),
                not_uri("/encryption/user_key/algorithm", "LCP-3.4-9"),
                at("/links", "LCP-schema-9", ViolationKind::TemplatedLink),
                not_uri("/links/0/href", "LCP-schema-11"),
                at(
                    "/links/1/href",
                    "LCP-schema-11",
                    ViolationKind::NotUriTemplate
                ),
                not_uri("/links/2/profile", "LCP-schema-12"),
                not_uri("/provider", "LCP-3.3-3"),
                not_uri("/signature/algorithm", "LCP-3.8-2"),
            ],
            "{text}"
        );
    }
}

#[test]
fn caps_violations() {
    let numbers: Vec<u32> = (0..1000).collect();
    let errors = errors(&serde_json::to_vec(&with("/user/encrypted", json!(numbers))).unwrap());
    assert_eq!((errors.len(), errors.omitted()), (100, 900));
}

#[test]
fn canonical_form_keeps_unknown_members_and_drops_signature() {
    let document = read(EXTENSIONS);
    assert_eq!(found(document.warnings()), []);
    let expected = concat!(
        r#"{"encryption":{"#,
        r#""content_key":{"algorithm":"http://www.w3.org/2001/04/xmlenc#aes256-cbc","#,
        r#""encrypted_value":"a2V5"},"#,
        r#""encryption_extension":"e","#,
        r#""profile":"http://readium.org/lcp/basic-profile","#,
        r#""user_key":{"algorithm":"http://www.w3.org/2001/04/xmlenc#sha256","#,
        r#""key_check":"Y2hlY2s=","text_hint":"Hint"}},"#,
        r#""id":"licence-1","#,
        r#""issued":"2026-01-02T03:04:05Z","#,
        r#""links":[{"href":"https://example.org/p","link_extension":{"a":2,"z":1},"#,
        r#""rel":"publication"},{"href":"https://example.org/h","rel":"hint"}],"#,
        r#""provider":"https://example.org","#,
        r#""rights":{"print":1,"rights_extension":-5},"#,
        r#""user":{"id":"user-1","user_extension":"u"},"#,
        r#""zz_extension":{"list":[{"c":null,"d":true}],"signature":{"a":1,"b":2}}}"#,
    );
    for form in CanonicalForm::ALL {
        let canonical = document.canonical_bytes(form).unwrap();
        assert_eq!(String::from_utf8(canonical).unwrap(), expected, "{form:?}");
    }
    assert!(document.as_json().get("signature").is_some());
}

#[test]
fn canonical_forms_differ_only_where_record_0010_says() {
    let licence = concat!(
        r#"{"id":"i","issued":"2026-01-02T03:04:05Z","provider":"a:p","encryption":{"#,
        r#""profile":"a:b","content_key":{"encrypted_value":"Y2s=","algorithm":"a:c"},"#,
        r#""user_key":{"text_hint":"A\nB\u001fC\u2028D","algorithm":"a:d","key_check":"a2M="}},"#,
        r#""links":[{"rel":"hint","href":"a:h"},{"rel":"publication","href":"a:e"}],"#,
        r#""signature":{"algorithm":"a:s","certificate":"Y2VydA==","value":"c2ln"}}"#,
    );
    let document = parse(licence.as_bytes()).unwrap();
    assert_eq!(
        document.encryption().user_key().text_hint(),
        "A\nB\u{1f}C\u{2028}D"
    );
    let canonical = |form| String::from_utf8(document.canonical_bytes(form).unwrap()).unwrap();

    let before = concat!(
        r#"{"encryption":{"content_key":{"algorithm":"a:c","encrypted_value":"Y2s="},"#,
        r#""profile":"a:b","user_key":{"algorithm":"a:d","key_check":"a2M=","text_hint":""#,
    );
    let after = concat!(
        r#""}},"id":"i","issued":"2026-01-02T03:04:05Z","#,
        r#""links":[{"href":"a:h","rel":"hint"},{"href":"a:e","rel":"publication"}],"#,
        r#""provider":"a:p"}"#,
    );
    let specification = concat!(r"A\u000AB\u001FC", "\u{2028}", "D");
    assert_eq!(
        canonical(CanonicalForm::Specification),
        format!("{before}{specification}{after}")
    );
    let observed = r"A\nB\u001fC\u2028D";
    assert_eq!(
        canonical(CanonicalForm::ObservedServer),
        format!("{before}{observed}{after}")
    );
}

#[test]
fn canonical_form_refuses_non_integers() {
    let document = parse(&with_literal(TWEET, "1.5")).unwrap();
    assert_eq!(found(document.warnings()), []);
    for form in CanonicalForm::ALL {
        let Err(CanonicalError::UnsupportedNumber { path }) = document.canonical_bytes(form) else {
            panic!("{form:?}");
        };
        assert_eq!(path.to_string(), TWEET);
    }
}

#[test]
fn to_json_bytes_round_trips() {
    let inputs = [
        fixture(FULL),
        fixture(OBSERVED),
        fixture(EXTENSIONS),
        with_literal(TWEET, "-0"),
        serde_json::to_vec(&with("/links/1/length", json!("1"))).unwrap(),
    ];
    for input in inputs {
        let document = parse(&input).unwrap();
        assert_eq!(parse(&document.to_json_bytes()).unwrap(), document);
    }
}

#[test]
fn messages_never_echo_values() {
    let secret = "SECRET-1234";
    let duplicate = String::from_utf8(fixture(FULL)).unwrap().replacen(
        r#""key_check":"#,
        &format!(r#""key_check":"{secret}","key_check":"#),
        1,
    );
    let documents = [
        with("/id", json!([secret])),
        with("/issued", json!(secret)),
        with("/encryption/content_key/encrypted_value", json!(secret)),
        with("/encryption/user_key/key_check", json!(secret)),
        with("/links", json!(secret)),
        with("/links/1/rel", json!({ secret: secret })),
        with("/rights/print", json!(secret)),
        with("/user/encrypted", json!(secret)),
        with("/signature/value", json!(secret)),
        json!(secret),
    ];
    let inputs = documents
        .iter()
        .map(|document| serde_json::to_vec(document).unwrap())
        .chain([duplicate.into_bytes()]);
    for input in inputs {
        let error = parse(&input).unwrap_err();
        assert!(!error.to_string().contains("SECRET"), "{error}");
        if let ProtocolError::Invalid(errors) = error {
            for violation in errors.iter() {
                assert!(!violation.to_string().contains("SECRET"), "{violation}");
            }
        }
    }

    for pointer in ["/provider", "/links/1/length", "/rights/print"] {
        let value = if pointer == "/rights/print" {
            json!(-1234)
        } else {
            json!(secret)
        };
        let document = accepted(&with(pointer, value));
        assert_eq!(document.warnings().len(), 1, "{pointer}");
        for warning in document.warnings().iter() {
            let message = warning.to_string();
            assert!(!message.contains("SECRET") && !message.contains("1234"));
        }
    }
}

#[test]
fn agrees_with_license_schema() {
    let validator = license_schema();
    let json = |document: serde_json::Value| serde_json::to_vec(&document).unwrap();
    let publication = json!({ "rel": "publication", "href": "https://example.org/p" });
    let mut templated_hint = full();
    templated_hint["links"][0]["href"] = json!("https://example.org/hint{?id}");
    templated_hint["links"][0]["templated"] = json!(true);
    let mut templated_plain_hint = full();
    templated_plain_hint["links"][0]["templated"] = json!(true);
    let mut empty_rel = full();
    empty_rel["links"]
        .as_array_mut()
        .unwrap()
        .push(json!({ "rel": [], "href": "https://example.org/e" }));
    let mut repeated_link = full();
    let links = repeated_link["links"].as_array_mut().unwrap();
    links.push(links[2].clone());

    let mut rows = vec![
        ("complete", fixture(FULL), vec![], vec![], true),
        (
            "missing id",
            json(without("", "id")),
            vec![missing("/id", "LCP-3.3-1")],
            vec![],
            false,
        ),
        (
            "no hint link",
            json(with("/links", json!([publication]))),
            vec![missing_link("hint", "LCP-3.5-11")],
            vec![],
            false,
        ),
        (
            "links object",
            json(with("/links", json!({}))),
            vec![wrong("/links", "LCP-schema-3", JsonType::Array)],
            vec![],
            false,
        ),
        // Divergences from the schema, recorded in decision record 0017.
        (
            "negative print",
            json(with("/rights/print", json!(-1))),
            vec![],
            vec![at(
                "/rights/print",
                "LCP-3.6-8",
                ViolationKind::NegativeRight,
            )],
            false,
        ),
        (
            "string length",
            json(with("/links/1/length", json!("264929"))),
            vec![],
            vec![at(
                "/links/1/length",
                "LCP-3.5-8",
                ViolationKind::InvalidLength,
            )],
            false,
        ),
        (
            "extra member in user_key",
            json(adding("/encryption/user_key", "extra", json!(1))),
            vec![],
            vec![at(
                "/encryption/user_key/extra",
                "LCP-schema-5",
                ViolationKind::ExtraMember,
            )],
            false,
        ),
        (
            "key_check not in Base64",
            json(with("/encryption/user_key/key_check", json!("not base64!"))),
            vec![at(
                "/encryption/user_key/key_check",
                "LCP-3.4-11",
                ViolationKind::NotBase64,
            )],
            vec![],
            false,
        ),
        (
            "only hint link templated",
            json(templated_hint),
            vec![],
            vec![at("/links", "LCP-schema-8", ViolationKind::TemplatedLink)],
            false,
        ),
        (
            "templated hint link with a URI",
            json(templated_plain_hint),
            vec![],
            vec![],
            true,
        ),
        (
            "print written with an exponent",
            with_literal("/rights/print", "1E2"),
            vec![at("/rights/print", "LCP-5.3-6", ViolationKind::NotInteger)],
            vec![],
            true,
        ),
        (
            "copy written with a fraction",
            with_literal("/rights/copy", "1.0"),
            vec![at("/rights/copy", "LCP-5.3-6", ViolationKind::NotInteger)],
            vec![],
            true,
        ),
        (
            "print written as -0",
            with_literal("/rights/print", "-0"),
            vec![at("/rights/print", "LCP-5.3-6", ViolationKind::NotInteger)],
            vec![],
            true,
        ),
        (
            "print beyond u64",
            with_literal("/rights/print", "18446744073709551616"),
            vec![at("/rights/print", "LCP-5.3-6", ViolationKind::NotInteger)],
            vec![],
            true,
        ),
        (
            "empty rel",
            json(empty_rel),
            vec![at(
                "/links/3/rel",
                "LCP-3.5-3",
                ViolationKind::RelNotStrings,
            )],
            vec![],
            true,
        ),
        (
            "leap second",
            json(with("/issued", json!("2016-12-31T23:59:60Z"))),
            vec![at("/issued", "LCP-schema-2", ViolationKind::NotRfc3339)],
            vec![],
            true,
        ),
        (
            "length with a fraction",
            with_literal("/links/1/length", "1.0"),
            vec![],
            vec![at(
                "/links/1/length",
                "LCP-3.5-8",
                ViolationKind::InvalidLength,
            )],
            true,
        ),
        (
            "provider not a URI",
            json(with("/provider", json!("retailer"))),
            vec![],
            vec![at("/provider", "LCP-3.3-3", ViolationKind::NotUri)],
            false,
        ),
        (
            "href not a URI",
            json(with("/links/2/href", json!("status"))),
            vec![],
            vec![at("/links/2/href", "LCP-schema-11", ViolationKind::NotUri)],
            false,
        ),
        (
            "link profile not a URI",
            json(with("/links/2/profile", json!("basic"))),
            vec![],
            vec![at(
                "/links/2/profile",
                "LCP-schema-12",
                ViolationKind::NotUri,
            )],
            false,
        ),
        (
            "hash not in Base64",
            json(with("/links/1/hash", json!("not base64!"))),
            vec![],
            vec![at("/links/1/hash", "LCP-3.5-9", ViolationKind::InvalidHash)],
            false,
        ),
        (
            "identical links",
            json(repeated_link),
            vec![],
            vec![at("/links/3", "LCP-schema-4", ViolationKind::DuplicateLink)],
            false,
        ),
        ("observed shape", fixture(OBSERVED), vec![], vec![], true),
        (
            "hex hash",
            json(with("/links/1/hash", json!(EXAMPLE_3_HASH))),
            vec![],
            vec![],
            true,
        ),
    ];
    let examples = [EXAMPLE_2, EXAMPLE_3, EXAMPLE_4, EXAMPLE_5, EXAMPLE_6]
        .into_iter()
        .chain(EXAMPLE_5_3_1)
        .chain([EXAMPLE_5_4_1]);
    rows.extend(examples.map(|path| {
        let errors = example_errors(path);
        (path, fixture(path), errors, vec![], false)
    }));

    for (name, bytes, expected_errors, expected_warnings, valid) in rows {
        let (errors, warnings) = match parse(&bytes) {
            Ok(document) => (vec![], found(document.warnings())),
            Err(ProtocolError::Invalid(errors)) => (found(&errors), vec![]),
            Err(error) => panic!("{name}: {error}"),
        };
        assert_eq!(errors, expected_errors, "{name}");
        assert_eq!(warnings, expected_warnings, "{name}");
        assert_eq!(schema_valid(&validator, &bytes), valid, "{name}");
    }
}

fn json_value() -> impl Strategy<Value = serde_json::Value> {
    let leaf = prop_oneof![
        Just(json!(null)),
        any::<bool>().prop_map(serde_json::Value::from),
        any::<i64>().prop_map(serde_json::Value::from),
        r"\PC{0,16}".prop_map(serde_json::Value::from),
        proptest::sample::select(vec![
            "hint",
            "publication",
            "2016-08-05T00:00:00Z",
            "a:{b}",
            "a:%€",
            "{%€}",
            "Y2s=",
        ])
        .prop_map(serde_json::Value::from),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        let name = proptest::sample::select(vec![
            "rel",
            "href",
            "templated",
            "profile",
            "content_key",
            "user_key",
            "algorithm",
            "key_check",
            "print",
            "encrypted",
        ]);
        prop_oneof![
            proptest::collection::vec(inner.clone(), 0..4).prop_map(serde_json::Value::from),
            proptest::collection::vec((name, inner), 0..4).prop_map(|members| {
                let members = members
                    .into_iter()
                    .map(|(name, value)| (name.to_owned(), value));
                serde_json::Value::Object(members.collect())
            }),
        ]
    })
}

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic(input in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = parse(&input);
    }

    #[test]
    fn no_member_value_makes_reading_panic(
        pointer in proptest::sample::select(vec![
            "",
            "/issued",
            "/provider",
            "/encryption",
            "/encryption/content_key",
            "/encryption/user_key",
            "/links",
            "/links/0",
            "/links/0/rel",
            "/links/0/href",
            "/rights",
            "/rights/print",
            "/user",
            "/user/encrypted",
            "/signature",
        ]),
        value in json_value(),
    ) {
        if let Ok(document) = parse(&serde_json::to_vec(&with(pointer, value)).unwrap()) {
            for form in CanonicalForm::ALL {
                let _ = document.canonical_bytes(form);
            }
            prop_assert_eq!(parse(&document.to_json_bytes()).unwrap(), document);
        }
    }
}

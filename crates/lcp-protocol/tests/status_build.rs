//! Building Status Documents: agreement with the Readium status schema, the LSD §1.3 example,
//! reading back and every value the builder refuses (LSD §2, decision record 0010).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::{fixture, schema_valid, status_schema};
use lcp_protocol::build_error::{BuildError, Field};
use lcp_protocol::json::Limits;
use lcp_protocol::link::{LinkRelation, NewLink};
use lcp_protocol::status::{
    EventType, NewEvent, NewStatusDocument, STATUS_MEDIA_TYPE, Status, StatusDocument, parse_status,
};
use lcp_protocol::timestamp::Timestamp;
use proptest::prelude::*;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const LICENSE_TYPE: &str = "application/vnd.readium.lcp.license.v1.0+json";
const BASIC_PROFILE: &str = "http://readium.org/lcp/basic-profile";

const FORBIDDEN: [char; 5] = ['\u{0}', '\u{A}', '\u{1F}', '\u{2028}', '\u{2029}'];

type Set = fn(&mut NewStatusDocument, String);

type UriField = (&'static str, usize, fn(Field) -> BuildError, Set);

const URI_FIELDS: [UriField; 4] = [
    (
        "links[].href",
        0,
        |field| BuildError::NotUri { field },
        |d, v| d.links[0].href = v,
    ),
    (
        "links[].profile",
        0,
        |field| BuildError::NotUri { field },
        |d, v| d.links[0].profile = Some(v),
    ),
    (
        "links[].href",
        1,
        |field| BuildError::NotUriTemplate { field },
        |d, v| d.links[1].href = v,
    ),
    (
        "links[].profile",
        3,
        |field| BuildError::NotUri { field },
        |d, v| d.links[3].profile = Some(v),
    ),
];

const TEXT_FIELDS: [(&str, Option<usize>, Set); 6] = [
    ("id", None, |d, v| d.id = v),
    ("message", None, |d, v| d.message = v),
    ("links[].title", Some(1), |d, v| d.links[1].title = Some(v)),
    ("links[].type", Some(2), |d, v| {
        d.links[2].media_type = Some(v);
    }),
    ("events[].name", Some(0), |d, v| d.events[0].name = Some(v)),
    ("events[].id", Some(1), |d, v| d.events[1].id = Some(v)),
];

fn timestamp(text: &str) -> Timestamp {
    Timestamp::from_datetime(OffsetDateTime::parse(text, &Rfc3339).unwrap()).unwrap()
}

fn license_link(href: &str) -> NewLink {
    NewLink {
        media_type: Some(LICENSE_TYPE.to_owned()),
        ..NewLink::new(LinkRelation::License, href)
    }
}

fn interaction(rel: LinkRelation, href: &str) -> NewLink {
    NewLink {
        media_type: Some(STATUS_MEDIA_TYPE.to_owned()),
        templated: true,
        ..NewLink::new(rel, href)
    }
}

fn sample() -> NewStatusDocument {
    NewStatusDocument {
        id: "ef15e740-697f-11e3-949a-0800200c9a66".to_owned(),
        status: Status::Active,
        message: "Your licence is active.".to_owned(),
        updated_license: timestamp("2026-01-02T03:04:05Z"),
        updated_status: timestamp("2026-02-03T04:05:06Z"),
        links: vec![
            NewLink {
                profile: Some(BASIC_PROFILE.to_owned()),
                ..license_link("https://provider.example.org/licenses/1")
            },
            interaction(
                LinkRelation::Register,
                "https://provider.example.org/lsd/1/register{?id,name}",
            ),
            interaction(
                LinkRelation::Return,
                "https://provider.example.org/lsd/1/return{?id,name}",
            ),
            interaction(
                LinkRelation::Renew,
                "https://provider.example.org/lsd/1/renew{?end,id,name}",
            ),
        ],
        potential_rights_end: Some(timestamp("2026-03-04T05:06:07Z")),
        events: vec![
            NewEvent {
                event_type: EventType::Register,
                timestamp: timestamp("2026-01-03T00:00:00Z"),
                id: Some("device-1".to_owned()),
                name: Some("Zoë's reader".to_owned()),
            },
            NewEvent {
                event_type: EventType::Renew,
                timestamp: timestamp("2026-02-03T04:05:06Z"),
                id: None,
                name: None,
            },
        ],
    }
}

fn build(change: impl FnOnce(&mut NewStatusDocument)) -> Result<StatusDocument, BuildError> {
    let mut document = sample();
    change(&mut document);
    document.build()
}

fn refused(change: impl FnOnce(&mut NewStatusDocument)) -> BuildError {
    build(change).unwrap_err()
}

fn field(name: &'static str, index: Option<usize>) -> Field {
    Field { name, index }
}

#[test]
fn built_status_validates_against_schema() {
    let bare = build(|document| {
        document.events.clear();
        document.potential_rights_end = None;
        document.links.truncate(1);
    });
    let every_event = build(|document| {
        document.events = [
            EventType::Register,
            EventType::Renew,
            EventType::Return,
            EventType::Revoke,
            EventType::Cancel,
        ]
        .map(|event_type| NewEvent {
            event_type,
            timestamp: timestamp("9999-12-31T23:59:59Z"),
            id: Some(String::new()),
            name: None,
        })
        .into();
    });
    let every_status = [
        Status::Ready,
        Status::Active,
        Status::Revoked,
        Status::Returned,
        Status::Cancelled,
        Status::Expired,
    ]
    .map(|status| build(|document| document.status = status));

    let validator = status_schema();
    for document in [sample().build(), bare, every_event]
        .into_iter()
        .chain(every_status)
    {
        let document = document.unwrap();
        assert_eq!(document.warnings().len(), 0);
        let bytes = document.to_json_bytes();
        assert!(
            schema_valid(&validator, &bytes),
            "{}",
            String::from_utf8_lossy(&bytes)
        );
    }
}

#[test]
fn writes_the_members_in_order() {
    let document = build(|document| {
        document.links.truncate(2);
        document.links[0].profile = None;
        document.potential_rights_end = None;
        document.events.remove(0);
    })
    .unwrap();
    let expected = concat!(
        r#"{"id":"ef15e740-697f-11e3-949a-0800200c9a66","status":"active","#,
        r#""message":"Your licence is active.","#,
        r#""updated":{"license":"2026-01-02T03:04:05Z","status":"2026-02-03T04:05:06Z"},"#,
        r#""links":[{"rel":"license","href":"https://provider.example.org/licenses/1","#,
        r#""type":"application/vnd.readium.lcp.license.v1.0+json"},"#,
        r#"{"rel":"register","href":"https://provider.example.org/lsd/1/register{?id,name}","#,
        r#""type":"application/vnd.readium.license.status.v1.0+json","templated":true}],"#,
        r#""events":[{"type":"renew","timestamp":"2026-02-03T04:05:06Z"}]}"#,
    );
    assert_eq!(
        String::from_utf8(document.to_json_bytes()).unwrap(),
        expected
    );

    let document = sample().build().unwrap();
    let text = String::from_utf8(document.to_json_bytes()).unwrap();
    assert!(text.contains(concat!(
        r#""potential_rights":{"end":"2026-03-04T05:06:07Z"},"#,
        r#""events":[{"type":"register","name":"Zoë's reader","id":"device-1","#,
        r#""timestamp":"2026-01-03T00:00:00Z"},"#,
    )));
}

#[test]
fn rebuilds_the_lsd_1_3_example() {
    let example = parse_status(
        &fixture("readium/examples/lsd-1.3-status.json"),
        Limits::DEFAULT,
    )
    .unwrap();
    let built = NewStatusDocument {
        id: "234-5435-3453-345354".to_owned(),
        status: Status::Active,
        message: "Your license is currently active and has been used on one device.".to_owned(),
        updated_license: timestamp("2016-08-05T00:00:00Z"),
        updated_status: timestamp("2016-08-08T00:00:00Z"),
        links: vec![
            NewLink {
                profile: Some(BASIC_PROFILE.to_owned()),
                ..license_link("https://example.org/license/35d9b2d6")
            },
            interaction(
                LinkRelation::Register,
                "https://example.org/license/35d9b2d6/register{?id,name}",
            ),
            interaction(
                LinkRelation::Return,
                "https://example.org/license/35d9b2d6/return{?id,name}",
            ),
            interaction(
                LinkRelation::Renew,
                "https://example.org/license/35d9b2d6/renew{?end,id,name}",
            ),
        ],
        potential_rights_end: Some(timestamp("2014-09-13T00:00:00Z")),
        events: vec![NewEvent {
            event_type: EventType::Register,
            timestamp: timestamp("2016-07-14T00:00:00Z"),
            id: Some("709e1380-3528-11e5-a2cb-0800200c9a66".to_owned()),
            name: Some("eBook App (Android)".to_owned()),
        }],
    }
    .build()
    .unwrap();

    assert_eq!(built.id(), example.id());
    assert_eq!(built.status(), example.status());
    assert_eq!(built.message(), example.message());
    assert_eq!(built.updated(), example.updated());
    assert_eq!(built.links(), example.links());
    assert_eq!(built.potential_rights_end(), example.potential_rights_end());
    assert_eq!(built.events(), example.events());
    assert_eq!(built.warnings(), example.warnings());
}

#[test]
fn reads_back_without_warnings() {
    let document = sample().build().unwrap();
    assert_eq!(document.warnings().len(), 0);
    let read = parse_status(&document.to_json_bytes(), Limits::DEFAULT).unwrap();
    assert_eq!(read, document);
}

#[test]
fn refuses_bad_input() {
    for (name, index, set) in TEXT_FIELDS {
        for forbidden in FORBIDDEN {
            let error = refused(|document| set(document, format!("a{forbidden}b")));
            let expected = BuildError::ForbiddenCharacter {
                field: field(name, index),
            };
            assert_eq!(error, expected, "{name} {forbidden:?}");
        }
    }
    for (name, index, _, set) in URI_FIELDS {
        let error = refused(|document| set(document, "a:b\u{2028}".to_owned()));
        let expected = BuildError::ForbiddenCharacter {
            field: field(name, Some(index)),
        };
        assert_eq!(error, expected, "{name}");
    }
    assert_eq!(
        refused(|document| document.id.clear()),
        BuildError::Empty {
            field: field("id", None)
        }
    );
    assert_eq!(
        refused(|document| document.links[1].href = "https://ex.org/{bad".to_owned()),
        BuildError::NotUriTemplate {
            field: field("links[].href", Some(1))
        }
    );
    assert_eq!(
        refused(|document| document.links[1].href.clear()),
        BuildError::Empty {
            field: field("links[].href", Some(1))
        }
    );
}

#[test]
fn refuses_a_templated_or_missing_license_link() {
    for href in [
        "https://provider.example.org/licenses/1{?profile}",
        "https://provider.example.org/licenses/1",
        "{%€}",
        "",
    ] {
        let error = refused(|document| {
            href.clone_into(&mut document.links[0].href);
            document.links[0].templated = true;
        });
        let expected = BuildError::Templated {
            field: field("links[].href", Some(0)),
        };
        assert_eq!(error, expected, "{href}");
    }

    let missing = BuildError::MissingLink {
        rel: LinkRelation::License,
    };
    assert_eq!(
        refused(|document| {
            document.links.remove(0);
        }),
        missing
    );
    assert_eq!(refused(|document| document.links.clear()), missing);
    assert_eq!(
        refused(|document| document.links.push(document.links[0].clone())),
        BuildError::DuplicateLink { index: 4 }
    );
}

#[test]
fn refuses_non_uris_without_panicking() {
    for value in [
        "relative path",
        "https://ex.org/a b",
        "%€",
        "https://ex.org/%€{id}",
        "https://ex.org/{%€}",
    ] {
        for (name, index, refusal, set) in URI_FIELDS {
            let error = refused(|document| set(document, value.to_owned()));
            assert_eq!(
                error,
                refusal(field(name, Some(index))),
                "{name} {index} {value}"
            );
        }
    }
}

#[test]
fn errors_never_echo_values() {
    let secret = "SECRET-1234\n";
    for (_, _, set) in TEXT_FIELDS {
        let error = refused(|document| set(document, secret.to_owned()));
        assert!(!error.to_string().contains("SECRET"), "{error}");
    }
    for (_, _, _, set) in URI_FIELDS {
        for value in [secret, "SECRET-1234 {"] {
            let error = refused(|document| set(document, value.to_owned()));
            assert!(!error.to_string().contains("SECRET"), "{error}");
        }
    }
    let error = refused(|document| document.events[1].name = Some(secret.to_owned()));
    assert_eq!(
        error.to_string(),
        "events[1].name holds a control character, U+2028 or U+2029"
    );
}

fn text() -> impl Strategy<Value = String> {
    prop_oneof![
        r"\PC{0,16}",
        r"[a-z0-9:/?#\[\]@!$&'()*+,;=%{}.~_ é€-]{0,24}",
        r"(http|https|urn|a):(//)?[a-zA-Z0-9:/?#\[\]@!$&'()*+,;=%.~_-]{0,24}",
        r"(https://ex\.org/)?[a-z0-9/%]{0,8}(\{[+#./;?&]?[a-z0-9_.%]{0,6}(:[0-9]{1,5}|\*)?(,[a-z]{1,3})?\}){0,3}",
        "\\PC{0,4}[\u{0}-\u{1F}\u{2028}\u{2029}]\\PC{0,4}",
    ]
}

proptest! {
    #[test]
    fn whatever_the_builder_accepts_validates(
        position in 0..URI_FIELDS.len() + TEXT_FIELDS.len(),
        value in text(),
    ) {
        let set = URI_FIELDS
            .into_iter()
            .map(|(_, _, _, set)| set)
            .chain(TEXT_FIELDS.into_iter().map(|(_, _, set)| set))
            .nth(position)
            .unwrap();
        match build(|document| set(document, value)) {
            Ok(document) => {
                prop_assert_eq!(document.warnings().len(), 0);
                prop_assert!(schema_valid(&status_schema(), &document.to_json_bytes()));
            }
            Err(error) => prop_assert!(!matches!(error, BuildError::NotReadable(_)), "{error}"),
        }
    }
}

#[test]
fn register_and_return_links_are_templated() {
    for index in [1, 2] {
        for href in ["https://provider.example.org/lsd/1/plain", "not a URI"] {
            let error = refused(|document| {
                href.clone_into(&mut document.links[index].href);
                document.links[index].templated = false;
            });
            let expected = BuildError::NotTemplated {
                field: field("links[].href", Some(index)),
            };
            assert_eq!(error, expected, "{index} {href}");
        }
    }
    assert_eq!(
        refused(|document| document.links[1].templated = false).to_string(),
        "links[1].href is not templated where a template is required"
    );

    let interactive_renew = build(|document| {
        "https://provider.example.org/renew".clone_into(&mut document.links[3].href);
        document.links[3].templated = false;
    })
    .unwrap();
    assert!(!interactive_renew.links()[3].templated());
}

#[test]
fn refuses_length_and_hash() {
    for index in 0..sample().links.len() {
        let error = refused(|document| document.links[index].length = Some(0));
        let expected = BuildError::MemberNotAllowed {
            field: field("links[].length", Some(index)),
        };
        assert_eq!(error, expected, "{index}");

        let error = refused(|document| document.links[index].hash = Some([0; 32]));
        let expected = BuildError::MemberNotAllowed {
            field: field("links[].hash", Some(index)),
        };
        assert_eq!(error, expected, "{index}");
    }
}

#[test]
fn several_license_links_each_need_a_profile() {
    let other = |profile: Option<&str>| NewLink {
        profile: profile.map(str::to_owned),
        ..license_link("https://provider.example.org/licenses/1?profile=other")
    };
    let missing = |index| BuildError::MissingProfile {
        field: field("links[].profile", Some(index)),
    };
    assert_eq!(
        refused(|document| document.links.push(other(None))),
        missing(4)
    );
    assert_eq!(
        refused(|document| {
            document.links[0].profile = None;
            document
                .links
                .push(other(Some("https://example.org/other")));
        }),
        missing(0)
    );

    let both = build(|document| {
        document
            .links
            .push(other(Some("https://example.org/other")));
    });
    assert_eq!(both.unwrap().warnings().len(), 0);
    assert!(build(|document| document.links[0].profile = None).is_ok());
}

#[test]
fn refuses_an_empty_link_type() {
    for index in 0..sample().links.len() {
        let error = refused(|document| document.links[index].media_type = Some(String::new()));
        let expected = BuildError::Empty {
            field: field("links[].type", Some(index)),
        };
        assert_eq!(error, expected, "{index}");
    }
}

#[test]
fn debug_leaves_out_ids_names_and_messages() {
    let mut new = sample();
    new.id = "SECRET-licence".to_owned();
    new.message = "SECRET-message".to_owned();
    new.links[0].href = "https://provider.example.org/licenses/SECRET-licence".to_owned();
    new.links[0].title = Some("SECRET-title".to_owned());
    new.events[0].id = Some("SECRET-device-id".to_owned());
    new.events[0].name = Some("SECRET-device-name".to_owned());
    for shown in [
        format!("{new:?}"),
        format!("{new:#?}"),
        format!("{:?}", new.links[0]),
        format!("{:?}", new.events[0]),
    ] {
        assert!(!shown.contains("SECRET"), "{shown}");
    }

    let built = new.build().unwrap();
    for shown in [format!("{built:?}"), format!("{built:#?}")] {
        assert!(!shown.contains("SECRET"), "{shown}");
    }
}

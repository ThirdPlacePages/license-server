//! Reading Status Documents: the LSD examples, the observed server's shape, every member rule,
//! hostile input and agreement with the Readium status schema.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::{fixture, proper_prefixes, schema_valid, status_schema};
use lcp_protocol::json::{self, JsonError, JsonPointer, JsonType, Limits, Value};
use lcp_protocol::link::Link;
use lcp_protocol::status::{
    EventType, STATUS_MEDIA_TYPE, Status, StatusDocument, Updated, parse_status,
};
use lcp_protocol::violation::{ProtocolError, ViolationKind, Violations};
use proptest::prelude::*;
use serde_json::json;
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

const EXAMPLE: &str = "readium/examples/lsd-1.3-status.json";
const FRAGMENTS: [&str; 4] = [
    "readium/examples/lsd-3.3-register.json",
    "readium/examples/lsd-3.4-return.json",
    "readium/examples/lsd-3.5-renew.json",
    "readium/examples/lsd-3.5-renew-interactive.json",
];
const MINIMAL: &str = concat!(
    r#"{"id":"i","status":"ready","message":"m","#,
    r#""updated":{"license":"2016-08-05T00:00:00Z","status":"2016-08-05T00:00:00Z"},"#,
    r#""links":[{"rel":"license","href":"https://example.org/l"}]}"#,
);

type Found = (String, &'static str, ViolationKind);

fn at(path: &str, requirement: &'static str, kind: ViolationKind) -> Found {
    (path.to_owned(), requirement, kind)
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

fn parse(input: &[u8]) -> Result<StatusDocument, ProtocolError> {
    parse_status(input, Limits::DEFAULT)
}

fn read(path: &str) -> StatusDocument {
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

fn accepted(document: &serde_json::Value) -> StatusDocument {
    parse(&serde_json::to_vec(document).unwrap()).unwrap()
}

fn full() -> serde_json::Value {
    serde_json::from_slice(&fixture("hand/status-full.json")).unwrap()
}

fn with(pointer: &str, value: serde_json::Value) -> serde_json::Value {
    let mut document = full();
    *document.pointer_mut(pointer).unwrap() = value;
    document
}

fn fragment_errors() -> [Found; 5] {
    [
        at("/id", "LSD-2.2-1", ViolationKind::MissingMember),
        at(
            "/links",
            "LSD-2.5-8",
            ViolationKind::MissingLink { rel: "license" },
        ),
        at("/message", "LSD-2.2-3", ViolationKind::MissingMember),
        at("/status", "LSD-2.2-2", ViolationKind::MissingMember),
        at("/updated", "LSD-2.4-1", ViolationKind::MissingMember),
    ]
}

fn templated_license(index: usize) -> Found {
    let path = format!("/links/{index}/templated");
    at(&path, "LSD-2.5-9", ViolationKind::TemplatedLink)
}

fn utc(text: &str) -> OffsetDateTime {
    OffsetDateTime::parse(text, &Rfc3339).unwrap()
}

#[test]
fn parses_lsd_1_3_example() {
    let document = read(EXAMPLE);
    assert_eq!(found(document.warnings()), []);
    assert_eq!(document.id(), "234-5435-3453-345354");
    assert_eq!(document.status(), Status::Active);
    assert_eq!(
        document.message(),
        "Your license is currently active and has been used on one device."
    );
    let updated: &Updated = document.updated();
    assert_eq!(updated.license(), utc("2016-08-05T00:00:00Z"));
    assert_eq!(updated.status(), utc("2016-08-08T00:00:00Z"));

    let links = document.links();
    let rels: Vec<&[String]> = links.iter().map(Link::rel).collect();
    assert_eq!(rels, [["license"], ["register"], ["return"], ["renew"]]);
    assert!(!links[0].templated());
    assert!(links[1..].iter().all(Link::templated));

    assert_eq!(
        document.potential_rights_end(),
        Some(utc("2014-09-13T00:00:00Z"))
    );
    let [event] = document.events() else {
        panic!("one event");
    };
    assert_eq!(event.event_type(), Some(EventType::Register));
    assert_eq!(event.name(), Some("eBook App (Android)"));
    assert_eq!(event.id(), Some("709e1380-3528-11e5-a2cb-0800200c9a66"));
    assert_eq!(event.timestamp(), Some(utc("2016-07-14T00:00:00Z")));

    assert_eq!(
        STATUS_MEDIA_TYPE,
        "application/vnd.readium.license.status.v1.0+json"
    );
}

#[test]
fn lsd_fragments_name_their_rules() {
    for path in FRAGMENTS {
        assert_eq!(found(&errors(&fixture(path))), fragment_errors(), "{path}");
    }
}

#[test]
fn reads_the_observed_server_shape() {
    let document = read("hand/status-observed-shape.json");
    assert_eq!(found(document.warnings()), [templated_license(0)]);
    assert_eq!(document.status(), Status::Active);
    assert_eq!(document.links().len(), 4);
    assert!(document.links()[0].templated());
    assert_eq!(
        document.updated().license(),
        utc("2026-12-01T10:15:30.123456789Z")
    );
    assert!(document.potential_rights_end().is_some());

    let types: Vec<Option<EventType>> = document
        .events()
        .iter()
        .map(|event| event.event_type())
        .collect();
    assert_eq!(types, [Some(EventType::Register), Some(EventType::Renew)]);
    for event in document.events() {
        assert_eq!(event.name(), None);
        assert_eq!(event.id(), None);
        assert!(event.timestamp().is_some());
    }
    let events = document.as_json().get("events").and_then(Value::as_array);
    for event in events.unwrap() {
        let event = event.as_object().unwrap();
        let name = event.get("device_name").and_then(Value::as_str);
        assert_eq!(name, Some("Test reader"));
    }
}

#[test]
fn keeps_unknown_members() {
    let bytes = fixture("hand/status-extensions.json");
    let document = parse(&bytes).unwrap();
    assert_eq!(found(document.warnings()), []);

    let tree = document.as_json();
    let first = |name| {
        let array = tree.get(name).and_then(Value::as_array).unwrap();
        array[0].as_object().unwrap()
    };
    assert!(tree.get("top_extension").is_some());
    assert!(first("links").get("link_extension").is_some());
    assert!(first("events").get("event_extension").is_some());
    assert_eq!(
        Value::Object(tree.clone()),
        json::parse(&bytes, Limits::DEFAULT).unwrap()
    );
}

#[test]
fn reads_every_status_and_event_type() {
    for (value, status) in [
        ("ready", Status::Ready),
        ("active", Status::Active),
        ("revoked", Status::Revoked),
        ("returned", Status::Returned),
        ("cancelled", Status::Cancelled),
        ("expired", Status::Expired),
    ] {
        let document = accepted(&with("/status", json!(value)));
        assert_eq!(document.status(), status, "{value}");
        assert_eq!(status.as_str(), value);
    }
    for (value, event_type) in [
        ("register", EventType::Register),
        ("renew", EventType::Renew),
        ("return", EventType::Return),
        ("revoke", EventType::Revoke),
        ("cancel", EventType::Cancel),
    ] {
        let document = accepted(&with("/events/0/type", json!(value)));
        assert_eq!(
            document.events()[0].event_type(),
            Some(event_type),
            "{value}"
        );
        assert_eq!(event_type.as_str(), value);
    }
}

#[test]
fn requires_only_the_required_members() {
    let without = |parent: &str, name: &str| {
        let mut document = full();
        let parent = document.pointer_mut(parent).unwrap();
        parent.as_object_mut().unwrap().remove(name).unwrap();
        document
    };
    for (parent, name, requirement) in [
        ("", "id", "LSD-2.2-1"),
        ("", "status", "LSD-2.2-2"),
        ("", "message", "LSD-2.2-3"),
        ("", "updated", "LSD-2.4-1"),
        ("/updated", "license", "LSD-2.4-1"),
        ("/updated", "status", "LSD-2.4-2"),
        ("", "links", "LSD-2.5-1"),
    ] {
        let path = format!("{parent}/{name}");
        let expected = at(&path, requirement, ViolationKind::MissingMember);
        assert_eq!(refused(&without(parent, name)), [expected], "{path}");
    }
    for (parent, name) in [
        ("", "potential_rights"),
        ("/potential_rights", "end"),
        ("", "events"),
        ("/events/0", "type"),
        ("/events/0", "name"),
        ("/events/0", "id"),
        ("/events/0", "timestamp"),
    ] {
        let document = accepted(&without(parent, name));
        assert_eq!(found(document.warnings()), [], "{parent}/{name}");
    }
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
        ("/id", JsonType::String, "LSD-2.2-1"),
        ("/message", JsonType::String, "LSD-2.2-3"),
        ("/status", JsonType::String, "LSD-2.2-2"),
        ("/updated", JsonType::Object, "LSD-2.4-1"),
        ("/updated/license", JsonType::String, "LSD-2.4-1"),
        ("/updated/status", JsonType::String, "LSD-2.4-2"),
        ("/links", JsonType::Array, "LSD-2.5-1"),
        ("/links/1", JsonType::Object, "LSD-2.5-1"),
        ("/links/1/href", JsonType::String, "LSD-2.5-2"),
        ("/links/1/title", JsonType::String, "LSD-2.5-4"),
        ("/links/1/type", JsonType::String, "LSD-2.5-5"),
        ("/links/1/templated", JsonType::Bool, "LSD-2.5-6"),
        ("/links/1/profile", JsonType::String, "LSD-2.5-7"),
        ("/potential_rights", JsonType::Object, "LSD-2.6-1"),
        ("/potential_rights/end", JsonType::String, "LSD-2.6-2"),
        ("/events", JsonType::Array, "LSD-2.7-1"),
        ("/events/0", JsonType::Object, "LSD-2.7-1"),
        ("/events/0/type", JsonType::String, "LSD-2.7-3"),
        ("/events/0/name", JsonType::String, "LSD-2.7-4"),
        ("/events/0/id", JsonType::String, "LSD-2.7-5"),
        ("/events/0/timestamp", JsonType::String, "LSD-2.7-6"),
    ] {
        for (value, _) in others.iter().filter(|(_, json)| *json != takes) {
            let kind = ViolationKind::WrongType { expected: takes };
            let expected = at(pointer, requirement, kind);
            let errors = refused(&with(pointer, value.clone()));
            assert_eq!(errors, [expected], "{pointer}: {value}");
        }
    }
    for (value, json) in &others {
        if *json != JsonType::String {
            let kind = ViolationKind::RelNotStrings;
            let expected = at("/links/1/rel", "LSD-2.5-3", kind);
            let errors = refused(&with("/links/1/rel", value.clone()));
            assert_eq!(errors, [expected], "{value}");
        }
        if *json != JsonType::Object {
            let kind = ViolationKind::WrongType {
                expected: JsonType::Object,
            };
            let errors = refused(value);
            assert_eq!(errors, [at("", "LSD-2.1-2", kind)], "{value}");
        }
    }
}

#[test]
fn refuses_bad_values() {
    let unknown = ViolationKind::UnknownValue;
    assert_eq!(
        refused(&with("/status", json!("open"))),
        [at("/status", "LSD-2.3-1", unknown.clone())]
    );
    assert_eq!(
        refused(&with("/events/0/type", json!("lend"))),
        [at("/events/0/type", "LSD-2.7-7", unknown)]
    );
    for pointer in [
        "/updated/license",
        "/updated/status",
        "/potential_rights/end",
        "/events/0/timestamp",
    ] {
        for date in ["2016-08-05T00:00:60Z", "2016-08-05"] {
            let expected = at(pointer, "LSD-schema-2", ViolationKind::NotRfc3339);
            let errors = refused(&with(pointer, json!(date)));
            assert_eq!(errors, [expected], "{pointer}: {date}");
        }
    }
}

#[test]
fn finds_the_license_link_by_any_of_its_relations() {
    let license = |rel: serde_json::Value, templated: bool| json!({ "rel": rel, "href": "https://example.org/l", "templated": templated });
    let document = accepted(&with(
        "/links",
        json!([
            { "rel": "help", "href": "https://example.org/help" },
            license(json!(["self", "license"]), true),
            license(json!("license"), false),
        ]),
    ));
    assert_eq!(found(document.warnings()), [templated_license(1)]);

    let kind = ViolationKind::MissingLink { rel: "license" };
    assert_eq!(
        refused(&with("/links", json!([]))),
        [at("/links", "LSD-2.5-8", kind)]
    );
}

#[test]
fn does_not_report_a_refused_license_link_as_missing() {
    let wrong = ViolationKind::WrongType {
        expected: JsonType::String,
    };
    assert_eq!(
        refused(&with("/links/0/href", json!(1))),
        [at("/links/0/href", "LSD-2.5-2", wrong)]
    );
}

#[test]
fn refuses_hostile_input() {
    let refusal = |input: &[u8]| {
        let Err(ProtocolError::Json(error)) = parse(input) else {
            panic!("not refused as JSON");
        };
        error
    };
    let added = |member: &str| format!("{{{member},{}", &MINIMAL[1..]).into_bytes();
    assert!(parse(MINIMAL.as_bytes()).is_ok());

    let mut large = MINIMAL.as_bytes().to_vec();
    large.resize(1_048_576, b' ');
    assert!(parse(&large).is_ok());
    large.push(b' ');
    assert_eq!(refusal(&large), JsonError::TooLarge { limit: 1_048_576 });

    let nested = |depth: usize| {
        let arrays = "[".repeat(depth) + &"]".repeat(depth);
        added(&format!(r#""x":{arrays}"#))
    };
    assert!(parse(&nested(31)).is_ok());
    assert_eq!(refusal(&nested(32)), JsonError::TooDeep { limit: 32 });

    assert_eq!(
        refusal(&added(r#""status":"ready""#)),
        JsonError::DuplicateMember {
            path: JsonPointer::root().member("status")
        }
    );

    let mut not_utf8 = MINIMAL.as_bytes().to_vec();
    let message = MINIMAL.find(r#""m""#).unwrap() + 1;
    not_utf8[message] = 0xFF;
    assert_eq!(
        refusal(&not_utf8),
        JsonError::InvalidUtf8 { offset: message }
    );

    let surrogate = added(r#""events":[{"name":"\ud800"}]"#);
    assert!(matches!(refusal(&surrogate), JsonError::Syntax { .. }));

    let example = fixture(EXAMPLE);
    for prefix in proper_prefixes(&example) {
        assert!(
            matches!(parse(prefix), Err(ProtocolError::Json(_))),
            "{}",
            prefix.len()
        );
    }
}

#[test]
fn caps_violations() {
    let numbers: Vec<u32> = (0..1000).collect();
    let errors = errors(&serde_json::to_vec(&with("/links", json!(numbers))).unwrap());
    // One per element and one for the missing `license` link.
    assert_eq!((errors.len(), errors.omitted()), (100, 901));
}

#[test]
fn messages_never_echo_values() {
    let secret = "SECRET-1234";
    let duplicate = format!(r#"{{"message":"{secret}",{}"#, &MINIMAL[1..]);
    let documents = [
        with("/message", json!([secret])),
        with("/status", json!(secret)),
        with("/updated/status", json!(secret)),
        with("/events/0/type", json!(secret)),
        with("/links/1/rel", json!({ secret: secret })),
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

    let document = accepted(&with("/links/1/profile", json!(secret)));
    assert_eq!(document.warnings().len(), 1);
    assert!(!document.warnings().to_string().contains("SECRET"));
}

#[test]
fn agrees_with_status_schema() {
    let validator = status_schema();
    let not_uri = |path| at(path, "LCP-schema-11", ViolationKind::NotUri);
    let mut rows: Vec<(&str, Vec<Found>, Vec<Found>, bool)> = vec![
        (EXAMPLE, vec![], vec![], true),
        (
            "hand/status-missing-updated-status.json",
            vec![at(
                "/updated/status",
                "LSD-2.4-2",
                ViolationKind::MissingMember,
            )],
            vec![],
            false,
        ),
        (
            "hand/status-bad-status.json",
            vec![at("/status", "LSD-2.3-1", ViolationKind::UnknownValue)],
            vec![],
            false,
        ),
        (
            "hand/status-bad-date.json",
            vec![at(
                "/updated/status",
                "LSD-schema-2",
                ViolationKind::NotRfc3339,
            )],
            vec![],
            false,
        ),
        (
            "hand/status-no-license-link.json",
            vec![at(
                "/links",
                "LSD-2.5-8",
                ViolationKind::MissingLink { rel: "license" },
            )],
            vec![],
            false,
        ),
        // Divergences from the schema, recorded in decision record 0017.
        (
            "hand/status-non-uri-href.json",
            vec![],
            vec![not_uri("/links/1/href")],
            false,
        ),
        (
            "hand/status-duplicate-links.json",
            vec![],
            vec![at("/links/1", "LSD-schema-3", ViolationKind::DuplicateLink)],
            false,
        ),
        (
            "hand/status-length-string.json",
            vec![],
            vec![at(
                "/links/0/length",
                "LCP-3.5-8",
                ViolationKind::InvalidLength,
            )],
            false,
        ),
        (
            "hand/status-non-uri-profile.json",
            vec![],
            vec![at(
                "/links/1/profile",
                "LCP-schema-12",
                ViolationKind::NotUri,
            )],
            false,
        ),
        (
            "hand/status-bad-hash.json",
            vec![],
            vec![at("/links/1/hash", "LCP-3.5-9", ViolationKind::InvalidHash)],
            false,
        ),
        (
            "hand/status-templated-license.json",
            vec![],
            vec![templated_license(0)],
            false,
        ),
        (
            "hand/status-duplicate-links-number.json",
            vec![],
            vec![],
            false,
        ),
        (
            "hand/status-empty-rel.json",
            vec![at(
                "/links/1/rel",
                "LSD-2.5-3",
                ViolationKind::RelNotStrings,
            )],
            vec![],
            true,
        ),
        (
            "hand/status-leap-second.json",
            vec![at(
                "/potential_rights/end",
                "LSD-schema-2",
                ViolationKind::NotRfc3339,
            )],
            vec![],
            true,
        ),
        (
            "hand/status-length-float.json",
            vec![],
            vec![at(
                "/links/1/length",
                "LCP-3.5-8",
                ViolationKind::InvalidLength,
            )],
            true,
        ),
        (
            "hand/status-observed-shape.json",
            vec![],
            vec![templated_license(0)],
            true,
        ),
        ("hand/status-hex-hash.json", vec![], vec![], true),
        ("hand/status-extensions.json", vec![], vec![], true),
        ("hand/status-full.json", vec![], vec![], true),
    ];
    rows.extend(FRAGMENTS.map(|path| (path, fragment_errors().to_vec(), vec![], false)));

    for (path, expected_errors, expected_warnings, valid) in rows {
        let bytes = fixture(path);
        let (errors, warnings) = match parse(&bytes) {
            Ok(document) => (vec![], found(document.warnings())),
            Err(ProtocolError::Invalid(errors)) => (found(&errors), vec![]),
            Err(error) => panic!("{path}: {error}"),
        };
        assert_eq!(errors, expected_errors, "{path}");
        assert_eq!(warnings, expected_warnings, "{path}");
        assert_eq!(schema_valid(&validator, &bytes), valid, "{path}");
    }
}

#[test]
fn warns_on_lengths_the_status_schema_accepts() {
    let validator = status_schema();
    for length in ["-1", "-0", "1E2", "18446744073709551616"] {
        let input = format!(
            "{},\"length\":{length}}}]}}",
            MINIMAL.strip_suffix("}]}").unwrap()
        );
        let document = parse(input.as_bytes()).unwrap();
        let expected = at("/links/0/length", "LCP-3.5-8", ViolationKind::InvalidLength);
        assert_eq!(found(document.warnings()), [expected], "{length}");
        assert!(schema_valid(&validator, input.as_bytes()), "{length}");
    }
}

fn json_value() -> impl Strategy<Value = serde_json::Value> {
    let leaf = prop_oneof![
        Just(json!(null)),
        any::<bool>().prop_map(serde_json::Value::from),
        any::<i64>().prop_map(serde_json::Value::from),
        r"\PC{0,16}".prop_map(serde_json::Value::from),
        proptest::sample::select(vec!["license", "active", "2016-08-05T00:00:00Z", "a:{b}"])
            .prop_map(serde_json::Value::from),
    ];
    leaf.prop_recursive(3, 24, 4, |inner| {
        let name = proptest::sample::select(vec![
            "rel",
            "href",
            "templated",
            "license",
            "status",
            "end",
            "type",
            "timestamp",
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
            "/status",
            "/updated",
            "/links",
            "/links/0",
            "/links/0/rel",
            "/potential_rights",
            "/events",
            "/events/0",
        ]),
        value in json_value(),
    ) {
        let _ = parse(&serde_json::to_vec(&with(pointer, value)).unwrap());
    }
}

#[test]
fn debug_leaves_out_ids_names_and_messages() {
    let mut document = full();
    document["id"] = json!("SECRET-licence");
    document["message"] = json!("SECRET-message");
    document["links"][0]["href"] = json!("https://example.org/licenses/SECRET-licence");
    document["links"][0]["title"] = json!("SECRET-title");
    document["events"][0]["id"] = json!("SECRET-device-id");
    document["events"][0]["name"] = json!("SECRET-device-name");
    let document = accepted(&document);
    for shown in [
        format!("{document:?}"),
        format!("{document:#?}"),
        format!("{:?}", document.links()),
        format!("{:?}", document.events()),
    ] {
        assert!(!shown.contains("SECRET"), "{shown}");
    }
    assert!(format!("{document:?}").starts_with("StatusDocument { status: "));
}

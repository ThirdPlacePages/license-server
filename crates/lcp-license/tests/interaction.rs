//! Tests of `lcp_license::interaction`: the query string of a register, renew or return request,
//! the forms of `end`, the hostile input of the LSD analysis, the answer to each refusal and what
//! `Debug` shows. Expected values are written from LSD §3, records 0014 and 0021 and the Hostile
//! input table.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use lcp_license::interaction::{InteractionQuery, MAX_QUERY_BYTES, QueryRefusal, parse_query};
use lcp_license::lifecycle::{ClientValue, Interaction};
use lcp_protocol::json::Value;
use lcp_protocol::problem::ProblemDetails;
use proptest::prelude::*;

const ALL: [Interaction; 3] = [
    Interaction::Register,
    Interaction::Renew,
    Interaction::Return,
];

fn read(interaction: Interaction, query: &str) -> Result<InteractionQuery, QueryRefusal> {
    parse_query(interaction, Some(query))
}

fn id_and_name(query: &InteractionQuery) -> (Option<&str>, Option<&str>) {
    (
        query.client.id.as_ref().map(ClientValue::as_str),
        query.client.name.as_ref().map(ClientValue::as_str),
    )
}

fn renewal_end(value: &str) -> Result<Option<String>, QueryRefusal> {
    read(Interaction::Renew, &format!("end={value}"))
        .map(|query| query.end.map(|end| end.to_string()))
}

fn assert_invalid(interaction: Interaction, query: &str) {
    assert_eq!(
        read(interaction, query),
        Err(QueryRefusal::Invalid(interaction)),
        "{interaction:?} {query:?}"
    );
}

#[test]
fn accepts() {
    for interaction in ALL {
        for (query, id, name) in [
            ("id=a&name=b", "a", "b"),
            ("name=b&id=a", "a", "b"),
            ("id=a&name=My%20Phone", "a", "My Phone"),
            ("id=a&name=My+Phone", "a", "My Phone"),
            ("id=a&name=%C3%A9", "a", "é"),
            ("id=a&name=%c3%a9", "a", "é"),
            ("id=a&name=é", "a", "é"),
            ("id=a&name=1%2B1", "a", "1+1"),
            ("id=a&name=A%26B", "a", "A&B"),
            ("id=a&name=b=c", "a", "b=c"),
            ("id=a&name=Tom&Jerry", "a", "Tom"),
            ("%69d=a&n%61me=b", "a", "b"),
            ("foo=1&id=a&bar&name=b&foo=2&ID=x&=y", "a", "b"),
        ] {
            let read = read(interaction, query).unwrap();
            assert_eq!(
                id_and_name(&read),
                (Some(id), Some(name)),
                "{interaction:?} {query}"
            );
            assert_eq!(read.end, None, "{interaction:?} {query}");
        }
    }

    for interaction in [Interaction::Register, Interaction::Return] {
        for query in [
            "id=a&name=b&end=2030-01-02T03:04:05Z",
            "id=a&name=b&end=not-a-date",
            "end=x&end=y&id=a&name=b",
        ] {
            let read = read(interaction, query).unwrap();
            assert_eq!(id_and_name(&read), (Some("a"), Some("b")), "{query}");
            assert_eq!(read.end, None, "{query}");
        }
    }

    for interaction in [Interaction::Renew, Interaction::Return] {
        for query in [None, Some(""), Some("&"), Some("bar")] {
            assert_eq!(
                parse_query(interaction, query),
                Ok(InteractionQuery::default()),
                "{interaction:?} {query:?}"
            );
        }
        let read = read(interaction, "&&id=a&").unwrap();
        assert_eq!(id_and_name(&read), (Some("a"), None));
    }
}

#[test]
fn empty_values_are_absent() {
    // What the Kotlin toolkit sends for a renewal without a date.
    let renewal = read(Interaction::Renew, "end=&id=a&name=b").unwrap();
    assert_eq!(id_and_name(&renewal), (Some("a"), Some("b")));
    assert_eq!(renewal.end, None);

    for query in ["id=&name=", "id&name", "id=&name=&end="] {
        for interaction in [Interaction::Renew, Interaction::Return] {
            assert_eq!(
                read(interaction, query),
                Ok(InteractionQuery::default()),
                "{interaction:?} {query}"
            );
        }
        assert_invalid(Interaction::Register, query);
    }
    assert_invalid(Interaction::Register, "id=a&name=");
    assert_invalid(Interaction::Register, "id=&name=b");
}

#[test]
fn end_formats() {
    for (value, instant) in [
        ("2030-01-02T03:04:05Z", "2030-01-02T03:04:05Z"),
        ("2030-01-02t03:04:05z", "2030-01-02T03:04:05Z"),
        ("2030-01-02T03%3A04%3A05Z", "2030-01-02T03:04:05Z"),
        ("2030-01-02T03:04:05%2B02:00", "2030-01-02T01:04:05Z"),
        ("2030-01-02T03:04:05+02:00", "2030-01-02T01:04:05Z"),
        ("2030-01-02T03:04:05-0500", "2030-01-02T08:04:05Z"),
        ("2030-01-02T03:04:05%2B0000", "2030-01-02T03:04:05Z"),
        ("2030-01-02T03:04:05+0000", "2030-01-02T03:04:05Z"),
        ("2030-01-02T03:04:05%2B0130", "2030-01-02T01:34:05Z"),
        ("2030-01-02T03:04:05.5Z", "2030-01-02T03:04:05Z"),
        ("2030-01-02T03:04:05.999+0000", "2030-01-02T03:04:05Z"),
        ("0000-01-01T00:00:00Z", "0000-01-01T00:00:00Z"),
        ("9999-12-31T23:59:59Z", "9999-12-31T23:59:59Z"),
    ] {
        assert_eq!(renewal_end(value), Ok(Some(instant.to_owned())), "{value}");
    }

    for value in [
        "2030-01-02",
        "2030-01-02T03:04Z",
        "2030-01-02T03:04:05",
        "2030-01-02T24:00:00Z",
        "2030-01-02T03:04:60Z",
        "2030-01-02T03:04:05+24:00",
        "2030-01-02T03:04:05+0060",
        "2030-01-02T03:04:05+02",
        "2030-01-02T03:04:05+020000",
        "2030-01-02%2003:04:05Z",
        "2030-01-02T03:04:05Z+",
        "99999-01-01T00:00:00Z",
        "0000-01-01T00:00:00+01:00",
        "9999-12-31T23:59:59-01:00",
        "+0100",
        "not-a-date",
    ] {
        assert_eq!(
            renewal_end(value),
            Err(QueryRefusal::Invalid(Interaction::Renew)),
            "{value}"
        );
    }
}

#[test]
fn hostile() {
    for interaction in ALL {
        for query in [
            "id=a&id=b&name=c",
            "id=a&id=a&name=c",
            "id=a&id=&name=c",
            "id=&id=&name=c",
            "id=a&%69d=b&name=c",
            "id=a&name=b&name=c",
        ] {
            assert_invalid(interaction, query);
        }

        let cut = read(interaction, "id=a&name=A%20&%20B").unwrap();
        assert_eq!(
            id_and_name(&cut),
            (Some("a"), Some("A ")),
            "{interaction:?}"
        );

        for broken in [
            "%zz",
            "%4",
            "%",
            "a%",
            "%+1",
            "%-1",
            "%%41",
            "%é",
            "%FF",
            "%C3",
            "%C3%28",
            "%C0%AF",
            "%ED%A0%80",
        ] {
            assert_invalid(interaction, &format!("id={broken}&name=b"));
            assert_invalid(interaction, &format!("id=a&name={broken}"));
            assert_invalid(interaction, &format!("id=a&name=b&x={broken}"));
            assert_invalid(interaction, &format!("id=a&name=b&{broken}=1"));
        }

        for forbidden in [
            "%00",
            "%09",
            "%0A",
            "%0D",
            "%10",
            "%7F",
            "%C2%85",
            "%E2%80%A8",
            "%E2%80%A9",
            "\n",
            "\0",
        ] {
            assert_invalid(interaction, &format!("id=x{forbidden}y&name=b"));
            assert_invalid(interaction, &format!("id=a&name={forbidden}"));
        }

        let plain = "a".repeat(255);
        let encoded = "%C3%A9".repeat(255);
        for value in [&plain, &encoded] {
            let read = read(interaction, &format!("id={value}&name={value}")).unwrap();
            let lengths = id_and_name(&read);
            assert_eq!(lengths.0.map(|id| id.chars().count()), Some(255));
            assert_eq!(lengths.1.map(|name| name.chars().count()), Some(255));
        }
        for value in [format!("{plain}a"), format!("{encoded}%C3%A9")] {
            assert_invalid(interaction, &format!("id={value}&name=b"));
            assert_invalid(interaction, &format!("id=a&name={value}"));
        }
    }

    assert_invalid(
        Interaction::Renew,
        "end=2030-01-02T03:04:05Z&end=2031-01-02T03:04:05Z",
    );
    assert_invalid(Interaction::Renew, "end=&end=");

    for query in ["id=a", "name=b", "foo=1", ""] {
        assert_invalid(Interaction::Register, query);
    }
    assert_eq!(
        parse_query(Interaction::Register, None),
        Err(QueryRefusal::Invalid(Interaction::Register))
    );
}

#[test]
fn query_length() {
    assert_eq!(MAX_QUERY_BYTES, 8192);
    let head = "id=a&name=b&x=";
    let at_limit = format!("{head}{}", "x".repeat(8192 - head.len()));
    assert_eq!(at_limit.len(), 8192);
    for interaction in ALL {
        let read_at_limit = read(interaction, &at_limit).unwrap();
        assert_eq!(id_and_name(&read_at_limit), (Some("a"), Some("b")));

        for over in [format!("{at_limit}x"), "%".repeat(8193), "é".repeat(4097)] {
            assert_eq!(
                read(interaction, &over),
                Err(QueryRefusal::TooLong),
                "{interaction:?} {} bytes",
                over.len()
            );
        }
    }
}

fn type_and_status(details: &ProblemDetails) -> (Option<&str>, Option<u16>) {
    (
        details.as_json().get("type").and_then(Value::as_str),
        details.status(),
    )
}

#[test]
fn refusals_answer_as_record_0014_says() {
    for (refusal, status, problem_type) in [
        (
            QueryRefusal::Invalid(Interaction::Register),
            400,
            "http://readium.org/license-status-document/error/registration",
        ),
        (
            QueryRefusal::Invalid(Interaction::Renew),
            400,
            "http://readium.org/license-status-document/error/renew",
        ),
        (
            QueryRefusal::Invalid(Interaction::Return),
            400,
            "http://readium.org/license-status-document/error/return",
        ),
        (QueryRefusal::TooLong, 414, "about:blank"),
    ] {
        assert_eq!(refusal.http_status(), status, "{refusal:?}");
        assert_eq!(
            type_and_status(&refusal.problem_details()),
            (Some(problem_type), Some(status)),
            "{refusal:?}"
        );
    }
}

#[test]
fn debug_redacts() {
    let secrets = ["device-123", "Reader"];
    let shows_none = |shown: &str| {
        for secret in secrets {
            assert!(!shown.contains(secret), "{shown}");
        }
    };

    let query = read(Interaction::Register, "id=device-123&name=Reader%20Phone").unwrap();
    shows_none(&format!("{query:?} {query:#?}"));

    let too_long = format!(
        "id=device-123&name=Reader&x={}",
        "x".repeat(MAX_QUERY_BYTES)
    );
    for text in [
        "id=device-123&id=Reader",
        "id=device-123&name=Reader%0APhone",
        "name=Reader&id=device-123%zz",
        "id=device-123&name=Reader&end=Reader",
        too_long.as_str(),
    ] {
        let refusal = read(Interaction::Renew, text).unwrap_err();
        let body = String::from_utf8(refusal.problem_details().to_json_bytes()).unwrap();
        shows_none(&format!("{refusal:?} {refusal} {body}"));
    }
}

proptest! {
    #[test]
    fn no_input_panics(
        query in prop_oneof![
            "[a-z=&%+0-9A-F:.TZ -]{0,300}",
            r"\PC{0,300}",
            "((id|name|end|%69d)=[0-9T:.Z+ %é-]{0,30}&?){0,6}",
        ],
    ) {
        for interaction in ALL {
            let _ = parse_query(interaction, Some(&query));
        }
    }
}

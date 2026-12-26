//! Tests of `lcp_license::status_document`: the Status Document of a loan and of a purchase in
//! every status, its links, members, events and URLs, and what `Debug` and errors show. Expected
//! values are written from LSD §2 and §3 and records 0014 and 0021, with the dates worked out by
//! hand; the documents are checked against the Readium status schema.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;
mod lifecycle_common;

use iri_string::spec::UriSpec;
use iri_string::template::UriTemplateStr;
use iri_string::template::simple_context::SimpleContext;
use lcp_license::interaction::parse_query;
use lcp_license::lifecycle::{Client, Interaction, LicenseEvent};
use lcp_license::record::LicenseRecord;
use lcp_license::status_document::{
    StatusError, StatusSettings, render_status, status_message, status_url_template,
};
use lcp_protocol::status::{EventType, Status, StatusDocument};
use lifecycle_common::*;
use serde_json::{Value, json};
use time::{Duration, OffsetDateTime};

const BASE: &str = "https://lcp.example.org";

/// `now`, when the sample licence is issued.
const ISSUED: &str = "2027-01-15T08:00:00Z";
const AN_HOUR_AGO: &str = "2027-01-15T07:00:00Z";
const YESTERDAY: &str = "2027-01-14T08:00:00Z";
/// The maximum end of the sample loan, 40 days after `now`.
const MAX_END: &str = "2027-02-24T08:00:00Z";

/// A link's relation and the variables of its template.
const REGISTER: (&str, &str) = ("register", "{?id,name}");
const RENEW: (&str, &str) = ("renew", "{?end,id,name}");
const RETURN: (&str, &str) = ("return", "{?id,name}");

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

fn status_settings(base_url: &str) -> StatusSettings {
    StatusSettings::new(base_url).unwrap()
}

fn render(record: &LicenseRecord, events: &[LicenseEvent]) -> StatusDocument {
    render_status(record, events, &status_settings(BASE), at(now())).unwrap()
}

fn json_of(document: &StatusDocument) -> Value {
    serde_json::from_slice(&document.to_json_bytes()).unwrap()
}

/// The status of a licence in `stage`, with the value of its `status` member and its message.
fn expected_status(stage: Stage) -> (Status, &'static str, &'static str) {
    match stage {
        Stage::Ready => (Status::Ready, "ready", "The license is ready to be used."),
        Stage::Active => (Status::Active, "active", "The license is active."),
        Stage::ExpiredReady | Stage::ExpiredActive => {
            (Status::Expired, "expired", "The license has expired.")
        }
        Stage::Returned => (
            Status::Returned,
            "returned",
            "The license has been returned.",
        ),
        Stage::Cancelled => (
            Status::Cancelled,
            "cancelled",
            "The license has been cancelled.",
        ),
        Stage::Revoked => (
            Status::Revoked,
            "revoked",
            "The license has been revoked by its provider.",
        ),
    }
}

fn expected_links(id: &str, offered: &[(&str, &str)]) -> Value {
    let license = json!({
        "rel": "license",
        "href": format!("https://lcp.example.org/licenses/{id}"),
        "type": "application/vnd.readium.lcp.license.v1.0+json",
    });
    let interactions = offered.iter().map(|(rel, variables)| {
        json!({
            "rel": rel,
            "href": format!("https://lcp.example.org/lsd/{id}/{rel}{variables}"),
            "type": "application/vnd.readium.license.status.v1.0+json",
            "templated": true,
        })
    });
    Value::Array(std::iter::once(license).chain(interactions).collect())
}

fn event(
    event_type: EventType,
    hours_ago: i64,
    id: Option<&str>,
    name: Option<&str>,
) -> LicenseEvent {
    LicenseEvent {
        event_type,
        timestamp: at(now() - Duration::hours(hours_ago)),
        client: Client {
            id: id.map(value),
            name: name.map(value),
        },
    }
}

#[test]
fn valid_in_every_status() {
    let schema = status_schema();
    assert!(!schema_valid(&schema, b"{}"));
    for stage in STAGES {
        for record in [loan_in(stage, now()), purchase_in(stage, now())] {
            let document = render(&record, &[]);
            assert!(
                schema_valid(&schema, &document.to_json_bytes()),
                "{stage:?}"
            );
            assert_eq!(json_of(&document)["status"], expected_status(stage).1);
        }
    }
}

#[test]
fn links_per_status() {
    let assert_links = |record: &LicenseRecord, offered: &[(&str, &str)], case: &str| {
        let links = json_of(&render(record, &[]))["links"].take();
        assert_eq!(links, expected_links(record.id.as_str(), offered), "{case}");
    };
    for stage in STAGES {
        let case = format!("{stage:?}");
        let (loan, purchase): (&[_], &[_]) = match stage {
            Stage::Ready | Stage::Active => (&[REGISTER, RENEW, RETURN], &[REGISTER]),
            _ => (&[], &[]),
        };
        assert_links(&loan_in(stage, now()), loan, &case);
        assert_links(&purchase_in(stage, now()), purchase, &case);
    }
    for stage in [Stage::Ready, Stage::Active] {
        let mut at_maximum = loan_in(stage, now());
        at_maximum.rights.end = Some(at(now() + Duration::days(40)));
        assert_links(&at_maximum, &[REGISTER, RETURN], &format!("{stage:?}"));
    }
}

#[test]
fn members() {
    for stage in STAGES {
        let (status, _, message) = expected_status(stage);
        let (updated_license, updated_status) = match stage {
            Stage::Ready => (ISSUED, ISSUED),
            Stage::Active => (ISSUED, AN_HOUR_AGO),
            Stage::ExpiredReady | Stage::ExpiredActive => (ISSUED, YESTERDAY),
            Stage::Returned | Stage::Cancelled | Stage::Revoked => (AN_HOUR_AGO, AN_HOUR_AGO),
        };
        let renewable = matches!(stage, Stage::Ready | Stage::Active);
        let loan = loan_in(stage, now());
        let purchase = purchase_in(stage, now());
        for (record, renew_offered) in [(loan, renewable), (purchase, false)] {
            let json = json_of(&render(&record, &[]));
            assert_eq!(json["id"], record.id.as_str(), "{stage:?}");
            assert_eq!(status_message(status), message, "{stage:?}");
            assert_eq!(json["message"], message, "{stage:?}");
            assert_eq!(
                json["updated"],
                json!({ "license": updated_license, "status": updated_status }),
                "{stage:?}"
            );
            assert_eq!(
                json.get("potential_rights"),
                renew_offered.then(|| json!({ "end": MAX_END })).as_ref(),
                "{stage:?}"
            );
            assert_eq!(json.get("events"), None, "{stage:?}");
        }
    }

    let mut changed_after_the_end = loan_in(Stage::ExpiredActive, now());
    changed_after_the_end.status_updated = at(now() - Duration::hours(1));
    assert_eq!(
        json_of(&render(&changed_after_the_end, &[]))["updated"]["status"],
        AN_HOUR_AGO
    );

    let mut updated = loan_in(Stage::Ready, now());
    updated.updated = Some(at(now() - Duration::hours(1)));
    assert_eq!(
        json_of(&render(&updated, &[]))["updated"],
        json!({ "license": AN_HOUR_AGO, "status": ISSUED })
    );

    let mut at_maximum = loan_in(Stage::Active, now());
    at_maximum.rights.end = Some(at(now() + Duration::days(40)));
    assert_eq!(
        json_of(&render(&at_maximum, &[])).get("potential_rights"),
        None
    );
}

#[test]
fn events_in_order() {
    let record = loan_in(Stage::Active, now());
    let events = [
        event(
            EventType::Register,
            3,
            Some("device-1"),
            Some("Reader's phone"),
        ),
        event(EventType::Renew, 2, None, None),
        event(EventType::Return, 1, Some("device-1"), None),
    ];

    let document = render(&record, &events);

    assert_eq!(
        json_of(&document)["events"],
        json!([
            {
                "type": "register",
                "name": "Reader's phone",
                "id": "device-1",
                "timestamp": "2027-01-15T05:00:00Z",
            },
            { "type": "renew", "timestamp": "2027-01-15T06:00:00Z" },
            { "type": "return", "id": "device-1", "timestamp": AN_HOUR_AGO },
        ])
    );
    assert!(schema_valid(&status_schema(), &document.to_json_bytes()));
}

#[test]
fn base_url() {
    let record = loan_in(Stage::Ready, now());
    let with_slash = status_settings("https://lcp.example.org/");

    let template = status_url_template(&with_slash);
    assert_eq!(template, "https://lcp.example.org/lsd/{license_id}");
    let status_url = template.replace("{license_id}", record.id.as_str());
    let document = render(&record, &[]);
    assert_eq!(
        json_of(&document)["links"][1]["href"],
        format!("{status_url}/register{{?id,name}}")
    );

    let slashed = render_status(&record, &[], &with_slash, at(now())).unwrap();
    assert_eq!(slashed.to_json_bytes(), document.to_json_bytes());
}

#[test]
fn base_url_checked() {
    for accepted in [
        "http://localhost:8989",
        "HTTPS://lcp.example.org",
        "https://lcp.example.org/reader/o'brien/%C3%A9//",
        "https://[2001:db8::1]:8443/lcp",
    ] {
        let settings = StatusSettings::new(accepted).unwrap();
        let record = loan_in(Stage::Ready, now());
        assert!(
            render_status(&record, &[], &settings, at(now())).is_ok(),
            "{accepted}"
        );
    }

    for refused in [
        "https://lcp.example.org?tenant=1",
        "https://lcp.example.org/?",
        "https://lcp.example.org/#part",
        "https://lcp.example.org/{tenant}",
        "https://lcp.example.org/{",
        "https://lcp.example.org/}",
        "lcp.example.org",
        "//lcp.example.org",
        "/lcp",
        "ftp://lcp.example.org",
        "mailto:reader@example.org",
        "https:lcp.example.org",
        "https://",
        "https:///lcp",
        "https://:8443",
        "https://lcp.example.org/a b",
        "https://lcp.example.org/é",
        "https://lcp.example.org/%zz",
        "not a uri",
        "",
    ] {
        assert!(
            matches!(
                StatusSettings::new(refused),
                Err(StatusError::InvalidBaseUrl)
            ),
            "{refused}"
        );
    }
}

/// A reading app fills the variables of a templated link (RFC 6570); the server reads them back.
#[test]
fn links_read_back() {
    let record = loan_in(Stage::Active, now());
    let document = json_of(&render(&record, &[]));
    let template = document["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["rel"] == "renew")
        .unwrap()["href"]
        .as_str()
        .unwrap();

    let (id, name) = ("device 1&2", "Reader's phone + é=?#%");
    let mut variables = SimpleContext::new();
    variables.insert("end", "2027-02-01T09:00:00+01:00");
    variables.insert("id", id);
    variables.insert("name", name);
    let url = UriTemplateStr::new(template)
        .unwrap()
        .expand::<UriSpec, _>(&variables)
        .unwrap()
        .to_string();

    let (path, query) = url.split_once('?').unwrap();
    assert_eq!(path, format!("{BASE}/lsd/{}/renew", record.id.as_str()));
    let read = parse_query(Interaction::Renew, Some(query)).unwrap();
    assert_eq!(
        read.client,
        Client {
            id: Some(value(id)),
            name: Some(value(name)),
        }
    );
    assert_eq!(
        read.end.map(|end| end.to_string()).as_deref(),
        Some("2027-02-01T08:00:00Z")
    );
}

#[test]
fn debug_redacts() {
    let record = loan_in(Stage::Active, now());
    let events = [event(
        EventType::Register,
        1,
        Some("throwaway-device-id"),
        Some("Throwaway device name"),
    )];

    let document = render(&record, &events);
    let error = StatusSettings::new("https://lcp.example.org?throwaway-secret").unwrap_err();

    for shown in [
        format!("{document:?}"),
        format!("{error:?}"),
        error.to_string(),
    ] {
        for hidden in [
            record.id.as_str(),
            "throwaway-device-id",
            "Throwaway device name",
            "throwaway-secret",
        ] {
            assert!(!shown.contains(hidden), "{shown}");
        }
    }
}

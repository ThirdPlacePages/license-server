//! Tests of `lcp_license::lifecycle`: the derived status and the two timestamps of a record, when
//! it ended, what each status offers, the values a client sends, refusals, the repeated `reference`
//! and what `Debug` and errors show. Expected values are written from records 0014, 0015 and 0021.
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

use common::*;
use lcp_license::lifecycle::{
    Client, ClientValue, ClientValueError, Device, Interaction, LicenseEvent, Offers, Refusal,
    Transition, ended_at, license_updated, offers, potential_end, repeated_issue, status_at,
    status_updated_at,
};
use lcp_license::record::StoredStatus;
use lcp_protocol::problem::{LsdProblem, ProblemDetails, ProblemType};
use lcp_protocol::status::{EventType, Status};
use lifecycle_common::*;
use serde_json::Value;
use time::{Duration, OffsetDateTime};

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

#[test]
fn derived_status() {
    use Status::{Active, Cancelled, Expired, Ready, Returned, Revoked};

    let ends = [
        Some(at(now() + Duration::SECOND)),
        Some(at(now())),
        Some(at(now() - Duration::SECOND)),
        None,
    ];
    let table = [
        (StoredStatus::Ready, [Ready, Expired, Expired, Ready]),
        (StoredStatus::Active, [Active, Expired, Expired, Active]),
        (StoredStatus::Returned, [Returned; 4]),
        (StoredStatus::Cancelled, [Cancelled; 4]),
        (StoredStatus::Revoked, [Revoked; 4]),
    ];
    for (stored, expected) in table {
        for (end, expected) in ends.into_iter().zip(expected) {
            let mut record = issue_sample(now());
            record.status = stored;
            record.rights.end = end;
            assert_eq!(
                status_at(&record, at(now())),
                expected,
                "{stored:?} {end:?}"
            );
        }
    }

    for (stage, stored) in [
        (Stage::ExpiredActive, StoredStatus::Active),
        (Stage::ExpiredReady, StoredStatus::Ready),
    ] {
        for record in [loan_in(stage, now()), purchase_in(stage, now())] {
            assert_eq!(record.status, stored);
            assert_eq!(status_at(&record, at(now())), Expired, "{stage:?}");
        }
    }
}

#[test]
fn ended_times() {
    for stage in STAGES {
        for mut record in [loan_in(stage, now()), purchase_in(stage, now())] {
            match stage {
                Stage::Ready | Stage::Active => {
                    assert_eq!(ended_at(&record, at(now())), None, "{stage:?}");
                }
                Stage::ExpiredReady | Stage::ExpiredActive => {
                    let end = at(now() - Duration::days(1));
                    assert_eq!(ended_at(&record, at(now())), Some(end), "{stage:?}");
                }
                Stage::Returned | Stage::Cancelled | Stage::Revoked => {
                    let end = at(now() - Duration::hours(2));
                    record.ended_at = Some(end);
                    assert_eq!(ended_at(&record, at(now())), Some(end), "{stage:?}");

                    record.ended_at = None;
                    let changed = record.status_updated;
                    assert_eq!(ended_at(&record, at(now())), Some(changed), "{stage:?}");
                }
            }
        }
    }
}

#[test]
fn timestamps() {
    for stage in STAGES {
        for mut record in [loan_in(stage, now()), purchase_in(stage, now())] {
            record.updated = None;
            assert_eq!(license_updated(&record), record.issued, "{stage:?}");
            let updated = at(now() + Duration::hours(1));
            record.updated = Some(updated);
            assert_eq!(license_updated(&record), updated, "{stage:?}");

            let expected = match stage {
                Stage::ExpiredReady | Stage::ExpiredActive => at(now() - Duration::days(1)),
                _ => record.status_updated,
            };
            assert_eq!(status_updated_at(&record, at(now())), expected, "{stage:?}");

            record.status_updated = at(now() - Duration::HOUR);
            assert_eq!(
                status_updated_at(&record, at(now())),
                record.status_updated,
                "{stage:?}: a change stored after the end"
            );
        }
    }
}

#[test]
fn offers_per_status() {
    let all = Offers {
        register: true,
        renew: true,
        return_license: true,
    };
    let register_only = Offers {
        register: true,
        renew: false,
        return_license: false,
    };
    let max_end = at(now() + Duration::days(40));
    for stage in STAGES {
        let open = matches!(stage, Stage::Ready | Stage::Active);

        let loan = loan_in(stage, now());
        let expected = if open { all } else { Offers::default() };
        assert_eq!(offers(&loan, at(now())), expected, "{stage:?}");
        assert_eq!(
            potential_end(&loan, at(now())),
            open.then_some(max_end),
            "{stage:?}"
        );

        let purchase = purchase_in(stage, now());
        let expected = if open {
            register_only
        } else {
            Offers::default()
        };
        assert_eq!(offers(&purchase, at(now())), expected, "{stage:?}");
        assert_eq!(potential_end(&purchase, at(now())), None, "{stage:?}");
    }

    for stage in [Stage::Ready, Stage::Active] {
        let mut loan = loan_in(stage, now());
        loan.rights.end = Some(max_end);
        assert_eq!(
            offers(&loan, at(now())),
            Offers {
                register: true,
                renew: false,
                return_license: true,
            }
        );
        assert_eq!(potential_end(&loan, at(now())), None);
    }
}

#[test]
fn client_values() {
    let longest = "é".repeat(255);
    for text in [
        longest.as_str(),
        "+&= ?#",
        "📚",
        "2a5f4a86-0c1e-4b8e-9d2a-7f3c1b6e5d40",
    ] {
        assert_eq!(ClientValue::new(text).unwrap().as_str(), text);
    }

    assert_eq!(ClientValue::new(""), Err(ClientValueError::Empty));
    for text in ["a".repeat(256), "é".repeat(256), "a".repeat(100_000)] {
        assert_eq!(ClientValue::new(text), Err(ClientValueError::TooLong));
    }
    for forbidden in [
        '\u{0}', '\u{9}', '\u{a}', '\u{d}', '\u{1f}', '\u{7f}', '\u{85}', '\u{9f}', '\u{2028}',
        '\u{2029}',
    ] {
        for text in [forbidden.to_string(), format!("dev{forbidden}ice")] {
            assert_eq!(
                ClientValue::new(text),
                Err(ClientValueError::ForbiddenCharacter),
                "{forbidden:?}"
            );
        }
    }
}

fn type_of(problem: &ProblemDetails) -> String {
    let body: Value = serde_json::from_slice(&problem.to_json_bytes()).unwrap();
    body["type"].as_str().unwrap().to_owned()
}

#[test]
fn refusals() {
    const ERRORS: &str = "http://readium.org/license-status-document/error/";

    for (problem, status, name) in [
        (LsdProblem::Registration, 400, "registration"),
        (LsdProblem::Return, 400, "return"),
        (LsdProblem::ReturnAlready, 403, "return/already"),
        (LsdProblem::ReturnExpired, 403, "return/expired"),
        (LsdProblem::Renew, 400, "renew"),
        (LsdProblem::RenewDate, 403, "renew/date"),
        (LsdProblem::Server, 500, "server"),
    ] {
        let refusal = Refusal::Interaction(problem);
        assert_eq!(refusal.http_status(), status);
        let details = refusal.problem_details();
        assert_eq!(details.status(), Some(status));
        assert_eq!(type_of(&details), format!("{ERRORS}{name}"));
        assert!(refusal.to_string().ends_with(name));
    }

    assert_eq!(Refusal::Conflict.http_status(), 409);
    let details = Refusal::Conflict.problem_details();
    assert_eq!(details.status(), Some(409));
    assert_eq!(details.problem_type(), &ProblemType::AboutBlank);

    for (interaction, problem, name) in [
        (
            Interaction::Register,
            LsdProblem::Registration,
            "registration",
        ),
        (Interaction::Renew, LsdProblem::Renew, "renew"),
        (Interaction::Return, LsdProblem::Return, "return"),
    ] {
        assert_eq!(interaction.problem(), problem);
        let details = interaction.not_found();
        assert_eq!(details.status(), Some(404));
        assert_eq!(type_of(&details), format!("{ERRORS}{name}"));
    }
}

#[test]
fn repeated_reference() {
    let record = issue_sample(now());
    let request = sample_request(now());
    assert_eq!(repeated_issue(&record, &request), Ok(()));

    let mut other = sample_request(now());
    other.publication_id = "pub-2".to_owned();
    assert_eq!(repeated_issue(&record, &other), Err(Refusal::Conflict));

    let mut other = sample_request(now());
    other.user.id = Some("user-2".to_owned());
    assert_eq!(repeated_issue(&record, &other), Err(Refusal::Conflict));

    let mut anonymous = sample_request(now());
    anonymous.user.id = None;
    assert_eq!(repeated_issue(&record, &anonymous), Err(Refusal::Conflict));

    let mut unnamed = issue_sample(now());
    unnamed.user.id = None;
    assert_eq!(repeated_issue(&unnamed, &request), Err(Refusal::Conflict));
    assert_eq!(repeated_issue(&unnamed, &anonymous), Ok(()));
}

/// The shared schema helper loads, and tells the specification's example from an empty object.
#[test]
fn status_schema_helper() {
    let schema = status_schema();
    let example = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../lcp-protocol/tests/fixtures/readium/examples/lsd-1.3-status.json"
    );
    assert!(schema_valid(&schema, &std::fs::read(example).unwrap()));
    assert!(!schema_valid(&schema, b"{}"));
}

#[test]
fn debug_redacts() {
    let record = loan_in(Stage::Active, now());
    let sent = client("device-4711", "Reader's own phone");
    let event = LicenseEvent {
        event_type: EventType::Register,
        timestamp: at(now()),
        client: sent.clone(),
    };
    let device = Device {
        id: value("device-4711"),
        name: value("Reader's own phone"),
        first_registered: at(now()),
    };
    let transition = Transition {
        record: record.clone(),
        event: Some(event.clone()),
        new_device: Some(device.clone()),
        changed: true,
    };
    let half = Client {
        id: sent.id.clone(),
        name: None,
    };
    assert_eq!(format!("{half:?}"), "Client { id: present, name: absent }");

    let shown = [
        format!("{:?}", value("device-4711")),
        format!("{sent:?}"),
        format!("{event:?}"),
        format!("{device:?}"),
        format!("{transition:?}"),
        format!("{:?}", Refusal::Conflict),
        Refusal::Conflict.to_string(),
        ClientValueError::Empty.to_string(),
        ClientValueError::TooLong.to_string(),
        ClientValueError::ForbiddenCharacter.to_string(),
    ];
    let secrets = [
        record.id.as_str(),
        "device-4711",
        "Reader's own phone",
        "user-1",
        "order-1",
    ];
    for text in &shown {
        for secret in secrets {
            assert!(!text.contains(secret), "{text} holds {secret}");
        }
    }
}

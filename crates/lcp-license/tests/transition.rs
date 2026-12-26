//! Tests of `lcp_license::transition`: every cell of the transition table of record 0014, what
//! each transition changes, the device cap, the renewal rules, purchases, timestamps that only move
//! forward and what `Debug` shows. Expected values are written from records 0014, 0015 and 0021.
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

use lcp_license::lifecycle::{
    Client, Device, LicenseEvent, Policy, Refusal, Registrations, Transition,
};
use lcp_license::record::{LicenseKind, LicenseRecord, LoanTerms, StoredStatus};
use lcp_license::transition::{RenewRequest, cancel, register, renew, return_license, revoke};
use lcp_protocol::problem::LsdProblem;
use lcp_protocol::status::EventType;
use lcp_protocol::timestamp::Timestamp;
use lifecycle_common::*;
use time::{Duration, OffsetDateTime};

const DEVICE_ID: &str = "throwaway-device-id";
const DEVICE_NAME: &str = "Throwaway Device Name";

/// The last second a timestamp can hold, 9999-12-31T23:59:59Z.
const LAST_SECOND: i64 = 253_402_300_799;

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_800_000_000).unwrap()
}

fn from_now(offset: Duration) -> Timestamp {
    at(now() + offset)
}

fn days(count: i64) -> Timestamp {
    from_now(Duration::days(count))
}

/// A time after the one at which the sample records were issued.
fn a_minute_later() -> Timestamp {
    from_now(Duration::minutes(1))
}

fn register_as(
    record: &LicenseRecord,
    registrations: Registrations,
    when: Timestamp,
) -> Result<Transition, Refusal> {
    let policy = Policy { max_devices: 2 };
    let (id, name) = (value(DEVICE_ID), value(DEVICE_NAME));
    register(record, id, name, registrations, policy, when)
}

#[derive(Debug, Clone, Copy)]
enum Action {
    Register,
    Renew,
    Return,
    Revoke,
    Cancel,
}

const ACTIONS: [Action; 5] = [
    Action::Register,
    Action::Renew,
    Action::Return,
    Action::Revoke,
    Action::Cancel,
];

fn take(action: Action, record: &LicenseRecord, when: Timestamp) -> Result<Transition, Refusal> {
    match action {
        Action::Register => register_as(record, Registrations::default(), when),
        Action::Renew => renew(record, &RenewRequest::default(), when),
        Action::Return => return_license(record, Client::default(), when),
        Action::Revoke => revoke(record, when),
        Action::Cancel => cancel(record, when),
    }
}

fn refusal(problem: LsdProblem) -> Refusal {
    Refusal::Interaction(problem)
}

fn event(event_type: EventType, timestamp: Timestamp, client: Client) -> Option<LicenseEvent> {
    Some(LicenseEvent {
        event_type,
        timestamp,
        client,
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Expected {
    Reaches(StoredStatus, EventType),
    Unchanged,
    Refused(Refusal),
}

#[test]
fn transition_table() {
    use EventType::{Cancel, Register, Renew, Return, Revoke};
    use Expected::{Reaches, Refused, Unchanged};
    use StoredStatus::{Active, Cancelled, Ready, Returned, Revoked};

    let registration = Refused(refusal(LsdProblem::Registration));
    let renewal = Refused(refusal(LsdProblem::Renew));
    let expired = Refused(refusal(LsdProblem::ReturnExpired));
    let already = Refused(refusal(LsdProblem::ReturnAlready));
    let not_returned = Refused(refusal(LsdProblem::Return));
    let conflict = Refused(Refusal::Conflict);

    // The columns are register, renew, return, revoke and cancel.
    let table = [
        (
            Stage::Ready,
            [
                Reaches(Active, Register),
                Reaches(Ready, Renew),
                Reaches(Cancelled, Return),
                Reaches(Cancelled, Cancel),
                Reaches(Cancelled, Cancel),
            ],
        ),
        (
            Stage::Active,
            [
                Reaches(Active, Register),
                Reaches(Active, Renew),
                Reaches(Returned, Return),
                Reaches(Revoked, Revoke),
                conflict,
            ],
        ),
        (
            Stage::ExpiredReady,
            [registration, renewal, expired, conflict, conflict],
        ),
        (
            Stage::ExpiredActive,
            [registration, renewal, expired, conflict, conflict],
        ),
        (
            Stage::Returned,
            [registration, renewal, already, conflict, conflict],
        ),
        (
            Stage::Cancelled,
            [registration, renewal, already, conflict, conflict],
        ),
        (
            Stage::Revoked,
            [registration, renewal, not_returned, Unchanged, conflict],
        ),
    ];
    assert_eq!(table.map(|(stage, _)| stage), STAGES);

    for (stage, row) in table {
        let record = loan_in(stage, now());
        for (action, expected) in ACTIONS.into_iter().zip(row) {
            let reached = match take(action, &record, from_now(Duration::ZERO)) {
                Ok(done) if done.changed => {
                    Reaches(done.record.status, done.event.unwrap().event_type)
                }
                Ok(done) => {
                    assert_eq!(done.event, None, "{stage:?} {action:?}");
                    Unchanged
                }
                Err(refused) => Refused(refused),
            };
            assert_eq!(reached, expected, "{stage:?} {action:?}");
        }
    }
}

#[test]
fn effects() {
    let when = a_minute_later();
    for stage in [Stage::Ready, Stage::Active] {
        let record = loan_in(stage, now());

        let done = register_as(&record, Registrations::default(), when).unwrap();
        let mut expected = record.clone();
        expected.status = StoredStatus::Active;
        expected.status_updated = when;
        expected.version = record.version + 1;
        assert_eq!(done.record, expected, "{stage:?}");
        assert_eq!(
            done.event,
            event(EventType::Register, when, client(DEVICE_ID, DEVICE_NAME))
        );
        assert_eq!(
            done.new_device,
            Some(Device {
                id: value(DEVICE_ID),
                name: value(DEVICE_NAME),
                first_registered: when,
            })
        );
        assert!(done.changed);

        let done = renew(&record, &RenewRequest::default(), when).unwrap();
        let mut expected = record.clone();
        expected.rights.end = Some(days(14 + 7));
        expected.updated = Some(when);
        expected.status_updated = when;
        expected.version = record.version + 1;
        assert_eq!(done.record, expected, "{stage:?}");
        assert_eq!(done.event, event(EventType::Renew, when, Client::default()));
        assert_eq!(done.new_device, None);
        assert!(done.changed);
    }

    let sent = client(DEVICE_ID, DEVICE_NAME);
    let ready = loan_in(Stage::Ready, now());
    let active = loan_in(Stage::Active, now());
    let ends = |record: &LicenseRecord, done, status, event_type, sent: &Client| {
        let done: Transition = done;
        let mut expected = record.clone();
        expected.status = status;
        expected.rights.end = Some(when);
        expected.updated = Some(when);
        expected.status_updated = when;
        expected.ended_at = Some(when);
        expected.version = record.version + 1;
        assert_eq!(done.record, expected, "{event_type:?}");
        assert_eq!(done.event, event(event_type, when, sent.clone()));
        assert_eq!(done.new_device, None);
        assert!(done.changed);
    };
    ends(
        &ready,
        return_license(&ready, sent.clone(), when).unwrap(),
        StoredStatus::Cancelled,
        EventType::Return,
        &sent,
    );
    ends(
        &active,
        return_license(&active, sent.clone(), when).unwrap(),
        StoredStatus::Returned,
        EventType::Return,
        &sent,
    );
    ends(
        &ready,
        revoke(&ready, when).unwrap(),
        StoredStatus::Cancelled,
        EventType::Cancel,
        &Client::default(),
    );
    ends(
        &active,
        revoke(&active, when).unwrap(),
        StoredStatus::Revoked,
        EventType::Revoke,
        &Client::default(),
    );
    ends(
        &ready,
        cancel(&ready, when).unwrap(),
        StoredStatus::Cancelled,
        EventType::Cancel,
        &Client::default(),
    );

    let revoked = loan_in(Stage::Revoked, now());
    let done = revoke(&revoked, when).unwrap();
    assert_eq!(done.record, revoked);
    assert_eq!(done.event, None);
    assert_eq!(done.new_device, None);
    assert!(!done.changed);
}

#[test]
fn registration_cap() {
    let when = a_minute_later();
    let record = loan_in(Stage::Active, now());
    let registrations = |count, known| Registrations { count, known };

    let done = register_as(&record, registrations(1, false), when).unwrap();
    assert!(done.new_device.is_some());
    assert!(done.event.is_some());

    for count in [2, 3] {
        assert_eq!(
            register_as(&record, registrations(count, false), when),
            Err(refusal(LsdProblem::Registration))
        );
    }

    for stage in [Stage::Ready, Stage::Active] {
        let record = loan_in(stage, now());
        let done = register_as(&record, registrations(2, true), when).unwrap();
        assert_eq!(done.event, None, "{stage:?}");
        assert_eq!(done.new_device, None);
        assert!(done.changed);
        assert_eq!(done.record.status, StoredStatus::Active);
        assert_eq!(done.record.status_updated, when);
        assert_eq!(done.record.version, record.version + 1);
        assert_eq!(done.record.updated, record.updated);
        assert_eq!(done.record.rights, record.rights);
    }
}

fn asking(end: Option<Timestamp>, beyond_maximum: bool) -> RenewRequest {
    RenewRequest {
        end,
        client: Client::default(),
        beyond_maximum,
    }
}

fn terms(record: &LicenseRecord) -> LoanTerms {
    match record.kind {
        LicenseKind::Loan(terms) => terms,
        LicenseKind::Purchase => panic!("not a loan"),
    }
}

#[test]
fn renewal_rules() {
    let when = a_minute_later();
    let record = loan_in(Stage::Active, now());
    assert_eq!(record.rights.end, Some(days(14)));
    assert_eq!(terms(&record).max_end, days(40));

    let mut renewed = record.clone();
    for end in [21, 28, 35, 40] {
        renewed = renew(&renewed, &asking(None, false), when).unwrap().record;
        assert_eq!(renewed.rights.end, Some(days(end)));
        assert_eq!(terms(&renewed), terms(&record));
    }
    assert_eq!(
        renew(&renewed, &asking(None, false), when),
        Err(refusal(LsdProblem::Renew))
    );
    assert_eq!(
        renew(&renewed, &asking(Some(days(1)), false), when),
        Err(refusal(LsdProblem::Renew)),
        "the maximum is judged before the date"
    );

    for (asked, given) in [(20, 20), (40, 40), (60, 40)] {
        let done = renew(&record, &asking(Some(days(asked)), false), when).unwrap();
        assert_eq!(done.record.rights.end, Some(days(given)), "{asked}");
        assert_eq!(terms(&done.record), terms(&record));
    }
    for asked in [days(14), days(10), when, days(-1)] {
        for beyond_maximum in [false, true] {
            assert_eq!(
                renew(&record, &asking(Some(asked), beyond_maximum), when),
                Err(refusal(LsdProblem::RenewDate)),
                "{asked}"
            );
        }
    }

    let done = renew(&record, &asking(Some(days(20)), true), when).unwrap();
    assert_eq!(done.record.rights.end, Some(days(20)));
    assert_eq!(terms(&done.record), terms(&record));

    let done = renew(&record, &asking(Some(days(60)), true), when).unwrap();
    assert_eq!(done.record.rights.end, Some(days(60)));
    assert_eq!(
        terms(&done.record),
        LoanTerms {
            max_end: days(60),
            ..terms(&record)
        }
    );

    let done = renew(&renewed, &asking(None, true), when).unwrap();
    assert_eq!(done.record.rights.end, Some(days(47)));
    assert_eq!(terms(&done.record).max_end, days(47));

    let sent = client(DEVICE_ID, DEVICE_NAME);
    let request = RenewRequest {
        client: sent.clone(),
        ..RenewRequest::default()
    };
    let done = renew(&record, &request, when).unwrap();
    assert_eq!(done.event, event(EventType::Renew, when, sent));

    let mut endless = record.clone();
    endless.rights.end = None;
    assert_eq!(
        renew(&endless, &asking(None, false), when),
        Err(refusal(LsdProblem::Server))
    );
}

#[test]
fn renewal_least_extension() {
    let when = a_minute_later();
    let record = loan_in(Stage::Active, now());
    let current = days(14);
    assert_eq!(record.rights.end, Some(current));
    let after = |end: Timestamp, by: Duration| at(end.as_datetime() + by);
    let too_close = Err(refusal(LsdProblem::RenewDate));

    for by in [Duration::SECOND, Duration::seconds(59 * 60 + 59)] {
        let request = asking(Some(after(current, by)), false);
        assert_eq!(renew(&record, &request, when), too_close, "{by}");
    }
    let hour = after(current, Duration::HOUR);
    let done = renew(&record, &asking(Some(hour), false), when).unwrap();
    assert_eq!(done.record.rights.end, Some(hour));

    let provider = after(current, Duration::SECOND);
    let done = renew(&record, &asking(Some(provider), true), when).unwrap();
    assert_eq!(done.record.rights.end, Some(provider));

    let max_end = days(40);
    let mut near = record.clone();
    near.rights.end = Some(after(max_end, -Duration::minutes(30)));
    let request = asking(Some(after(max_end, -Duration::SECOND)), false);
    assert_eq!(renew(&near, &request, when), too_close);
    for asked in [max_end, days(60)] {
        let done = renew(&near, &asking(Some(asked), false), when).unwrap();
        assert_eq!(done.record.rights.end, Some(max_end), "{asked}");
    }
    let done = renew(&near, &asking(None, false), when).unwrap();
    assert_eq!(done.record.rights.end, Some(max_end));
}

#[test]
fn the_end_itself_has_expired() {
    let end = a_minute_later();
    let before = at(end.as_datetime() - Duration::SECOND);
    for stage in [Stage::Ready, Stage::Active] {
        let mut record = loan_in(stage, now());
        record.rights.end = Some(end);
        for (action, problem) in [
            (Action::Register, refusal(LsdProblem::Registration)),
            (Action::Renew, refusal(LsdProblem::Renew)),
            (Action::Return, refusal(LsdProblem::ReturnExpired)),
            (Action::Revoke, Refusal::Conflict),
        ] {
            assert_eq!(
                take(action, &record, end),
                Err(problem),
                "{stage:?} {action:?}"
            );
            assert!(
                take(action, &record, before).is_ok(),
                "{stage:?} {action:?}"
            );
        }
    }
}

#[test]
fn renewal_past_the_last_year() {
    let unix = |seconds| at(OffsetDateTime::from_unix_timestamp(seconds).unwrap());
    let max_end = unix(LAST_SECOND - 86_399);
    let mut record = loan_in(Stage::Active, now());
    record.rights.end = Some(unix(LAST_SECOND - 86_399 - 86_400));
    record.kind = LicenseKind::Loan(LoanTerms {
        max_end,
        renew_period: Duration::days(30),
    });
    assert_eq!(max_end.to_string(), "9999-12-31T00:00:00Z");

    let done = renew(&record, &asking(None, false), a_minute_later()).unwrap();
    assert_eq!(done.record.rights.end, Some(max_end));
    assert_eq!(
        renew(&record, &asking(None, true), a_minute_later()),
        Err(refusal(LsdProblem::Renew))
    );
}

#[test]
fn purchases() {
    let when = a_minute_later();
    for stage in [Stage::Ready, Stage::Active] {
        let record = purchase_in(stage, now());
        for beyond_maximum in [false, true] {
            assert_eq!(
                renew(&record, &asking(None, beyond_maximum), when),
                Err(refusal(LsdProblem::Renew)),
                "{stage:?}"
            );
        }
        assert_eq!(
            return_license(&record, Client::default(), when),
            Err(refusal(LsdProblem::Return)),
            "{stage:?}"
        );
    }

    let ready = purchase_in(Stage::Ready, now());
    let done = register_as(&ready, Registrations::default(), when).unwrap();
    assert_eq!(done.record.status, StoredStatus::Active);
    assert_eq!(done.record.rights.end, None);

    let active = purchase_in(Stage::Active, now());
    for (done, status) in [
        (revoke(&active, when), StoredStatus::Revoked),
        (revoke(&ready, when), StoredStatus::Cancelled),
        (cancel(&ready, when), StoredStatus::Cancelled),
    ] {
        let record = done.unwrap().record;
        assert_eq!(record.status, status);
        assert_eq!(record.rights.end, Some(when));
        assert_eq!(record.updated, Some(when));
        assert_eq!(record.ended_at, Some(when));
    }

    let returned = purchase_in(Stage::Returned, now());
    assert_eq!(
        return_license(&returned, Client::default(), when),
        Err(refusal(LsdProblem::Return))
    );
}

#[test]
fn future_start() {
    let when = a_minute_later();
    let mut record = loan_in(Stage::Ready, now());
    record.rights.start = Some(days(2));
    let done = return_license(&record, Client::default(), when).unwrap();
    assert_eq!(done.record.rights.end, Some(when));
    assert_eq!(done.record.rights.start, Some(days(2)));
}

#[test]
fn same_second() {
    let second = |offset| from_now(Duration::seconds(offset));
    let record = loan_in(Stage::Ready, now());
    assert_eq!(record.issued, second(0));
    assert_eq!(record.status_updated, second(0));

    let registered = register_as(&record, Registrations::default(), second(0))
        .unwrap()
        .record;
    assert_eq!(registered.status_updated, second(1));
    assert_eq!(registered.updated, None);

    let renewed = renew(&registered, &RenewRequest::default(), second(0))
        .unwrap()
        .record;
    assert_eq!(renewed.updated, Some(second(1)));
    assert_eq!(renewed.status_updated, second(2));

    for done in [
        return_license(&renewed, Client::default(), second(0)),
        revoke(&renewed, second(0)),
    ] {
        let done = done.unwrap();
        assert_eq!(done.record.updated, Some(second(2)));
        assert_eq!(done.record.status_updated, second(3));
        assert_eq!(done.record.rights.end, Some(second(0)));
        assert_eq!(done.record.ended_at, Some(second(0)));
        assert_eq!(done.event.unwrap().timestamp, second(0));
    }

    let cancelled = cancel(&record, second(0)).unwrap().record;
    assert_eq!(cancelled.updated, Some(second(1)));
    assert_eq!(cancelled.status_updated, second(1));
}

#[test]
fn clock_set_back() {
    let hour_ahead = from_now(Duration::HOUR);
    let moved = from_now(Duration::HOUR + Duration::SECOND);
    let when = from_now(Duration::ZERO);
    let mut record = loan_in(Stage::Active, now());
    record.updated = Some(hour_ahead);
    record.status_updated = hour_ahead;

    let done = renew(&record, &RenewRequest::default(), when).unwrap();
    assert_eq!(done.record.updated, Some(moved));
    assert_eq!(done.record.status_updated, moved);

    let done = return_license(&record, Client::default(), when).unwrap();
    assert_eq!(done.record.updated, Some(moved));
    assert_eq!(done.record.status_updated, moved);
    assert_eq!(done.record.rights.end, Some(when));
    assert_eq!(done.record.ended_at, Some(when));

    let done = register_as(&record, Registrations::default(), when).unwrap();
    assert_eq!(done.record.updated, Some(hour_ahead));
    assert_eq!(done.record.status_updated, moved);

    let last = at(OffsetDateTime::from_unix_timestamp(LAST_SECOND).unwrap());
    record.updated = Some(last);
    record.status_updated = last;
    let done = revoke(&record, when).unwrap();
    assert_eq!(done.record.updated, Some(last));
    assert_eq!(done.record.status_updated, last);
}

#[test]
fn pure() {
    for stage in STAGES {
        for record in [loan_in(stage, now()), purchase_in(stage, now())] {
            let before = record.clone();
            for action in ACTIONS {
                let _ = take(action, &record, a_minute_later());
                assert_eq!(record, before, "{stage:?} {action:?}");
            }
        }
    }
}

#[test]
fn debug_redacts() {
    let request = RenewRequest {
        client: client(DEVICE_ID, DEVICE_NAME),
        ..RenewRequest::default()
    };
    let mut shown = vec![format!("{request:?}")];
    let mut ids = Vec::new();
    for stage in STAGES {
        for record in [loan_in(stage, now()), purchase_in(stage, now())] {
            ids.push(record.id.to_string());
            let results = ACTIONS
                .into_iter()
                .map(|action| take(action, &record, a_minute_later()))
                .chain([
                    renew(&record, &request, a_minute_later()),
                    return_license(&record, request.client.clone(), a_minute_later()),
                ]);
            for result in results {
                match result {
                    Ok(done) => shown.push(format!("{done:?}")),
                    Err(refused) => shown.push(format!("{refused:?} {refused}")),
                }
            }
        }
    }

    let user = ["user-1", "reader@example.org", "Throwaway Reader"];
    for text in shown {
        for secret in ids.iter().map(String::as_str).chain(user) {
            assert!(!text.contains(secret), "{text}");
        }
        assert!(!text.contains(DEVICE_ID), "{text}");
        assert!(!text.contains(DEVICE_NAME), "{text}");
    }
}

//! Helpers of the lifecycle tests: a licence in each stage of its life, client values and the
//! Readium Status Document schema. A test file that declares this module declares `common` too.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use lcp_license::lifecycle::{Client, ClientValue};
use lcp_license::record::{LicenseKind, LicenseRecord, StoredStatus};
use lcp_protocol::timestamp::Timestamp;
use serde_json::Value;
use time::{Duration, OffsetDateTime};

use crate::common::issue_sample;
#[allow(unused_imports)]
pub use crate::common::schema_valid;

const SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lcp-protocol/tests/fixtures/readium/schema/"
);

pub fn at(time: OffsetDateTime) -> Timestamp {
    Timestamp::from_datetime(time).unwrap()
}

/// Where a licence is in its life. `ExpiredReady` and `ExpiredActive` are stored `ready` and
/// `active` with an end that has passed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Stage {
    Ready,
    Active,
    ExpiredReady,
    ExpiredActive,
    Returned,
    Cancelled,
    Revoked,
}

pub const STAGES: [Stage; 7] = [
    Stage::Ready,
    Stage::Active,
    Stage::ExpiredReady,
    Stage::ExpiredActive,
    Stage::Returned,
    Stage::Cancelled,
    Stage::Revoked,
];

/// The sample loan (end `now` + 14 days, maximum `now` + 40 days, period 7 days) in `stage`.
pub fn loan_in(stage: Stage, now: OffsetDateTime) -> LicenseRecord {
    put_in(issue_sample(now), stage, now)
}

/// The sample licence as a purchase in `stage`. It has no end until a stage gives it one.
pub fn purchase_in(stage: Stage, now: OffsetDateTime) -> LicenseRecord {
    let mut record = issue_sample(now);
    record.kind = LicenseKind::Purchase;
    record.rights.end = None;
    put_in(record, stage, now)
}

pub fn value(text: &str) -> ClientValue {
    ClientValue::new(text).unwrap()
}

pub fn client(id: &str, name: &str) -> Client {
    Client {
        id: Some(value(id)),
        name: Some(value(name)),
    }
}

pub fn status_schema() -> jsonschema::Validator {
    let registry = jsonschema::Registry::new()
        .add(
            "https://readium.org/lcp-specs/schema/link.schema.json",
            schema("link.schema.json"),
        )
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::draft7::options()
        .offline()
        .should_validate_formats(true)
        .with_registry(&registry)
        .build(&schema("status.schema.json"))
        .unwrap()
}

fn schema(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(format!("{SCHEMAS}{name}")).unwrap()).unwrap()
}

fn put_in(mut record: LicenseRecord, stage: Stage, now: OffsetDateTime) -> LicenseRecord {
    let an_hour_ago = at(now - Duration::hours(1));
    let yesterday = at(now - Duration::days(1));
    let two_days_ago = at(now - Duration::days(2));
    match stage {
        Stage::Ready => {}
        Stage::Active => {
            record.status = StoredStatus::Active;
            record.status_updated = an_hour_ago;
        }
        Stage::ExpiredReady => {
            record.status_updated = two_days_ago;
            record.rights.end = Some(yesterday);
        }
        Stage::ExpiredActive => {
            record.status = StoredStatus::Active;
            record.status_updated = two_days_ago;
            record.rights.end = Some(yesterday);
        }
        Stage::Returned => end_at(&mut record, StoredStatus::Returned, an_hour_ago),
        Stage::Cancelled => end_at(&mut record, StoredStatus::Cancelled, an_hour_ago),
        Stage::Revoked => end_at(&mut record, StoredStatus::Revoked, an_hour_ago),
    }
    record
}

/// Ends a record as the transitions leave it.
fn end_at(record: &mut LicenseRecord, status: StoredStatus, end: Timestamp) {
    record.status = status;
    record.rights.end = Some(end);
    record.updated = Some(end);
    record.status_updated = end;
    record.ended_at = Some(end);
}

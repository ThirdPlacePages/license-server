//! Purge of device data and erasure of a user through the store: which licences the purge empties,
//! what erasure clears, and that deleted values leave the SQLite files.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::licensing::{
    EMAIL, NAME, add_publication, basic_profiles, credential, license_schema, loan_request,
    purchase_request, schema_valid, settings, status_schema, user_key,
};
use common::{RawDb, TestDb, at, contains, now, on_both_engines};
use lcp_license::issue::{IssueRequest, UserField};
use lcp_license::lifecycle::{Client, ClientValue, Policy, ended_at};
use lcp_license::record::{LicenseId, UserRecord};
use lcp_license::render::render_license;
use lcp_license::status_document::{StatusSettings, render_status};
use lcp_store::error::StoreError;
use lcp_store::privacy::{ErasureReport, PurgeReport};
use lcp_store::store::{Engine, Store};
use lcp_store::transition::LicenseState;
use serde_json::Value;
use time::{Duration, OffsetDateTime};

const POLICY: Policy = Policy { max_devices: 3 };
const D: Duration = Duration::DAY;
const RETENTION: Duration = Duration::days(30);

fn status_settings() -> StatusSettings {
    StatusSettings::new("https://lcp.example.org").unwrap()
}

fn cv(value: &str) -> ClientValue {
    ClientValue::new(value).unwrap()
}

async fn issue(store: &Store, request: IssueRequest, t: OffsetDateTime) -> LicenseId {
    store
        .issue_license(request, &user_key(), &basic_profiles(), &settings(), at(t))
        .await
        .unwrap()
        .into_record()
        .id
}

async fn loan(store: &Store, user: &str, t: OffsetDateTime) -> LicenseId {
    let publication = add_publication(store, t).await;
    issue(store, loan_request(&publication, None, user, t), t).await
}

async fn purchase(store: &Store, user: &str, t: OffsetDateTime) -> LicenseId {
    let publication = add_publication(store, t).await;
    issue(store, purchase_request(&publication, None, user, t), t).await
}

async fn register(store: &Store, id: &LicenseId, device: &str, t: OffsetDateTime) {
    store
        .register(id, cv(device), cv("Throwaway device"), POLICY, at(t))
        .await
        .unwrap();
}

async fn give_back(store: &Store, id: &LicenseId, t: OffsetDateTime) {
    store
        .return_license(id, Client::default(), at(t))
        .await
        .unwrap();
}

async fn state(store: &Store, id: &LicenseId) -> LicenseState {
    store.license_state(id).await.unwrap().unwrap()
}

struct Licences {
    purged: Vec<(&'static str, LicenseId)>,
    kept: Vec<(&'static str, LicenseId)>,
    revoked: LicenseId,
    expired: LicenseId,
}

async fn returned_at(
    store: &Store,
    device: &str,
    now: OffsetDateTime,
    returned: OffsetDateTime,
) -> LicenseId {
    let id = loan(store, "user-1", now - 40 * D).await;
    register(store, &id, device, now - 39 * D).await;
    give_back(store, &id, returned).await;
    id
}

async fn nine_licences(store: &Store, now: OffsetDateTime) -> Licences {
    let r31 = returned_at(store, "device-erase-me-31", now, now - 31 * D).await;
    let r30 = returned_at(store, "device-r30", now, now - 30 * D).await;
    let r29 = returned_at(store, "device-r29", now, now - 29 * D).await;

    let v31 = loan(store, "user-1", now - 40 * D).await;
    register(store, &v31, "device-v31", now - 39 * D).await;
    store.revoke(&v31, at(now - 31 * D)).await.unwrap();

    let c31 = loan(store, "user-1", now - 40 * D).await;
    store.cancel(&c31, at(now - 31 * D)).await.unwrap();

    let e31 = loan(store, "user-1", now - 45 * D).await;
    register(store, &e31, "device-e31", now - 44 * D).await;

    let e29 = loan(store, "user-1", now - 43 * D).await;
    register(store, &e29, "device-e29", now - 42 * D).await;

    let a = loan(store, "user-1", now - D).await;
    register(store, &a, "device-a", now - D + Duration::hours(1)).await;

    let p = purchase(store, "user-1", now - 100 * D).await;
    register(store, &p, "device-p", now - 99 * D).await;

    Licences {
        purged: vec![
            ("R31", r31),
            ("R30", r30),
            ("V31", v31.clone()),
            ("C31", c31),
            ("E31", e31.clone()),
        ],
        kept: vec![("R29", r29), ("E29", e29), ("A", a), ("P", p)],
        revoked: v31,
        expired: e31,
    }
}

async fn purge_boundaries(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let now = now();
    let licences = nine_licences(&store, now).await;

    let mut before = Vec::new();
    for (name, id) in licences.purged.iter().chain(&licences.kept) {
        before.push((*name, state(&store, id).await));
    }
    let counts: Vec<(usize, usize)> = before
        .iter()
        .map(|(_, s)| (s.devices.len(), s.events.len()))
        .collect();
    assert_eq!(
        counts,
        [
            (1, 2),
            (1, 2),
            (1, 2),
            (0, 1),
            (1, 1),
            (1, 2),
            (1, 1),
            (1, 1),
            (1, 1)
        ]
    );

    let report = store.purge_device_data(RETENTION, at(now)).await.unwrap();
    assert_eq!(
        report,
        PurgeReport {
            licences: 5,
            devices: 4,
            events: 8,
            wal_pending: false,
        }
    );

    for (index, (name, id)) in licences.purged.iter().chain(&licences.kept).enumerate() {
        let old = &before[index].1;
        let new = state(&store, id).await;
        if index < licences.purged.len() {
            assert!(new.devices.is_empty(), "{name}");
            assert!(new.events.is_empty(), "{name}");
            assert_eq!(new.record.status_updated, at(now), "{name}");
            assert_eq!(new.record.version, old.record.version + 1, "{name}");
            let mut expected = old.record.clone();
            expected.status_updated = at(now);
            expected.version += 1;
            assert_eq!(new.record, expected, "{name}");
            assert_eq!(new.certificate_sha256, old.certificate_sha256, "{name}");
        } else {
            assert_eq!(&new, old, "{name}");
        }
    }

    let expired = state(&store, &licences.expired).await;
    let document = render_status(
        &expired.record,
        &expired.events,
        &status_settings(),
        at(now),
    )
    .unwrap();
    assert!(expired.record.rights.end < Some(at(now)));
    assert_eq!(document.updated().status(), now);
    store.close().await;
}

async fn purge_agrees_with_ended_at(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let now = now();
    let licences = nine_licences(&store, now).await;
    let mut expected = Vec::new();
    for (name, id) in licences.purged.iter().chain(&licences.kept) {
        let record = store.license(id).await.unwrap().unwrap();
        let due =
            ended_at(&record, at(now)).is_some_and(|end| end.as_datetime() + RETENTION <= now);
        expected.push((*name, due));
    }
    store.purge_device_data(RETENTION, at(now)).await.unwrap();
    for (index, (name, id)) in licences.purged.iter().chain(&licences.kept).enumerate() {
        let after = state(&store, id).await;
        let emptied = after.devices.is_empty() && after.events.is_empty();
        assert_eq!(expected[index], (*name, emptied), "{name}");
    }
    store.close().await;
}

async fn purged_status_has_no_events(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let now = now();
    let licences = nine_licences(&store, now).await;
    store.purge_device_data(RETENTION, at(now)).await.unwrap();
    let revoked = state(&store, &licences.revoked).await;
    let bytes = render_status(
        &revoked.record,
        &revoked.events,
        &status_settings(),
        at(now),
    )
    .unwrap()
    .to_json_bytes();
    let json: Value = serde_json::from_slice(&bytes).unwrap();
    assert_eq!(json["status"], "revoked");
    assert!(json.get("events").is_none(), "{json}");
    assert!(schema_valid(&status_schema(), &bytes));
    store.close().await;
}

async fn purge_refuses_bad_periods(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    for period in [-Duration::SECOND, Duration::milliseconds(1500)] {
        assert!(matches!(
            store.purge_device_data(period, at(now())).await,
            Err(StoreError::ValueOutOfRange { field: "retention" })
        ));
    }
    store.close().await;
}

const USER_COLUMNS: &str =
    "SELECT user_id, user_email_state, user_name_state FROM licenses WHERE id = $1";
const NONCES: &str = "SELECT nonce FROM license_material WHERE license_id = $1 ORDER BY position";

type UserColumns = (Option<String>, Option<String>, Option<String>);

async fn user_columns(raw: &RawDb, id: &LicenseId) -> UserColumns {
    match raw {
        RawDb::Postgres(pool) => {
            sqlx::query_as(USER_COLUMNS)
                .bind(id.as_str())
                .fetch_one(pool)
                .await
        }
        RawDb::Sqlite(pool) => {
            sqlx::query_as(USER_COLUMNS)
                .bind(id.as_str())
                .fetch_one(pool)
                .await
        }
    }
    .unwrap()
}

async fn nonces(raw: &RawDb, id: &LicenseId) -> Vec<Vec<u8>> {
    match raw {
        RawDb::Postgres(pool) => {
            sqlx::query_scalar(NONCES)
                .bind(id.as_str())
                .fetch_all(pool)
                .await
        }
        RawDb::Sqlite(pool) => {
            sqlx::query_scalar(NONCES)
                .bind(id.as_str())
                .fetch_all(pool)
                .await
        }
    }
    .unwrap()
}

struct Users {
    active: LicenseId,
    returned: LicenseId,
    other: LicenseId,
}

async fn three_licences(store: &Store, now: OffsetDateTime) -> Users {
    let active = loan(store, "user-A", now - 2 * D).await;
    register(
        store,
        &active,
        "device-erase-me-A",
        now - 2 * D + Duration::hours(1),
    )
    .await;
    register(
        store,
        &active,
        "device-a-2",
        now - 2 * D + Duration::hours(2),
    )
    .await;

    let returned = loan(store, "user-A", now - 10 * D).await;
    register(store, &returned, "device-a-3", now - 9 * D).await;
    give_back(store, &returned, now - 5 * D).await;

    let other = loan(store, "user-B", now - 2 * D).await;
    register(store, &other, "device-b", now - 2 * D + Duration::hours(1)).await;

    Users {
        active,
        returned,
        other,
    }
}

async fn erase_user(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let now = now();
    let users = three_licences(&store, now).await;
    let active_before = state(&store, &users.active).await;
    let returned_before = state(&store, &users.returned).await;
    let other_before = state(&store, &users.other).await;
    let raw = db.raw().await;
    let nonces_before = nonces(&raw, &users.returned).await;

    let report = store.erase_user("user-A", at(now)).await.unwrap();
    assert_eq!(
        report,
        ErasureReport {
            licences: 2,
            devices: 3,
            events: 4,
            wal_pending: false,
        }
    );

    for (id, before) in [
        (&users.returned, &returned_before),
        (&users.active, &active_before),
    ] {
        let after = state(&store, id).await;
        assert!(after.devices.is_empty() && after.events.is_empty());
        assert_eq!(after.record.user, UserRecord::default());
        for material in &after.record.materials {
            assert!(material.email.is_none() && material.name.is_none());
        }
        assert_eq!(after.record.updated, Some(at(now)));
        assert_eq!(after.record.status_updated, at(now));
        assert_eq!(after.record.version, before.record.version + 1);
        let mut expected = before.record.clone();
        expected.user = UserRecord::default();
        for material in &mut expected.materials {
            material.email = None;
            material.name = None;
        }
        expected.updated = Some(at(now));
        expected.status_updated = at(now);
        expected.version += 1;
        assert_eq!(after.record, expected);

        let rendered = render_license(
            &after.record,
            after.record.default_profile().unwrap(),
            std::slice::from_ref(credential()),
        )
        .unwrap();
        assert!(schema_valid(&license_schema(), &rendered.bytes));
        let json: Value = serde_json::from_slice(&rendered.bytes).unwrap();
        assert!(json["user"].get("email").is_none(), "{json}");
        assert!(json["user"].get("name").is_none(), "{json}");
        for needle in ["user-A", EMAIL, NAME] {
            assert!(!contains(&rendered.bytes, needle.as_bytes()), "{needle}");
        }
        assert_eq!(user_columns(&raw, id).await, (None, None, None));
    }

    let active = state(&store, &users.active).await;
    let device = store
        .register(
            &users.active,
            cv("device-after"),
            cv("Throwaway device"),
            POLICY,
            at(now),
        )
        .await
        .unwrap();
    assert_eq!(device.devices.len(), 1);
    assert!(device.record.status_updated > active.record.status_updated);

    assert_eq!(state(&store, &users.other).await, other_before);

    let nonces_after = nonces(&raw, &users.returned).await;
    assert_eq!(nonces_after.len(), nonces_before.len());
    assert_ne!(nonces_after, nonces_before);
    raw.close().await;
    store.close().await;
}

async fn records(store: &Store, ids: &[&LicenseId]) -> Vec<LicenseState> {
    let mut states = Vec::new();
    for id in ids {
        states.push(state(store, id).await);
    }
    states
}

async fn erase_unknown_user(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let now = now();
    let users = three_licences(&store, now).await;
    let ids = [&users.active, &users.returned, &users.other];
    let before = records(&store, &ids).await;
    let counts = db.row_counts().await;

    assert_eq!(
        store.erase_user("nobody", at(now)).await.unwrap(),
        ErasureReport::default()
    );
    assert_eq!(records(&store, &ids).await, before);
    assert_eq!(db.row_counts().await, counts);

    assert!(matches!(
        store.erase_user("", at(now)).await,
        Err(StoreError::InvalidText { field: "user_id" })
    ));
    assert!(matches!(
        store.erase_user(&"u".repeat(256), at(now)).await,
        Err(StoreError::TooLong { field: "user_id" })
    ));
    store.close().await;
}

on_both_engines!(
    purge_boundaries,
    purge_agrees_with_ended_at,
    purged_status_has_no_events,
    purge_refuses_bad_periods,
    erase_user,
    erase_unknown_user,
);

const ERASED_USER: &str = "user-erase-me";
const ERASED_EMAIL: &str = "erase-me@example.org";
const ERASED_NAME: &str = "Erase Me Reader";
const ERASED_DEVICE: &str = "device-erase-me";
const ERASED_DEVICE_NAME: &str = "Erase Me Tablet";
const ERASED_VALUES: [&str; 5] = [
    ERASED_USER,
    ERASED_EMAIL,
    ERASED_NAME,
    ERASED_DEVICE,
    ERASED_DEVICE_NAME,
];

/// A returned loan and an active one of [`ERASED_USER`], with the e-mail and name in clear, each
/// with a registered device and a `return` or `register` event naming it.
async fn clear_user_licences(store: &Store, now: OffsetDateTime) -> [LicenseId; 2] {
    let mut ids = Vec::new();
    for (index, start) in [now - 40 * D, now - D].into_iter().enumerate() {
        let publication = add_publication(store, start).await;
        let mut request = loan_request(&publication, None, ERASED_USER, start);
        request.user.email = Some(UserField::clear(ERASED_EMAIL));
        request.user.name = Some(UserField::clear(ERASED_NAME));
        let id = issue(store, request, start).await;
        let device = format!("{ERASED_DEVICE}-{index}");
        store
            .register(
                &id,
                cv(&device),
                cv(ERASED_DEVICE_NAME),
                POLICY,
                at(start + Duration::hours(1)),
            )
            .await
            .unwrap();
        ids.push(id);
    }
    let client = Client {
        id: Some(cv(&format!("{ERASED_DEVICE}-0"))),
        name: Some(cv(ERASED_DEVICE_NAME)),
    };
    store
        .return_license(&ids[0], client, at(now - 31 * D))
        .await
        .unwrap();
    [ids[0].clone(), ids[1].clone()]
}

fn assert_in_files(contents: &[u8], values: &[&str], present: bool) {
    for value in values {
        assert_eq!(contains(contents, value.as_bytes()), present, "{value}");
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn purged_data_leaves_the_files() {
    let db = TestDb::new(Engine::Sqlite).await;
    let store = db.open().await;
    let now = now();
    let [returned, active] = clear_user_licences(&store, now).await;
    let device_values = [ERASED_DEVICE, ERASED_DEVICE_NAME];
    assert_in_files(&db.database_contents().await, &device_values, true);
    let report = store.purge_device_data(RETENTION, at(now)).await.unwrap();
    assert_eq!((report.licences, report.wal_pending), (1, false));
    assert!(state(&store, &returned).await.devices.is_empty());
    let contents = db.database_contents().await;
    assert!(!contains(
        &contents,
        format!("{ERASED_DEVICE}-0").as_bytes()
    ));
    assert!(contains(&contents, format!("{ERASED_DEVICE}-1").as_bytes()));
    assert_eq!(state(&store, &active).await.devices.len(), 1);
    store.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn erased_user_leaves_the_files() {
    let db = TestDb::new(Engine::Sqlite).await;
    let store = db.open().await;
    let now = now();
    let ids = clear_user_licences(&store, now).await;
    assert_in_files(&db.database_contents().await, &ERASED_VALUES, true);
    let report = store.erase_user(ERASED_USER, at(now)).await.unwrap();
    assert_eq!((report.licences, report.wal_pending), (2, false));
    assert_in_files(&db.database_contents().await, &ERASED_VALUES, false);
    for id in &ids {
        assert_eq!(state(&store, id).await.record.user, UserRecord::default());
    }
    store.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_busy_checkpoint_keeps_the_deletion() {
    let db = TestDb::new(Engine::Sqlite).await;
    let options = lcp_store::options::StoreOptions {
        lock_timeout: std::time::Duration::from_millis(200),
        ..db.options()
    };
    let store = Store::open(&options, db.keys()).await.unwrap();
    let now = now();
    let [returned, _] = clear_user_licences(&store, now).await;

    let RawDb::Sqlite(pool) = db.raw().await else {
        unreachable!()
    };
    let mut reader = pool.begin().await.unwrap();
    let _: i64 = sqlx::query_scalar("SELECT count(*) FROM devices")
        .fetch_one(&mut *reader)
        .await
        .unwrap();

    let report = store.purge_device_data(RETENTION, at(now)).await.unwrap();
    assert_eq!((report.licences, report.wal_pending), (1, true));
    assert!(state(&store, &returned).await.devices.is_empty());
    let erased = store.erase_user(ERASED_USER, at(now)).await.unwrap();
    assert_eq!((erased.licences, erased.wal_pending), (2, true));

    reader.rollback().await.unwrap();
    pool.close().await;
    let again = store.purge_device_data(RETENTION, at(now)).await.unwrap();
    assert_eq!(
        again,
        PurgeReport {
            wal_pending: false,
            ..PurgeReport::default()
        }
    );
    assert_in_files(&db.database_contents().await, &ERASED_VALUES, false);
    store.close().await;
}

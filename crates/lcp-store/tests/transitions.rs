//! The transitions through the store: the rows each writes, refusals that write nothing, a loan
//! whose end passed while stored `active`, the provider's actions and an unknown licence.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::licensing::{EMAIL, NAME, issue_loan, issue_purchase};
use common::{RawDb, TestDb, at, now, on_both_engines};
use lcp_license::lifecycle::{Client, ClientValue, LicenseEvent, Policy, Refusal};
use lcp_license::record::{LicenseId, LicenseKind, StoredStatus};
use lcp_license::transition::RenewRequest;
use lcp_protocol::problem::LsdProblem;
use lcp_protocol::status::EventType;
use lcp_store::error::StoreError;
use lcp_store::store::{Engine, Store};
use time::{Duration, OffsetDateTime};

const POLICY: Policy = Policy { max_devices: 3 };

const ROW: &str = "SELECT status, version, rights_end, ended_at, updated, status_updated, max_end \
    FROM licenses WHERE id = $1";
const EVENT_TYPES: &str = "SELECT event_type FROM events WHERE license_id = $1 ORDER BY id";
const DEVICE_COUNT: &str = "SELECT count(*) FROM devices WHERE license_id = $1";
const SET_END: &str = "UPDATE licenses SET rights_end = $1 WHERE id = $2";

#[derive(Debug, PartialEq, Eq, Clone, sqlx::FromRow)]
struct Row {
    status: String,
    version: i64,
    rights_end: Option<i64>,
    ended_at: Option<i64>,
    updated: Option<i64>,
    status_updated: i64,
    max_end: Option<i64>,
}

async fn row(raw: &RawDb, id: &LicenseId) -> Row {
    match raw {
        RawDb::Postgres(pool) => sqlx::query_as(ROW).bind(id.as_str()).fetch_one(pool).await,
        RawDb::Sqlite(pool) => sqlx::query_as(ROW).bind(id.as_str()).fetch_one(pool).await,
    }
    .unwrap()
}

async fn event_types(raw: &RawDb, id: &LicenseId) -> Vec<String> {
    match raw {
        RawDb::Postgres(pool) => {
            sqlx::query_scalar(EVENT_TYPES)
                .bind(id.as_str())
                .fetch_all(pool)
                .await
        }
        RawDb::Sqlite(pool) => {
            sqlx::query_scalar(EVENT_TYPES)
                .bind(id.as_str())
                .fetch_all(pool)
                .await
        }
    }
    .unwrap()
}

async fn device_count(raw: &RawDb, id: &LicenseId) -> i64 {
    match raw {
        RawDb::Postgres(pool) => {
            sqlx::query_scalar(DEVICE_COUNT)
                .bind(id.as_str())
                .fetch_one(pool)
                .await
        }
        RawDb::Sqlite(pool) => {
            sqlx::query_scalar(DEVICE_COUNT)
                .bind(id.as_str())
                .fetch_one(pool)
                .await
        }
    }
    .unwrap()
}

async fn set_end(raw: &RawDb, id: &LicenseId, end: OffsetDateTime) {
    let end = end.unix_timestamp();
    match raw {
        RawDb::Postgres(pool) => sqlx::query(SET_END)
            .bind(end)
            .bind(id.as_str())
            .execute(pool)
            .await
            .map(|_| ()),
        RawDb::Sqlite(pool) => sqlx::query(SET_END)
            .bind(end)
            .bind(id.as_str())
            .execute(pool)
            .await
            .map(|_| ()),
    }
    .unwrap()
}

fn cv(value: &str) -> ClientValue {
    ClientValue::new(value).unwrap()
}

fn secs(t: OffsetDateTime) -> i64 {
    t.unix_timestamp()
}

async fn register(
    store: &Store,
    id: &LicenseId,
    device: &str,
    t: OffsetDateTime,
) -> Result<lcp_store::transition::LicenseState, StoreError> {
    store
        .register(id, cv(device), cv("Reader's tablet"), POLICY, at(t))
        .await
}

fn refused(result: Result<lcp_store::transition::LicenseState, StoreError>) -> Refusal {
    match result {
        Err(StoreError::Refused(refusal)) => refusal,
        other => panic!("expected a refusal, got {other:?}"),
    }
}

async fn lifecycle_rows(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    let id = &record.id;
    let raw = db.raw().await;

    let t1 = t + Duration::minutes(1);
    let state = register(&store, id, "device-1", t1).await.unwrap();
    assert_eq!(state.record.status, StoredStatus::Active);
    assert_eq!(state.record.version, 2);
    assert_eq!(state.devices.len(), 1);
    assert_eq!(state.devices[0].id, cv("device-1"));
    assert_eq!(state.devices[0].first_registered, at(t1));
    assert_eq!(
        state.events,
        vec![LicenseEvent {
            event_type: EventType::Register,
            timestamp: at(t1),
            client: Client {
                id: Some(cv("device-1")),
                name: Some(cv("Reader's tablet")),
            },
        }]
    );
    let after_register = row(&raw, id).await;
    assert_eq!(after_register.status, "active");
    assert_eq!(after_register.version, 2);
    assert_eq!(after_register.status_updated, secs(t1));
    assert_eq!(device_count(&raw, id).await, 1);
    assert_eq!(event_types(&raw, id).await, ["register"]);

    let state = register(&store, id, "device-1", t1).await.unwrap();
    assert_eq!(state.record.version, 3);
    assert_eq!(state.events.len(), 1);
    assert_eq!(state.devices.len(), 1);
    let again = row(&raw, id).await;
    assert_eq!(again.version, 3);
    assert_eq!(
        again.status_updated,
        secs(t1) + 1,
        "updated.status moves strictly forward within one second (record 0021)"
    );
    assert_eq!(device_count(&raw, id).await, 1);
    assert_eq!(event_types(&raw, id).await, ["register"]);

    let t3 = t + Duration::minutes(3);
    let state = store
        .renew(id, &RenewRequest::default(), at(t3))
        .await
        .unwrap();
    assert_eq!(state.record.rights.end, Some(at(t + Duration::days(21))));
    assert_eq!(state.record.updated, Some(at(t3)));
    assert_eq!(state.record.version, 4);
    assert_eq!(event_types(&raw, id).await, ["register", "renew"]);
    assert_eq!(
        row(&raw, id).await.rights_end,
        Some(secs(t + Duration::days(21)))
    );

    let t4 = t + Duration::minutes(4);
    let last = store
        .return_license(id, Client::default(), at(t4))
        .await
        .unwrap();
    assert_eq!(last.record.status, StoredStatus::Returned);
    assert_eq!(last.record.rights.end, Some(at(t4)));
    assert_eq!(last.record.ended_at, Some(at(t4)));
    assert_eq!(last.record.updated, Some(at(t4)));
    assert_eq!(last.record.version, 5);
    let types: Vec<EventType> = last.events.iter().map(|e| e.event_type).collect();
    assert_eq!(
        types,
        [EventType::Register, EventType::Renew, EventType::Return]
    );

    assert_eq!(store.license_state(id).await.unwrap(), Some(last));
    let stored = row(&raw, id).await;
    assert_eq!(
        stored,
        Row {
            status: "returned".to_owned(),
            version: 5,
            rights_end: Some(secs(t4)),
            ended_at: Some(secs(t4)),
            updated: Some(secs(t4)),
            status_updated: secs(t4),
            max_end: Some(secs(t + Duration::days(40))),
        }
    );
    assert_eq!(event_types(&raw, id).await, ["register", "renew", "return"]);
    raw.close().await;
}

async fn expired_while_stored_active(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    let id = &record.id;
    register(&store, id, "device-1", t).await.unwrap();
    let raw = db.raw().await;
    set_end(&raw, id, t - Duration::days(1)).await;
    let before = row(&raw, id).await;
    assert_eq!((before.status.as_str(), before.version), ("active", 2));

    let later = t + Duration::minutes(1);
    let refusals = [
        refused(register(&store, id, "device-2", later).await),
        refused(store.renew(id, &RenewRequest::default(), at(later)).await),
        refused(store.return_license(id, Client::default(), at(later)).await),
        refused(store.revoke(id, at(later)).await),
        refused(store.cancel(id, at(later)).await),
    ];
    assert_eq!(
        refusals,
        [
            Refusal::Interaction(LsdProblem::Registration),
            Refusal::Interaction(LsdProblem::Renew),
            Refusal::Interaction(LsdProblem::ReturnExpired),
            Refusal::Conflict,
            Refusal::Conflict,
        ]
    );
    assert_eq!(row(&raw, id).await, before);
    assert_eq!(event_types(&raw, id).await, ["register"]);
    assert_eq!(device_count(&raw, id).await, 1);
    raw.close().await;
}

async fn admin_actions(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let t1 = t + Duration::minutes(1);
    let t2 = t + Duration::minutes(2);
    let raw = db.raw().await;

    let ready = issue_loan(&store, t).await;
    let state = store.revoke(&ready.id, at(t1)).await.unwrap();
    assert_eq!(state.record.status, StoredStatus::Cancelled);
    assert_eq!(event_types(&raw, &ready.id).await, ["cancel"]);

    let active = issue_loan(&store, t).await;
    register(&store, &active.id, "device-1", t).await.unwrap();
    let state = store.revoke(&active.id, at(t1)).await.unwrap();
    assert_eq!(state.record.status, StoredStatus::Revoked);
    assert_eq!(state.record.rights.end, Some(at(t1)));
    assert_eq!(event_types(&raw, &active.id).await, ["register", "revoke"]);
    let revoked = row(&raw, &active.id).await;
    assert_eq!(revoked.rights_end, Some(secs(t1)));
    assert_eq!(revoked.status, "revoked");

    let again = store.revoke(&active.id, at(t2)).await.unwrap();
    assert_eq!(again.record.version, state.record.version);
    assert_eq!(again.events.len(), 2);
    assert_eq!(row(&raw, &active.id).await, revoked);

    let other = issue_loan(&store, t).await;
    register(&store, &other.id, "device-1", t).await.unwrap();
    assert_eq!(
        refused(store.cancel(&other.id, at(t1)).await),
        Refusal::Conflict
    );

    let purchase = issue_purchase(&store, t).await;
    register(&store, &purchase.id, "device-1", t).await.unwrap();
    let state = store.revoke(&purchase.id, at(t1)).await.unwrap();
    assert_eq!(state.record.status, StoredStatus::Revoked);
    assert_eq!(state.record.rights.end, Some(at(t1)));
    assert_eq!(row(&raw, &purchase.id).await.rights_end, Some(secs(t1)));

    let loan = issue_loan(&store, t).await;
    let beyond = t + Duration::days(60);
    let request = RenewRequest {
        end: Some(at(beyond)),
        client: Client::default(),
        beyond_maximum: true,
    };
    let state = store.renew(&loan.id, &request, at(t1)).await.unwrap();
    assert_eq!(state.record.rights.end, Some(at(beyond)));
    let LicenseKind::Loan(terms) = state.record.kind else {
        panic!("a loan");
    };
    assert_eq!(terms.max_end, at(beyond));
    let stored = row(&raw, &loan.id).await;
    assert_eq!(stored.max_end, Some(secs(beyond)));
    assert_eq!(stored.rights_end, Some(secs(beyond)));
    raw.close().await;
}

async fn refusals_write_nothing(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let t1 = t + Duration::minutes(1);
    let t2 = t + Duration::minutes(2);
    let raw = db.raw().await;

    let purchase = issue_purchase(&store, t).await;
    let before = row(&raw, &purchase.id).await;
    assert_eq!(
        refused(
            store
                .renew(&purchase.id, &RenewRequest::default(), at(t1))
                .await
        ),
        Refusal::Interaction(LsdProblem::Renew)
    );
    assert_eq!(row(&raw, &purchase.id).await, before);
    assert!(event_types(&raw, &purchase.id).await.is_empty());

    let returned = issue_loan(&store, t).await;
    register(&store, &returned.id, "device-1", t).await.unwrap();
    store
        .return_license(&returned.id, Client::default(), at(t1))
        .await
        .unwrap();
    let before = row(&raw, &returned.id).await;
    assert_eq!(
        refused(
            store
                .return_license(&returned.id, Client::default(), at(t2))
                .await
        ),
        Refusal::Interaction(LsdProblem::ReturnAlready)
    );
    assert_eq!(row(&raw, &returned.id).await, before);
    assert_eq!(
        event_types(&raw, &returned.id).await,
        ["register", "return"]
    );

    let capped = issue_loan(&store, t).await;
    let one = Policy { max_devices: 1 };
    store
        .register(&capped.id, cv("device-1"), cv("one"), one, at(t))
        .await
        .unwrap();
    let before = row(&raw, &capped.id).await;
    assert_eq!(
        refused(
            store
                .register(&capped.id, cv("device-2"), cv("two"), one, at(t1))
                .await
        ),
        Refusal::Interaction(LsdProblem::Registration)
    );
    assert_eq!(row(&raw, &capped.id).await, before);
    assert_eq!(event_types(&raw, &capped.id).await, ["register"]);
    assert_eq!(device_count(&raw, &capped.id).await, 1);
    raw.close().await;
}

async fn unknown_licence(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = at(now());
    issue_loan(&store, now()).await;
    let id = LicenseId::generate().unwrap();
    let results = [
        store
            .register(&id, cv("device-1"), cv("name"), POLICY, t)
            .await,
        store.renew(&id, &RenewRequest::default(), t).await,
        store.return_license(&id, Client::default(), t).await,
        store.revoke(&id, t).await,
        store.cancel(&id, t).await,
    ];
    for result in results {
        assert!(
            matches!(result, Err(StoreError::LicenseNotFound)),
            "{result:?}"
        );
    }
    assert_eq!(store.license_state(&id).await.unwrap(), None);
    let counts = db.row_counts().await;
    assert!(counts.contains(&("devices", 0)));
    assert!(counts.contains(&("events", 0)));
}

async fn debug_redacts(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    let state = store
        .register(
            &record.id,
            cv("device-secret-id"),
            cv("Device Secret Name"),
            POLICY,
            at(t),
        )
        .await
        .unwrap();
    let debug = format!("{state:?}");
    for secret in [
        record.id.as_str(),
        "device-secret-id",
        "Device Secret Name",
        "user-1",
        EMAIL,
        NAME,
    ] {
        assert!(!debug.contains(secret), "{debug}");
    }
    assert!(debug.contains("events: 1"), "{debug}");
    assert!(debug.contains("devices: 1"), "{debug}");
}

on_both_engines!(
    lifecycle_rows,
    expired_while_stored_active,
    admin_actions,
    refusals_write_nothing,
    unknown_licence,
    debug_redacts,
);

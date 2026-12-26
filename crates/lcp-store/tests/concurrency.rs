//! Concurrent transitions on one licence: every task runs over a clone of the store, all spawned
//! before any is awaited, and only what holds in every interleaving is asserted.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::licensing::issue_loan;
use common::{RawDb, TestDb, at, now, on_both_engines};
use lcp_license::lifecycle::{Client, ClientValue, Policy, Refusal};
use lcp_license::record::{LicenseId, StoredStatus};
use lcp_license::transition::RenewRequest;
use lcp_protocol::problem::LsdProblem;
use lcp_protocol::status::EventType;
use lcp_store::error::StoreError;
use lcp_store::store::{Engine, Store};
use lcp_store::transition::LicenseState;
use time::{Duration, OffsetDateTime};
use tokio::task::JoinHandle;

const POLICY: Policy = Policy { max_devices: 3 };

const DEVICE_COUNT: &str = "SELECT count(*) FROM devices WHERE license_id = $1";
const EVENT_TYPES: &str = "SELECT event_type FROM events WHERE license_id = $1 ORDER BY id";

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

fn cv(value: &str) -> ClientValue {
    ClientValue::new(value).unwrap()
}

type Outcome = Result<LicenseState, StoreError>;

fn spawn_register(
    store: &Store,
    id: &LicenseId,
    device: String,
    t: OffsetDateTime,
) -> JoinHandle<Outcome> {
    let store = store.clone();
    let id = id.clone();
    tokio::spawn(async move {
        store
            .register(&id, cv(&device), cv("tablet"), POLICY, at(t))
            .await
    })
}

fn spawn_renew(store: &Store, id: &LicenseId, t: OffsetDateTime) -> JoinHandle<Outcome> {
    let store = store.clone();
    let id = id.clone();
    tokio::spawn(async move { store.renew(&id, &RenewRequest::default(), at(t)).await })
}

fn spawn_return(store: &Store, id: &LicenseId, t: OffsetDateTime) -> JoinHandle<Outcome> {
    let store = store.clone();
    let id = id.clone();
    tokio::spawn(async move { store.return_license(&id, Client::default(), at(t)).await })
}

async fn join(tasks: Vec<JoinHandle<Outcome>>) -> Vec<Outcome> {
    let mut outcomes = Vec::new();
    for task in tasks {
        outcomes.push(task.await.unwrap());
    }
    outcomes
}

fn successes(outcomes: &[Outcome]) -> usize {
    outcomes.iter().filter(|o| o.is_ok()).count()
}

fn assert_refused_or_ok(outcomes: &[Outcome], expected: Refusal) {
    for outcome in outcomes {
        match outcome {
            Ok(_) => {}
            Err(StoreError::Refused(refusal)) => assert_eq!(*refusal, expected),
            Err(other) => panic!("unexpected error {other:?}"),
        }
    }
}

async fn state(store: &Store, id: &LicenseId) -> LicenseState {
    store.license_state(id).await.unwrap().unwrap()
}

async fn registrations_respect_the_cap(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    let tasks = (0..10)
        .map(|n| spawn_register(&store, &record.id, format!("device-{n}"), t))
        .collect();
    let outcomes = join(tasks).await;
    assert_eq!(successes(&outcomes), 3);
    assert_refused_or_ok(&outcomes, Refusal::Interaction(LsdProblem::Registration));

    let raw = db.raw().await;
    assert_eq!(device_count(&raw, &record.id).await, 3);
    assert_eq!(
        event_types(&raw, &record.id).await,
        ["register", "register", "register"]
    );
    raw.close().await;
    let state = state(&store, &record.id).await;
    assert_eq!(state.record.version, 4);
    assert_eq!(state.record.status, StoredStatus::Active);
    assert_eq!(state.devices.len(), 3);
}

async fn one_device_twice(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    let tasks = (0..8)
        .map(|_| spawn_register(&store, &record.id, "device-1".to_owned(), t))
        .collect();
    let outcomes = join(tasks).await;
    assert_eq!(successes(&outcomes), 8, "{outcomes:?}");

    let raw = db.raw().await;
    assert_eq!(device_count(&raw, &record.id).await, 1);
    assert_eq!(event_types(&raw, &record.id).await, ["register"]);
    raw.close().await;
    assert_eq!(state(&store, &record.id).await.record.version, 9);
}

async fn renewals_stop_at_the_maximum(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    let tasks = (0..8).map(|_| spawn_renew(&store, &record.id, t)).collect();
    let outcomes = join(tasks).await;
    assert_eq!(successes(&outcomes), 4);
    assert_refused_or_ok(&outcomes, Refusal::Interaction(LsdProblem::Renew));

    let state = state(&store, &record.id).await;
    assert_eq!(state.record.rights.end, Some(at(t + Duration::days(40))));
    assert_eq!(state.record.version, 5);
    let raw = db.raw().await;
    assert_eq!(event_types(&raw, &record.id).await, ["renew"; 4]);
    raw.close().await;
}

async fn return_against_renewals(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    let registered = spawn_register(&store, &record.id, "device-1".to_owned(), t)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(registered.record.version, 2);

    let t1 = t + Duration::minutes(1);
    let mut tasks = vec![spawn_return(&store, &record.id, t1)];
    tasks.extend((0..6).map(|_| spawn_renew(&store, &record.id, t1)));
    let outcomes = join(tasks).await;
    assert!(outcomes[0].is_ok(), "{:?}", outcomes[0]);
    assert_refused_or_ok(&outcomes[1..], Refusal::Interaction(LsdProblem::Renew));
    let renewed = successes(&outcomes[1..]);

    let state = state(&store, &record.id).await;
    assert_eq!(state.record.status, StoredStatus::Returned);
    assert_eq!(state.record.rights.end, state.record.ended_at);
    assert_eq!(
        state.record.version,
        2 + 1 + u64::try_from(renewed).unwrap()
    );
    let types: Vec<EventType> = state.events.iter().map(|e| e.event_type).collect();
    let returns: Vec<usize> = types
        .iter()
        .enumerate()
        .filter(|(_, t)| **t == EventType::Return)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(returns.len(), 1);
    let renew_positions: Vec<usize> = types
        .iter()
        .enumerate()
        .filter(|(_, t)| **t == EventType::Renew)
        .map(|(i, _)| i)
        .collect();
    assert_eq!(renew_positions.len(), renewed);
    assert!(renew_positions.iter().all(|p| *p < returns[0]), "{types:?}");
    assert_eq!(types[0], EventType::Register);
    assert_eq!(types.len(), 2 + renewed);
}

async fn reads_are_one_state(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    spawn_register(&store, &record.id, "device-1".to_owned(), t)
        .await
        .unwrap()
        .unwrap();

    let returning = spawn_return(&store, &record.id, t + Duration::minutes(1));
    let reads: Vec<_> = (0..20)
        .map(|_| {
            let store = store.clone();
            let id = record.id.clone();
            tokio::spawn(async move { store.license_state(&id).await })
        })
        .collect();
    returning.await.unwrap().unwrap();
    for read in reads {
        let state = read.await.unwrap().unwrap().unwrap();
        match state.record.status {
            StoredStatus::Active => {
                assert_eq!(state.events.len(), 1);
                assert_eq!(state.record.version, 2);
            }
            StoredStatus::Returned => {
                assert_eq!(state.events.len(), 2);
                assert_eq!(state.events[1].event_type, EventType::Return);
                assert_eq!(state.record.version, 3);
            }
            other => panic!("a mixed or unexpected state: {other:?}"),
        }
        assert_eq!(state.devices.len(), 1);
    }
}

async fn revoke_against_registrations(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    let t1 = t + Duration::minutes(1);

    let revoking = {
        let store = store.clone();
        let id = record.id.clone();
        tokio::spawn(async move { store.revoke(&id, at(t1)).await })
    };
    let tasks = (0..5)
        .map(|n| spawn_register(&store, &record.id, format!("device-{n}"), t1))
        .collect();
    let outcomes = join(tasks).await;
    revoking.await.unwrap().unwrap();
    assert_refused_or_ok(&outcomes, Refusal::Interaction(LsdProblem::Registration));

    let state = state(&store, &record.id).await;
    let types: Vec<EventType> = state.events.iter().map(|e| e.event_type).collect();
    let ends: Vec<usize> = types
        .iter()
        .enumerate()
        .filter(|(_, t)| matches!(t, EventType::Cancel | EventType::Revoke))
        .map(|(i, _)| i)
        .collect();
    assert_eq!(ends.len(), 1, "{types:?}");
    match state.record.status {
        StoredStatus::Cancelled => {
            assert!(state.devices.is_empty());
            assert_eq!(types, [EventType::Cancel]);
        }
        StoredStatus::Revoked => {
            assert!(!state.devices.is_empty());
            assert_eq!(types.last(), Some(&EventType::Revoke));
            assert_eq!(types.len(), state.devices.len() + 1);
            assert!(
                types[..types.len() - 1]
                    .iter()
                    .all(|t| *t == EventType::Register)
            );
        }
        other => panic!("unexpected status {other:?}"),
    }
    assert_eq!(successes(&outcomes), state.devices.len());
}

on_both_engines!(
    registrations_respect_the_cap,
    one_device_twice,
    renewals_stop_at_the_maximum,
    return_against_renewals,
    reads_are_one_state,
    revoke_against_registrations,
);

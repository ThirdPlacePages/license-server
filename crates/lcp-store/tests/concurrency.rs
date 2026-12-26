//! Concurrent transitions, purges and erasures on one licence: every task runs over a clone of the
//! store, and only what holds in every interleaving is asserted. A test holds the licence row's lock
//! (PostgreSQL) or the write lock (SQLite) while it spawns the tasks, and on PostgreSQL waits until
//! every task waits on a lock, so the tasks overlap; the lock wait itself is bounded by the store's
//! lock timeout.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use std::time::Instant;

use common::licensing::issue_loan;
use common::{RawDb, TestDb, at, now, on_both_engines};
use lcp_license::lifecycle::{Client, ClientValue, Policy, Refusal};
use lcp_license::record::UserRecord;
use lcp_license::record::{LicenseId, StoredStatus};
use lcp_license::transition::RenewRequest;
use lcp_protocol::problem::LsdProblem;
use lcp_protocol::status::EventType;
use lcp_store::error::{DatabaseFailure, StoreError};
use lcp_store::options::StoreOptions;
use lcp_store::privacy::PurgeReport;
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

const LOCK_ROW: &str = "SELECT id FROM licenses WHERE id = $1 FOR UPDATE";
const LOCK_WAITERS: &str = "SELECT count(*) FROM pg_stat_activity \
    WHERE datname = current_database() AND wait_event_type = 'Lock'";

/// A lock held past the store: the licence row's on PostgreSQL, the write lock on SQLite.
enum Hold {
    Postgres(RawDb, sqlx::Transaction<'static, sqlx::Postgres>),
    Sqlite(RawDb, sqlx::Transaction<'static, sqlx::Sqlite>),
}

impl Hold {
    async fn take(db: &TestDb, id: &LicenseId) -> Self {
        match db.raw().await {
            RawDb::Postgres(pool) => {
                let mut tx = pool.begin().await.unwrap();
                sqlx::query(LOCK_ROW)
                    .bind(id.as_str())
                    .fetch_one(&mut *tx)
                    .await
                    .unwrap();
                Self::Postgres(RawDb::Postgres(pool), tx)
            }
            RawDb::Sqlite(pool) => {
                let tx = pool.begin_with("BEGIN IMMEDIATE").await.unwrap();
                Self::Sqlite(RawDb::Sqlite(pool), tx)
            }
        }
    }

    /// Waits until `tasks` statements wait on a lock (PostgreSQL), or long enough for the tasks
    /// to reach the write lock (SQLite).
    async fn wait_for(&self, tasks: usize) {
        match self {
            Self::Postgres(RawDb::Postgres(pool), _) => {
                let expected = i64::try_from(tasks).unwrap();
                let deadline = Instant::now() + std::time::Duration::from_secs(30);
                loop {
                    let waiting: i64 = sqlx::query_scalar(LOCK_WAITERS)
                        .fetch_one(pool)
                        .await
                        .unwrap();
                    if waiting >= expected {
                        return;
                    }
                    assert!(
                        Instant::now() < deadline,
                        "{waiting} of {expected} tasks wait on a lock"
                    );
                    tokio::time::sleep(std::time::Duration::from_millis(10)).await;
                }
            }
            _ => tokio::time::sleep(std::time::Duration::from_millis(300)).await,
        }
    }

    async fn release(self) {
        match self {
            Self::Postgres(raw, tx) => {
                tx.commit().await.unwrap();
                raw.close().await;
            }
            Self::Sqlite(raw, tx) => {
                tx.commit().await.unwrap();
                raw.close().await;
            }
        }
    }
}

/// Spawns `tasks` while the licence's lock is held, releases it once they all wait, and joins
/// them.
async fn overlapping<T: Send + 'static>(
    db: &TestDb,
    id: &LicenseId,
    tasks: impl FnOnce() -> Vec<JoinHandle<T>>,
) -> Vec<T> {
    let hold = Hold::take(db, id).await;
    let tasks = tasks();
    hold.wait_for(tasks.len()).await;
    hold.release().await;
    let mut outcomes = Vec::new();
    for task in tasks {
        outcomes.push(task.await.unwrap());
    }
    outcomes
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
    let outcomes = overlapping(&db, &record.id, || {
        (0..10)
            .map(|n| spawn_register(&store, &record.id, format!("device-{n}"), t))
            .collect()
    })
    .await;
    assert_eq!(successes(&outcomes), 3, "{outcomes:?}");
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
    let outcomes = overlapping(&db, &record.id, || {
        (0..8)
            .map(|_| spawn_register(&store, &record.id, "device-1".to_owned(), t))
            .collect()
    })
    .await;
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
    let outcomes = overlapping(&db, &record.id, || {
        (0..8).map(|_| spawn_renew(&store, &record.id, t)).collect()
    })
    .await;
    assert_eq!(successes(&outcomes), 4, "{outcomes:?}");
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
    let outcomes = overlapping(&db, &record.id, || {
        let mut tasks = vec![spawn_return(&store, &record.id, t1)];
        tasks.extend((0..6).map(|_| spawn_renew(&store, &record.id, t1)));
        tasks
    })
    .await;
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

    let mut outcomes = overlapping(&db, &record.id, || {
        let revoking = {
            let store = store.clone();
            let id = record.id.clone();
            tokio::spawn(async move { store.revoke(&id, at(t1)).await })
        };
        let mut tasks = vec![revoking];
        tasks.extend((0..5).map(|n| spawn_register(&store, &record.id, format!("device-{n}"), t1)));
        tasks
    })
    .await;
    outcomes.remove(0).unwrap();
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

async fn store_with_lock_timeout(db: &TestDb, millis: u64) -> Store {
    let options = StoreOptions {
        lock_timeout: std::time::Duration::from_millis(millis),
        ..db.options()
    };
    Store::open(&options, db.keys()).await.unwrap()
}

fn is_lock_timeout(error: &StoreError) -> bool {
    matches!(
        error,
        StoreError::Database {
            kind: DatabaseFailure::Timeout,
            code: Some(_)
        }
    )
}

async fn lock_waits_time_out(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = store_with_lock_timeout(&db, 200).await;
    let t = now();
    let record = issue_loan(&store, t).await;

    let hold = Hold::take(&db, &record.id).await;
    let started = Instant::now();
    let waited = tokio::time::timeout(
        std::time::Duration::from_secs(20),
        store.register(&record.id, cv("device-1"), cv("tablet"), POLICY, at(t)),
    )
    .await
    .expect("the lock wait is bounded");
    let error = waited.unwrap_err();
    assert!(is_lock_timeout(&error), "{error:?}");
    assert!(started.elapsed() >= std::time::Duration::from_millis(150));
    let purged = store.purge_device_data(Duration::ZERO, at(t)).await;
    if engine == Engine::Sqlite {
        assert!(is_lock_timeout(&purged.unwrap_err()));
    }
    hold.release().await;

    let state = store
        .register(&record.id, cv("device-1"), cv("tablet"), POLICY, at(t))
        .await
        .unwrap();
    assert_eq!(state.record.version, 2);
    assert_eq!(state.devices.len(), 1);
    store.close().await;
}

async fn purge_beside_transitions(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let ended = issue_loan(&store, t - Duration::days(50)).await;
    spawn_register(
        &store,
        &ended.id,
        "device-old".to_owned(),
        t - Duration::days(49),
    )
    .await
    .unwrap()
    .unwrap();
    store
        .return_license(&ended.id, Client::default(), at(t - Duration::days(40)))
        .await
        .unwrap();
    let before = state(&store, &ended.id).await;
    assert_eq!(before.record.version, 3);

    let mut outcomes = overlapping(&db, &ended.id, || {
        let purging = {
            let store = store.clone();
            tokio::spawn(async move {
                store
                    .purge_device_data(Duration::days(30), at(t))
                    .await
                    .map(|report| (report, None))
            })
        };
        let mut tasks = vec![purging];
        for n in 0..3 {
            let task = spawn_register(&store, &ended.id, format!("device-{n}"), t);
            tasks.push(tokio::spawn(async move {
                task.await
                    .unwrap()
                    .map(|s| (PurgeReport::default(), Some(s)))
            }));
            let task = spawn_return(&store, &ended.id, t);
            tasks.push(tokio::spawn(async move {
                task.await
                    .unwrap()
                    .map(|s| (PurgeReport::default(), Some(s)))
            }));
        }
        tasks
    })
    .await;
    let (report, _) = outcomes.remove(0).unwrap();
    assert_eq!(
        (report.licences, report.devices, report.events),
        (1, 1, 2),
        "{report:?}"
    );
    for (index, outcome) in outcomes.iter().enumerate() {
        let expected = if index % 2 == 0 {
            Refusal::Interaction(LsdProblem::Registration)
        } else {
            Refusal::Interaction(LsdProblem::ReturnAlready)
        };
        match outcome {
            Err(StoreError::Refused(refusal)) => assert_eq!(*refusal, expected),
            other => panic!("unexpected outcome {other:?}"),
        }
    }
    let after = state(&store, &ended.id).await;
    assert!(after.events.is_empty() && after.devices.is_empty());
    assert_eq!(after.record.version, 4);
    assert_eq!(after.record.status, StoredStatus::Returned);
}

async fn erasure_beside_transitions(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    spawn_register(&store, &record.id, "device-erased".to_owned(), t)
        .await
        .unwrap()
        .unwrap();

    let mut outcomes = overlapping(&db, &record.id, || {
        let erasing = {
            let store = store.clone();
            tokio::spawn(async move {
                store
                    .erase_user("user-1", at(t))
                    .await
                    .map(|r| (Some(r), None))
            })
        };
        let mut tasks = vec![erasing];
        for n in 0..2 {
            let task = spawn_register(&store, &record.id, format!("device-{n}"), t);
            tasks.push(tokio::spawn(async move {
                task.await.unwrap().map(|s| (None, Some(s)))
            }));
            let task = spawn_renew(&store, &record.id, t);
            tasks.push(tokio::spawn(async move {
                task.await.unwrap().map(|s| (None, Some(s)))
            }));
        }
        tasks
    })
    .await;
    let (report, _) = outcomes.remove(0).unwrap();
    assert_eq!(report.unwrap().licences, 1);
    for outcome in &outcomes {
        assert!(outcome.is_ok(), "{outcome:?}");
    }

    let after = state(&store, &record.id).await;
    assert_eq!(after.record.user, UserRecord::default());
    for material in &after.record.materials {
        assert!(material.email.is_none() && material.name.is_none());
    }
    assert_eq!(after.record.version, 2 + 1 + 4);
    assert!(
        after
            .devices
            .iter()
            .all(|d| d.id.as_str() != "device-erased")
    );
    let registered = after
        .events
        .iter()
        .filter(|e| e.event_type == EventType::Register)
        .count();
    assert_eq!(registered, after.devices.len());
    assert!(after.events.len() <= 4, "{:?}", after.events.len());
    assert_eq!(
        after.record.rights.end,
        Some(at(t + Duration::days(14 + 2 * 7)))
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn postgres_purged_licence_is_not_locked_again() {
    let db = TestDb::new(Engine::Postgres).await;
    let store = store_with_lock_timeout(&db, 200).await;
    let t = now();
    let ended = issue_loan(&store, t - Duration::days(50)).await;
    spawn_register(
        &store,
        &ended.id,
        "device-old".to_owned(),
        t - Duration::days(49),
    )
    .await
    .unwrap()
    .unwrap();
    store
        .revoke(&ended.id, at(t - Duration::days(40)))
        .await
        .unwrap();
    let first = store
        .purge_device_data(Duration::days(30), at(t))
        .await
        .unwrap();
    assert_eq!(first.licences, 1);

    let hold = Hold::take(&db, &ended.id).await;
    let second = store.purge_device_data(Duration::days(30), at(t)).await;
    hold.release().await;
    assert_eq!(second.unwrap(), PurgeReport::default());
    store.close().await;
}

on_both_engines!(
    lock_waits_time_out,
    purge_beside_transitions,
    erasure_beside_transitions,
    registrations_respect_the_cap,
    one_device_twice,
    renewals_stop_at_the_maximum,
    return_against_renewals,
    reads_are_one_state,
    revoke_against_registrations,
);

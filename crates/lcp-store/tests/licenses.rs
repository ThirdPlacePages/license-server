//! Licences: Issue with the repeated reference, reads, the material sealed at rest, and the same
//! licence bytes after the store is reopened.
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
    self, EMAIL, NAME, SECOND_PROFILE, TEXT_HINT, add_publication, basic_profiles, credential,
    issue_loan, issue_purchase, license_schema, loan_request, schema_valid, settings, two_profiles,
    user_key,
};
use common::{RawDb, TestDb, at, contains, forms, now, on_both_engines};
use lcp_crypto::profile::BASIC_PROFILE_URI;
use lcp_license::issue::{IssueError, IssueRequest, IssueSettings, UserField};
use lcp_license::record::{FieldState, LicenseId, LicenseRecord};
use lcp_license::render::render_license;
use lcp_store::error::StoreError;
use lcp_store::license::Issued;
use lcp_store::store::{Engine, Store};
use time::{Duration, OffsetDateTime};

const UNKNOWN_ID: &str = "00000000-0000-4000-8000-000000000000";

async fn issue_with(
    store: &Store,
    request: IssueRequest,
    settings: &IssueSettings,
    now: OffsetDateTime,
) -> Result<Issued, StoreError> {
    store
        .issue_license(request, &user_key(), &basic_profiles(), settings, at(now))
        .await
}

async fn issue(
    store: &Store,
    request: IssueRequest,
    now: OffsetDateTime,
) -> Result<Issued, StoreError> {
    issue_with(store, request, &settings(), now).await
}

async fn count(db: &TestDb, table: &str) -> i64 {
    db.row_counts()
        .await
        .into_iter()
        .find(|(t, _)| *t == table)
        .unwrap()
        .1
}

const STATUS_AND_VERSION: &str = "SELECT status, version FROM licenses WHERE id = $1";
const CERTIFICATE: &str = "SELECT certificate_sha256, version FROM licenses WHERE id = $1";
const BY_REFERENCE: &str = "SELECT count(*) FROM licenses WHERE reference = $1";
const MATERIAL_ROWS: &str = "SELECT count(*) FROM license_material WHERE license_id = $1";
const SEALED: &str = "SELECT kek_id, nonce, sealed FROM license_material WHERE license_id = $1";
const MOVE: &str =
    "UPDATE license_material SET kek_id = $1, nonce = $2, sealed = $3 WHERE license_id = $4";

async fn status_and_version(raw: &RawDb, id: &str) -> (String, i64) {
    match raw {
        RawDb::Postgres(pool) => {
            sqlx::query_as(STATUS_AND_VERSION)
                .bind(id)
                .fetch_one(pool)
                .await
        }
        RawDb::Sqlite(pool) => {
            sqlx::query_as(STATUS_AND_VERSION)
                .bind(id)
                .fetch_one(pool)
                .await
        }
    }
    .unwrap()
}

async fn certificate(raw: &RawDb, id: &str) -> (Option<Vec<u8>>, i64) {
    match raw {
        RawDb::Postgres(pool) => sqlx::query_as(CERTIFICATE).bind(id).fetch_one(pool).await,
        RawDb::Sqlite(pool) => sqlx::query_as(CERTIFICATE).bind(id).fetch_one(pool).await,
    }
    .unwrap()
}

async fn count_where(raw: &RawDb, sql: &'static str, value: &str) -> i64 {
    match raw {
        RawDb::Postgres(pool) => sqlx::query_scalar(sql).bind(value).fetch_one(pool).await,
        RawDb::Sqlite(pool) => sqlx::query_scalar(sql).bind(value).fetch_one(pool).await,
    }
    .unwrap()
}

async fn move_material(raw: &RawDb, from: &str, to: &str) {
    let (kek_id, nonce, sealed): (String, Vec<u8>, Vec<u8>) = match raw {
        RawDb::Postgres(pool) => sqlx::query_as(SEALED).bind(from).fetch_one(pool).await,
        RawDb::Sqlite(pool) => sqlx::query_as(SEALED).bind(from).fetch_one(pool).await,
    }
    .unwrap();
    let changed = match raw {
        RawDb::Postgres(pool) => sqlx::query(MOVE)
            .bind(kek_id)
            .bind(nonce)
            .bind(sealed)
            .bind(to)
            .execute(pool)
            .await
            .map(|r| r.rows_affected()),
        RawDb::Sqlite(pool) => sqlx::query(MOVE)
            .bind(kek_id)
            .bind(nonce)
            .bind(sealed)
            .bind(to)
            .execute(pool)
            .await
            .map(|r| r.rows_affected()),
    }
    .unwrap();
    assert_eq!(changed, 1);
}

fn new(issued: Issued) -> LicenseRecord {
    match issued {
        Issued::New(record) => record,
        other => panic!("expected a new licence: {other:?}"),
    }
}

fn existing(issued: Issued) -> LicenseRecord {
    match issued {
        Issued::Existing(record) => record,
        other => panic!("expected the existing licence: {other:?}"),
    }
}

async fn issue_and_read(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;

    let issued = issue(
        &store,
        loan_request(&publication, Some("order-1"), "user-1", t),
        t,
    )
    .await
    .unwrap();
    assert_eq!(issued.record(), &issued.clone().into_record());
    let record = new(issued);
    assert_eq!(record.publication_id, publication.id);
    assert_eq!(record.reference.as_deref(), Some("order-1"));
    assert_eq!(record.version, 1);

    assert_eq!(
        store.license(&record.id).await.unwrap(),
        Some(record.clone())
    );
    assert_eq!(
        store.license_by_reference("order-1").await.unwrap(),
        Some(record.clone())
    );
    assert_eq!(
        store
            .license(&LicenseId::parse(UNKNOWN_ID).unwrap())
            .await
            .unwrap(),
        None
    );
    assert_eq!(store.license_by_reference("order-2").await.unwrap(), None);
    store.close().await;

    let raw = db.raw().await;
    assert_eq!(
        status_and_version(&raw, record.id.as_str()).await,
        ("ready".to_owned(), 1)
    );
    assert_eq!(
        count_where(&raw, MATERIAL_ROWS, record.id.as_str()).await,
        1
    );
    raw.close().await;
}

async fn reopen_renders_the_same_licence(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now() - Duration::days(3);

    let loan = issue_loan(&store, t).await;
    let purchase = issue_purchase(&store, t).await;
    let publication = add_publication(&store, t).await;
    let mut request = loan_request(&publication, None, "user-2", t);
    request.user.name = Some(UserField::clear(NAME));
    let clear_name = new(issue(&store, request, t).await.unwrap());
    assert_eq!(
        clear_name.user.name,
        Some(FieldState::Clear(NAME.to_owned()))
    );

    let records = [loan, purchase, clear_name];
    let schema = license_schema();
    let mut before = Vec::new();
    for record in &records {
        let rendered = render_license(
            record,
            record.default_profile().unwrap(),
            std::slice::from_ref(credential()),
        )
        .unwrap();
        assert!(schema_valid(&schema, &rendered.bytes));
        before.push(rendered.bytes);
    }
    store.close().await;

    let reopened = db.open().await;
    for (record, bytes) in records.iter().zip(&before) {
        let read = reopened.license(&record.id).await.unwrap().unwrap();
        assert_eq!(&read, record);
        let rendered = render_license(
            &read,
            read.default_profile().unwrap(),
            std::slice::from_ref(credential()),
        )
        .unwrap();
        assert_eq!(&rendered.bytes, bytes);
    }
    reopened.close().await;
}

async fn repeated_reference(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    let other = add_publication(&store, t).await;

    let first = new(issue(
        &store,
        loan_request(&publication, Some("order-7"), "user-1", t),
        t,
    )
    .await
    .unwrap());
    let again = existing(
        issue(
            &store,
            loan_request(
                &publication,
                Some("order-7"),
                "user-1",
                t + Duration::seconds(5),
            ),
            t + Duration::seconds(5),
        )
        .await
        .unwrap(),
    );
    assert_eq!(again, first);

    assert!(matches!(
        issue(
            &store,
            loan_request(&publication, Some("order-7"), "user-2", t),
            t
        )
        .await,
        Err(StoreError::ReferenceConflict)
    ));
    assert!(matches!(
        issue(
            &store,
            loan_request(&other, Some("order-7"), "user-1", t),
            t
        )
        .await,
        Err(StoreError::ReferenceConflict)
    ));
    assert_eq!(count(&db, "licenses").await, 1);

    let a = new(
        issue(&store, loan_request(&publication, None, "user-1", t), t)
            .await
            .unwrap(),
    );
    let b = new(
        issue(&store, loan_request(&publication, None, "user-1", t), t)
            .await
            .unwrap(),
    );
    assert_ne!(a.id, b.id);
    store.close().await;
    assert_eq!(count(&db, "licenses").await, 3);
}

async fn retry_after_withdrawal(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;

    let first = new(issue(
        &store,
        loan_request(&publication, Some("order-9"), "user-1", t),
        t,
    )
    .await
    .unwrap());
    store
        .withdraw_publication(&publication.id, at(t + Duration::seconds(1)))
        .await
        .unwrap();

    let retried = existing(
        issue(
            &store,
            loan_request(&publication, Some("order-9"), "user-1", t),
            t + Duration::seconds(2),
        )
        .await
        .unwrap(),
    );
    assert_eq!(retried.id, first.id);
    assert!(matches!(
        issue(
            &store,
            loan_request(&publication, Some("order-9"), "user-2", t),
            t
        )
        .await,
        Err(StoreError::ReferenceConflict)
    ));
    assert!(matches!(
        issue(
            &store,
            loan_request(&publication, Some("order-10"), "user-1", t),
            t
        )
        .await,
        Err(StoreError::PublicationWithdrawn)
    ));
    store.close().await;
    assert_eq!(count(&db, "licenses").await, 1);
}

async fn admin_strings_refused(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;

    let bell = loan_request(&publication, Some("order\u{7}"), "user-1", t);
    let long_user = loan_request(&publication, None, &"u".repeat(256), t);
    let mut no_publication = loan_request(&publication, None, "user-1", t);
    no_publication.publication_id = String::new();

    match issue(&store, bell, t).await {
        Err(StoreError::InvalidText { field }) => assert_eq!(field, "reference"),
        other => panic!("{other:?}"),
    }
    match issue(&store, long_user, t).await {
        Err(StoreError::TooLong { field }) => assert_eq!(field, "user.id"),
        other => panic!("{other:?}"),
    }
    match issue(&store, no_publication, t).await {
        Err(StoreError::InvalidText { field }) => assert_eq!(field, "publication_id"),
        other => panic!("{other:?}"),
    }
    assert!(matches!(
        store.license_by_reference("a\nb").await,
        Err(StoreError::InvalidText { field: "reference" })
    ));
    store.close().await;
    assert_eq!(count(&db, "licenses").await, 0);
}

async fn withdrawn_and_unknown(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    store
        .withdraw_publication(&publication.id, at(t))
        .await
        .unwrap();
    assert!(matches!(
        issue(&store, loan_request(&publication, None, "user-1", t), t).await,
        Err(StoreError::PublicationWithdrawn)
    ));

    let mut unknown = loan_request(&publication, None, "user-1", t);
    unknown.publication_id = UNKNOWN_ID.to_owned();
    assert!(matches!(
        issue(&store, unknown, t).await,
        Err(StoreError::PublicationNotFound)
    ));

    let open = add_publication(&store, t).await;
    let mut strict = settings();
    strict.allow_test_profile = false;
    assert!(matches!(
        issue_with(&store, loan_request(&open, None, "user-1", t), &strict, t).await,
        Err(StoreError::Issue(IssueError::TestProfileNotAllowed))
    ));
    store.close().await;
    assert_eq!(count(&db, "licenses").await, 0);
    assert_eq!(count(&db, "license_material").await, 0);
}

async fn concurrent_issues_one_reference(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;

    let request = loan_request(&publication, Some("order-race"), "user-1", t);
    let tasks: Vec<_> = (0..8)
        .map(|_| {
            let store = store.clone();
            let request = request.clone();
            tokio::spawn(async move { issue(&store, request, t).await })
        })
        .collect();
    let mut new_count = 0;
    let mut ids = Vec::new();
    for task in tasks {
        let issued = task.await.unwrap().unwrap();
        if matches!(issued, Issued::New(_)) {
            new_count += 1;
        }
        ids.push(issued.into_record().id);
    }
    assert_eq!(new_count, 1);
    assert!(ids.iter().all(|id| *id == ids[0]));

    let raw = db.raw().await;
    assert_eq!(count_where(&raw, BY_REFERENCE, "order-race").await, 1);
    assert_eq!(count_where(&raw, MATERIAL_ROWS, ids[0].as_str()).await, 1);

    let p2 = add_publication(&store, t).await;
    let p3 = add_publication(&store, t).await;
    let tasks: Vec<_> = [p2, p3]
        .iter()
        .map(|p| {
            let store = store.clone();
            let request = loan_request(p, Some("order-split"), "user-1", t);
            tokio::spawn(async move { issue(&store, request, t).await })
        })
        .collect();
    let mut outcomes = Vec::new();
    for task in tasks {
        outcomes.push(task.await.unwrap());
    }
    assert_eq!(
        outcomes
            .iter()
            .filter(|o| matches!(o, Ok(Issued::New(_))))
            .count(),
        1,
        "{outcomes:?}"
    );
    assert_eq!(
        outcomes
            .iter()
            .filter(|o| matches!(o, Err(StoreError::ReferenceConflict)))
            .count(),
        1,
        "{outcomes:?}"
    );
    assert_eq!(count_where(&raw, BY_REFERENCE, "order-split").await, 1);
    raw.close().await;
    store.close().await;
    assert_eq!(count(&db, "licenses").await, 2);
    assert_eq!(count(&db, "license_material").await, 2);
}

async fn concurrent_issue_and_withdraw(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;

    let issues: Vec<_> = (0..10)
        .map(|_| {
            let store = store.clone();
            let request = loan_request(&publication, None, "user-1", t);
            tokio::spawn(async move { issue(&store, request, t).await })
        })
        .collect();
    let withdraw = {
        let store = store.clone();
        let id = publication.id.clone();
        tokio::spawn(async move { store.withdraw_publication(&id, at(t)).await })
    };
    let mut ids = Vec::new();
    for task in issues {
        match task.await.unwrap() {
            Ok(Issued::New(record)) => ids.push(record.id),
            Err(StoreError::PublicationWithdrawn) => {}
            other => panic!("{other:?}"),
        }
    }
    withdraw.await.unwrap().unwrap();
    for id in &ids {
        assert!(store.license(id).await.unwrap().is_some());
    }
    assert!(matches!(
        issue(&store, loan_request(&publication, None, "user-1", t), t).await,
        Err(StoreError::PublicationWithdrawn)
    ));
    store.close().await;
    assert_eq!(
        count(&db, "licenses").await,
        i64::try_from(ids.len()).unwrap()
    );
}

async fn sealed_at_rest(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let record = issue_loan(&store, t).await;
    store.close().await;

    let contents = db.database_contents().await;
    assert!(contains(&contents, TEXT_HINT.as_bytes()));
    let mut secrets: Vec<Vec<u8>> = vec![
        licensing::user_key_bytes().to_vec(),
        licensing::CONTENT_KEY.to_vec(),
        db.kek_bytes().to_vec(),
        EMAIL.as_bytes().to_vec(),
        NAME.as_bytes().to_vec(),
    ];
    for material in &record.materials {
        secrets.push(material.content_key.clone());
        secrets.push(material.key_check.clone());
        secrets.push(material.email.clone().unwrap());
        secrets.push(material.name.clone().unwrap());
    }
    for secret in &secrets {
        for form in forms(secret) {
            assert!(
                !contains(&contents, &form),
                "{}",
                String::from_utf8_lossy(&form)
            );
        }
    }
}

async fn moved_material_does_not_open(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let first = issue_loan(&store, t).await;
    let second = issue_loan(&store, t).await;

    let raw = db.raw().await;
    move_material(&raw, first.id.as_str(), second.id.as_str()).await;
    raw.close().await;

    assert!(matches!(
        store.license(&second.id).await,
        Err(StoreError::SealedValueDoesNotOpen)
    ));
    assert_eq!(store.license(&first.id).await.unwrap(), Some(first));
    store.close().await;
}

async fn values_out_of_range(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    let mut request = loan_request(&publication, None, "user-1", t);
    request.rights.print = Some(u64::MAX);
    assert!(matches!(
        issue(&store, request, t).await,
        Err(StoreError::Issue(IssueError::ValueOutOfRange { .. }))
    ));
    store.close().await;
    assert_eq!(count(&db, "licenses").await, 0);
}

async fn certificate_fingerprint(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let record = issue_loan(&store, now()).await;
    let rendered = render_license(
        &record,
        record.default_profile().unwrap(),
        std::slice::from_ref(credential()),
    )
    .unwrap();
    store
        .record_certificate(&record.id, rendered.certificate_sha256)
        .await
        .unwrap();
    assert!(matches!(
        store
            .record_certificate(&LicenseId::parse(UNKNOWN_ID).unwrap(), [1; 32])
            .await,
        Err(StoreError::LicenseNotFound)
    ));
    assert_eq!(
        store.license(&record.id).await.unwrap(),
        Some(record.clone())
    );
    store.close().await;

    let raw = db.raw().await;
    assert_eq!(
        certificate(&raw, record.id.as_str()).await,
        (Some(rendered.certificate_sha256.to_vec()), 1)
    );
    raw.close().await;
}

async fn debug_redacts(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    let request = loan_request(&publication, Some("order-secret-ref"), "user-1", t);
    let first = issue(&store, request.clone(), t).await.unwrap();
    let again = issue(&store, request.clone(), t).await.unwrap();
    let record = first.record().clone();

    let mut errors = Vec::new();
    errors.push(
        issue(
            &store,
            loan_request(&publication, Some("order-secret-ref"), "user-2", t),
            t,
        )
        .await
        .unwrap_err(),
    );
    let mut bad = request.clone();
    bad.reference = Some("order-secret-ref\n".to_owned());
    errors.push(issue(&store, bad, t).await.unwrap_err());
    let mut unknown = request.clone();
    unknown.publication_id = UNKNOWN_ID.to_owned();
    errors.push(issue(&store, unknown, t).await.unwrap_err());
    let mut strict = settings();
    strict.allow_test_profile = false;
    let other = add_publication(&store, t).await;
    errors.push(
        issue_with(&store, loan_request(&other, None, "user-1", t), &strict, t)
            .await
            .unwrap_err(),
    );
    errors.push(
        store
            .record_certificate(&LicenseId::parse(UNKNOWN_ID).unwrap(), [0; 32])
            .await
            .unwrap_err(),
    );
    store.withdraw_publication(&other.id, at(t)).await.unwrap();
    errors.push(
        issue(&store, loan_request(&other, None, "user-1", t), t)
            .await
            .unwrap_err(),
    );
    let second = issue_loan(&store, t).await;
    let raw = db.raw().await;
    move_material(&raw, record.id.as_str(), second.id.as_str()).await;
    raw.close().await;
    errors.push(store.license(&second.id).await.unwrap_err());
    store.close().await;

    let mut texts = vec![format!("{first:?}"), format!("{again:?}")];
    for error in &errors {
        texts.push(format!("{error:?}"));
        texts.push(error.to_string());
    }
    let forbidden = [
        record.id.as_str().to_owned(),
        second.id.as_str().to_owned(),
        "user-1".to_owned(),
        "user-2".to_owned(),
        EMAIL.to_owned(),
        NAME.to_owned(),
        "order-secret-ref".to_owned(),
        hex::encode(licensing::CONTENT_KEY),
        hex::encode(licensing::user_key_bytes()),
        TEXT_HINT.to_owned(),
    ];
    for text in &texts {
        for value in &forbidden {
            assert!(!text.contains(value.as_str()), "{text} holds {value}");
        }
    }
}

const PROFILES: &str = "SELECT profile, position FROM license_material \
    WHERE license_id = $1 ORDER BY position";
const SEALED_BY_POSITION: &str = "SELECT kek_id, nonce, sealed FROM license_material \
    WHERE license_id = $1 ORDER BY position";
const SET_SEALED: &str = "UPDATE license_material SET kek_id = $1, nonce = $2, sealed = $3 \
    WHERE license_id = $4 AND position = $5";
const SET_POSITION: &str =
    "UPDATE license_material SET position = $1 WHERE license_id = $2 AND position = $3";

async fn profiles(raw: &RawDb, id: &str) -> Vec<(String, i64)> {
    match raw {
        RawDb::Postgres(pool) => sqlx::query_as(PROFILES).bind(id).fetch_all(pool).await,
        RawDb::Sqlite(pool) => sqlx::query_as(PROFILES).bind(id).fetch_all(pool).await,
    }
    .unwrap()
}

async fn set_position(raw: &RawDb, id: &str, from: i64, to: i64) {
    macro_rules! set {
        ($pool:expr) => {
            sqlx::query(SET_POSITION)
                .bind(to)
                .bind(id)
                .bind(from)
                .execute($pool)
                .await
                .map(|r| r.rows_affected())
        };
    }
    let changed = match raw {
        RawDb::Postgres(pool) => set!(pool),
        RawDb::Sqlite(pool) => set!(pool),
    }
    .unwrap();
    assert_eq!(changed, 1);
}

async fn swap_sealed(raw: &RawDb, id: &str) {
    let rows: Vec<(String, Vec<u8>, Vec<u8>)> = match raw {
        RawDb::Postgres(pool) => {
            sqlx::query_as(SEALED_BY_POSITION)
                .bind(id)
                .fetch_all(pool)
                .await
        }
        RawDb::Sqlite(pool) => {
            sqlx::query_as(SEALED_BY_POSITION)
                .bind(id)
                .fetch_all(pool)
                .await
        }
    }
    .unwrap();
    assert_eq!(rows.len(), 2);
    for (position, (kek_id, nonce, sealed)) in [1_i64, 0].into_iter().zip(rows) {
        macro_rules! set {
            ($pool:expr) => {
                sqlx::query(SET_SEALED)
                    .bind(kek_id)
                    .bind(nonce)
                    .bind(sealed)
                    .bind(id)
                    .bind(position)
                    .execute($pool)
                    .await
                    .map(|r| r.rows_affected())
            };
        }
        let changed = match raw {
            RawDb::Postgres(pool) => set!(pool),
            RawDb::Sqlite(pool) => set!(pool),
        }
        .unwrap();
        assert_eq!(changed, 1);
    }
}

async fn swap_positions(raw: &RawDb, id: &str) {
    set_position(raw, id, 0, 2).await;
    set_position(raw, id, 1, 0).await;
    set_position(raw, id, 2, 1).await;
}

async fn two_profiles_in_order(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    let request = loan_request(&publication, None, "user-1", t);
    let record = new(store
        .issue_license(request, &user_key(), &two_profiles(), &settings(), at(t))
        .await
        .unwrap());
    let uris: Vec<&str> = record
        .materials
        .iter()
        .map(|m| m.profile.as_str())
        .collect();
    assert_eq!(uris, [BASIC_PROFILE_URI, SECOND_PROFILE.uri]);
    assert_ne!(
        record.materials[0].content_key,
        record.materials[1].content_key
    );
    assert_eq!(
        store.license(&record.id).await.unwrap(),
        Some(record.clone())
    );
    for material in &record.materials {
        let rendered = render_license(
            &record,
            &material.profile,
            std::slice::from_ref(credential()),
        )
        .unwrap();
        assert!(schema_valid(&license_schema(), &rendered.bytes));
    }

    let id = record.id.as_str();
    let raw = db.raw().await;
    assert_eq!(
        profiles(&raw, id).await,
        [
            (BASIC_PROFILE_URI.to_owned(), 0),
            (SECOND_PROFILE.uri.to_owned(), 1)
        ]
    );

    swap_sealed(&raw, id).await;
    assert!(matches!(
        store.license(&record.id).await,
        Err(StoreError::SealedValueDoesNotOpen)
    ));
    swap_sealed(&raw, id).await;
    assert_eq!(
        store.license(&record.id).await.unwrap(),
        Some(record.clone())
    );

    swap_positions(&raw, id).await;
    assert_eq!(
        profiles(&raw, id).await,
        [
            (SECOND_PROFILE.uri.to_owned(), 0),
            (BASIC_PROFILE_URI.to_owned(), 1)
        ]
    );
    assert!(matches!(
        store.license(&record.id).await,
        Err(StoreError::SealedValueDoesNotOpen)
    ));
    swap_positions(&raw, id).await;
    assert_eq!(store.license(&record.id).await.unwrap(), Some(record));
    raw.close().await;
    store.close().await;
}

async fn publication_link_must_match(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    let changes: [fn(&mut IssueRequest); 3] = [
        |r| r.publication.media_type = "application/pdf".to_owned(),
        |r| r.publication.length += 1,
        |r| r.publication.sha256[0] ^= 1,
    ];
    for change in changes {
        let mut request = loan_request(&publication, Some("order-mismatch"), "user-1", t);
        change(&mut request);
        assert!(matches!(
            issue(&store, request, t).await,
            Err(StoreError::PublicationMismatch)
        ));
    }
    store.close().await;
    assert_eq!(count(&db, "licenses").await, 0);
    let store = db.open().await;
    let mut request = loan_request(&publication, None, "user-1", t);
    request.publication.href = "https://elsewhere.example/p.epub".to_owned();
    request.publication.title = None;
    new(issue(&store, request, t).await.unwrap());
    store.close().await;
}

const SET_REFERENCE: &str = "UPDATE licenses SET reference = $1 WHERE id = $2";
const LOCK_WAITERS: &str = "SELECT count(*) FROM pg_stat_activity \
    WHERE datname = current_database() AND wait_event_type = 'Lock'";

async fn issue_behind_an_uncommitted_reference(
    db: &TestDb,
    store: &Store,
    holder: &LicenseRecord,
    request: IssueRequest,
    t: OffsetDateTime,
) -> Result<Issued, StoreError> {
    let RawDb::Postgres(pool) = db.raw().await else {
        unreachable!()
    };
    let reference = request.reference.clone().unwrap();
    let mut tx = pool.begin().await.unwrap();
    sqlx::query(SET_REFERENCE)
        .bind(reference.as_str())
        .bind(holder.id.as_str())
        .execute(&mut *tx)
        .await
        .unwrap();
    let issuing = {
        let store = store.clone();
        tokio::spawn(async move { issue(&store, request, t).await })
    };
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(30);
    loop {
        let waiting: i64 = sqlx::query_scalar(LOCK_WAITERS)
            .fetch_one(&pool)
            .await
            .unwrap();
        if waiting >= 1 {
            break;
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the Issue never waited"
        );
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    tx.commit().await.unwrap();
    let outcome = issuing.await.unwrap();
    pool.close().await;
    outcome
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn postgres_unique_index_settles_a_repeat() {
    let db = TestDb::new(Engine::Postgres).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    let holder = new(
        issue(&store, loan_request(&publication, None, "user-1", t), t)
            .await
            .unwrap(),
    );

    let request = loan_request(&publication, Some("order-uncommitted"), "user-1", t);
    let issued = issue_behind_an_uncommitted_reference(&db, &store, &holder, request, t).await;
    let mut expected = holder.clone();
    expected.reference = Some("order-uncommitted".to_owned());
    assert_eq!(existing(issued.unwrap()), expected);

    let other = new(
        issue(&store, loan_request(&publication, None, "user-1", t), t)
            .await
            .unwrap(),
    );
    let request = loan_request(&publication, Some("order-other-user"), "user-2", t);
    let issued = issue_behind_an_uncommitted_reference(&db, &store, &other, request, t).await;
    assert!(
        matches!(issued, Err(StoreError::ReferenceConflict)),
        "{issued:?}"
    );

    store.close().await;
    assert_eq!(count(&db, "licenses").await, 2);
    assert_eq!(count(&db, "license_material").await, 2);
}

on_both_engines!(
    two_profiles_in_order,
    publication_link_must_match,
    issue_and_read,
    reopen_renders_the_same_licence,
    repeated_reference,
    retry_after_withdrawal,
    admin_strings_refused,
    withdrawn_and_unknown,
    concurrent_issues_one_reference,
    concurrent_issue_and_withdraw,
    sealed_at_rest,
    moved_material_does_not_open,
    values_out_of_range,
    certificate_fingerprint,
    debug_redacts,
);

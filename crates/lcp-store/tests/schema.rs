//! The schema: migrations, the refusal of another schema, constraints, errors and redaction.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::{RawDb, TestDb};
use lcp_crypto::seal::{KeyEncryptionKey, KeyId};
use lcp_store::admin::Page;
use lcp_store::error::{DatabaseFailure, StoreError};
use lcp_store::keys::SealingKeys;
use lcp_store::options::StoreOptions;
use lcp_store::publication::PublicationRecord;
use lcp_store::store::{Engine, Store};

async fn execute(raw: &RawDb, sql: &'static str) -> Result<u64, sqlx::Error> {
    match raw {
        RawDb::Postgres(pool) => sqlx::query(sql)
            .execute(pool)
            .await
            .map(|r| r.rows_affected()),
        RawDb::Sqlite(pool) => sqlx::query(sql)
            .execute(pool)
            .await
            .map(|r| r.rows_affected()),
    }
}

async fn open_error(db: &TestDb) -> StoreError {
    Store::open(&db.options(), db.keys()).await.unwrap_err()
}

async fn migrate_error(db: &TestDb) -> StoreError {
    lcp_store::schema::migrate(&db.options()).await.unwrap_err()
}

async fn migrates_an_empty_database(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    assert_eq!(store.engine(), engine);
    store.close().await;
    for (table, count) in db.row_counts().await {
        assert_eq!(count, 0, "{table}");
    }
    lcp_store::schema::migrate(&db.options()).await.unwrap();
    db.open().await.close().await;
}

async fn refuses_an_unmigrated_database(engine: Engine) {
    let db = TestDb::empty(engine).await;
    assert!(matches!(
        open_error(&db).await,
        StoreError::SchemaNotCurrent
    ));
}

const ADD_VERSION_2: &str = "INSERT INTO _sqlx_migrations \
    (version, description, success, checksum, execution_time) \
    VALUES (2, 'later', TRUE, X'00', 0)";
const ADD_VERSION_2_POSTGRES: &str = "INSERT INTO _sqlx_migrations \
    (version, description, success, checksum, execution_time) \
    VALUES (2, 'later', TRUE, '\\x00', 0)";
const DROP_VERSION_2: &str = "DELETE FROM _sqlx_migrations WHERE version = 2";
const SAVE_CHECKSUM: &str =
    "CREATE TABLE saved AS SELECT checksum FROM _sqlx_migrations WHERE version = 1";
const ALTER_CHECKSUM: &str = "UPDATE _sqlx_migrations SET checksum = X'00' WHERE version = 1";
const ALTER_CHECKSUM_POSTGRES: &str =
    "UPDATE _sqlx_migrations SET checksum = '\\x00' WHERE version = 1";
const RESTORE_CHECKSUM: &str =
    "UPDATE _sqlx_migrations SET checksum = (SELECT checksum FROM saved) WHERE version = 1";
const FAIL_VERSION_1: &str = "UPDATE _sqlx_migrations SET success = FALSE WHERE version = 1";

async fn refuses_another_schema(engine: Engine) {
    let db = TestDb::new(engine).await;
    let raw = db.raw().await;

    let (add, alter) = match engine {
        Engine::Postgres => (ADD_VERSION_2_POSTGRES, ALTER_CHECKSUM_POSTGRES),
        _ => (ADD_VERSION_2, ALTER_CHECKSUM),
    };
    execute(&raw, add).await.unwrap();
    assert!(matches!(
        open_error(&db).await,
        StoreError::SchemaNotCurrent
    ));
    assert!(matches!(
        migrate_error(&db).await,
        StoreError::SchemaNotCurrent
    ));
    execute(&raw, DROP_VERSION_2).await.unwrap();
    db.open().await.close().await;

    execute(&raw, SAVE_CHECKSUM).await.unwrap();
    assert_eq!(execute(&raw, alter).await.unwrap(), 1);
    assert!(matches!(
        open_error(&db).await,
        StoreError::SchemaNotCurrent
    ));
    assert!(matches!(
        migrate_error(&db).await,
        StoreError::SchemaNotCurrent
    ));
    execute(&raw, RESTORE_CHECKSUM).await.unwrap();
    db.open().await.close().await;

    assert_eq!(execute(&raw, FAIL_VERSION_1).await.unwrap(), 1);
    assert!(matches!(
        open_error(&db).await,
        StoreError::SchemaNotCurrent
    ));
    assert!(matches!(
        migrate_error(&db).await,
        StoreError::SchemaNotCurrent
    ));
    raw.close().await;
}

const PUBLICATION: &str = "INSERT INTO publications (id, kind, media_type, file_key, size, \
    sha256, content_key_kek_id, content_key_nonce, content_key_sealed, created_at) \
    VALUES ($1, 'epub', 'application/epub+zip', 'file', $2, $3, 'test-1', $4, $5, 0)";

const LICENSE: &str = "INSERT INTO licenses (id, publication_id, provider, kind, max_end, \
    renew_period, issued, publication_href, publication_type, publication_length, \
    publication_sha256, hint_url, text_hint, user_email_state, user_email, user_name_state, \
    user_name, status, status_updated, version) \
    VALUES ($1, $2, 'https://provider.example', $3, $4, $5, 0, 'https://p.example/b.epub', \
    'application/epub+zip', 1, $6, 'https://hint.example', 'hint', $7, $8, $9, $10, 'ready', \
    0, 1)";

const EVENT: &str = "INSERT INTO events (license_id, event_type, occurred_at) VALUES ($1, $2, 0)";

const DEVICE: &str = "INSERT INTO devices (license_id, device_id, device_name, first_registered) \
    VALUES ($1, 'device', 'name', 0)";

async fn add_publication(raw: &RawDb, id: &str, size: i64) -> Result<(), sqlx::Error> {
    macro_rules! run {
        ($pool:expr) => {
            sqlx::query(PUBLICATION)
                .bind(id)
                .bind(size)
                .bind(vec![7_u8; 32])
                .bind(vec![1_u8; 12])
                .bind(vec![2_u8; 48])
                .execute($pool)
                .await
                .map(|_| ())
        };
    }
    match raw {
        RawDb::Postgres(pool) => run!(pool),
        RawDb::Sqlite(pool) => run!(pool),
    }
}

struct License<'a> {
    id: &'a str,
    publication_id: &'a str,
    kind: &'a str,
    max_end: Option<i64>,
    renew_period: Option<i64>,
    email_state: Option<&'a str>,
    email: Option<&'a str>,
    name_state: Option<&'a str>,
    name: Option<&'a str>,
}

const PURCHASE: License<'static> = License {
    id: "l1",
    publication_id: "p1",
    kind: "purchase",
    max_end: None,
    renew_period: None,
    email_state: None,
    email: None,
    name_state: None,
    name: None,
};

async fn add_license(raw: &RawDb, l: &License<'_>) -> Result<(), sqlx::Error> {
    macro_rules! run {
        ($pool:expr) => {
            sqlx::query(LICENSE)
                .bind(l.id)
                .bind(l.publication_id)
                .bind(l.kind)
                .bind(l.max_end)
                .bind(l.renew_period)
                .bind(vec![7_u8; 32])
                .bind(l.email_state)
                .bind(l.email)
                .bind(l.name_state)
                .bind(l.name)
                .execute($pool)
                .await
                .map(|_| ())
        };
    }
    match raw {
        RawDb::Postgres(pool) => run!(pool),
        RawDb::Sqlite(pool) => run!(pool),
    }
}

async fn add_event(raw: &RawDb, license_id: &str, event_type: &str) -> Result<(), sqlx::Error> {
    match raw {
        RawDb::Postgres(pool) => sqlx::query(EVENT)
            .bind(license_id)
            .bind(event_type)
            .execute(pool)
            .await
            .map(|_| ()),
        RawDb::Sqlite(pool) => sqlx::query(EVENT)
            .bind(license_id)
            .bind(event_type)
            .execute(pool)
            .await
            .map(|_| ()),
    }
}

async fn add_device(raw: &RawDb, license_id: &str) -> Result<(), sqlx::Error> {
    match raw {
        RawDb::Postgres(pool) => sqlx::query(DEVICE)
            .bind(license_id)
            .execute(pool)
            .await
            .map(|_| ()),
        RawDb::Sqlite(pool) => sqlx::query(DEVICE)
            .bind(license_id)
            .execute(pool)
            .await
            .map(|_| ()),
    }
}

fn constraint(error: sqlx::Error) -> StoreError {
    let error = StoreError::from(error);
    assert!(
        matches!(
            error,
            StoreError::Database {
                kind: DatabaseFailure::Constraint,
                code: Some(_)
            }
        ),
        "{error:?}"
    );
    assert!(!error.is_unique_violation());
    error
}

async fn constraints_hold(engine: Engine) {
    let db = TestDb::new(engine).await;
    let raw = db.raw().await;
    add_publication(&raw, "p1", 1).await.unwrap();
    add_license(&raw, &PURCHASE).await.unwrap();

    let loan_without_end = License {
        id: "l2",
        kind: "loan",
        renew_period: Some(86_400),
        ..PURCHASE
    };
    constraint(add_license(&raw, &loan_without_end).await.unwrap_err());
    let purchase_with_terms = License {
        id: "l2",
        max_end: Some(10),
        renew_period: Some(86_400),
        ..PURCHASE
    };
    constraint(add_license(&raw, &purchase_with_terms).await.unwrap_err());
    let loan = License {
        id: "l2",
        kind: "loan",
        max_end: Some(10),
        renew_period: Some(86_400),
        ..PURCHASE
    };
    add_license(&raw, &loan).await.unwrap();

    let clear_without_state = License {
        id: "l3",
        email: Some("reader@example.com"),
        ..PURCHASE
    };
    constraint(add_license(&raw, &clear_without_state).await.unwrap_err());
    let state_without_value = License {
        id: "l3",
        email_state: Some("clear"),
        ..PURCHASE
    };
    constraint(add_license(&raw, &state_without_value).await.unwrap_err());
    let value_of_an_encrypted_field = License {
        id: "l3",
        email_state: Some("encrypted"),
        email: Some("reader@example.com"),
        ..PURCHASE
    };
    constraint(
        add_license(&raw, &value_of_an_encrypted_field)
            .await
            .unwrap_err(),
    );
    let clear = License {
        id: "l3",
        email_state: Some("clear"),
        email: Some("reader@example.com"),
        ..PURCHASE
    };
    add_license(&raw, &clear).await.unwrap();
    let encrypted = License {
        id: "l4",
        email_state: Some("encrypted"),
        ..PURCHASE
    };
    add_license(&raw, &encrypted).await.unwrap();

    let name_cases = [
        (None, Some("Reader")),
        (Some("clear"), None),
        (Some("encrypted"), Some("Reader")),
        (Some("plain"), Some("Reader")),
    ];
    for (name_state, name) in name_cases {
        let bad = License {
            id: "l5",
            name_state,
            name,
            ..PURCHASE
        };
        constraint(add_license(&raw, &bad).await.unwrap_err());
    }
    for (id, name_state, name) in [
        ("l5", Some("clear"), Some("Reader")),
        ("l6", Some("encrypted"), None),
    ] {
        let good = License {
            id,
            name_state,
            name,
            ..PURCHASE
        };
        add_license(&raw, &good).await.unwrap();
    }

    constraint(add_event(&raw, "l1", "expire").await.unwrap_err());
    add_event(&raw, "l1", "register").await.unwrap();
    constraint(add_event(&raw, "unknown", "register").await.unwrap_err());
    constraint(add_device(&raw, "unknown").await.unwrap_err());
    add_device(&raw, "l1").await.unwrap();
    raw.close().await;
}

async fn unique_is_told_apart(engine: Engine) {
    let db = TestDb::new(engine).await;
    let raw = db.raw().await;
    add_publication(&raw, "p1", 1).await.unwrap();

    let duplicate = StoreError::from(add_publication(&raw, "p1", 1).await.unwrap_err());
    assert!(
        matches!(
            duplicate,
            StoreError::Database {
                kind: DatabaseFailure::UniqueViolation,
                code: Some(_)
            }
        ),
        "{duplicate:?}"
    );
    assert!(duplicate.is_unique_violation());

    constraint(add_publication(&raw, "p2", -1).await.unwrap_err());
    let unknown_publication = License {
        publication_id: "unknown",
        ..PURCHASE
    };
    constraint(add_license(&raw, &unknown_publication).await.unwrap_err());
    raw.close().await;
}

const TEXT_COLUMNS_NOT_C: &str = "SELECT count(*) FROM information_schema.columns \
    WHERE table_schema = current_schema() AND data_type = 'text' \
    AND table_name IN ('publications', 'licenses', 'license_material', 'devices', 'events') \
    AND collation_name IS DISTINCT FROM 'C'";

async fn text_compares_bytes(engine: Engine) {
    let db = TestDb::new(engine).await;
    let raw = db.raw().await;
    if let RawDb::Postgres(pool) = &raw {
        let not_c: i64 = sqlx::query_scalar(TEXT_COLUMNS_NOT_C)
            .fetch_one(pool)
            .await
            .unwrap();
        assert_eq!(not_c, 0);
    }
    for id in ["b", "B", "a", "A", "é", "e"] {
        add_publication(&raw, id, 1).await.unwrap();
    }
    raw.close().await;
    let store = db.open().await;
    let first = Page {
        after: None,
        limit: 3,
    };
    let ids = |records: Vec<PublicationRecord>| -> Vec<String> {
        records.into_iter().map(|r| r.id).collect()
    };
    assert_eq!(
        ids(store.list_publications(&first).await.unwrap()),
        ["A", "B", "a"]
    );
    let next = Page {
        after: Some("a".to_owned()),
        limit: 10,
    };
    assert_eq!(
        ids(store.list_publications(&next).await.unwrap()),
        ["b", "e", "é"]
    );
    assert!(store.publication("A").await.unwrap().is_some());
    assert!(store.publication("é").await.unwrap().is_some());
    assert!(store.publication("E").await.unwrap().is_none());
    store.close().await;
}

common::on_both_engines!(
    text_compares_bytes,
    migrates_an_empty_database,
    refuses_an_unmigrated_database,
    refuses_another_schema,
    constraints_hold,
    unique_is_told_apart,
);

#[tokio::test]
async fn sqlite_settings() {
    let db = TestDb::new(Engine::Sqlite).await;
    db.open().await.close().await;
    let RawDb::Sqlite(pool) = db.raw().await else {
        unreachable!()
    };
    let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(mode, "wal");
    pool.close().await;
}

#[tokio::test]
async fn options_and_errors_redact() {
    let options = StoreOptions::new("postgres://user:secret@host/db");
    let debug = format!("{options:?}");
    assert!(!debug.contains("secret"), "{debug}");
    assert!(!debug.contains("user"), "{debug}");
    assert!(!debug.contains("host"), "{debug}");
    assert_eq!(options.engine().unwrap(), Engine::Postgres);
    assert_eq!(
        StoreOptions::new("postgresql://h/d").engine().unwrap(),
        Engine::Postgres
    );
    assert_eq!(
        StoreOptions::new("sqlite://x.sqlite").engine().unwrap(),
        Engine::Sqlite
    );
    assert!(matches!(
        StoreOptions::new("mysql://x").engine(),
        Err(StoreError::UnsupportedUrl)
    ));
    assert!(matches!(
        Store::open(&StoreOptions::new("mysql://x"), keys("test-1", [1; 32])).await,
        Err(StoreError::UnsupportedUrl)
    ));
    let debug = format!("{:?}", StoreOptions::new("mysql://user:secret@h/d"));
    assert!(debug.contains("unsupported") && !debug.contains("secret"));

    let error = StoreError::from(sqlx::Error::Protocol("secret value".into()));
    assert!(matches!(
        error,
        StoreError::Database {
            kind: DatabaseFailure::Connection,
            code: None
        }
    ));
    assert!(!error.to_string().contains("secret"));
    assert!(!format!("{error:?}").contains("secret"));
    let error = StoreError::from(sqlx::Error::ColumnNotFound("secret".into()));
    assert!(!format!("{error:?} {error}").contains("secret"));

    let bytes = [0xab_u8; 32];
    let sealing = keys("test-1", bytes);
    let debug = format!("{sealing:?}");
    assert!(debug.contains("test-1"), "{debug}");
    assert!(!debug.to_lowercase().contains("abab"), "{debug}");
    assert!(!debug.contains("171"), "{debug}");

    let duplicate = SealingKeys::new(kek("test-1", [1; 32]), vec![kek("test-1", [2; 32])]);
    assert!(matches!(duplicate, Err(StoreError::DuplicateKeyId)));
}

#[tokio::test]
async fn store_debug_shows_the_engine_and_key_ids() {
    let db = TestDb::new(Engine::Sqlite).await;
    let store = db.open().await;
    let debug = format!("{store:?}");
    assert!(
        debug.contains("Sqlite") && debug.contains("test-1"),
        "{debug}"
    );
    assert!(!debug.contains("store.sqlite"), "{debug}");
    store.close().await;
}

#[tokio::test]
async fn a_missing_sqlite_file_is_not_created_by_open() {
    let db = TestDb::empty(Engine::Sqlite).await;
    let missing = StoreOptions::new(format!("{}-missing", db.options().url));
    let error = Store::open(&missing, db.keys()).await.unwrap_err();
    assert!(matches!(error, StoreError::Database { .. }), "{error:?}");
}

fn kek(id: &str, bytes: [u8; 32]) -> KeyEncryptionKey {
    KeyEncryptionKey::new(KeyId::new(id).unwrap(), bytes).unwrap()
}

fn keys(id: &str, bytes: [u8; 32]) -> SealingKeys {
    SealingKeys::new(kek(id, bytes), vec![]).unwrap()
}

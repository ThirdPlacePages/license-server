//! Helpers of the store tests: a throwaway database of either engine.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

pub mod licensing;

use std::path::PathBuf;
use std::str::FromStr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use lcp_crypto::seal::{KeyEncryptionKey, KeyId};
use lcp_protocol::timestamp::Timestamp;
use lcp_store::keys::SealingKeys;
use lcp_store::options::StoreOptions;
use lcp_store::store::{Engine, Store};
use lcp_test_support::postgres::TestPostgres;
use sqlx::postgres::PgPool;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool};
use time::OffsetDateTime;

static DIRS: AtomicU64 = AtomicU64::new(0);

/// A directory removed when dropped.
struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lcp-store-test-{}-{}-{nanos}",
            std::process::id(),
            DIRS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A connection pool straight to the test database, past the store.
pub enum RawDb {
    Postgres(PgPool),
    Sqlite(SqlitePool),
}

/// A throwaway database: a SQLite file in a fresh directory, or a PostgreSQL
/// container of its own.
pub struct TestDb {
    engine: Engine,
    url: String,
    kek: [u8; 32],
    _postgres: Option<TestPostgres>,
    _dir: Option<TempDir>,
}

const TABLES: [&str; 5] = [
    "publications",
    "licenses",
    "license_material",
    "devices",
    "events",
];

const ROWS_AS_JSON: [&str; 5] = [
    "SELECT row_to_json(t)::text FROM publications t",
    "SELECT row_to_json(t)::text FROM licenses t",
    "SELECT row_to_json(t)::text FROM license_material t",
    "SELECT row_to_json(t)::text FROM devices t",
    "SELECT row_to_json(t)::text FROM events t",
];

impl TestDb {
    /// A migrated database.
    pub async fn new(engine: Engine) -> Self {
        let db = Self::unmigrated(engine).await;
        lcp_store::schema::migrate(&db.options()).await.unwrap();
        db
    }

    /// A database that exists but was never migrated.
    pub async fn empty(engine: Engine) -> Self {
        let db = Self::unmigrated(engine).await;
        if let Engine::Sqlite = engine {
            let options = SqliteConnectOptions::from_str(&db.url)
                .unwrap()
                .create_if_missing(true);
            let pool = SqlitePool::connect_with(options).await.unwrap();
            pool.close().await;
        }
        db
    }

    async fn unmigrated(engine: Engine) -> Self {
        let mut kek = [0u8; 32];
        lcp_crypto::random::fill(&mut kek).unwrap();
        match engine {
            Engine::Sqlite => {
                let dir = TempDir::new();
                let url = format!("sqlite://{}/store.sqlite", dir.0.display());
                Self {
                    engine,
                    url,
                    kek,
                    _postgres: None,
                    _dir: Some(dir),
                }
            }
            Engine::Postgres => {
                let postgres = lcp_test_support::postgres::start().await;
                Self {
                    engine,
                    url: postgres.url().to_owned(),
                    kek,
                    _postgres: Some(postgres),
                    _dir: None,
                }
            }
            _ => unreachable!("no other engine"),
        }
    }

    pub fn engine(&self) -> Engine {
        self.engine
    }

    pub fn options(&self) -> StoreOptions {
        StoreOptions::new(self.url.clone())
    }

    /// The keys of this database: key ID `test-1`, the same bytes every call.
    pub fn keys(&self) -> SealingKeys {
        let kek = KeyEncryptionKey::from_slice(KeyId::new("test-1").unwrap(), &self.kek).unwrap();
        SealingKeys::new(kek, vec![]).unwrap()
    }

    /// The bytes of the key-encryption key, for tests that search for it.
    pub fn kek_bytes(&self) -> [u8; 32] {
        self.kek
    }

    pub async fn open(&self) -> Store {
        Store::open(&self.options(), self.keys()).await.unwrap()
    }

    pub async fn raw(&self) -> RawDb {
        match self.engine {
            Engine::Postgres => RawDb::Postgres(PgPool::connect(&self.url).await.unwrap()),
            Engine::Sqlite => {
                let options = SqliteConnectOptions::from_str(&self.url)
                    .unwrap()
                    .foreign_keys(true);
                RawDb::Sqlite(SqlitePool::connect_with(options).await.unwrap())
            }
            _ => unreachable!("no other engine"),
        }
    }

    /// Everything the database holds: the SQLite file and its WAL, or every
    /// row of the five tables of PostgreSQL as JSON text.
    pub async fn database_contents(&self) -> Vec<u8> {
        match self.engine {
            Engine::Sqlite => {
                let dir = &self._dir.as_ref().unwrap().0;
                let mut bytes = std::fs::read(dir.join("store.sqlite")).unwrap();
                if let Ok(wal) = std::fs::read(dir.join("store.sqlite-wal")) {
                    bytes.extend(wal);
                }
                bytes
            }
            Engine::Postgres => {
                let RawDb::Postgres(pool) = self.raw().await else {
                    unreachable!()
                };
                let mut bytes = Vec::new();
                for query in ROWS_AS_JSON {
                    let rows: Vec<String> =
                        sqlx::query_scalar(query).fetch_all(&pool).await.unwrap();
                    for row in rows {
                        bytes.extend(row.into_bytes());
                    }
                }
                pool.close().await;
                bytes
            }
            _ => unreachable!("no other engine"),
        }
    }

    /// The number of rows of each of the five tables.
    pub async fn row_counts(&self) -> Vec<(&'static str, i64)> {
        const COUNTS: [&str; 5] = [
            "SELECT count(*) FROM publications",
            "SELECT count(*) FROM licenses",
            "SELECT count(*) FROM license_material",
            "SELECT count(*) FROM devices",
            "SELECT count(*) FROM events",
        ];
        let raw = self.raw().await;
        let mut counts = Vec::new();
        for (table, query) in TABLES.into_iter().zip(COUNTS) {
            let count: i64 = match &raw {
                RawDb::Postgres(pool) => sqlx::query_scalar(query).fetch_one(pool).await,
                RawDb::Sqlite(pool) => sqlx::query_scalar(query).fetch_one(pool).await,
            }
            .unwrap();
            counts.push((table, count));
        }
        raw.close().await;
        counts
    }
}

impl RawDb {
    pub async fn close(&self) {
        match self {
            Self::Postgres(pool) => pool.close().await,
            Self::Sqlite(pool) => pool.close().await,
        }
    }
}

/// The forms a secret may take in the database: its bytes, hex in either case
/// and standard Base64 with and without padding.
pub fn forms(secret: &[u8]) -> Vec<Vec<u8>> {
    vec![
        secret.to_vec(),
        hex::encode(secret).into_bytes(),
        hex::encode_upper(secret).into_bytes(),
        base64::engine::general_purpose::STANDARD
            .encode(secret)
            .into_bytes(),
        base64::engine::general_purpose::STANDARD_NO_PAD
            .encode(secret)
            .into_bytes(),
    ]
}

/// Whether `needle` occurs in `haystack`.
pub fn contains(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && haystack.windows(needle.len()).any(|w| w == needle)
}

/// Now, truncated to the second.
pub fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc().replace_nanosecond(0).unwrap()
}

/// `t` as a [`Timestamp`].
pub fn at(t: OffsetDateTime) -> Timestamp {
    Timestamp::from_datetime(t).unwrap()
}

/// Makes a `sqlite` and a `postgres` module with one test of each named
/// `async fn name(engine: Engine)` on that engine.
macro_rules! on_both_engines {
    ($($name:ident),+ $(,)?) => {
        mod sqlite {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $name() {
                    super::$name(lcp_store::store::Engine::Sqlite).await
                }
            )+
        }
        mod postgres {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $name() {
                    super::$name(lcp_store::store::Engine::Postgres).await
                }
            )+
        }
    };
}
pub(crate) use on_both_engines;

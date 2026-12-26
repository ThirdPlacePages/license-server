use lcp_protocol::timestamp::Timestamp;
use sqlx::postgres::{PgPool, PgPoolOptions};
use sqlx::sqlite::{SqlitePool, SqlitePoolOptions};
use sqlx::{Postgres, Sqlite, Transaction};
use time::OffsetDateTime;

use crate::error::StoreError;
use crate::options::StoreOptions;
use crate::store::Engine;

#[derive(Clone)]
pub(crate) enum Pool {
    Postgres(PgPool),
    Sqlite(SqlitePool),
}

impl Pool {
    pub(crate) async fn connect(options: &StoreOptions, create: bool) -> Result<Self, StoreError> {
        let engine = options.engine()?;
        options.check()?;
        match engine {
            Engine::Postgres => {
                let connect = options.postgres_options()?;
                let pool = PgPoolOptions::new()
                    .max_connections(options.max_connections)
                    .connect_with(connect)
                    .await?;
                Ok(Self::Postgres(pool))
            }
            Engine::Sqlite => {
                let connect = options.sqlite_options(create)?;
                let pool = SqlitePoolOptions::new()
                    .max_connections(options.max_connections)
                    .connect_with(connect)
                    .await?;
                Ok(Self::Sqlite(pool))
            }
        }
    }

    pub(crate) fn engine(&self) -> Engine {
        match self {
            Self::Postgres(_) => Engine::Postgres,
            Self::Sqlite(_) => Engine::Sqlite,
        }
    }

    pub(crate) async fn begin_write(&self) -> Result<Tx, StoreError> {
        Ok(match self {
            Self::Postgres(pool) => Tx::Postgres(
                pool.begin_with("BEGIN ISOLATION LEVEL READ COMMITTED")
                    .await?,
            ),
            Self::Sqlite(pool) => Tx::Sqlite(pool.begin_with("BEGIN IMMEDIATE").await?),
        })
    }

    pub(crate) async fn begin_read(&self) -> Result<Tx, StoreError> {
        Ok(match self {
            Self::Postgres(pool) => Tx::Postgres(
                pool.begin_with("BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY")
                    .await?,
            ),
            Self::Sqlite(pool) => Tx::Sqlite(pool.begin().await?),
        })
    }

    pub(crate) async fn checkpoint_pending(&self) -> bool {
        match self {
            Self::Postgres(_) => false,
            Self::Sqlite(pool) => {
                let result: Result<(i64, i64, i64), sqlx::Error> =
                    sqlx::query_as("PRAGMA wal_checkpoint(TRUNCATE)")
                        .fetch_one(pool)
                        .await;
                !matches!(result, Ok((0, log, moved)) if log == moved)
            }
        }
    }

    pub(crate) async fn close(&self) {
        on_pool!(self, |executor| executor.close().await)
    }
}

pub(crate) enum Tx {
    Postgres(Transaction<'static, Postgres>),
    Sqlite(Transaction<'static, Sqlite>),
}

impl Tx {
    pub(crate) fn engine(&self) -> Engine {
        match self {
            Self::Postgres(_) => Engine::Postgres,
            Self::Sqlite(_) => Engine::Sqlite,
        }
    }

    pub(crate) async fn commit(self) -> Result<(), StoreError> {
        match self {
            Self::Postgres(t) => t.commit().await?,
            Self::Sqlite(t) => t.commit().await?,
        }
        Ok(())
    }

    pub(crate) async fn rollback(self) -> Result<(), StoreError> {
        match self {
            Self::Postgres(t) => t.rollback().await?,
            Self::Sqlite(t) => t.rollback().await?,
        }
        Ok(())
    }
}

macro_rules! on_tx {
    ($tx:expr, |$conn:ident| $body:expr) => {
        match $tx {
            $crate::engine::Tx::Postgres(t) => {
                let $conn = &mut **t;
                $body
            }
            $crate::engine::Tx::Sqlite(t) => {
                let $conn = &mut **t;
                $body
            }
        }
    };
}
pub(crate) use on_tx;

macro_rules! on_pool {
    ($pool:expr, |$executor:ident| $body:expr) => {
        match $pool {
            $crate::engine::Pool::Postgres($executor) => $body,
            $crate::engine::Pool::Sqlite($executor) => $body,
        }
    };
}
pub(crate) use on_pool;

pub(crate) const fn by_engine(
    engine: Engine,
    postgres: &'static str,
    sqlite: &'static str,
) -> &'static str {
    match engine {
        Engine::Postgres => postgres,
        Engine::Sqlite => sqlite,
    }
}

pub(crate) fn to_i64(value: u64, field: &'static str) -> Result<i64, StoreError> {
    i64::try_from(value).map_err(|_| StoreError::ValueOutOfRange { field })
}

pub(crate) fn to_u64(value: i64, column: &'static str) -> Result<u64, StoreError> {
    u64::try_from(value).map_err(|_| StoreError::CorruptValue { column })
}

pub(crate) fn time_to_i64(t: Timestamp) -> i64 {
    t.as_datetime().unix_timestamp()
}

pub(crate) fn time_from_i64(seconds: i64, column: &'static str) -> Result<Timestamp, StoreError> {
    OffsetDateTime::from_unix_timestamp(seconds)
        .ok()
        .and_then(|t| Timestamp::from_datetime(t).ok())
        .ok_or(StoreError::CorruptValue { column })
}

pub(crate) const SHORT_TEXT: usize = 255;
pub(crate) const LONG_TEXT: usize = 2048;

pub(crate) fn check_text(
    value: &str,
    field: &'static str,
    max_chars: usize,
) -> Result<(), StoreError> {
    let forbidden = |c: char| c.is_control() || c == '\u{2028}' || c == '\u{2029}';
    if value.is_empty() || value.chars().any(forbidden) {
        return Err(StoreError::InvalidText { field });
    }
    if value.chars().count() > max_chars {
        return Err(StoreError::TooLong { field });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU64, Ordering};
    use std::time::Duration;

    use super::*;

    static DIRS: AtomicU64 = AtomicU64::new(0);

    fn sqlite_dir() -> std::path::PathBuf {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lcp-store-unit-{}-{}-{nanos}",
            std::process::id(),
            DIRS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn check_text_limits() {
        assert!(check_text(&"é".repeat(255), "f", SHORT_TEXT).is_ok());
        assert!(matches!(
            check_text(&"é".repeat(256), "f", SHORT_TEXT),
            Err(StoreError::TooLong { field: "f" })
        ));
        assert!(check_text(&"a".repeat(2048), "f", LONG_TEXT).is_ok());
        for bad in ["", "a\nb", "\u{7f}", "\u{2028}", "a\u{2029}", "\0"] {
            assert!(
                matches!(
                    check_text(bad, "f", SHORT_TEXT),
                    Err(StoreError::InvalidText { field: "f" })
                ),
                "{bad:?}"
            );
        }
    }

    #[test]
    fn integer_and_time_conversions() {
        assert_eq!(to_i64(5, "f").unwrap(), 5);
        assert!(matches!(
            to_i64(u64::MAX, "f"),
            Err(StoreError::ValueOutOfRange { field: "f" })
        ));
        assert_eq!(to_u64(7, "c").unwrap(), 7);
        assert!(matches!(
            to_u64(-1, "c"),
            Err(StoreError::CorruptValue { column: "c" })
        ));
        let t = time_from_i64(1_700_000_000, "c").unwrap();
        assert_eq!(time_to_i64(t), 1_700_000_000);
        assert!(matches!(
            time_from_i64(i64::MAX, "c"),
            Err(StoreError::CorruptValue { column: "c" })
        ));
        assert!(matches!(
            time_from_i64(253_402_300_800, "c"),
            Err(StoreError::CorruptValue { column: "c" })
        ));
    }

    #[test]
    fn by_engine_picks_the_text() {
        assert_eq!(by_engine(Engine::Postgres, "p", "s"), "p");
        assert_eq!(by_engine(Engine::Sqlite, "p", "s"), "s");
    }

    #[tokio::test]
    async fn sqlite_settings() {
        let dir = sqlite_dir();
        let url = format!("sqlite://{}/store.sqlite", dir.display());
        let pool = Pool::connect(&StoreOptions::new(url), true).await.unwrap();
        assert_eq!(pool.engine(), Engine::Sqlite);
        let Pool::Sqlite(sqlite) = &pool else {
            unreachable!()
        };
        for (pragma, expected) in [
            ("PRAGMA busy_timeout", 5000_i64),
            ("PRAGMA foreign_keys", 1),
            ("PRAGMA secure_delete", 1),
        ] {
            let value: i64 = sqlx::query_scalar(pragma).fetch_one(sqlite).await.unwrap();
            assert_eq!(value, expected, "{pragma}");
        }
        let mode: String = sqlx::query_scalar("PRAGMA journal_mode")
            .fetch_one(sqlite)
            .await
            .unwrap();
        assert_eq!(mode, "wal");
        assert!(!pool.checkpoint_pending().await);
        pool.close().await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    async fn count(tx: &mut Tx) -> i64 {
        on_tx!(tx, |conn| sqlx::query_scalar(
            "SELECT count(*) FROM publications"
        )
        .fetch_one(&mut *conn)
        .await
        .unwrap())
    }

    const INSERT: &str = "INSERT INTO publications (id, kind, media_type, file_key, size, sha256, \
        content_key_kek_id, content_key_nonce, content_key_sealed, created_at) \
        VALUES ($1, 'epub', 'application/epub+zip', 'f', 1, $2, 'k', $3, $4, 0)";

    async fn insert(pool: &Pool, id: &'static str) -> Result<(), StoreError> {
        on_pool!(pool, |executor| sqlx::query(INSERT)
            .bind(id)
            .bind(vec![0_u8; 32])
            .bind(vec![0_u8; 12])
            .bind(vec![0_u8; 16])
            .execute(executor)
            .await
            .map(|_| ())
            .map_err(StoreError::from))
    }

    async fn read_transaction_has_one_snapshot(options: StoreOptions) {
        crate::schema::migrate(&options).await.unwrap();
        let pool = Pool::connect(&options, false).await.unwrap();
        insert(&pool, "a").await.unwrap();

        let mut tx = pool.begin_read().await.unwrap();
        let before = count(&mut tx).await;
        insert(&pool, "b").await.unwrap();
        let after = count(&mut tx).await;
        assert_eq!(before, 1);
        assert_eq!(after, before);

        if tx.engine() == Engine::Postgres {
            let write = on_tx!(&mut tx, |conn| sqlx::query(INSERT)
                .bind("c")
                .bind(vec![0_u8; 32])
                .bind(vec![0_u8; 12])
                .bind(vec![0_u8; 16])
                .execute(&mut *conn)
                .await
                .is_err());
            assert!(write, "a READ ONLY transaction refuses a write");
        }
        tx.rollback().await.unwrap();

        let mut tx = pool.begin_write().await.unwrap();
        assert_eq!(count(&mut tx).await, 2);
        tx.commit().await.unwrap();
        pool.close().await;
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn read_transactions_sqlite() {
        let dir = sqlite_dir();
        let url = format!("sqlite://{}/store.sqlite", dir.display());
        read_transaction_has_one_snapshot(StoreOptions::new(url)).await;
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
    async fn read_transactions_postgres() {
        let postgres = lcp_test_support::postgres::start().await;
        read_transaction_has_one_snapshot(StoreOptions::new(postgres.url())).await;

        let mut options = StoreOptions::new(postgres.url());
        for (timeout, shown) in [
            (Duration::from_secs(5), "5s"),
            (Duration::from_millis(250), "250ms"),
        ] {
            options.lock_timeout = timeout;
            let pool = Pool::connect(&options, false).await.unwrap();
            let Pool::Postgres(postgres) = &pool else {
                unreachable!()
            };
            let value: String = sqlx::query_scalar("SHOW lock_timeout")
                .fetch_one(postgres)
                .await
                .unwrap();
            assert_eq!(value, shown);
            assert!(!pool.checkpoint_pending().await);
            pool.close().await;
        }
    }

    #[tokio::test]
    async fn options_that_cannot_be_used() {
        let dir = sqlite_dir();
        let url = format!("sqlite://{}/store.sqlite", dir.display());
        let zero_connections = StoreOptions {
            max_connections: 0,
            ..StoreOptions::new(url.clone())
        };
        let mut cases = vec![zero_connections];
        for lock_timeout in [
            Duration::ZERO,
            Duration::from_micros(999),
            Duration::from_millis(u64::from(u32::MAX)),
        ] {
            cases.push(StoreOptions {
                lock_timeout,
                ..StoreOptions::new(url.clone())
            });
            cases.push(StoreOptions {
                lock_timeout,
                ..StoreOptions::new("postgres://127.0.0.1:1/none")
            });
        }
        for options in cases {
            let started = std::time::Instant::now();
            assert!(matches!(
                Pool::connect(&options, true).await,
                Err(StoreError::InvalidOptions)
            ));
            assert!(started.elapsed() < Duration::from_secs(1));
        }
        assert!(!dir.join("store.sqlite").exists());
        std::fs::remove_dir_all(dir).unwrap();
    }
}

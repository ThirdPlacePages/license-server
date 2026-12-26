//! How to reach the database.

use std::fmt;
use std::str::FromStr;
use std::time::Duration;

use sqlx::ConnectOptions;
use sqlx::postgres::PgConnectOptions;
use sqlx::sqlite::{SqliteConnectOptions, SqliteJournalMode};

use crate::error::StoreError;
use crate::store::Engine;

/// The connection options of a [`Store`](crate::store::Store).
///
/// The URL may hold a password: `Debug` never shows it.
#[derive(Clone)]
pub struct StoreOptions {
    /// `postgres://…` or `postgresql://…` for PostgreSQL, `sqlite:…` for a
    /// SQLite file.
    pub url: String,
    /// The most connections the pool opens, at least 1.
    pub max_connections: u32,
    /// How long a statement waits for a lock before it fails with
    /// [`DatabaseFailure::Timeout`](crate::error::DatabaseFailure::Timeout):
    /// PostgreSQL's `lock_timeout`, which bounds the wait for a row lock, and
    /// SQLite's busy timeout, which bounds the wait for the write lock (record
    /// 0014, Concurrency). From 1 millisecond to `i32::MAX` milliseconds.
    pub lock_timeout: Duration,
}

impl StoreOptions {
    /// The options for `url`, with 10 connections and a lock timeout of 5
    /// seconds.
    pub fn new(url: impl Into<String>) -> Self {
        Self {
            url: url.into(),
            max_connections: 10,
            lock_timeout: Duration::from_secs(5),
        }
    }

    /// The engine the URL names.
    ///
    /// # Errors
    ///
    /// [`StoreError::UnsupportedUrl`] for a URL of any other engine.
    pub fn engine(&self) -> Result<Engine, StoreError> {
        if self.url.starts_with("postgres://") || self.url.starts_with("postgresql://") {
            Ok(Engine::Postgres)
        } else if self.url.starts_with("sqlite:") {
            Ok(Engine::Sqlite)
        } else {
            Err(StoreError::UnsupportedUrl)
        }
    }

    pub(crate) fn check(&self) -> Result<(), StoreError> {
        if self.max_connections == 0 {
            return Err(StoreError::InvalidOptions);
        }
        self.lock_timeout_millis().map(|_| ())
    }

    fn lock_timeout_millis(&self) -> Result<i32, StoreError> {
        i32::try_from(self.lock_timeout.as_millis())
            .ok()
            .filter(|millis| *millis > 0)
            .ok_or(StoreError::InvalidOptions)
    }

    pub(crate) fn sqlite_options(&self, create: bool) -> Result<SqliteConnectOptions, StoreError> {
        let options =
            SqliteConnectOptions::from_str(&self.url).map_err(|_| StoreError::InvalidOptions)?;
        Ok(options
            .create_if_missing(create)
            .journal_mode(SqliteJournalMode::Wal)
            .busy_timeout(self.lock_timeout)
            .foreign_keys(true)
            .pragma("secure_delete", "ON")
            .disable_statement_logging())
    }

    pub(crate) fn postgres_options(&self) -> Result<PgConnectOptions, StoreError> {
        let millis = self.lock_timeout_millis()?;
        let options =
            PgConnectOptions::from_str(&self.url).map_err(|_| StoreError::InvalidOptions)?;
        Ok(options
            .options([("lock_timeout", format!("{millis}ms"))])
            .disable_statement_logging())
    }
}

impl fmt::Debug for StoreOptions {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let engine = match self.engine() {
            Ok(Engine::Postgres) => "postgres",
            Ok(Engine::Sqlite) => "sqlite",
            Err(_) => "unsupported",
        };
        f.debug_struct("StoreOptions")
            .field("engine", &engine)
            .field("max_connections", &self.max_connections)
            .field("lock_timeout", &self.lock_timeout)
            .finish_non_exhaustive()
    }
}

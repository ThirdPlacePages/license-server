//! The store: one type over PostgreSQL and SQLite.

use std::fmt;
use std::sync::Arc;

use crate::engine::Pool;
use crate::error::StoreError;
use crate::keys::SealingKeys;
use crate::options::StoreOptions;
use crate::schema;

/// A database engine the store runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Engine {
    /// PostgreSQL.
    Postgres,
    /// SQLite, one file in WAL mode.
    Sqlite,
}

/// The store of publications, licences, devices and events.
///
/// One `Store` is shared by cloning it: the clones use one connection pool
/// and one set of sealing keys. Every method that changes data is one
/// transaction.
///
/// `Debug` shows the engine and the key IDs only.
#[derive(Clone)]
pub struct Store {
    pub(crate) pool: Pool,
    pub(crate) keys: Arc<SealingKeys>,
}

impl Store {
    /// Opens the store of a database at the current schema.
    ///
    /// It never creates the database or changes its schema: run
    /// [`schema::migrate`] first.
    ///
    /// # Errors
    ///
    /// [`StoreError::SchemaNotCurrent`] when the database's applied migrations
    /// are not exactly those of this build; [`StoreError::Database`] when the
    /// database cannot be reached, a missing SQLite file included;
    /// [`StoreError::UnsupportedUrl`] and [`StoreError::InvalidOptions`] for
    /// options that cannot be used.
    pub async fn open(options: &StoreOptions, keys: SealingKeys) -> Result<Self, StoreError> {
        let pool = Pool::connect(options, false).await?;
        if let Err(error) = schema::check_current(&pool).await {
            pool.close().await;
            return Err(error);
        }
        Ok(Self {
            pool,
            keys: Arc::new(keys),
        })
    }

    /// The engine of the database.
    pub fn engine(&self) -> Engine {
        self.pool.engine()
    }

    /// Closes every connection of the pool, for every clone.
    pub async fn close(&self) {
        self.pool.close().await;
    }
}

impl fmt::Debug for Store {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("engine", &self.engine())
            .field("keys", &self.keys)
            .finish()
    }
}

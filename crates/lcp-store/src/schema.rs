//! The schema and its migrations: one per engine, embedded in the build.

use sqlx::migrate::{Migration, Migrator};

use crate::engine::{Pool, on_tx};
use crate::error::StoreError;
use crate::options::StoreOptions;
use crate::store::Engine;

static POSTGRES: Migrator = sqlx::migrate!("migrations/postgres");
static SQLITE: Migrator = sqlx::migrate!("migrations/sqlite");

const POSTGRES_HAS_TABLE: &str = "SELECT to_regclass('_sqlx_migrations') IS NOT NULL";
const SQLITE_HAS_TABLE: &str =
    "SELECT count(*) > 0 FROM sqlite_master WHERE type = 'table' AND name = '_sqlx_migrations'";
const APPLIED: &str = "SELECT version, checksum, success FROM _sqlx_migrations ORDER BY version";

/// Brings the database to the current schema, creating a missing SQLite file.
///
/// This is the only call that changes the schema: [`Store::open`] never
/// migrates, and opens only a database at the current schema. Running it on a
/// database already at the current schema changes nothing.
///
/// [`Store::open`]: crate::store::Store::open
///
/// # Errors
///
/// [`StoreError::SchemaNotCurrent`] for a database migrated by another build:
/// one that holds a migration this build does not have, one whose migration
/// has another checksum, or one with a failed migration;
/// [`StoreError::Database`] when the database cannot be reached or a
/// migration fails; [`StoreError::UnsupportedUrl`] and
/// [`StoreError::InvalidOptions`] for options that cannot be used.
pub async fn migrate(options: &StoreOptions) -> Result<(), StoreError> {
    let pool = Pool::connect(options, true).await?;
    let result = match &pool {
        Pool::Postgres(p) => POSTGRES.run(p).await,
        Pool::Sqlite(p) => SQLITE.run(p).await,
    };
    pool.close().await;
    Ok(result?)
}

pub(crate) async fn check_current(pool: &Pool) -> Result<(), StoreError> {
    let (has_table, migrator) = match pool.engine() {
        Engine::Postgres => (POSTGRES_HAS_TABLE, &POSTGRES),
        Engine::Sqlite => (SQLITE_HAS_TABLE, &SQLITE),
    };
    let mut tx = pool.begin_read().await?;
    let applied = on_tx!(&mut tx, |conn| {
        let exists: bool = sqlx::query_scalar(has_table).fetch_one(&mut *conn).await?;
        if exists {
            let rows: Vec<(i64, Vec<u8>, bool)> =
                sqlx::query_as(APPLIED).fetch_all(&mut *conn).await?;
            Some(rows)
        } else {
            None
        }
    });
    tx.rollback().await?;
    let expected = applied_by(migrator.iter());
    let current = applied.is_some_and(|rows| {
        rows.iter().all(|(_, _, success)| *success)
            && rows
                .iter()
                .map(|(version, checksum, _)| (*version, checksum.as_slice()))
                .eq(expected.iter().copied())
    });
    if current {
        Ok(())
    } else {
        Err(StoreError::SchemaNotCurrent)
    }
}

fn applied_by<'a>(migrations: impl Iterator<Item = &'a Migration>) -> Vec<(i64, &'a [u8])> {
    migrations
        .filter(|m| !m.migration_type.is_down_migration())
        .map(|m| (m.version, m.checksum.as_ref()))
        .collect()
}

#[cfg(test)]
mod tests {
    use sqlx::migrate::MigrationType;
    use sqlx::{AssertSqlSafe, SqlSafeStr};

    use super::*;

    fn migration(version: i64, kind: MigrationType, sql: &'static str) -> Migration {
        Migration::new(
            version,
            "m".into(),
            kind,
            AssertSqlSafe(sql).into_sql_str(),
            false,
        )
    }

    #[test]
    fn down_migrations_are_not_counted() {
        let migrations = [
            migration(1, MigrationType::ReversibleUp, "CREATE TABLE a (x INTEGER)"),
            migration(1, MigrationType::ReversibleDown, "DROP TABLE a"),
            migration(2, MigrationType::Simple, "CREATE TABLE b (x INTEGER)"),
        ];
        let expected = applied_by(migrations.iter());
        assert_eq!(expected.iter().map(|(v, _)| *v).collect::<Vec<_>>(), [1, 2]);
        assert_eq!(expected[0].1, migrations[0].checksum.as_ref());
    }
}

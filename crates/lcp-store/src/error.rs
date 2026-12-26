//! The error type of the crate.
//!
//! No error holds a licence id, a key, a user value, a device value, a URL or
//! the database's own message: a database failure keeps only its kind and its
//! SQLSTATE or SQLite result code.

use std::fmt;

use lcp_crypto::error::CryptoError;
use lcp_license::issue::IssueError;
use lcp_license::lifecycle::Refusal;

/// What the store could not do.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StoreError {
    /// The URL names an engine other than PostgreSQL (`postgres://`,
    /// `postgresql://`) or SQLite (`sqlite:`).
    #[error("the database URL must start with postgres://, postgresql:// or sqlite:")]
    UnsupportedUrl,
    /// The URL or another connection option could not be read, or is out of
    /// its range: no connection, or a lock timeout under 1 millisecond or
    /// over `i32::MAX` milliseconds.
    #[error("the database connection options are invalid")]
    InvalidOptions,
    /// The database's applied migrations are not exactly those of this build.
    #[error("the database is not at the current schema: run the migrations")]
    SchemaNotCurrent,
    /// The database failed.
    #[error("the database failed: {kind}{}", code.as_deref().map(|c| format!(" (code {c})")).unwrap_or_default())]
    Database {
        /// What kind of failure it was.
        kind: DatabaseFailure,
        /// The SQLSTATE (PostgreSQL) or extended result code (SQLite), when
        /// there is one.
        code: Option<String>,
    },
    /// A stored value cannot be what the column holds.
    #[error("the stored value of {column} is not valid")]
    CorruptValue {
        /// The column.
        column: &'static str,
    },
    /// A value is outside the range the database can store.
    #[error("the value of {field} is out of the range the database stores")]
    ValueOutOfRange {
        /// The field.
        field: &'static str,
    },
    /// A text is empty or holds a control character, U+2028 or U+2029.
    #[error("the {field} must be non-empty and hold no control character, U+2028 or U+2029")]
    InvalidText {
        /// The field.
        field: &'static str,
    },
    /// A text is longer than its limit.
    #[error("the {field} is longer than its limit")]
    TooLong {
        /// The field.
        field: &'static str,
    },
    /// A sealed value names a key ID that is neither current nor retired.
    #[error("the sealed value names a key ID the store does not hold")]
    UnknownKeyId,
    /// Two sealing keys share one key ID.
    #[error("two sealing keys share one key ID")]
    DuplicateKeyId,
    /// A sealed value did not open under its key with its row's associated
    /// data.
    #[error("a sealed value does not open: wrong key, wrong row or altered value")]
    SealedValueDoesNotOpen,
    /// A cryptographic operation failed.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    /// No publication has this id or reference.
    #[error("the publication does not exist")]
    PublicationNotFound,
    /// The publication link of an Issue request does not match the
    /// publication row: its media type, length or hash differs.
    #[error("the publication link does not match the stored publication")]
    PublicationMismatch,
    /// The publication is withdrawn and issues no licence.
    #[error("the publication is withdrawn")]
    PublicationWithdrawn,
    /// Another publication has this reference.
    #[error("another publication has this reference")]
    PublicationReferenceTaken,
    /// No licence has this id or reference.
    #[error("the licence does not exist")]
    LicenseNotFound,
    /// The reference belongs to a licence that the request does not repeat.
    #[error("the reference belongs to another licence")]
    ReferenceConflict,
    /// The licence could not be issued.
    #[error(transparent)]
    Issue(#[from] IssueError),
    /// The licence, as it is, refuses the action.
    #[error(transparent)]
    Refused(#[from] Refusal),
    /// The licence changed while it was locked: the change was not written.
    #[error("the licence changed during the transaction")]
    ConcurrentUpdate,
}

impl StoreError {
    /// Whether this is a unique-constraint violation of the database.
    ///
    /// Only a unique violation means that a reference or an id is taken; any
    /// other constraint failure is a defect.
    pub fn is_unique_violation(&self) -> bool {
        matches!(
            self,
            Self::Database {
                kind: DatabaseFailure::UniqueViolation,
                ..
            }
        )
    }
}

/// The kind of a database failure.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DatabaseFailure {
    /// The connection failed or the pool is closed.
    Connection,
    /// No connection became free in time, or a lock was not obtained within
    /// the lock timeout.
    Timeout,
    /// A unique or primary-key constraint was violated.
    UniqueViolation,
    /// Another constraint (check, foreign key, not null) was violated.
    Constraint,
    /// A value read could not be decoded.
    Decode,
    /// A migration failed.
    Migration,
    /// Any other failure.
    Other,
}

impl fmt::Display for DatabaseFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Connection => "connection failed",
            Self::Timeout => "timed out waiting for a connection or a lock",
            Self::UniqueViolation => "unique constraint violated",
            Self::Constraint => "constraint violated",
            Self::Decode => "value could not be decoded",
            Self::Migration => "migration failed",
            Self::Other => "other failure",
        })
    }
}

const SQLITE_CONSTRAINT_CODES: [&str; 11] = [
    "19", "275", "531", "787", "1043", "1299", "1555", "1811", "2067", "2579", "2835",
];

const POSTGRES_LOCK_NOT_AVAILABLE: &str = "55P03";
const SQLITE_LOCK_CODES: [&str; 5] = ["5", "6", "261", "262", "773"];

fn is_lock_code(code: &str) -> bool {
    code == POSTGRES_LOCK_NOT_AVAILABLE || SQLITE_LOCK_CODES.contains(&code)
}

fn is_constraint_code(code: &str) -> bool {
    let postgres_class_23 = code.len() == 5 && code.starts_with("23");
    postgres_class_23 || SQLITE_CONSTRAINT_CODES.contains(&code)
}

pub(crate) fn is_unique_violation(error: &sqlx::Error) -> bool {
    matches!(error, sqlx::Error::Database(e) if e.is_unique_violation())
}

impl From<sqlx::Error> for StoreError {
    fn from(error: sqlx::Error) -> Self {
        let unique = is_unique_violation(&error);
        let kind = match &error {
            sqlx::Error::Database(e) => {
                let code = e.code().map(|c| c.into_owned());
                let kind = if unique {
                    DatabaseFailure::UniqueViolation
                } else if e.is_foreign_key_violation()
                    || e.is_check_violation()
                    || code.as_deref().is_some_and(is_constraint_code)
                {
                    DatabaseFailure::Constraint
                } else if code.as_deref().is_some_and(is_lock_code) {
                    DatabaseFailure::Timeout
                } else {
                    DatabaseFailure::Other
                };
                return Self::Database { kind, code };
            }
            sqlx::Error::Io(_)
            | sqlx::Error::Tls(_)
            | sqlx::Error::Protocol(_)
            | sqlx::Error::PoolClosed
            | sqlx::Error::WorkerCrashed => DatabaseFailure::Connection,
            sqlx::Error::PoolTimedOut => DatabaseFailure::Timeout,
            sqlx::Error::ColumnDecode { .. }
            | sqlx::Error::Decode(_)
            | sqlx::Error::ColumnNotFound(_)
            | sqlx::Error::ColumnIndexOutOfBounds { .. }
            | sqlx::Error::TypeNotFound { .. }
            | sqlx::Error::RowNotFound => DatabaseFailure::Decode,
            sqlx::Error::Migrate(_) => DatabaseFailure::Migration,
            _ => DatabaseFailure::Other,
        };
        Self::Database { kind, code: None }
    }
}

impl From<sqlx::migrate::MigrateError> for StoreError {
    fn from(error: sqlx::migrate::MigrateError) -> Self {
        use sqlx::migrate::MigrateError;
        match error {
            MigrateError::VersionMissing(_)
            | MigrateError::VersionMismatch(_)
            | MigrateError::Dirty(_) => Self::SchemaNotCurrent,
            _ => Self::Database {
                kind: DatabaseFailure::Migration,
                code: None,
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constraint_codes() {
        assert!(is_constraint_code("23505"));
        assert!(is_constraint_code("23514"));
        assert!(is_constraint_code("1299"));
        assert!(!is_constraint_code("42P01"));
        assert!(!is_constraint_code("5"));
        assert!(!is_constraint_code("2314"));
    }

    #[test]
    fn lock_codes() {
        for code in ["55P03", "5", "6", "261", "262", "773"] {
            assert!(is_lock_code(code), "{code}");
        }
        for code in ["57014", "40P01", "517", "19", "55000"] {
            assert!(!is_lock_code(code), "{code}");
        }
    }

    #[test]
    fn a_database_of_another_build_is_not_current() {
        use sqlx::migrate::MigrateError;
        for error in [
            MigrateError::VersionMissing(2),
            MigrateError::VersionMismatch(1),
            MigrateError::Dirty(1),
        ] {
            assert!(matches!(
                StoreError::from(error),
                StoreError::SchemaNotCurrent
            ));
        }
        assert!(matches!(
            StoreError::from(MigrateError::VersionNotPresent(3)),
            StoreError::Database {
                kind: DatabaseFailure::Migration,
                code: None
            }
        ));
    }

    #[test]
    fn display_of_a_database_failure() {
        let error = StoreError::Database {
            kind: DatabaseFailure::Constraint,
            code: Some("23514".to_owned()),
        };
        assert_eq!(
            error.to_string(),
            "the database failed: constraint violated (code 23514)"
        );
        let error = StoreError::Database {
            kind: DatabaseFailure::Timeout,
            code: None,
        };
        assert_eq!(
            error.to_string(),
            "the database failed: timed out waiting for a connection or a lock"
        );
    }
}

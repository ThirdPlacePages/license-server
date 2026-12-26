//! The typed errors of the service: [`AdminError`] for the operator's calls,
//! which the HTTP API and the CLI map to their own codes, and [`ReaderError`]
//! for a reading app's, which carries its HTTP status and Problem Details body.
//!
//! Every message is fixed text: none holds a licence id, a user value, a
//! device value, a path or a key.

use std::fmt;

use lcp_license::interaction::QueryRefusal;
use lcp_license::issue::IssueError;
use lcp_license::lifecycle::{Interaction, Refusal};
use lcp_protocol::problem::{LsdProblem, ProblemDetails};
use lcp_store::error::{DatabaseFailure, StoreError};
use lcp_store::files::FileStoreError;

/// Why an operator's call failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum AdminError {
    /// A value of the request is not valid (HTTP 400).
    #[error("{field} is not valid: {reason}")]
    Invalid {
        /// The field.
        field: &'static str,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// What the request names does not exist (HTTP 404).
    #[error("the {resource} does not exist")]
    NotFound {
        /// What does not exist.
        resource: Resource,
    },
    /// The request conflicts with the state of what it names (HTTP 409).
    #[error("{reason}")]
    Conflict {
        /// What it conflicts with.
        reason: ConflictReason,
    },
    /// The publication is larger than
    /// [`Limits::max_input_bytes`](lcp_publication::limits::Limits::max_input_bytes)
    /// (HTTP 413, record 0013).
    #[error("the publication is larger than the limit of {limit} bytes")]
    PublicationTooLarge {
        /// The limit, in bytes.
        limit: u64,
    },
    /// The publication is hostile, over a limit or cannot be read (HTTP 422,
    /// record 0013).
    #[error("the publication was refused: {reason}")]
    PublicationRejected {
        /// Why: the message of the publication error, which holds no byte of
        /// the input.
        reason: String,
    },
    /// Something the service depends on is not available (HTTP 503).
    #[error("the {what} is not available")]
    Unavailable {
        /// What: `database`, `files` or `signing`.
        what: &'static str,
        /// The failure of the store, when one caused it.
        #[source]
        source: Option<Cause>,
    },
    /// The service failed (HTTP 500).
    #[error("an internal failure of the {what}")]
    Internal {
        /// What failed.
        what: &'static str,
        /// The failure of the store, when one caused it.
        #[source]
        source: Option<Cause>,
    },
}

impl AdminError {
    /// [`AdminError::Unavailable`] with no cause.
    pub fn unavailable(what: &'static str) -> Self {
        Self::Unavailable { what, source: None }
    }

    /// [`AdminError::Internal`] with no cause.
    pub fn internal(what: &'static str) -> Self {
        Self::Internal { what, source: None }
    }
}

/// The failure of the store behind an [`AdminError::Unavailable`] or
/// [`AdminError::Internal`]. Its messages are fixed text, as those of
/// `lcp-store` are: none holds a licence id, a user value, a key or a path.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum Cause {
    /// The database.
    #[error(transparent)]
    Store(#[from] StoreError),
    /// The publication files.
    #[error(transparent)]
    Files(#[from] FileStoreError),
}

/// What an [`AdminError::NotFound`] names.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Resource {
    /// A publication.
    Publication,
    /// A licence.
    License,
}

impl fmt::Display for Resource {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Publication => "publication",
            Self::License => "licence",
        })
    }
}

/// What an [`AdminError::Conflict`] conflicts with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConflictReason {
    /// Another publication has the reference.
    PublicationReferenceTaken,
    /// The publication is withdrawn and issues no licence.
    PublicationWithdrawn,
    /// The reference belongs to a licence that the request does not repeat.
    ReferenceConflict,
    /// The licence, as it is, refuses the action with this LSD failure type.
    Status(LsdProblem),
    /// The licence's status forbids the action.
    StatusForbids,
}

impl fmt::Display for ConflictReason {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PublicationReferenceTaken => {
                f.write_str("another publication has this reference")
            }
            Self::PublicationWithdrawn => f.write_str("the publication is withdrawn"),
            Self::ReferenceConflict => f.write_str("the reference belongs to another licence"),
            Self::Status(problem) => {
                write!(f, "the licence refuses the action: {}", problem.title())
            }
            Self::StatusForbids => f.write_str("the licence, as it is, does not allow this action"),
        }
    }
}

/// Why a reading app's request failed: its HTTP status and its Problem
/// Details body (record 0014).
#[derive(Debug, Clone)]
pub struct ReaderError {
    status: u16,
    problem: Box<ProblemDetails>,
}

impl ReaderError {
    /// The HTTP status of the answer.
    pub fn status(&self) -> u16 {
        self.status
    }

    /// The body of the answer.
    pub fn problem(&self) -> &ProblemDetails {
        &self.problem
    }

    fn new(status: u16, problem: ProblemDetails) -> Self {
        Self {
            status,
            problem: Box::new(problem),
        }
    }

    /// 404 with an `about:blank` problem: what the request names does not
    /// exist.
    pub fn not_found() -> Self {
        Self::new(
            404,
            ProblemDetails::about_blank(404)
                .unwrap_or_else(|| ProblemDetails::lsd(LsdProblem::Server)),
        )
    }

    /// 500 with the LSD `server` problem.
    pub fn server() -> Self {
        Self::new(500, ProblemDetails::lsd(LsdProblem::Server))
    }

    /// 503 with the LSD `server` problem: something the service depends on is
    /// not available.
    pub fn unavailable() -> Self {
        let problem = match ProblemDetails::lsd(LsdProblem::Server).with_status(503) {
            Ok(problem) | Err(problem) => problem,
        };
        Self::new(503, problem)
    }

    /// The answer to an action the licence refuses.
    pub fn from_refusal(refusal: Refusal) -> Self {
        Self::new(refusal.http_status(), refusal.problem_details())
    }

    /// The answer to a query string that was refused.
    pub fn from_query(refusal: QueryRefusal) -> Self {
        Self::new(refusal.http_status(), refusal.problem_details())
    }

    /// 404 with the interaction's own failure type: the licence does not
    /// exist (record 0014).
    pub fn not_found_for(interaction: Interaction) -> Self {
        Self::new(404, interaction.not_found())
    }
}

impl fmt::Display for ReaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the request was answered with status {}", self.status)
    }
}

impl std::error::Error for ReaderError {}

/// The [`AdminError`] of a store failure.
pub(crate) fn admin_from_store(error: StoreError) -> AdminError {
    match error {
        StoreError::PublicationNotFound => AdminError::NotFound {
            resource: Resource::Publication,
        },
        StoreError::LicenseNotFound => AdminError::NotFound {
            resource: Resource::License,
        },
        StoreError::PublicationReferenceTaken => {
            conflict(ConflictReason::PublicationReferenceTaken)
        }
        StoreError::PublicationWithdrawn => conflict(ConflictReason::PublicationWithdrawn),
        StoreError::ReferenceConflict => conflict(ConflictReason::ReferenceConflict),
        StoreError::Refused(Refusal::Conflict) => conflict(ConflictReason::StatusForbids),
        StoreError::Refused(Refusal::Interaction(LsdProblem::RenewDate)) => AdminError::Invalid {
            field: "end",
            reason: "earlier than one hour after the current end",
        },
        StoreError::Refused(Refusal::Interaction(problem)) => {
            conflict(ConflictReason::Status(problem))
        }
        StoreError::InvalidText { field } => AdminError::Invalid {
            field,
            reason: "must be non-empty and hold no control character, U+2028 or U+2029",
        },
        StoreError::TooLong { field } => AdminError::Invalid {
            field,
            reason: "longer than its limit",
        },
        StoreError::ValueOutOfRange { field } => AdminError::Invalid {
            field,
            reason: "out of range",
        },
        StoreError::Issue(error) => admin_from_issue(error),
        error @ StoreError::Database {
            kind: DatabaseFailure::Connection | DatabaseFailure::Timeout,
            ..
        } => AdminError::Unavailable {
            what: "database",
            source: Some(error.into()),
        },
        error => AdminError::Internal {
            what: "database",
            source: Some(error.into()),
        },
    }
}

fn conflict(reason: ConflictReason) -> AdminError {
    AdminError::Conflict { reason }
}

fn admin_from_issue(error: IssueError) -> AdminError {
    let invalid = |field, reason| AdminError::Invalid { field, reason };
    match error {
        IssueError::ForbiddenCharacter { field } => {
            invalid(field, "holds a control character, U+2028 or U+2029")
        }
        IssueError::TemplateNotExpanded { field } => {
            invalid(field, "holds a template expression other than {license_id}")
        }
        IssueError::ValueOutOfRange { field } => invalid(field, "out of range"),
        IssueError::EndBeforeStart => invalid("rights.end", "before rights.start"),
        IssueError::LoanWithoutEnd => invalid("rights.end", "a loan needs an end"),
        IssueError::PurchaseWithEnd => invalid("rights.end", "a purchase has no end"),
        IssueError::MaxEndBeforeEnd => invalid("renewal.max_end", "before rights.end"),
        IssueError::RenewPeriodNotPositive => invalid("renewal.period_days", "must be positive"),
        IssueError::RenewPeriodNotWholeSeconds => {
            invalid("renewal.period_days", "must be a whole number of seconds")
        }
        _ => AdminError::internal("licence issue"),
    }
}

/// The [`ReaderError`] of a store failure; `interaction` is the one asked
/// for, which sets the type of a 404.
pub(crate) fn reader_from_store(
    error: StoreError,
    interaction: Option<Interaction>,
) -> ReaderError {
    match error {
        StoreError::PublicationNotFound | StoreError::LicenseNotFound => match interaction {
            Some(interaction) => ReaderError::not_found_for(interaction),
            None => ReaderError::not_found(),
        },
        StoreError::Refused(refusal) => ReaderError::from_refusal(refusal),
        StoreError::Database {
            kind: DatabaseFailure::Connection | DatabaseFailure::Timeout,
            ..
        } => ReaderError::unavailable(),
        _ => ReaderError::server(),
    }
}

#[cfg(test)]
mod tests {
    use lcp_protocol::problem::ProblemType;

    use super::*;

    #[test]
    fn reader_errors() {
        let not_found = ReaderError::not_found();
        assert_eq!(not_found.status(), 404);
        assert_eq!(not_found.problem().status(), Some(404));
        assert_eq!(not_found.problem().problem_type(), &ProblemType::AboutBlank);
        let unavailable = ReaderError::unavailable();
        assert_eq!(unavailable.status(), 503);
        assert_eq!(unavailable.problem().status(), Some(503));
        assert_eq!(ReaderError::server().status(), 500);
        let register = ReaderError::not_found_for(Interaction::Register);
        assert_eq!(register.status(), 404);
        assert_eq!(register.problem().status(), Some(404));
        assert_eq!(ReaderError::from_refusal(Refusal::Conflict).status(), 409);
        assert_eq!(ReaderError::from_query(QueryRefusal::TooLong).status(), 414);
    }

    #[test]
    fn store_errors_map_to_admin_errors() {
        assert!(matches!(
            admin_from_store(StoreError::PublicationNotFound),
            AdminError::NotFound {
                resource: Resource::Publication
            }
        ));
        assert!(matches!(
            admin_from_store(StoreError::Refused(Refusal::Interaction(
                LsdProblem::RenewDate
            ))),
            AdminError::Invalid { field: "end", .. }
        ));
        assert!(matches!(
            admin_from_store(StoreError::Refused(Refusal::Interaction(
                LsdProblem::ReturnAlready
            ))),
            AdminError::Conflict {
                reason: ConflictReason::Status(LsdProblem::ReturnAlready)
            }
        ));
        assert!(matches!(
            admin_from_store(StoreError::Refused(Refusal::Conflict)),
            AdminError::Conflict {
                reason: ConflictReason::StatusForbids
            }
        ));
        assert!(matches!(
            admin_from_store(StoreError::Issue(IssueError::MaxEndBeforeEnd)),
            AdminError::Invalid {
                field: "renewal.max_end",
                ..
            }
        ));
        assert!(matches!(
            admin_from_store(StoreError::Issue(IssueError::NoProfile)),
            AdminError::Internal { .. }
        ));
        assert!(matches!(
            admin_from_store(StoreError::Database {
                kind: DatabaseFailure::Timeout,
                code: None
            }),
            AdminError::Unavailable {
                what: "database",
                ..
            }
        ));
        assert!(matches!(
            admin_from_store(StoreError::SchemaNotCurrent),
            AdminError::Internal { .. }
        ));
        let error = admin_from_store(StoreError::SchemaNotCurrent);
        assert_eq!(error.to_string(), "an internal failure of the database");
        assert_eq!(
            std::error::Error::source(&error).map(ToString::to_string),
            Some(StoreError::SchemaNotCurrent.to_string())
        );
    }

    #[test]
    fn store_errors_map_to_reader_errors() {
        let error = reader_from_store(StoreError::LicenseNotFound, Some(Interaction::Renew));
        assert_eq!(error.status(), 404);
        assert_eq!(
            error.problem().problem_type(),
            &ProblemType::Lsd(LsdProblem::Renew)
        );
        let error = reader_from_store(StoreError::PublicationNotFound, None);
        assert_eq!(error.problem().problem_type(), &ProblemType::AboutBlank);
        let error = reader_from_store(
            StoreError::Database {
                kind: DatabaseFailure::Connection,
                code: None,
            },
            None,
        );
        assert_eq!(error.status(), 503);
        assert_eq!(
            reader_from_store(StoreError::ConcurrentUpdate, None).status(),
            500
        );
    }
}

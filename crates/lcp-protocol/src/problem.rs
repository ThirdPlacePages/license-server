//! Problem Details (RFC 9457), the error body LSD §3.1 requires.
//!
//! [`ProblemDetails::lsd`] and [`ProblemDetails::about_blank`] make one to serve, and
//! [`parse_problem_details`] reads one. How a faulty body is read is recorded in decision record
//! 0017 (`docs/decisions/0017-reading-and-canonicalising-documents.md`).

use std::fmt;

use crate::build_error::{BuildError, Field};
use crate::json::{self, JsonPointer, JsonType, Limits, Object, Value};
use crate::link::{integer, object};
use crate::text::check_text;
use crate::violation::{ProtocolError, Violation, ViolationKind, Violations};

/// The media type of a Problem Details body (RFC 9457 §6.1).
pub const PROBLEM_MEDIA_TYPE: &str = "application/problem+json";

const ABOUT_BLANK: &str = "about:blank";

/// The failure types of LSD §3.3 to §3.5.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LsdProblem {
    /// The device could not be registered (LSD §3.3).
    Registration,
    /// The publication could not be returned (LSD §3.4).
    Return,
    /// The publication has already been returned (LSD §3.4).
    ReturnAlready,
    /// The publication has already expired (LSD §3.4).
    ReturnExpired,
    /// The publication could not be renewed (LSD §3.5).
    Renew,
    /// The renewal period is incorrect (LSD §3.5).
    RenewDate,
    /// An unexpected error of the server (LSD §3.3 to §3.5).
    Server,
}

impl LsdProblem {
    const ALL: [Self; 7] = [
        Self::Registration,
        Self::Return,
        Self::ReturnAlready,
        Self::ReturnExpired,
        Self::Renew,
        Self::RenewDate,
        Self::Server,
    ];

    /// The value of the `type` member.
    pub fn type_uri(self) -> &'static str {
        match self {
            Self::Registration => "http://readium.org/license-status-document/error/registration",
            Self::Return => "http://readium.org/license-status-document/error/return",
            Self::ReturnAlready => {
                "http://readium.org/license-status-document/error/return/already"
            }
            Self::ReturnExpired => {
                "http://readium.org/license-status-document/error/return/expired"
            }
            Self::Renew => "http://readium.org/license-status-document/error/renew",
            Self::RenewDate => "http://readium.org/license-status-document/error/renew/date",
            Self::Server => "http://readium.org/license-status-document/error/server",
        }
    }

    /// The title, as LSD prints it.
    pub fn title(self) -> &'static str {
        match self {
            Self::Registration => "Your device could not be registered properly.",
            Self::Return => "Your publication could not be returned properly.",
            Self::ReturnAlready => "Your publication has already been returned before.",
            Self::ReturnExpired => "Your publication has already expired.",
            Self::Renew => "Your publication could not be renewed properly.",
            Self::RenewDate => "Incorrect renewal period, your publication could not be renewed.",
            Self::Server => "An unexpected error has occurred.",
        }
    }

    /// The HTTP status of a new problem: the one LSD gives, or 400 for `renew` (LSD: 4xx) and
    /// 500 for `server` (LSD: 5xx).
    pub fn default_status(self) -> u16 {
        match self {
            Self::Registration | Self::Return | Self::Renew => 400,
            Self::ReturnAlready | Self::ReturnExpired | Self::RenewDate => 403,
            Self::Server => 500,
        }
    }

    /// Whether this type is served with `status`: any 4xx for `renew` and any 5xx for `server`, as
    /// LSD says; 400, or 404 for an unknown licence (decision record 0014), for `registration` and
    /// `return`; only the [default](Self::default_status) for the others.
    pub fn allows_status(self, status: u16) -> bool {
        match self {
            Self::Renew => (400..=499).contains(&status),
            Self::Server => (500..=599).contains(&status),
            Self::Registration | Self::Return => status == 400 || status == 404,
            _ => status == self.default_status(),
        }
    }
}

/// What the `type` member of a Problem Details body says.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProblemType {
    /// `about:blank`, which is also what no usable `type` means (RFC 9457 §3.1.1).
    AboutBlank,
    /// One of the failure types of LSD.
    Lsd(LsdProblem),
    /// Any other type, as read from a document.
    Other(String),
}

impl ProblemType {
    fn from_uri(uri: &str) -> Self {
        if uri == ABOUT_BLANK {
            return Self::AboutBlank;
        }
        LsdProblem::ALL
            .into_iter()
            .find(|problem| problem.type_uri() == uri)
            .map_or_else(|| Self::Other(uri.to_owned()), Self::Lsd)
    }
}

/// A Problem Details body: one made to be served, or one read.
///
/// Problem Details are not signed, so they have no canonical form. A body can name a licence or a
/// device, so [`Debug`](fmt::Debug) shows only the type, the status and the warnings.
#[derive(Clone, PartialEq, Eq)]
pub struct ProblemDetails {
    json: Object,
    problem_type: ProblemType,
    title: Option<String>,
    status: Option<u16>,
    detail: Option<String>,
    warnings: Violations,
}

impl fmt::Debug for ProblemDetails {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProblemDetails")
            .field("problem_type", &self.problem_type)
            .field("status", &self.status)
            .field("warnings", &self.warnings)
            .finish_non_exhaustive()
    }
}

impl ProblemDetails {
    /// The LSD failure `problem`, with its type, title and
    /// [default status](LsdProblem::default_status).
    pub fn lsd(problem: LsdProblem) -> Self {
        Self::new(
            ProblemType::Lsd(problem),
            problem.type_uri(),
            problem.title(),
            problem.default_status(),
        )
    }

    /// An `about:blank` problem, titled with the reason phrase of `status` (RFC 9457 §4.2.1;
    /// the phrases of RFC 9110 §15.5 and §15.6, and of RFC 6585 §4 for 429).
    ///
    /// `None` for any status but 400, 401, 403, 404, 405, 409, 413, 414, 422, 429 and 503.
    pub fn about_blank(status: u16) -> Option<Self> {
        let title = reason_phrase(status)?;
        Some(Self::new(
            ProblemType::AboutBlank,
            ABOUT_BLANK,
            title,
            status,
        ))
    }

    fn new(problem_type: ProblemType, type_uri: &str, title: &str, status: u16) -> Self {
        let string = |text: &str| Value::String(text.to_owned());
        Self {
            json: object([
                Some(("type", string(type_uri))),
                Some(("title", string(title))),
                Some(("status", integer(status.into()))),
            ]),
            problem_type,
            title: Some(title.to_owned()),
            status: Some(status),
            detail: None,
            warnings: Violations::default(),
        }
    }

    /// The same problem with another `status`, without any warning about the one it replaces.
    ///
    /// Gives the problem back, unchanged, as the error unless the type is an LSD one that
    /// [allows](LsdProblem::allows_status) `status`: the title of an `about:blank` problem names
    /// its status, and the statuses of other types are unknown.
    #[allow(clippy::result_large_err)]
    pub fn with_status(mut self, status: u16) -> Result<Self, Self> {
        match self.problem_type {
            ProblemType::Lsd(problem) if problem.allows_status(status) => {
                set(&mut self.json, "status", integer(status.into()));
                self.warnings
                    .remove_at(&JsonPointer::root().member("status"));
                self.status = Some(status);
                Ok(self)
            }
            _ => Err(self),
        }
    }

    /// The same problem with `detail`, which holds no U+0000 to U+001F, U+2028 or U+2029.
    pub fn with_detail(mut self, detail: String) -> Result<Self, BuildError> {
        let field = Field {
            name: "detail",
            index: None,
        };
        check_text(&detail, field)?;
        set(&mut self.json, "detail", Value::String(detail.clone()));
        self.warnings
            .remove_at(&JsonPointer::root().member("detail"));
        self.detail = Some(detail);
        Ok(self)
    }

    /// The type of the problem.
    pub fn problem_type(&self) -> &ProblemType {
        &self.problem_type
    }

    /// The summary of the problem type.
    pub fn title(&self) -> Option<&str> {
        self.title.as_deref()
    }

    /// The HTTP status code.
    pub fn status(&self) -> Option<u16> {
        self.status
    }

    /// The explanation of this occurrence of the problem.
    pub fn detail(&self) -> Option<&str> {
        self.detail.as_deref()
    }

    /// What is wrong with the members of a body that was read.
    pub fn warnings(&self) -> &Violations {
        &self.warnings
    }

    /// The whole tree, extension members and ignored members included.
    pub fn as_json(&self) -> &Object {
        &self.json
    }

    /// The tree, compact, members in their order ([`Value::to_json_bytes`]).
    pub fn to_json_bytes(&self) -> Vec<u8> {
        Value::Object(self.json.clone()).to_json_bytes()
    }
}

/// Reads a Problem Details body (RFC 9457 §3).
///
/// Only input that is not JSON within `limits`, or not an object, is refused. A member of the
/// wrong type is ignored, with a warning (RFC 9457 §3.1), and so is a `status` that is not an
/// integer from 100 to 599. A missing `type` or `title` is warned about (LSD §3.1).
pub fn parse_problem_details(
    input: &[u8],
    limits: Limits,
) -> Result<ProblemDetails, ProtocolError> {
    match json::parse(input, limits)? {
        Value::Object(json) => Ok(read_problem(json)),
        _ => {
            let mut errors = Violations::default();
            errors.push(Violation {
                path: JsonPointer::root(),
                kind: ViolationKind::WrongType {
                    expected: JsonType::Object,
                },
                requirement: "LSD-3.1-1",
            });
            Err(ProtocolError::Invalid(errors))
        }
    }
}

fn read_problem(json: Object) -> ProblemDetails {
    let mut warnings = Violations::default();
    for name in ["type", "title"] {
        if json.get(name).is_none() {
            warn(
                &mut warnings,
                name,
                ViolationKind::MissingMember,
                "LSD-3.1-2",
            );
        }
    }
    let type_uri = read_member(&json, "type", "LSD-3.1-2", text, &mut warnings);
    let title = read_member(&json, "title", "LSD-3.1-2", text, &mut warnings);
    let status = read_member(&json, "status", "LSD-3.1-1", http_status, &mut warnings);
    let detail = read_member(&json, "detail", "LSD-3.1-1", text, &mut warnings);
    // `instance` has no accessor, but RFC 9457 §3.1 ignores it too when it is not a string.
    read_member(&json, "instance", "LSD-3.1-1", text, &mut warnings);

    ProblemDetails {
        problem_type: type_uri.map_or(ProblemType::AboutBlank, ProblemType::from_uri),
        title: title.map(str::to_owned),
        status,
        detail: detail.map(str::to_owned),
        warnings,
        json,
    }
}

fn read_member<'a, T>(
    json: &'a Object,
    name: &str,
    requirement: &'static str,
    read: fn(&'a Value) -> Result<T, ViolationKind>,
    warnings: &mut Violations,
) -> Option<T> {
    read(json.get(name)?)
        .map_err(|kind| warn(warnings, name, kind, requirement))
        .ok()
}

fn warn(warnings: &mut Violations, name: &str, kind: ViolationKind, requirement: &'static str) {
    warnings.push(Violation {
        path: JsonPointer::root().member(name),
        kind,
        requirement,
    });
}

fn text(value: &Value) -> Result<&str, ViolationKind> {
    value.as_str().ok_or(ViolationKind::WrongType {
        expected: JsonType::String,
    })
}

fn http_status(value: &Value) -> Result<u16, ViolationKind> {
    let number = value.as_number().ok_or(ViolationKind::WrongType {
        expected: JsonType::Number,
    })?;
    number
        .as_u64()
        .and_then(|number| u16::try_from(number).ok())
        .filter(|status| (100..=599).contains(status))
        .ok_or(ViolationKind::OutOfRange)
}

fn set(object: &mut Object, name: &str, value: Value) {
    match object.members.iter_mut().find(|(member, _)| member == name) {
        Some((_, old)) => *old = value,
        None => object.members.push((name.to_owned(), value)),
    }
}

fn reason_phrase(status: u16) -> Option<&'static str> {
    Some(match status {
        400 => "Bad Request",
        401 => "Unauthorized",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        409 => "Conflict",
        413 => "Content Too Large",
        414 => "URI Too Long",
        422 => "Unprocessable Content",
        429 => "Too Many Requests",
        503 => "Service Unavailable",
        _ => return None,
    })
}

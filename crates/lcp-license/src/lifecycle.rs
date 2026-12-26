//! The lifecycle of a licence: the status of a record at a time (LSD §2.3),
//! its two `updated` timestamps (LSD §2.4), what the status offers and how far
//! a renewal can go (LSD §2.6), the events of LSD §2.7, the values a client
//! sends, devices, refusals and the repeated-`reference` rule.
//!
//! The rules are records 0014, 0015 and 0021. Everything here is a function of
//! its arguments, the current time among them.

use std::fmt;

use lcp_protocol::problem::{LsdProblem, ProblemDetails};
use lcp_protocol::status::{EventType, Status};
use lcp_protocol::timestamp::Timestamp;

use crate::issue::IssueRequest;
use crate::record::{LicenseKind, LicenseRecord, StoredStatus};

/// The status of `record` at `now` (LSD §2.3).
///
/// A licence stored `ready` or `active` is `expired` from its `rights.end` on;
/// the other stored statuses do not change with time.
pub fn status_at(record: &LicenseRecord, now: Timestamp) -> Status {
    let ended = record.rights.end.is_some_and(|end| end <= now);
    match record.status {
        StoredStatus::Ready | StoredStatus::Active if ended => Status::Expired,
        StoredStatus::Ready => Status::Ready,
        StoredStatus::Active => Status::Active,
        StoredStatus::Returned => Status::Returned,
        StoredStatus::Cancelled => Status::Cancelled,
        StoredStatus::Revoked => Status::Revoked,
    }
}

/// When the License Document was last updated, `updated.license` (LSD §2.4):
/// the licence's `updated`, else its `issued`.
pub fn license_updated(record: &LicenseRecord) -> Timestamp {
    record.updated.unwrap_or(record.issued)
}

/// When the Status Document was last updated, `updated.status` (LSD §2.4): the
/// time of the last stored change, or `rights.end` once the licence has
/// expired.
pub fn status_updated_at(record: &LicenseRecord, now: Timestamp) -> Timestamp {
    match (status_at(record, now), record.rights.end) {
        (Status::Expired, Some(end)) => end,
        _ => record.status_updated,
    }
}

/// The interactions of LSD §3 that a licence offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Offers {
    /// A device can register.
    pub register: bool,
    /// The loan can be renewed.
    pub renew: bool,
    /// The loan can be returned.
    pub return_license: bool,
}

/// What `record` offers at `now` (record 0014).
///
/// Registration is offered while the licence is `ready` or `active`. A loan in
/// one of those can be returned, and renewed while its end is before the
/// maximum end. A purchase can be neither returned nor renewed.
pub fn offers(record: &LicenseRecord, now: Timestamp) -> Offers {
    let open = matches!(status_at(record, now), Status::Ready | Status::Active);
    match record.kind {
        LicenseKind::Loan(terms) => Offers {
            register: open,
            renew: open && record.rights.end.is_some_and(|end| end < terms.max_end),
            return_license: open,
        },
        LicenseKind::Purchase => Offers {
            register: open,
            ..Offers::default()
        },
    }
}

/// The latest end a renewal can give, `potential_rights.end` (LSD §2.6): the
/// loan's maximum end while a renewal is [offered](offers), else `None`.
pub fn potential_end(record: &LicenseRecord, now: Timestamp) -> Option<Timestamp> {
    match record.kind {
        LicenseKind::Loan(terms) if offers(record, now).renew => Some(terms.max_end),
        _ => None,
    }
}

/// When the licence ended, from which the retention period of its device data
/// runs (record 0015), or `None` while it is `ready` or `active`.
///
/// An expired licence ended at its `rights.end`. A returned, revoked or
/// cancelled one ended at its `ended_at`; should a record lack it, at the last
/// change of its status.
pub fn ended_at(record: &LicenseRecord, now: Timestamp) -> Option<Timestamp> {
    match status_at(record, now) {
        Status::Ready | Status::Active => None,
        Status::Expired => record.rights.end,
        Status::Returned | Status::Cancelled | Status::Revoked => {
            Some(record.ended_at.unwrap_or(record.status_updated))
        }
    }
}

/// The `id` or `name` that a client sends in an interaction (LSD §3.3 to §3.5).
///
/// It is not empty, is at most [`MAX_CHARS`](Self::MAX_CHARS) characters and
/// holds no control character, U+2028 or U+2029 (record 0014). It identifies a
/// device, and a name can name a person, so [`Debug`](fmt::Debug) never shows
/// it.
#[derive(Clone, PartialEq, Eq)]
pub struct ClientValue(String);

impl ClientValue {
    /// The most characters a value has.
    pub const MAX_CHARS: usize = 255;

    /// Checks a value, already decoded from the request.
    ///
    /// # Errors
    ///
    /// The [`ClientValueError`] of the first rule the value breaks: it is
    /// empty, too long or holds a forbidden character, in this order.
    pub fn new(value: impl Into<String>) -> Result<Self, ClientValueError> {
        let value = value.into();
        if value.is_empty() {
            return Err(ClientValueError::Empty);
        }
        if value.chars().nth(Self::MAX_CHARS).is_some() {
            return Err(ClientValueError::TooLong);
        }
        if value
            .chars()
            .any(|c| c.is_control() || matches!(c, '\u{2028}' | '\u{2029}'))
        {
            return Err(ClientValueError::ForbiddenCharacter);
        }
        Ok(Self(value))
    }

    /// The value.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for ClientValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("ClientValue(<redacted>)")
    }
}

/// Why a [`ClientValue`] was refused.
///
/// No message holds the value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum ClientValueError {
    /// The value is empty.
    #[error("a device value is empty")]
    Empty,
    /// The value has more than [`ClientValue::MAX_CHARS`] characters.
    #[error("a device value is at most 255 characters")]
    TooLong,
    /// The value holds a control character, U+2028 or U+2029.
    #[error("a device value holds no control character, U+2028 or U+2029")]
    ForbiddenCharacter,
}

/// What a client sent about itself in an interaction. Return and renew may send
/// neither value (LSD §3.4, §3.5), and an action of the provider has none.
///
/// [`Debug`](fmt::Debug) shows only which values are present.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct Client {
    /// The device identifier: the `id` parameter.
    pub id: Option<ClientValue>,
    /// The device name: the `name` parameter.
    pub name: Option<ClientValue>,
}

impl fmt::Debug for Client {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        fn presence(value: Option<&ClientValue>) -> &'static str {
            if value.is_some() { "present" } else { "absent" }
        }
        f.debug_struct("Client")
            .field("id", &format_args!("{}", presence(self.id.as_ref())))
            .field("name", &format_args!("{}", presence(self.name.as_ref())))
            .finish()
    }
}

/// An element of the `events` member of a Status Document (LSD §2.7), which
/// lists them oldest first.
///
/// An action of the provider carries an empty [`Client`].
/// [`Debug`](fmt::Debug) shows the type, the time and which client values there
/// are.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LicenseEvent {
    /// What happened: the `type` member.
    pub event_type: EventType,
    /// When it happened.
    pub timestamp: Timestamp,
    /// What the client sent: the `id` and `name` members.
    pub client: Client,
}

/// A device registered for a licence.
///
/// [`Debug`](fmt::Debug) shows only when it first registered.
#[derive(Clone, PartialEq, Eq)]
pub struct Device {
    /// The identifier the device gave.
    pub id: ClientValue,
    /// The name the device gave.
    pub name: ClientValue,
    /// When it first registered.
    pub first_registered: Timestamp,
}

impl fmt::Debug for Device {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Device")
            .field("first_registered", &self.first_registered)
            .finish_non_exhaustive()
    }
}

/// The devices registered for a licence, as a registration needs to know them.
/// The caller reads them while it holds the licence's lock.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Registrations {
    /// How many devices are registered.
    pub count: u32,
    /// Whether the registering `id` is one of them.
    pub known: bool,
}

/// The provider's settings that a registration is decided on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Policy {
    /// The most devices a licence can have registered (record 0015).
    pub max_devices: u32,
}

/// An interaction that a reading app asks for (LSD §3.3 to §3.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Interaction {
    /// Register a device (LSD §3.3).
    Register,
    /// Renew a loan (LSD §3.5).
    Renew,
    /// Return a loan (LSD §3.4).
    Return,
}

impl Interaction {
    /// The interaction's own failure type.
    pub fn problem(self) -> LsdProblem {
        match self {
            Self::Register => LsdProblem::Registration,
            Self::Renew => LsdProblem::Renew,
            Self::Return => LsdProblem::Return,
        }
    }

    /// The answer to an interaction on a licence that does not exist: 404 with
    /// the interaction's type (record 0014).
    pub fn not_found(self) -> ProblemDetails {
        // These three types allow 404; either side is the problem.
        match ProblemDetails::lsd(self.problem()).with_status(404) {
            Ok(problem) | Err(problem) => problem,
        }
    }
}

/// Why an action on a licence was refused. Nothing changes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum Refusal {
    /// A failure of LSD §3.3 to §3.5, answered with the type's
    /// [default status](LsdProblem::default_status).
    #[error("refused with the LSD problem type {}", .0.type_uri())]
    Interaction(LsdProblem),
    /// An action of the provider that the licence, as it is, does not allow:
    /// one its status forbids, or an Issue whose `reference` belongs to another
    /// licence.
    #[error("the licence's status does not allow this action")]
    Conflict,
}

impl Refusal {
    /// The HTTP status of the answer.
    pub fn http_status(self) -> u16 {
        match self {
            Self::Interaction(problem) => problem.default_status(),
            Self::Conflict => 409,
        }
    }

    /// The body of the answer.
    pub fn problem_details(self) -> ProblemDetails {
        match self {
            Self::Interaction(problem) => ProblemDetails::lsd(problem),
            // `about_blank` knows 409, so the fallback is never taken.
            Self::Conflict => ProblemDetails::about_blank(409)
                .unwrap_or_else(|| ProblemDetails::lsd(LsdProblem::Server)),
        }
    }
}

/// What an accepted action does to a licence.
///
/// `record` is the record to store, its `version` already raised when
/// `changed`. When `changed` is false nothing is written, as for a revocation
/// of a revoked licence (record 0014).
///
/// [`Debug`](fmt::Debug) shows the record as its own `Debug` does, the type of
/// the event and whether a device is added.
#[derive(Clone, PartialEq, Eq)]
pub struct Transition {
    /// The record after the action.
    pub record: LicenseRecord,
    /// The event to add.
    pub event: Option<LicenseEvent>,
    /// The device to add.
    pub new_device: Option<Device>,
    /// Whether anything is to be written.
    pub changed: bool,
}

impl fmt::Debug for Transition {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Transition")
            .field("record", &self.record)
            .field("event", &self.event.as_ref().map(|event| event.event_type))
            .field("new_device", &self.new_device.is_some())
            .field("changed", &self.changed)
            .finish()
    }
}

/// Whether an Issue that repeats the `reference` of `existing` is for the same
/// licence: the publication and `user.id` match, both absent counting as equal
/// (record 0015).
///
/// On `Ok` the caller answers with the existing licence (`200`) and does not
/// issue.
///
/// # Errors
///
/// [`Refusal::Conflict`] (`409`) when the publication or `user.id` differs.
pub fn repeated_issue(existing: &LicenseRecord, request: &IssueRequest) -> Result<(), Refusal> {
    if existing.publication_id == request.publication_id && existing.user.id == request.user.id {
        Ok(())
    } else {
        Err(Refusal::Conflict)
    }
}

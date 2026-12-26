//! The Status Document of LSD §2: the state of a licence and the interactions it offers.
//!
//! [`parse_status`] reads one into a [`StatusDocument`], which keeps the whole tree as read,
//! unknown members included. What refuses a document and what only warns is recorded in decision
//! record 0017 (`docs/decisions/0017-reading-and-canonicalising-documents.md`).
//! [`NewStatusDocument`] builds one.

use std::fmt;

use time::OffsetDateTime;

use crate::json::{Object, Value};
use crate::link::Link;
use crate::violation::Violations;

mod build;
mod parse;

pub use build::{NewEvent, NewStatusDocument};
pub use parse::parse_status;

/// The media type of a Status Document (LSD §2.1).
pub const STATUS_MEDIA_TYPE: &str = "application/vnd.readium.license.status.v1.0+json";

/// A Status Document that breaks no rule that refuses it.
///
/// [`Debug`](fmt::Debug) leaves out the licence id, the message and the tree.
#[derive(Clone, PartialEq, Eq)]
pub struct StatusDocument {
    json: Object,
    id: String,
    status: Status,
    message: String,
    updated: Updated,
    links: Vec<Link>,
    potential_rights_end: Option<OffsetDateTime>,
    events: Vec<Event>,
    warnings: Violations,
}

impl StatusDocument {
    /// The identifier of the License Document this is the status of.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// The status of the licence.
    pub fn status(&self) -> Status {
        self.status
    }

    /// The message meant for the user about the status.
    pub fn message(&self) -> &str {
        &self.message
    }

    /// When the License Document and the Status Document were last updated.
    pub fn updated(&self) -> &Updated {
        &self.updated
    }

    /// The links, at least one of them with the relation `license`.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// The latest end the licence could be given, the `potential_rights.end` member.
    pub fn potential_rights_end(&self) -> Option<OffsetDateTime> {
        self.potential_rights_end
    }

    /// The events, in document order; empty when the member is absent.
    pub fn events(&self) -> &[Event] {
        &self.events
    }

    /// The breaches that did not refuse the document.
    pub fn warnings(&self) -> &Violations {
        &self.warnings
    }

    /// The whole tree as read, unknown members included.
    pub fn as_json(&self) -> &Object {
        &self.json
    }

    /// The tree, compact, members in their order ([`Value::to_json_bytes`]).
    pub fn to_json_bytes(&self) -> Vec<u8> {
        Value::Object(self.json.clone()).to_json_bytes()
    }
}

impl fmt::Debug for StatusDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StatusDocument")
            .field("status", &self.status)
            .field("updated", &self.updated)
            .field("links", &self.links)
            .field("potential_rights_end", &self.potential_rights_end)
            .field("events", &self.events)
            .field("warnings", &self.warnings)
            .finish_non_exhaustive()
    }
}

/// The `updated` member of a Status Document (LSD §2.4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Updated {
    license: OffsetDateTime,
    status: OffsetDateTime,
}

impl Updated {
    /// When the License Document was last updated.
    pub fn license(&self) -> OffsetDateTime {
        self.license
    }

    /// When the Status Document was last updated.
    pub fn status(&self) -> OffsetDateTime {
        self.status
    }
}

/// The status of a licence, one of the values of LSD §2.3.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Status {
    /// Available, and not yet accessed by the user.
    Ready,
    /// Active, with a device registered.
    Active,
    /// Invalidated by the issuer.
    Revoked,
    /// Invalidated by the user.
    Returned,
    /// Cancelled before activation.
    Cancelled,
    /// Expired.
    Expired,
}

impl Status {
    const ALL: [Self; 6] = [
        Self::Ready,
        Self::Active,
        Self::Revoked,
        Self::Returned,
        Self::Cancelled,
        Self::Expired,
    ];

    /// The value of the `status` member.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Ready => "ready",
            Self::Active => "active",
            Self::Revoked => "revoked",
            Self::Returned => "returned",
            Self::Cancelled => "cancelled",
            Self::Expired => "expired",
        }
    }

    fn from_value(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|status| status.as_str() == value)
    }
}

/// The kind of an [`Event`], one of the values of LSD §2.7.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EventType {
    /// A device registered.
    Register,
    /// The licence was renewed.
    Renew,
    /// The licence was returned.
    Return,
    /// The licence was revoked.
    Revoke,
    /// The licence was cancelled.
    Cancel,
}

impl EventType {
    const ALL: [Self; 5] = [
        Self::Register,
        Self::Renew,
        Self::Return,
        Self::Revoke,
        Self::Cancel,
    ];

    /// The value of an event's `type` member.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Register => "register",
            Self::Renew => "renew",
            Self::Return => "return",
            Self::Revoke => "revoke",
            Self::Cancel => "cancel",
        }
    }

    fn from_value(value: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|event_type| event_type.as_str() == value)
    }
}

/// An element of the `events` member (LSD §2.7).
///
/// Every member is optional, as the Readium status schema requires none. [`Debug`](fmt::Debug)
/// leaves out the device's `id` and `name`.
#[derive(Clone, PartialEq, Eq)]
pub struct Event {
    event_type: Option<EventType>,
    name: Option<String>,
    id: Option<String>,
    timestamp: Option<OffsetDateTime>,
}

impl Event {
    /// What happened, the `type` member.
    pub fn event_type(&self) -> Option<EventType> {
        self.event_type
    }

    /// The name the client gave.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The identifier the client gave.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// When the event occurred.
    pub fn timestamp(&self) -> Option<OffsetDateTime> {
        self.timestamp
    }
}

impl fmt::Debug for Event {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Event")
            .field("event_type", &self.event_type)
            .field("timestamp", &self.timestamp)
            .finish_non_exhaustive()
    }
}

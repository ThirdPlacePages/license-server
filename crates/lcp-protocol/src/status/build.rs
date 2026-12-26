use std::fmt;

use super::parse::read_status;
use super::{EventType, Status, StatusDocument};
use crate::build_error::{BuildError, Field, refuse_warnings};
use crate::json::{Array, Value};
use crate::link::{LinkRelation, NewLink, check_distinct, object, write_link};
use crate::text::check_text;
use crate::timestamp::Timestamp;

/// A Status Document to build (LSD §2).
///
/// [`Debug`](fmt::Debug) leaves out the licence id and the message.
#[derive(Clone, PartialEq, Eq)]
pub struct NewStatusDocument {
    /// The identifier of the licence this is the status of, not empty.
    pub id: String,
    /// The status of the licence.
    pub status: Status,
    /// The message meant for the user about the status.
    pub message: String,
    /// When the License Document was last updated.
    pub updated_license: Timestamp,
    /// When the Status Document was last updated.
    pub updated_status: Timestamp,
    /// The links, in order: at least one with the relation `license`, none of those templated,
    /// each with a `profile` when there are several (LSD §3.2). `register` and `return` links are
    /// templated (LSD §3.3, §3.4), and no link has a `length` or `hash` (LSD §2.5).
    pub links: Vec<NewLink>,
    /// The latest end the licence could be given; `potential_rights` is omitted when `None`.
    pub potential_rights_end: Option<Timestamp>,
    /// The events, in order; the member is omitted when there is none.
    pub events: Vec<NewEvent>,
}

/// An element of the `events` member to write (LSD §2.7).
///
/// [`Debug`](fmt::Debug) leaves out the device's `id` and `name`.
#[derive(Clone, PartialEq, Eq)]
pub struct NewEvent {
    /// What happened, the `type` member.
    pub event_type: EventType,
    /// When the event occurred.
    pub timestamp: Timestamp,
    /// The identifier the client gave.
    pub id: Option<String>,
    /// The name the client gave.
    pub name: Option<String>,
}

impl fmt::Debug for NewStatusDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewStatusDocument")
            .field("status", &self.status)
            .field("updated_license", &self.updated_license)
            .field("updated_status", &self.updated_status)
            .field("links", &self.links)
            .field("potential_rights_end", &self.potential_rights_end)
            .field("events", &self.events)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for NewEvent {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewEvent")
            .field("event_type", &self.event_type)
            .field("timestamp", &self.timestamp)
            .finish_non_exhaustive()
    }
}

impl NewStatusDocument {
    /// Checks every value, writes the document and reads it back as [`parse_status`] would.
    ///
    /// [`parse_status`]: super::parse_status
    pub fn build(self) -> Result<StatusDocument, BuildError> {
        check_text(&self.id, field("id", None))?;
        if self.id.is_empty() {
            let field = field("id", None);
            return Err(BuildError::Empty { field });
        }
        check_text(&self.message, field("message", None))?;
        let links = write_links(&self.links)?;
        let events = self
            .events
            .into_iter()
            .enumerate()
            .map(|(index, event)| event.write(index))
            .collect::<Result<Vec<_>, _>>()?;

        let updated = object([
            Some(("license", date(self.updated_license))),
            Some(("status", date(self.updated_status))),
        ]);
        let potential_rights = self
            .potential_rights_end
            .map(|end| Value::Object(object([Some(("end", date(end)))])));
        let events = (!events.is_empty()).then_some(Value::Array(Array { items: events }));

        let json = object([
            Some(("id", Value::String(self.id))),
            Some(("status", Value::String(self.status.as_str().to_owned()))),
            Some(("message", Value::String(self.message))),
            Some(("updated", Value::Object(updated))),
            Some(("links", links)),
            potential_rights.map(|rights| ("potential_rights", rights)),
            events.map(|events| ("events", events)),
        ]);
        let document = read_status(json).map_err(BuildError::NotReadable)?;
        refuse_warnings(document.warnings())?;
        Ok(document)
    }
}

impl NewEvent {
    fn write(self, index: usize) -> Result<Value, BuildError> {
        for (name, text) in [("events[].name", &self.name), ("events[].id", &self.id)] {
            if let Some(text) = text {
                check_text(text, field(name, Some(index)))?;
            }
        }
        let event_type = self.event_type.as_str().to_owned();
        Ok(Value::Object(object([
            Some(("type", Value::String(event_type))),
            self.name.map(|name| ("name", Value::String(name))),
            self.id.map(|id| ("id", Value::String(id))),
            Some(("timestamp", date(self.timestamp))),
        ])))
    }
}

fn write_links(links: &[NewLink]) -> Result<Value, BuildError> {
    let items = links
        .iter()
        .enumerate()
        .map(|(index, link)| write_status_link(link, index))
        .collect::<Result<Vec<_>, _>>()?;
    check_license_links(links)?;
    check_distinct(&items)?;
    Ok(Value::Array(Array { items }))
}

fn write_status_link(link: &NewLink, index: usize) -> Result<Value, BuildError> {
    let refused = |name| field(name, Some(index));
    let needs_template = matches!(link.rel, LinkRelation::Register | LinkRelation::Return);
    if needs_template && !link.templated {
        let field = refused("links[].href");
        return Err(BuildError::NotTemplated { field });
    }
    if link.length.is_some() {
        let field = refused("links[].length");
        return Err(BuildError::MemberNotAllowed { field });
    }
    if link.hash.is_some() {
        let field = refused("links[].hash");
        return Err(BuildError::MemberNotAllowed { field });
    }
    write_link(link, index, link.rel != LinkRelation::License)
}

fn check_license_links(links: &[NewLink]) -> Result<(), BuildError> {
    let rel = LinkRelation::License;
    let license_links = || links.iter().enumerate().filter(|(_, link)| link.rel == rel);
    match license_links().count() {
        0 => Err(BuildError::MissingLink { rel }),
        1 => Ok(()),
        _ => match license_links().find(|(_, link)| link.profile.is_none()) {
            Some((index, _)) => Err(BuildError::MissingProfile {
                field: field("links[].profile", Some(index)),
            }),
            None => Ok(()),
        },
    }
}

fn field(name: &'static str, index: Option<usize>) -> Field {
    Field { name, index }
}

fn date(value: Timestamp) -> Value {
    Value::String(value.to_string())
}

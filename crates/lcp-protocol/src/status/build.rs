//! Building Status Documents: only what decision records 0010 and 0011 let us write.

use super::parse::read_status;
use super::{EventType, Status, StatusDocument};
use crate::build_error::{BuildError, Field};
use crate::json::{Array, Value};
use crate::link::{LinkRelation, NewLink, check_distinct, object, write_link};
use crate::text::check_text;
use crate::timestamp::Timestamp;

/// A Status Document to build (LSD §2).
#[derive(Debug, Clone, PartialEq, Eq)]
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
    /// The links, in order: at least one with the relation `license`, none of those templated.
    pub links: Vec<NewLink>,
    /// The latest end the licence could be given; `potential_rights` is omitted when `None`.
    pub potential_rights_end: Option<Timestamp>,
    /// The events, in order; the member is omitted when there is none.
    pub events: Vec<NewEvent>,
}

/// An element of the `events` member to write (LSD §2.7).
#[derive(Debug, Clone, PartialEq, Eq)]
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
        read_status(json).map_err(BuildError::NotReadable)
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

impl StatusDocument {
    /// The tree, compact, members in their order ([`Value::to_json_bytes`]).
    pub fn to_json_bytes(&self) -> Vec<u8> {
        Value::Object(self.json.clone()).to_json_bytes()
    }
}

/// The `links` array: distinct links, with a `license` link, no `license` link templated.
fn write_links(links: &[NewLink]) -> Result<Value, BuildError> {
    let items = links
        .iter()
        .enumerate()
        .map(|(index, link)| write_link(link, index, link.rel != LinkRelation::License))
        .collect::<Result<Vec<_>, _>>()?;
    let rel = LinkRelation::License;
    if !links.iter().any(|link| link.rel == rel) {
        return Err(BuildError::MissingLink { rel });
    }
    check_distinct(&items)?;
    Ok(Value::Array(Array { items }))
}

fn field(name: &'static str, index: Option<usize>) -> Field {
    Field { name, index }
}

fn date(value: Timestamp) -> Value {
    Value::String(value.to_string())
}

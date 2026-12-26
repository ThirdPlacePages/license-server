use super::{Event, EventType, Status, StatusDocument, Updated};
use crate::extract::{Checker, Presence};
use crate::json::{self, JsonPointer, JsonType, Limits, Object, Value};
use crate::link::{Link, LinkRules, read_links};
use crate::violation::{ProtocolError, Violation, ViolationKind, Violations};

const STATUS_LINK_RULES: LinkRules = LinkRules {
    element: "LSD-2.5-1",
    href: "LSD-2.5-2",
    rel: "LSD-2.5-3",
    title: "LSD-2.5-4",
    media_type: "LSD-2.5-5",
    templated: "LSD-2.5-6",
    profile: "LSD-2.5-7",
    duplicate: "LSD-schema-3",
};

/// Reads a Status Document (LSD §2).
///
/// The input is parsed as [`json::parse`] does, within `limits`. A refused document gives all the
/// errors found; a document that is kept records its warnings.
pub fn parse_status(input: &[u8], limits: Limits) -> Result<StatusDocument, ProtocolError> {
    match json::parse(input, limits)? {
        Value::Object(json) => read_status(json),
        _ => {
            let mut errors = Violations::default();
            errors.push(Violation {
                path: JsonPointer::root(),
                kind: ViolationKind::WrongType {
                    expected: JsonType::Object,
                },
                requirement: "LSD-2.1-2",
            });
            Err(ProtocolError::Invalid(errors))
        }
    }
}

/// Reads the members of a Status Document from its tree.
pub(crate) fn read_status(json: Object) -> Result<StatusDocument, ProtocolError> {
    let mut checker = Checker::new();
    let root = JsonPointer::root();

    let id = checker.string(&json, &root, "id", Presence::Required, "LSD-2.2-1");
    let message = checker.string(&json, &root, "message", Presence::Required, "LSD-2.2-3");
    let status = checker.string(&json, &root, "status", Presence::Required, "LSD-2.2-2");
    let status = enumerated(
        &mut checker,
        status,
        Status::from_value,
        &root,
        "status",
        "LSD-2.3-1",
    );
    let updated = checker
        .object(&json, &root, "updated", Presence::Required, "LSD-2.4-1")
        .and_then(|updated| read_updated(&mut checker, updated, &root.member("updated")));
    let links = checker
        .array(&json, &root, "links", Presence::Required, "LSD-2.5-1")
        .map(|links| read_status_links(&mut checker, links, &root.member("links")));
    let potential_rights_end = checker
        .object(
            &json,
            &root,
            "potential_rights",
            Presence::Optional,
            "LSD-2.6-1",
        )
        .and_then(|rights| {
            checker.datetime(
                rights,
                &root.member("potential_rights"),
                "end",
                Presence::Optional,
                "LSD-2.6-2",
                "LSD-schema-2",
            )
        });
    let events = checker
        .array(&json, &root, "events", Presence::Optional, "LSD-2.7-1")
        .map(|events| read_events(&mut checker, events, &root.member("events")))
        .unwrap_or_default();

    let (Some(id), Some(message), Some(status), Some(updated), Some(links)) =
        (id, message, status, updated, links)
    else {
        // Each of these is `None` only once an error is recorded, so `finish` fails.
        return checker
            .finish()
            .and(Err(ProtocolError::Invalid(Violations::default())));
    };
    let warnings = checker.finish()?;

    Ok(StatusDocument {
        id: id.to_owned(),
        status,
        message: message.to_owned(),
        updated,
        links,
        potential_rights_end,
        events,
        warnings,
        json,
    })
}

/// The value `text`, the member `name` of the object at `at`, stands for.
fn enumerated<T>(
    checker: &mut Checker,
    text: Option<&str>,
    from_value: fn(&str) -> Option<T>,
    at: &JsonPointer,
    name: &str,
    requirement: &'static str,
) -> Option<T> {
    let value = from_value(text?);
    if value.is_none() {
        checker.error(at.member(name), ViolationKind::UnknownValue, requirement);
    }
    value
}

fn read_updated(checker: &mut Checker, updated: &Object, at: &JsonPointer) -> Option<Updated> {
    let mut date = |name, requirement| {
        checker.datetime(
            updated,
            at,
            name,
            Presence::Required,
            requirement,
            "LSD-schema-2",
        )
    };
    let license = date("license", "LSD-2.4-1");
    let status = date("status", "LSD-2.4-2");
    Some(Updated {
        license: license?,
        status: status?,
    })
}

fn read_status_links(checker: &mut Checker, values: &[Value], at: &JsonPointer) -> Vec<Link> {
    let links = read_links(checker, values, at, &STATUS_LINK_RULES);
    // The values are searched, as a `license` link refused for another member is not missing.
    if !values.iter().any(has_license_rel) {
        let kind = ViolationKind::MissingLink { rel: "license" };
        checker.error(at.clone(), kind, "LSD-2.5-8");
    }
    // The indices are those of `values` unless a link was refused, and then warnings are dropped.
    for (index, link) in links.iter().enumerate() {
        if link.has_rel("license") && link.templated() {
            let path = at.index(index).member("templated");
            checker.warn(path, ViolationKind::TemplatedLink, "LSD-2.5-9");
        }
    }
    links
}

fn has_license_rel(link: &Value) -> bool {
    match link.as_object().and_then(|link| link.get("rel")) {
        Some(Value::String(rel)) => rel == "license",
        Some(Value::Array(rel)) => rel.iter().any(|rel| rel.as_str() == Some("license")),
        _ => false,
    }
}

fn read_events(checker: &mut Checker, events: &[Value], at: &JsonPointer) -> Vec<Event> {
    events
        .iter()
        .enumerate()
        .filter_map(|(index, event)| read_event(checker, event, &at.index(index)))
        .collect()
}

fn read_event(checker: &mut Checker, value: &Value, at: &JsonPointer) -> Option<Event> {
    let Some(event) = value.as_object() else {
        let kind = ViolationKind::WrongType {
            expected: JsonType::Object,
        };
        checker.error(at.clone(), kind, "LSD-2.7-1");
        return None;
    };
    let event_type = checker.string(event, at, "type", Presence::Optional, "LSD-2.7-3");
    let event_type = enumerated(
        checker,
        event_type,
        EventType::from_value,
        at,
        "type",
        "LSD-2.7-7",
    );
    let name = checker.string(event, at, "name", Presence::Optional, "LSD-2.7-4");
    let id = checker.string(event, at, "id", Presence::Optional, "LSD-2.7-5");
    let timestamp = checker.datetime(
        event,
        at,
        "timestamp",
        Presence::Optional,
        "LSD-2.7-6",
        "LSD-schema-2",
    );
    Some(Event {
        event_type,
        name: name.map(str::to_owned),
        id: id.map(str::to_owned),
        timestamp,
    })
}

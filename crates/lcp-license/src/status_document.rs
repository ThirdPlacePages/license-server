//! The Status Document of LSD §2, rendered from a licence record and its
//! events: the status at a time, the two `updated` timestamps, the links the
//! status offers, how far a renewal can go and the events (records 0014 and
//! 0021).

use iri_string::types::UriStr;
use lcp_protocol::build_error::BuildError;
use lcp_protocol::license::LICENSE_MEDIA_TYPE;
use lcp_protocol::link::{LinkRelation, NewLink};
use lcp_protocol::status::{
    NewEvent, NewStatusDocument, STATUS_MEDIA_TYPE, Status, StatusDocument,
};
use lcp_protocol::timestamp::Timestamp;

use crate::issue::LICENSE_ID_PLACEHOLDER;
use crate::lifecycle::{self, LicenseEvent, Offers};
use crate::record::LicenseRecord;

/// The provider's settings that the Status Document needs, checked when they are
/// made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct StatusSettings {
    base_url: String,
}

impl StatusSettings {
    /// Settings with the public base URL of the reader-facing routes, such as
    /// `https://lcp.example.org`, without the routes themselves; a trailing `/`
    /// is ignored.
    ///
    /// # Errors
    ///
    /// [`StatusError::InvalidBaseUrl`] unless `base_url` is an `http` or `https`
    /// URI with a host and without a query, a fragment or a brace.
    pub fn new(base_url: &str) -> Result<Self, StatusError> {
        let base_url = base_url.trim_end_matches('/');
        let uri = UriStr::new(base_url).map_err(|_| StatusError::InvalidBaseUrl)?;
        let web = ["http", "https"]
            .iter()
            .any(|scheme| uri.scheme_str().eq_ignore_ascii_case(scheme));
        let hosted = uri
            .authority_components()
            .is_some_and(|authority| !authority.host().is_empty());
        if !web || !hosted || base_url.contains(['?', '#', '{', '}']) {
            return Err(StatusError::InvalidBaseUrl);
        }
        Ok(Self {
            base_url: base_url.to_owned(),
        })
    }
}

/// Why the settings were refused or a Status Document was not rendered.
///
/// No message holds a value of the record, its events or the settings.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StatusError {
    /// The base URL is not one that the links can be written on.
    #[error("the base URL is not an http or https URL without a query, a fragment or a brace")]
    InvalidBaseUrl,
    /// The document cannot be built from the values given.
    #[error(transparent)]
    Build(#[from] BuildError),
}

/// The URL of the Status Document with `{license_id}` in place of the id:
/// `{base}/lsd/{license_id}`.
///
/// It is the value for
/// [`IssueSettings::status_url`](crate::issue::IssueSettings::status_url), so
/// that a licence's `status` link and the links of its Status Document come from
/// one base (record 0021).
pub fn status_url_template(settings: &StatusSettings) -> String {
    format!("{}/lsd/{LICENSE_ID_PLACEHOLDER}", settings.base_url)
}

/// The message about a status, the `message` member (LSD §2.2), in English only
/// (record 0014).
pub fn status_message(status: Status) -> &'static str {
    match status {
        Status::Ready => "The license is ready to be used.",
        Status::Active => "The license is active.",
        Status::Revoked => "The license has been revoked by its provider.",
        Status::Returned => "The license has been returned.",
        Status::Cancelled => "The license has been cancelled.",
        Status::Expired => "The license has expired.",
    }
}

/// The Status Document of `record` at `now`.
///
/// `events` are the licence's stored events, oldest first, and are written in
/// the order given. The caller serves
/// [`to_json_bytes`](StatusDocument::to_json_bytes) with [`STATUS_MEDIA_TYPE`].
///
/// # Errors
///
/// [`StatusError::Build`] for a value the document cannot carry.
pub fn render_status(
    record: &LicenseRecord,
    events: &[LicenseEvent],
    settings: &StatusSettings,
    now: Timestamp,
) -> Result<StatusDocument, StatusError> {
    let status = lifecycle::status_at(record, now);
    let document = NewStatusDocument {
        id: record.id.as_str().to_owned(),
        status,
        message: status_message(status).to_owned(),
        updated_license: lifecycle::license_updated(record),
        updated_status: lifecycle::status_updated_at(record, now),
        links: links(
            record.id.as_str(),
            &settings.base_url,
            lifecycle::offers(record, now),
        ),
        potential_rights_end: lifecycle::potential_end(record, now),
        events: events.iter().map(new_event).collect(),
    };
    Ok(document.build()?)
}

/// The links in the order of record 0021, each only when offered.
fn links(id: &str, base: &str, offers: Offers) -> Vec<NewLink> {
    let license = NewLink {
        media_type: Some(LICENSE_MEDIA_TYPE.to_owned()),
        ..NewLink::new(LinkRelation::License, format!("{base}/licenses/{id}"))
    };
    let interaction = |rel, template: &str| NewLink {
        media_type: Some(STATUS_MEDIA_TYPE.to_owned()),
        templated: true,
        ..NewLink::new(rel, format!("{base}/lsd/{id}/{template}"))
    };
    [
        Some(license),
        offers
            .register
            .then(|| interaction(LinkRelation::Register, "register{?id,name}")),
        offers
            .renew
            .then(|| interaction(LinkRelation::Renew, "renew{?end,id,name}")),
        offers
            .return_license
            .then(|| interaction(LinkRelation::Return, "return{?id,name}")),
    ]
    .into_iter()
    .flatten()
    .collect()
}

fn new_event(event: &LicenseEvent) -> NewEvent {
    NewEvent {
        event_type: event.event_type,
        timestamp: event.timestamp,
        id: event.client.id.as_ref().map(|id| id.as_str().to_owned()),
        name: event
            .client
            .name
            .as_ref()
            .map(|name| name.as_str().to_owned()),
    }
}

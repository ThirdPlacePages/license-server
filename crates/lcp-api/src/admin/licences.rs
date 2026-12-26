//! The licence operations of the admin API (record 0027): issue, get, list,
//! the License Document, the status, the operator's transitions, and the
//! erasure of a user's data (record 0023).
//!
//! No request or response body of these routes is logged: an Issue request
//! carries a User Key, and the answers name the licence and the user.

use std::fmt;

use axum::Json;
use axum::body::Body;
use axum::extract::State;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use lcp_crypto::secret::UserKey;
use lcp_license::issue::{UserField, UserRequest};
use lcp_license::lifecycle::status_updated_at;
use lcp_license::record::{FieldState, LicenseKind, LicenseRecord, Rights};
use lcp_license::render::CredentialChoice;
use lcp_protocol::license::LICENSE_MEDIA_TYPE;
use lcp_protocol::status::Status;
use lcp_protocol::timestamp::{Timestamp, parse_rfc3339};
use lcp_service::error::AdminError;
use lcp_service::licences::{IssueLicense, KindRequest, LicenseView, RenderedDocument};
use lcp_service::service::Service;
use lcp_store::admin::LicenseFilter;
use serde::de::{self, Deserializer, Visitor};
use serde::{Deserialize, Serialize};
use time::OffsetDateTime;
use utoipa::{IntoParams, ToSchema};
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::admin::PREFIX;
use crate::admin::dto::{
    AdminId, AdminJson, AdminProblem, AdminQuery, DEFAULT_PAGE, NoBody, NoQuery, OptionalJson,
    ProblemJson, admin_problem,
};
use crate::problem::NO_STORE;

const PROBLEM: &str = "application/problem+json";

/// The longest renewal period, in days: a hundred years.
const MAX_PERIOD_DAYS: u32 = 36_500;

/// The licence and user routes, relative to `/admin/v1`.
pub(crate) fn routes() -> OpenApiRouter<Service> {
    OpenApiRouter::new()
        .routes(routes!(issue_license, list_licenses))
        .routes(routes!(get_license))
        .routes(routes!(license_document))
        .routes(routes!(license_status))
        .routes(routes!(renew_license))
        .routes(routes!(return_license))
        .routes(routes!(revoke_license))
        .routes(routes!(cancel_license))
        .routes(routes!(erase_user))
}

/// A User Key as the request gives it: 64 hexadecimal digits or padded
/// Base64 of 32 bytes (record 0012). It is read straight into the zeroised
/// key, and anything else is kept only as the fact that it was refused, so
/// the refusal is a `validation` problem on `user_key`. `Debug` shows
/// nothing.
pub(crate) enum UserKeyInput {
    Valid(UserKey),
    Invalid,
}

impl fmt::Debug for UserKeyInput {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("<redacted>")
    }
}

impl<'de> Deserialize<'de> for UserKeyInput {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        struct KeyVisitor;

        impl Visitor<'_> for KeyVisitor {
            type Value = UserKeyInput;

            fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str("a string")
            }

            fn visit_str<E: de::Error>(self, text: &str) -> Result<UserKeyInput, E> {
                let key = if text.len() == 64 {
                    UserKey::from_hex(text)
                } else {
                    UserKey::from_base64(text)
                };
                Ok(key.map_or(UserKeyInput::Invalid, UserKeyInput::Valid))
            }
        }

        deserializer.deserialize_str(KeyVisitor)
    }
}

/// A licence to issue.
#[derive(Debug, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct IssueLicenseJson {
    /// The id of a stored publication that is not withdrawn.
    publication_id: String,
    /// `purchase` or `loan`.
    kind: KindJson,
    /// The User Key: 32 bytes as 64 hexadecimal digits or padded Base64.
    #[schema(value_type = String)]
    user_key: UserKeyInput,
    /// The hint shown to the user for the passphrase.
    text_hint: String,
    /// The URL of the hint page; `{license_id}` is expanded.
    hint_url: String,
    /// The user.
    user: UserJson,
    /// The rights; a loan needs `end`.
    #[serde(default)]
    rights: Option<RightsJson>,
    /// The limits of renewals: required for a loan, refused for a purchase.
    #[serde(default)]
    renewal: Option<RenewalJson>,
    /// The operator's reference: a repeated Issue with it, the same
    /// publication and the same `user.id` gives the same licence, and every
    /// other member of the repeated request is ignored.
    #[serde(default)]
    reference: Option<String>,
}

/// Whether a licence is a sale or a loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum KindJson {
    Purchase,
    Loan,
}

/// The status of a licence now, one of the six of LSD §2.3; `expired` is
/// derived from the end of its rights.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum StatusJson {
    Ready,
    Active,
    Revoked,
    Returned,
    Cancelled,
    Expired,
}

impl From<Status> for StatusJson {
    fn from(status: Status) -> Self {
        match status {
            Status::Ready => Self::Ready,
            Status::Active => Self::Active,
            Status::Revoked => Self::Revoked,
            Status::Returned => Self::Returned,
            Status::Cancelled => Self::Cancelled,
            Status::Expired => Self::Expired,
        }
    }
}

/// A user field that the licence may carry in clear.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize, Serialize, ToSchema)]
#[serde(rename_all = "lowercase")]
pub(crate) enum UserFieldName {
    Name,
    Email,
}

/// The user of a licence to issue. `name` and `email` are encrypted unless
/// `clear` lists them.
#[derive(Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct UserJson {
    /// The operator's opaque id of the user, always in clear.
    #[serde(default)]
    id: Option<String>,
    /// The name.
    #[serde(default)]
    name: Option<String>,
    /// The e-mail address.
    #[serde(default)]
    email: Option<String>,
    /// The fields to leave in clear.
    #[serde(default)]
    clear: Vec<UserFieldName>,
}

impl fmt::Debug for UserJson {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserJson")
            .field("id", &self.id.is_some())
            .field("name", &self.name.is_some())
            .field("email", &self.email.is_some())
            .field("clear", &self.clear)
            .finish()
    }
}

/// The rights of a licence (LCP §3.6); an absent right is unconstrained.
#[derive(Debug, Clone, Default, Deserialize, Serialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RightsJson {
    /// The most pages that can be printed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    print: Option<u64>,
    /// The most characters that can be copied.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    copy: Option<u64>,
    /// When the licence begins, in RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    start: Option<String>,
    /// When the licence ends, in RFC 3339.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    end: Option<String>,
}

/// The limits of a loan's renewals.
#[derive(Debug, Clone, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RenewalJson {
    /// The latest end a renewal may reach, in RFC 3339.
    max_end: String,
    /// What a renewal without an end adds, in days, 1 to 36 500.
    #[schema(minimum = 1, maximum = 36500)]
    period_days: u32,
}

/// The user of a stored licence: `name` and `email` appear only when in
/// clear, and `encrypted` lists those the licence carries encrypted.
#[derive(Serialize, ToSchema)]
pub(crate) struct LicenseUserJson {
    /// The operator's id of the user; erasure clears it.
    #[serde(skip_serializing_if = "Option::is_none")]
    id: Option<String>,
    /// The name, when in clear.
    #[serde(skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    /// The e-mail address, when in clear.
    #[serde(skip_serializing_if = "Option::is_none")]
    email: Option<String>,
    /// The fields the licence carries encrypted.
    encrypted: Vec<UserFieldName>,
}

/// A stored licence.
#[derive(Serialize, ToSchema)]
pub(crate) struct LicenseJson {
    /// The licence id, a random UUID.
    id: String,
    /// The id of its publication.
    publication_id: String,
    /// The operator's reference.
    #[serde(skip_serializing_if = "Option::is_none")]
    reference: Option<String>,
    /// `purchase` or `loan`.
    kind: KindJson,
    /// Its status now.
    status: StatusJson,
    /// When it was issued, in RFC 3339.
    issued: String,
    /// When it last changed, in RFC 3339.
    #[serde(skip_serializing_if = "Option::is_none")]
    updated: Option<String>,
    /// When its status last changed, `updated.status` of LSD §2.4.
    status_updated: String,
    /// When it left `ready` and `active`.
    #[serde(skip_serializing_if = "Option::is_none")]
    ended_at: Option<String>,
    /// Its rights.
    rights: RightsJson,
    /// The limits of a loan's renewals.
    #[serde(skip_serializing_if = "Option::is_none")]
    renewal: Option<LicenseRenewalJson>,
    /// Its user.
    user: LicenseUserJson,
    /// The number of registered devices; not in list items.
    #[serde(skip_serializing_if = "Option::is_none")]
    devices: Option<u64>,
    /// The SHA-256 of the certificate that last signed it, in lower-case hex;
    /// not in list items.
    #[serde(skip_serializing_if = "Option::is_none")]
    certificate_sha256: Option<String>,
    /// The record's version, which every change raises.
    version: u64,
}

/// The limits of a stored loan's renewals.
#[derive(Serialize, ToSchema)]
pub(crate) struct LicenseRenewalJson {
    /// The latest end a renewal may reach, in RFC 3339.
    max_end: String,
    /// What a renewal without an end adds, in whole days.
    period_days: i64,
}

impl LicenseJson {
    fn new(record: &LicenseRecord, status: Status, status_updated: Timestamp) -> Self {
        let (kind, renewal) = match record.kind {
            LicenseKind::Purchase => (KindJson::Purchase, None),
            LicenseKind::Loan(terms) => (
                KindJson::Loan,
                Some(LicenseRenewalJson {
                    max_end: terms.max_end.to_string(),
                    period_days: terms.renew_period.whole_days(),
                }),
            ),
        };
        let clear = |field: &Option<FieldState>| match field {
            Some(FieldState::Clear(value)) => Some(value.clone()),
            _ => None,
        };
        let mut encrypted = Vec::new();
        if matches!(record.user.name, Some(FieldState::Encrypted)) {
            encrypted.push(UserFieldName::Name);
        }
        if matches!(record.user.email, Some(FieldState::Encrypted)) {
            encrypted.push(UserFieldName::Email);
        }
        Self {
            id: record.id.as_str().to_owned(),
            publication_id: record.publication_id.clone(),
            reference: record.reference.clone(),
            kind,
            status: status.into(),
            issued: record.issued.to_string(),
            updated: record.updated.map(|at| at.to_string()),
            status_updated: status_updated.to_string(),
            ended_at: record.ended_at.map(|at| at.to_string()),
            rights: RightsJson {
                print: record.rights.print,
                copy: record.rights.copy,
                start: record.rights.start.map(|at| at.to_string()),
                end: record.rights.end.map(|at| at.to_string()),
            },
            renewal,
            user: LicenseUserJson {
                id: record.user.id.clone(),
                name: clear(&record.user.name),
                email: clear(&record.user.email),
                encrypted,
            },
            devices: None,
            certificate_sha256: None,
            version: record.version,
        }
    }

    fn from_view(view: &LicenseView) -> Self {
        let state = &view.state;
        let mut json = Self::new(&state.record, view.status, view.status_updated);
        json.devices = Some(state.devices.len() as u64);
        json.certificate_sha256 = state.certificate_sha256.map(hex::encode);
        json
    }
}

/// A page of licences.
#[derive(Serialize, ToSchema)]
pub(crate) struct LicensePage {
    /// The licences, in ascending id order, without `devices` and
    /// `certificate_sha256`.
    items: Vec<LicenseJson>,
    /// The `after` of the next page: the last id, when the page is full.
    next: Option<String>,
}

/// The query of a licence list.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub(crate) struct LicenseListQuery {
    /// The operator's reference: the page holds the licence that has it, if
    /// any. Not with any other parameter.
    reference: Option<String>,
    /// The licences of this `user.id`.
    user: Option<String>,
    /// The licences of this publication.
    publication: Option<String>,
    /// The licences with this status now.
    #[param(value_type = Option<StatusJson>)]
    status: Option<String>,
    /// The id the page starts after.
    after: Option<String>,
    /// The most licences of the page, 1 to 500; 100 when absent.
    #[param(minimum = 1, maximum = 500)]
    limit: Option<u32>,
}

/// What the erasure of a user's data removed (record 0023).
#[derive(Serialize, ToSchema)]
pub(crate) struct ErasureJson {
    /// Licences that lost their `user.id`, `user.name` and `user.email`.
    licences: u64,
    /// Device rows deleted.
    devices: u64,
    /// Event rows deleted.
    events: u64,
    /// Whether the deleted values may remain in the SQLite WAL file until
    /// its next checkpoint.
    wal_pending: bool,
}

/// A registered device.
#[derive(Serialize, ToSchema)]
pub(crate) struct DeviceJson {
    /// The id the device gave.
    id: String,
    /// The name the device gave.
    name: String,
    /// When it first registered, in RFC 3339.
    first_registered: String,
}

/// The Status Document as a reading app gets it, and the stored devices.
#[derive(Serialize, ToSchema)]
pub(crate) struct AdminStatusJson {
    /// The Status Document (LSD §2).
    #[schema(value_type = Object)]
    status_document: serde_json::Value,
    /// The registered devices, by first registration.
    devices: Vec<DeviceJson>,
}

/// An operator's renewal.
#[derive(Debug, Clone, Default, Deserialize, ToSchema)]
#[serde(deny_unknown_fields)]
pub(crate) struct RenewJson {
    /// The new end, in RFC 3339; without it the loan's period is added.
    #[serde(default)]
    end: Option<String>,
    /// Whether the new end may pass the loan's maximum, which then rises.
    #[serde(default)]
    beyond_maximum: Option<bool>,
}

/// `text` as a [`Timestamp`], or `validation` on `field`.
fn timestamp(text: &str, field: &str) -> Result<Timestamp, AdminProblem> {
    parse_rfc3339(text)
        .and_then(|value| Timestamp::from_datetime(value).ok())
        .ok_or_else(|| {
            AdminProblem::invalid(field, "not an RFC 3339 date-time in the years 0000 to 9999")
        })
}

fn optional_timestamp(text: Option<&str>, field: &str) -> Result<Option<Timestamp>, AdminProblem> {
    text.map(|text| timestamp(text, field)).transpose()
}

fn status_filter(text: &str) -> Result<Status, AdminProblem> {
    [
        Status::Ready,
        Status::Active,
        Status::Revoked,
        Status::Returned,
        Status::Cancelled,
        Status::Expired,
    ]
    .into_iter()
    .find(|status| status.as_str() == text)
    .ok_or_else(|| AdminProblem::invalid("status", "not an LSD status"))
}

/// A user field, encrypted unless `clear` lists it; `clear` may not list a
/// field that is not given.
fn user_field(
    value: Option<String>,
    clear: bool,
    not_given: &str,
) -> Result<Option<UserField>, AdminProblem> {
    match (value, clear) {
        (Some(value), true) => Ok(Some(UserField::clear(value))),
        (Some(value), false) => Ok(Some(UserField::encrypted(value))),
        (None, true) => Err(AdminProblem::invalid("user.clear", not_given)),
        (None, false) => Ok(None),
    }
}

impl IssueLicenseJson {
    /// The service's request; the shape checks only, every rule of issuing is
    /// the service's.
    fn into_request(self) -> Result<IssueLicense, AdminProblem> {
        let UserKeyInput::Valid(user_key) = self.user_key else {
            return Err(AdminProblem::invalid(
                "user_key",
                "not 32 bytes as 64 hexadecimal digits or padded Base64",
            ));
        };
        let kind = match (self.kind, self.renewal) {
            (KindJson::Purchase, None) => KindRequest::Purchase,
            (KindJson::Purchase, Some(_)) => {
                return Err(AdminProblem::invalid("renewal", "refused for a purchase"));
            }
            (KindJson::Loan, None) => {
                return Err(AdminProblem::invalid("renewal", "required for a loan"));
            }
            (KindJson::Loan, Some(renewal)) => {
                if !(1..=MAX_PERIOD_DAYS).contains(&renewal.period_days) {
                    return Err(AdminProblem::invalid(
                        "renewal.period_days",
                        "not between 1 and 36500",
                    ));
                }
                KindRequest::Loan {
                    max_end: timestamp(&renewal.max_end, "renewal.max_end")?,
                    renew_period: time::Duration::days(i64::from(renewal.period_days)),
                }
            }
        };
        let rights = self.rights.unwrap_or_default();
        let rights = Rights {
            print: rights.print,
            copy: rights.copy,
            start: optional_timestamp(rights.start.as_deref(), "rights.start")?,
            end: optional_timestamp(rights.end.as_deref(), "rights.end")?,
        };
        let UserJson {
            id,
            name,
            email,
            clear,
        } = self.user;
        let name = user_field(
            name,
            clear.contains(&UserFieldName::Name),
            "names name, which is not given",
        )?;
        let email = user_field(
            email,
            clear.contains(&UserFieldName::Email),
            "names email, which is not given",
        )?;
        Ok(IssueLicense {
            publication_id: self.publication_id,
            kind,
            user_key,
            text_hint: self.text_hint,
            hint_url: self.hint_url,
            user: UserRequest { id, email, name },
            rights,
            reference: self.reference,
        })
    }
}

/// Logs what the operator must see of a rendering, as the reader route does:
/// the version and the certificate fingerprint, never the licence id.
fn log_rendering(rendered: &RenderedDocument) {
    let certificate_sha256 = hex::encode(rendered.certificate_sha256);
    if rendered.credential == CredentialChoice::UpdatedOnly {
        tracing::warn!(
            version = rendered.version,
            certificate_sha256 = certificate_sha256.as_str(),
            "licence signed with a certificate not valid at its issue time"
        );
    }
    if rendered.retired {
        tracing::info!(
            version = rendered.version,
            certificate_sha256 = certificate_sha256.as_str(),
            "licence signed with a retired credential"
        );
    }
}

/// The License Document with `status`, never stored.
fn license_document_response(status: StatusCode, rendered: &RenderedDocument) -> Response {
    log_rendering(rendered);
    let mut response = Response::new(Body::from(rendered.bytes.to_vec()));
    *response.status_mut() = status;
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(LICENSE_MEDIA_TYPE),
    );
    headers.insert(header::CACHE_CONTROL, NO_STORE);
    response
}

/// `body` as JSON with `status`, never stored.
fn answer<T: Serialize>(status: StatusCode, body: &T) -> Response {
    (status, [(header::CACHE_CONTROL, NO_STORE)], Json(body)).into_response()
}

fn license_answer(result: Result<LicenseView, AdminError>) -> Response {
    match result {
        Ok(view) => answer(StatusCode::OK, &LicenseJson::from_view(&view)),
        Err(error) => admin_problem(error),
    }
}

/// Issues a licence and answers its License Document.
#[utoipa::path(
    post,
    path = "/licenses",
    tag = "licences",
    request_body(content = IssueLicenseJson, content_type = "application/json"),
    responses(
        (status = 201, description = "The licence was issued: its License Document (LCP §3), signed now.",
            body = Object, content_type = "application/vnd.readium.lcp.license.v1.0+json",
            headers(("Location" = String, description = "The path of the licence."))),
        (status = 200, description = "A repeat of `reference` with the same publication and `user.id`: the existing licence's License Document (LCP §3). Every other member of the request is ignored.",
            body = Object, content_type = "application/vnd.readium.lcp.license.v1.0+json",
            headers(("Location" = String, description = "The path of the licence."))),
        (status = 400, description = "A malformed body, a value refused, or a query parameter, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No publication has the id.", body = ProblemJson, content_type = PROBLEM),
        (status = 409, description = "The publication is withdrawn, or the reference belongs to another licence.", body = ProblemJson, content_type = PROBLEM),
        (status = 413, description = "The body is larger than 64 KiB.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database or signing is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn issue_license(
    State(service): State<Service>,
    _: NoQuery,
    AdminJson(body): AdminJson<IssueLicenseJson>,
) -> Response {
    let request = match body.into_request() {
        Ok(request) => request,
        Err(problem) => return problem.into_response(),
    };
    let issued = match service.issue_license(request).await {
        Ok(issued) => issued,
        Err(error) => return admin_problem(error),
    };
    let status = if issued.created {
        StatusCode::CREATED
    } else {
        StatusCode::OK
    };
    let mut response = license_document_response(status, &issued.document);
    if let Ok(location) =
        HeaderValue::from_str(&format!("{PREFIX}/licenses/{}", issued.record.id.as_str()))
    {
        response.headers_mut().insert(header::LOCATION, location);
    }
    response
}

/// The licence with this id.
#[utoipa::path(
    get,
    path = "/licenses/{id}",
    tag = "licences",
    params(("id" = String, Path, description = "The licence id.")),
    responses(
        (status = 200, description = "The licence.", body = LicenseJson),
        (status = 400, description = "A query parameter, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No licence has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn get_license(State(service): State<Service>, AdminId(id): AdminId, _: NoQuery) -> Response {
    license_answer(service.license(&id).await)
}

/// A page of licences in ascending id order, filtered by user, publication
/// and status; or, with `reference`, the page of the licence that has it.
#[utoipa::path(
    get,
    path = "/licenses",
    tag = "licences",
    params(LicenseListQuery),
    responses(
        (status = 200, description = "A page of licences.", body = LicensePage),
        (status = 400, description = "A malformed query, or a value refused.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn list_licenses(
    State(service): State<Service>,
    AdminQuery(query): AdminQuery<LicenseListQuery>,
) -> Response {
    if let Some(reference) = query.reference {
        if query.after.is_some()
            || query.limit.is_some()
            || query.user.is_some()
            || query.publication.is_some()
            || query.status.is_some()
        {
            return AdminProblem::invalid("reference", "not with another parameter")
                .into_response();
        }
        let items = match service.license_by_reference(&reference).await {
            Ok(view) => vec![LicenseJson::new(
                &view.state.record,
                view.status,
                view.status_updated,
            )],
            Err(AdminError::NotFound { .. }) => Vec::new(),
            Err(error) => return admin_problem(error),
        };
        return answer(StatusCode::OK, &LicensePage { items, next: None });
    }
    let status = match query.status.as_deref().map(status_filter).transpose() {
        Ok(status) => status,
        Err(problem) => return problem.into_response(),
    };
    let filter = LicenseFilter {
        user_id: query.user,
        publication_id: query.publication,
        status,
    };
    let limit = query.limit.unwrap_or(DEFAULT_PAGE);
    let summaries = match service.list_licenses(filter, query.after, limit).await {
        Ok(summaries) => summaries,
        Err(error) => return admin_problem(error),
    };
    let Ok(at) = Timestamp::from_datetime(OffsetDateTime::now_utc()) else {
        return admin_problem(AdminError::Internal { what: "clock" });
    };
    let full = u32::try_from(summaries.len()).is_ok_and(|length| length == limit);
    let next = full
        .then(|| {
            summaries
                .last()
                .map(|summary| summary.record.id.as_str().to_owned())
        })
        .flatten();
    let items = summaries
        .iter()
        .map(|summary| {
            LicenseJson::new(
                &summary.record,
                summary.status,
                status_updated_at(&summary.record, at),
            )
        })
        .collect();
    answer(StatusCode::OK, &LicensePage { items, next })
}

/// The licence's License Document, signed now.
#[utoipa::path(
    get,
    path = "/licenses/{id}/document",
    tag = "licences",
    params(("id" = String, Path, description = "The licence id.")),
    responses(
        (status = 200, description = "The License Document (LCP §3), signed now.",
            body = Object, content_type = "application/vnd.readium.lcp.license.v1.0+json"),
        (status = 400, description = "A query parameter, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No licence has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database or signing is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn license_document(
    State(service): State<Service>,
    AdminId(id): AdminId,
    _: NoQuery,
) -> Response {
    match service.license_document(&id).await {
        Ok(rendered) => license_document_response(StatusCode::OK, &rendered),
        Err(error) => admin_problem(error),
    }
}

/// The licence's Status Document as a reading app gets it, and its stored
/// devices.
#[utoipa::path(
    get,
    path = "/licenses/{id}/status",
    tag = "licences",
    params(("id" = String, Path, description = "The licence id.")),
    responses(
        (status = 200, description = "The Status Document and the devices.", body = AdminStatusJson),
        (status = 400, description = "A query parameter, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No licence has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn license_status(
    State(service): State<Service>,
    AdminId(id): AdminId,
    _: NoQuery,
) -> Response {
    let status = match service.license_status(&id).await {
        Ok(status) => status,
        Err(error) => return admin_problem(error),
    };
    let Ok(status_document) = serde_json::from_slice(&status.status.bytes) else {
        return admin_problem(AdminError::Internal {
            what: "status document",
        });
    };
    let devices = status
        .devices
        .iter()
        .map(|device| DeviceJson {
            id: device.id.as_str().to_owned(),
            name: device.name.as_str().to_owned(),
            first_registered: device.first_registered.to_string(),
        })
        .collect();
    answer(
        StatusCode::OK,
        &AdminStatusJson {
            status_document,
            devices,
        },
    )
}

/// Renews a loan: to `end`, or by its period without one. With
/// `beyond_maximum` the end may pass the loan's maximum, which rises to it.
#[utoipa::path(
    post,
    path = "/licenses/{id}/renew",
    tag = "licences",
    params(("id" = String, Path, description = "The licence id.")),
    request_body(content = Option<RenewJson>, content_type = "application/json",
        description = "Optional: with an empty body, or `null`, the loan's period is added. A non-empty body is read as JSON when it has no `Content-Type`, and refused when its `Content-Type` is neither `application/json` nor a `+json` type."),
    responses(
        (status = 200, description = "The licence, renewed.", body = LicenseJson),
        (status = 400, description = "A malformed body, a body that is not JSON, an `end` refused, or a query parameter, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No licence has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 409, description = "The licence refuses a renewal; the detail names the LSD failure type.", body = ProblemJson, content_type = PROBLEM),
        (status = 413, description = "The body is larger than 64 KiB.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn renew_license(
    State(service): State<Service>,
    AdminId(id): AdminId,
    _: NoQuery,
    OptionalJson(body): OptionalJson<RenewJson>,
) -> Response {
    let body = body.unwrap_or_default();
    let end = match optional_timestamp(body.end.as_deref(), "end") {
        Ok(end) => end,
        Err(problem) => return problem.into_response(),
    };
    license_answer(
        service
            .admin_renew(&id, end, body.beyond_maximum.unwrap_or(false))
            .await,
    )
}

/// Returns a loan: `active` becomes `returned`, `ready` becomes `cancelled`.
#[utoipa::path(
    post,
    path = "/licenses/{id}/return",
    tag = "licences",
    params(("id" = String, Path, description = "The licence id.")),
    responses(
        (status = 200, description = "The licence, returned.", body = LicenseJson),
        (status = 400, description = "A query parameter or a body, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No licence has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 409, description = "The licence refuses a return; the detail names the LSD failure type.", body = ProblemJson, content_type = PROBLEM),
        (status = 413, description = "The body is larger than 64 KiB.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn return_license(
    State(service): State<Service>,
    AdminId(id): AdminId,
    _: NoQuery,
    _: NoBody,
) -> Response {
    license_answer(service.admin_return(&id).await)
}

/// Revokes a licence: `active` becomes `revoked`, `ready` becomes
/// `cancelled`; revoking again changes nothing.
#[utoipa::path(
    post,
    path = "/licenses/{id}/revoke",
    tag = "licences",
    params(("id" = String, Path, description = "The licence id.")),
    responses(
        (status = 200, description = "The licence, revoked.", body = LicenseJson),
        (status = 400, description = "A query parameter or a body, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No licence has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 409, description = "The licence is expired, returned or cancelled.", body = ProblemJson, content_type = PROBLEM),
        (status = 413, description = "The body is larger than 64 KiB.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn revoke_license(
    State(service): State<Service>,
    AdminId(id): AdminId,
    _: NoQuery,
    _: NoBody,
) -> Response {
    license_answer(service.revoke(&id).await)
}

/// Cancels a licence no device has registered: `ready` becomes `cancelled`.
#[utoipa::path(
    post,
    path = "/licenses/{id}/cancel",
    tag = "licences",
    params(("id" = String, Path, description = "The licence id.")),
    responses(
        (status = 200, description = "The licence, cancelled.", body = LicenseJson),
        (status = 400, description = "A query parameter or a body, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No licence has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 409, description = "The licence is not ready.", body = ProblemJson, content_type = PROBLEM),
        (status = 413, description = "The body is larger than 64 KiB.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn cancel_license(
    State(service): State<Service>,
    AdminId(id): AdminId,
    _: NoQuery,
    _: NoBody,
) -> Response {
    license_answer(service.cancel(&id).await)
}

/// Erases a user's data from every licence of the user, ended or running:
/// devices and events are deleted, `user.id`, `user.name` and `user.email`
/// cleared (record 0023). The licences still open with the passphrase.
#[utoipa::path(
    post,
    path = "/users/{id}/erase",
    tag = "users",
    params(("id" = String, Path, description = "The user's `user.id`.")),
    responses(
        (status = 200, description = "What was erased.", body = ErasureJson),
        (status = 400, description = "The id is empty, too long or holds a control character; or a query parameter or a body, which the route does not take.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 413, description = "The body is larger than 64 KiB.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn erase_user(
    State(service): State<Service>,
    AdminId(id): AdminId,
    _: NoQuery,
    _: NoBody,
) -> Response {
    match service.erase_user(&id).await {
        Ok(report) => answer(
            StatusCode::OK,
            &ErasureJson {
                licences: report.licences,
                devices: report.devices,
                events: report.events,
                wal_pending: report.wal_pending,
            },
        ),
        Err(error) => admin_problem(error),
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use super::*;

    fn parse(json: &str) -> IssueLicenseJson {
        serde_json::from_str(json).unwrap()
    }

    fn request(user_key: &str, extra: &str) -> String {
        format!(
            r#"{{"publication_id":"p","kind":"purchase","user_key":"{user_key}",
               "text_hint":"h","hint_url":"https://h.example/{{license_id}}","user":{{}}{extra}}}"#
        )
    }

    #[test]
    fn user_key_is_hex_or_base64_of_32_bytes() {
        let hex = "00".repeat(32);
        let base64 = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA=";
        for valid in [hex.as_str(), base64] {
            assert!(parse(&request(valid, "")).into_request().is_ok(), "{valid}");
        }
        let short_hex = "00".repeat(31);
        let long_hex = "00".repeat(33);
        let long_base64 = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA";
        for invalid in [short_hex.as_str(), long_hex.as_str(), long_base64, "zz", ""] {
            assert!(
                matches!(parse(&request(invalid, "")).user_key, UserKeyInput::Invalid),
                "{invalid}"
            );
        }
        assert_eq!(
            format!("{:?}", parse(&request(&hex, "")).user_key),
            "<redacted>"
        );
    }

    #[test]
    fn shape_checks_refuse_before_the_service() {
        let hex = "00".repeat(32);
        let purchase_with_renewal = parse(&request(
            &hex,
            r#","renewal":{"max_end":"2030-01-01T00:00:00Z","period_days":7}"#,
        ));
        assert!(purchase_with_renewal.into_request().is_err());
        assert!(
            parse(&request(&hex, r#","rights":{"end":"tomorrow"}"#))
                .into_request()
                .is_err()
        );
        let unknown: Result<IssueLicenseJson, _> =
            serde_json::from_str(&request(&hex, r#","extra":1"#));
        assert!(unknown.is_err());
    }

    #[test]
    fn statuses_are_the_six_of_lsd() {
        for status in [
            "ready",
            "active",
            "revoked",
            "returned",
            "cancelled",
            "expired",
        ] {
            let parsed = status_filter(status).unwrap();
            assert_eq!(parsed.as_str(), status);
            assert_eq!(
                serde_json::to_value(StatusJson::from(parsed)).unwrap(),
                status
            );
        }
        assert!(status_filter("Ready").is_err());
    }

    #[test]
    fn clear_names_only_given_fields() {
        assert!(user_field(None, true, "x").is_err());
        assert!(user_field(None, false, "x").unwrap().is_none());
        assert!(
            user_field(Some("a".to_owned()), true, "x")
                .unwrap()
                .is_some()
        );
    }
}

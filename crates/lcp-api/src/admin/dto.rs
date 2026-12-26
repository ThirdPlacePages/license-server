//! The shapes of the admin API (record 0027): its Problem Details, the
//! publication answers and queries, and the extractors that answer a refused
//! query or JSON body with a problem that quotes nothing of the input.

use axum::body::Bytes;
use axum::extract::rejection::PathRejection;
use axum::extract::{FromRequest, FromRequestParts, Path, Query, Request};
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use http_body_util::BodyExt;
use lcp_protocol::problem::PROBLEM_MEDIA_TYPE;
use lcp_service::error::{AdminError, ConflictReason};
use lcp_store::publication::PublicationRecord;
use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use utoipa::{IntoParams, ToSchema};
use zeroize::{Zeroize, Zeroizing};

use crate::problem::NO_STORE;

/// The base URI of the admin problem types (record 0027).
pub(crate) const PROBLEM_BASE: &str = "https://lcp-server.invalid/problems/";

/// The largest admin JSON body.
pub(crate) const MAX_JSON_BODY_BYTES: usize = 65_536;

/// The page size when a query gives none.
pub(crate) const DEFAULT_PAGE: u32 = 100;

/// A Problem Details answer of the admin API (RFC 9457 §3.1).
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct ProblemJson {
    /// The problem type, under `https://lcp-server.invalid/problems/`.
    #[serde(rename = "type")]
    pub(crate) problem_type: String,
    /// A fixed sentence for the type.
    pub(crate) title: String,
    /// The HTTP status.
    pub(crate) status: u16,
    /// What went wrong, in fixed text that names a field, a reason or a limit
    /// and never a value of the request.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) detail: Option<String>,
    /// The fields refused, for a `validation` problem.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub(crate) errors: Vec<FieldError>,
}

/// A refused field of a `validation` problem.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct FieldError {
    /// The field, as the request names it.
    pub(crate) field: String,
    /// Why it was refused.
    pub(crate) reason: String,
}

/// The kinds of admin problem, each with its type, status and title.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum ProblemKind {
    Validation,
    Unauthorized,
    BodyTooLarge,
    NotFound,
    Conflict,
    PublicationTooLarge,
    PublicationRejected,
    Internal,
    Unavailable,
}

impl ProblemKind {
    fn slug(self) -> &'static str {
        match self {
            Self::Validation => "validation",
            Self::Unauthorized => "unauthorized",
            Self::BodyTooLarge => "body-too-large",
            Self::NotFound => "not-found",
            Self::Conflict => "conflict",
            Self::PublicationTooLarge => "publication-too-large",
            Self::PublicationRejected => "publication-rejected",
            Self::Internal => "internal",
            Self::Unavailable => "unavailable",
        }
    }

    fn status(self) -> StatusCode {
        match self {
            Self::Validation => StatusCode::BAD_REQUEST,
            Self::Unauthorized => StatusCode::UNAUTHORIZED,
            Self::BodyTooLarge | Self::PublicationTooLarge => StatusCode::PAYLOAD_TOO_LARGE,
            Self::NotFound => StatusCode::NOT_FOUND,
            Self::Conflict => StatusCode::CONFLICT,
            Self::PublicationRejected => StatusCode::UNPROCESSABLE_ENTITY,
            Self::Internal => StatusCode::INTERNAL_SERVER_ERROR,
            Self::Unavailable => StatusCode::SERVICE_UNAVAILABLE,
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Validation => "The request is not valid.",
            Self::Unauthorized => "A valid bearer token is required.",
            Self::BodyTooLarge => "The request body is larger than 64 KiB.",
            Self::NotFound => "The resource does not exist.",
            Self::Conflict => "The request conflicts with the state of the resource.",
            Self::PublicationTooLarge => "The publication is larger than the limit.",
            Self::PublicationRejected => "The publication was refused.",
            Self::Internal => "The server failed.",
            Self::Unavailable => "Something the server depends on is not available.",
        }
    }
}

/// An admin problem answer: its kind, detail and refused fields.
#[derive(Debug, Clone)]
pub(crate) struct AdminProblem {
    kind: ProblemKind,
    detail: Option<String>,
    errors: Vec<FieldError>,
}

impl AdminProblem {
    /// A problem of `kind` without detail.
    pub(crate) fn new(kind: ProblemKind) -> Self {
        Self {
            kind,
            detail: None,
            errors: Vec::new(),
        }
    }

    /// A problem of `kind` with `detail`.
    pub(crate) fn with_detail(kind: ProblemKind, detail: impl Into<String>) -> Self {
        Self {
            kind,
            detail: Some(detail.into()),
            errors: Vec::new(),
        }
    }

    /// A `validation` problem on `field`.
    pub(crate) fn invalid(field: &str, reason: &str) -> Self {
        Self {
            kind: ProblemKind::Validation,
            detail: Some(format!("{field} is not valid: {reason}")),
            errors: vec![FieldError {
                field: field.to_owned(),
                reason: reason.to_owned(),
            }],
        }
    }

    fn body(&self) -> ProblemJson {
        ProblemJson {
            problem_type: format!("{PROBLEM_BASE}{}", self.kind.slug()),
            title: self.kind.title().to_owned(),
            status: self.kind.status().as_u16(),
            detail: self.detail.clone(),
            errors: self.errors.clone(),
        }
    }
}

impl IntoResponse for AdminProblem {
    fn into_response(self) -> Response {
        let bytes = serde_json::to_vec(&self.body()).unwrap_or_default();
        let mut response = Response::new(axum::body::Body::from(bytes));
        *response.status_mut() = self.kind.status();
        let headers = response.headers_mut();
        headers.insert(
            header::CONTENT_TYPE,
            HeaderValue::from_static(PROBLEM_MEDIA_TYPE),
        );
        headers.insert(header::CACHE_CONTROL, NO_STORE);
        if self.kind == ProblemKind::Unauthorized {
            headers.insert(header::WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}

impl From<AdminError> for AdminProblem {
    fn from(error: AdminError) -> Self {
        let detail = error.to_string();
        match error {
            AdminError::Invalid { field, reason } => Self::invalid(field, reason),
            AdminError::NotFound { .. } => Self::with_detail(ProblemKind::NotFound, detail),
            AdminError::Conflict {
                reason: ConflictReason::Status(problem),
            } => Self::with_detail(
                ProblemKind::Conflict,
                format!("the licence refuses the action: {}", problem.type_uri()),
            ),
            AdminError::Conflict { .. } => Self::with_detail(ProblemKind::Conflict, detail),
            AdminError::PublicationTooLarge { .. } => {
                Self::with_detail(ProblemKind::PublicationTooLarge, detail)
            }
            AdminError::PublicationRejected { .. } => {
                Self::with_detail(ProblemKind::PublicationRejected, detail)
            }
            AdminError::Unavailable { .. } => Self::with_detail(ProblemKind::Unavailable, detail),
            _ => Self::with_detail(ProblemKind::Internal, detail),
        }
    }
}

/// The answer to `error`.
pub(crate) fn admin_problem(error: AdminError) -> Response {
    AdminProblem::from(error).into_response()
}

/// A query string, refused as a `validation` problem with the fixed detail
/// "malformed query". The `http` crate refuses a URI over 64 KiB before any
/// router sees it.
#[derive(Debug, Clone)]
pub(crate) struct AdminQuery<T>(pub(crate) T);

impl<T, S> FromRequestParts<S> for AdminQuery<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AdminProblem;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Query::<T>::from_request_parts(parts, state)
            .await
            .map(|Query(value)| Self(value))
            .map_err(|_| AdminProblem::with_detail(ProblemKind::Validation, "malformed query"))
    }
}

/// The query of a route that takes none: any parameter is refused as a
/// `validation` problem with the fixed detail "malformed query".
#[derive(Debug, Clone, Copy)]
pub(crate) struct NoQuery;

impl<S> FromRequestParts<S> for NoQuery
where
    S: Send + Sync,
{
    type Rejection = AdminProblem;

    async fn from_request_parts(parts: &mut Parts, _state: &S) -> Result<Self, Self::Rejection> {
        match parts.uri.query() {
            None | Some("") => Ok(Self),
            Some(_) => Err(AdminProblem::with_detail(
                ProblemKind::Validation,
                "malformed query",
            )),
        }
    }
}

/// The body of a route that takes none: a non-empty one is a `validation`
/// problem on `body`, one over 64 KiB `body-too-large`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct NoBody;

impl<S> FromRequest<S> for NoBody
where
    S: Send + Sync,
{
    type Rejection = AdminProblem;

    async fn from_request(request: Request, _state: &S) -> Result<Self, Self::Rejection> {
        let bytes = read_body(request).await?;
        if bytes.is_empty() {
            Ok(Self)
        } else {
            Err(AdminProblem::invalid("body", "must be empty"))
        }
    }
}

/// The whole body, copied into a buffer that is zeroised when dropped;
/// each frame is zeroised too when nothing else holds it. A body declared or
/// counted over 64 KiB is `body-too-large`, one that cannot be read a
/// `validation` problem on `body`.
async fn read_body(request: Request) -> Result<Zeroizing<Vec<u8>>, AdminProblem> {
    let too_large = || AdminProblem::new(ProblemKind::BodyTooLarge);
    let declared = request
        .headers()
        .get_all(header::CONTENT_LENGTH)
        .iter()
        .filter_map(|value| value.to_str().ok()?.trim().parse::<u64>().ok())
        .max();
    if declared.is_some_and(|length| length > MAX_JSON_BODY_BYTES as u64) {
        return Err(too_large());
    }
    let mut body = request.into_body();
    let mut bytes = Zeroizing::new(Vec::new());
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| AdminProblem::invalid("body", "could not be read"))?;
        let Ok(data) = frame.into_data() else {
            continue;
        };
        if bytes.len().saturating_add(data.len()) > MAX_JSON_BODY_BYTES {
            clear(data);
            return Err(too_large());
        }
        bytes.extend_from_slice(&data);
        clear(data);
    }
    Ok(bytes)
}

/// Zeroises `data` when nothing else holds its bytes.
fn clear(data: Bytes) {
    if let Ok(mut unique) = data.try_into_mut() {
        unique.as_mut().zeroize();
    }
}

/// Whether a request's `Content-Type`, if it has one, names JSON.
fn content_type_is_json(request: &Request) -> Option<bool> {
    request
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|value| value.to_str().is_ok_and(is_json))
}

/// An optional JSON body of at most 64 KiB, read whatever its
/// `Content-Type` says unless that names another type: an empty body, or
/// `null`, is `None`; a non-empty body whose `Content-Type` is neither
/// `application/json` nor a `+json` type is a `validation` problem with the
/// fixed detail "the body is not JSON"; one that does not parse is
/// "malformed JSON body".
#[derive(Debug, Clone)]
pub(crate) struct OptionalJson<T>(pub(crate) Option<T>);

impl<T, S> FromRequest<S> for OptionalJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AdminProblem;

    async fn from_request(request: Request, _state: &S) -> Result<Self, Self::Rejection> {
        let declared_json = content_type_is_json(&request);
        let bytes = read_body(request).await?;
        if bytes.is_empty() {
            return Ok(Self(None));
        }
        if declared_json == Some(false) {
            return Err(AdminProblem::with_detail(
                ProblemKind::Validation,
                "the body is not JSON",
            ));
        }
        serde_json::from_slice::<Option<T>>(&bytes)
            .map(Self)
            .map_err(|_| malformed_json())
    }
}

/// Whether a `Content-Type` value names JSON: `application/json` or a
/// `+json` type of `application`, in any case, with any parameters.
fn is_json(value: &str) -> bool {
    let essence = value
        .split(';')
        .next()
        .unwrap_or_default()
        .trim()
        .to_ascii_lowercase();
    essence == "application/json"
        || essence
            .strip_prefix("application/")
            .is_some_and(|subtype| subtype.ends_with("+json"))
}

/// A JSON body of at most 64 KiB, with `Content-Type: application/json` or
/// a `+json` type: a larger one is `body-too-large`, any other refusal a
/// `validation` problem with the fixed detail "malformed JSON body". The
/// bytes read are zeroised once parsed, as a body may hold a User Key.
#[derive(Debug, Clone)]
pub(crate) struct AdminJson<T>(pub(crate) T);

fn malformed_json() -> AdminProblem {
    AdminProblem::with_detail(ProblemKind::Validation, "malformed JSON body")
}

impl<T, S> FromRequest<S> for AdminJson<T>
where
    T: DeserializeOwned,
    S: Send + Sync,
{
    type Rejection = AdminProblem;

    async fn from_request(request: Request, _state: &S) -> Result<Self, Self::Rejection> {
        let declared_json = content_type_is_json(&request);
        let bytes = read_body(request).await?;
        if declared_json != Some(true) {
            return Err(malformed_json());
        }
        serde_json::from_slice(&bytes)
            .map(Self)
            .map_err(|_| malformed_json())
    }
}

/// The id in a path; one that cannot be read names nothing, so it is
/// `not-found`.
#[derive(Debug, Clone)]
pub(crate) struct AdminId(pub(crate) String);

impl<S> FromRequestParts<S> for AdminId
where
    S: Send + Sync,
{
    type Rejection = AdminProblem;

    async fn from_request_parts(parts: &mut Parts, state: &S) -> Result<Self, Self::Rejection> {
        Path::<String>::from_request_parts(parts, state)
            .await
            .map(|Path(id)| Self(id))
            .map_err(|_: PathRejection| AdminProblem::new(ProblemKind::NotFound))
    }
}

/// A stored publication.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct PublicationJson {
    /// The publication id, a random UUID.
    pub(crate) id: String,
    /// The operator's reference.
    pub(crate) reference: Option<String>,
    /// `epub` or `pdf`, detected from the bytes.
    #[schema(example = "epub")]
    pub(crate) kind: &'static str,
    /// The title.
    pub(crate) title: Option<String>,
    /// The media type of the protected file.
    pub(crate) media_type: String,
    /// The size of the protected file, in bytes.
    pub(crate) size: u64,
    /// The SHA-256 of the protected file, in lower-case hex.
    pub(crate) sha256: String,
    /// When it was added, in RFC 3339.
    pub(crate) created_at: String,
    /// When it was withdrawn, in RFC 3339.
    pub(crate) withdrawn_at: Option<String>,
    /// What protecting it produced; only in the answer to an upload.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) encryption: Option<EncryptionJson>,
}

/// What protecting a publication produced.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct EncryptionJson {
    /// The resources encrypted.
    pub(crate) encrypted_resources: usize,
    /// The files copied in clear.
    pub(crate) clear_resources: usize,
    /// The clear files that are clear only because no manifest lists them.
    pub(crate) unlisted_clear_resources: usize,
    /// The number of pages of a PDF.
    pub(crate) number_of_pages: Option<u32>,
}

impl PublicationJson {
    pub(crate) fn new(record: &PublicationRecord, encryption: Option<EncryptionJson>) -> Self {
        Self {
            id: record.id.clone(),
            reference: record.reference.clone(),
            kind: record.kind.as_str(),
            title: record.title.clone(),
            media_type: record.media_type.clone(),
            size: record.size,
            sha256: hex::encode(record.sha256),
            created_at: record.created_at.to_string(),
            withdrawn_at: record.withdrawn_at.map(|at| at.to_string()),
            encryption,
        }
    }
}

/// A page of publications.
#[derive(Debug, Clone, Serialize, ToSchema)]
pub(crate) struct PublicationPage {
    /// The publications, in ascending id order.
    pub(crate) items: Vec<PublicationJson>,
    /// The `after` of the next page: the last id, when the page is full.
    pub(crate) next: Option<String>,
}

/// The query of an upload.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub(crate) struct AddPublicationQuery {
    /// The operator's reference, unique among publications.
    pub(crate) reference: Option<String>,
    /// The title of a PDF; an EPUB's own title comes first.
    pub(crate) title: Option<String>,
    /// The name of the uploaded file, the last source of a PDF's title.
    pub(crate) filename: Option<String>,
}

/// The query of a publication list.
#[derive(Debug, Clone, Deserialize, IntoParams)]
#[serde(deny_unknown_fields)]
#[into_params(parameter_in = Query)]
pub(crate) struct PublicationListQuery {
    /// The operator's reference: the page holds the publication that has it,
    /// if any. Not with `after` or `limit`.
    pub(crate) reference: Option<String>,
    /// The id the page starts after.
    pub(crate) after: Option<String>,
    /// The most publications of the page, 1 to 500; 100 when absent.
    #[param(minimum = 1, maximum = 500)]
    pub(crate) limit: Option<u32>,
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used)]

    use lcp_protocol::problem::LsdProblem;
    use lcp_service::error::Resource;

    use super::*;

    fn body(problem: AdminProblem) -> serde_json::Value {
        serde_json::to_value(problem.body()).unwrap()
    }

    #[test]
    fn errors_map_to_kinds() {
        let cases = [
            (
                AdminError::Invalid {
                    field: "limit",
                    reason: "out of range",
                },
                "validation",
                400,
            ),
            (
                AdminError::NotFound {
                    resource: Resource::Publication,
                },
                "not-found",
                404,
            ),
            (
                AdminError::Conflict {
                    reason: ConflictReason::PublicationReferenceTaken,
                },
                "conflict",
                409,
            ),
            (
                AdminError::PublicationTooLarge { limit: 10 },
                "publication-too-large",
                413,
            ),
            (
                AdminError::PublicationRejected {
                    reason: "unsafe entry name".to_owned(),
                },
                "publication-rejected",
                422,
            ),
            (AdminError::unavailable("database"), "unavailable", 503),
            (AdminError::internal("database"), "internal", 500),
        ];
        for (error, slug, status) in cases {
            let body = body(AdminProblem::from(error));
            assert_eq!(body["type"], format!("{PROBLEM_BASE}{slug}"));
            assert_eq!(body["status"], status);
            assert!(body["title"].is_string());
            assert!(body["detail"].is_string());
        }
    }

    #[test]
    fn a_cause_stays_out_of_the_body() {
        let error = AdminError::Internal {
            what: "database",
            source: Some(lcp_store::error::StoreError::ConcurrentUpdate.into()),
        };
        let body = body(AdminProblem::from(error));
        assert_eq!(body["detail"], "an internal failure of the database");
    }

    #[test]
    fn validation_names_the_field() {
        let body = body(AdminProblem::from(AdminError::Invalid {
            field: "limit",
            reason: "out of range",
        }));
        assert_eq!(body["errors"][0]["field"], "limit");
        assert_eq!(body["errors"][0]["reason"], "out of range");
        let body = body_without_errors();
        assert!(body.get("errors").is_none());
        assert!(body.get("detail").is_none());
    }

    fn body_without_errors() -> serde_json::Value {
        body(AdminProblem::new(ProblemKind::Unauthorized))
    }

    #[test]
    fn status_conflict_names_the_lsd_type() {
        let body = body(AdminProblem::from(AdminError::Conflict {
            reason: ConflictReason::Status(LsdProblem::ReturnAlready),
        }));
        assert_eq!(body["status"], 409);
        assert!(
            body["detail"]
                .as_str()
                .unwrap()
                .contains(LsdProblem::ReturnAlready.type_uri())
        );
    }

    #[test]
    fn unauthorized_asks_for_a_bearer_token() {
        let response = AdminProblem::new(ProblemKind::Unauthorized).into_response();
        assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
        assert_eq!(response.headers()[header::WWW_AUTHENTICATE], "Bearer");
        assert_eq!(response.headers()[header::CACHE_CONTROL], "no-store");
        assert_eq!(
            response.headers()[header::CONTENT_TYPE],
            "application/problem+json"
        );
    }

    #[derive(Debug, Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Sample {
        #[allow(dead_code)]
        name: String,
    }

    fn json_request(body: Vec<u8>, content_type: Option<&str>) -> Request {
        let mut builder = axum::http::Request::builder().method("POST").uri("/");
        if let Some(content_type) = content_type {
            builder = builder.header(header::CONTENT_TYPE, content_type);
        }
        builder.body(axum::body::Body::from(body)).unwrap()
    }

    #[tokio::test]
    async fn json_refusals_quote_nothing() {
        let hostile = br#"{"name": "<script>", "extra": "<script>"}"#.to_vec();
        let refused = <AdminJson<Sample> as FromRequest<()>>::from_request(
            json_request(hostile, Some("application/json")),
            &(),
        )
        .await
        .unwrap_err();
        let body = body(refused);
        assert_eq!(body["type"], format!("{PROBLEM_BASE}validation"));
        assert_eq!(body["detail"], "malformed JSON body");
        assert!(!body.to_string().contains("script"));

        let ok = <AdminJson<Sample> as FromRequest<()>>::from_request(
            json_request(br#"{"name":"a"}"#.to_vec(), Some("application/json")),
            &(),
        )
        .await;
        assert!(ok.is_ok());
    }

    async fn optional(body: &[u8], content_type: Option<&str>) -> Result<bool, AdminProblem> {
        <OptionalJson<Sample> as FromRequest<()>>::from_request(
            json_request(body.to_vec(), content_type),
            &(),
        )
        .await
        .map(|OptionalJson(value)| value.is_some())
    }

    #[tokio::test]
    async fn optional_json_reads_the_body_whatever_its_type_says() {
        let sample = br#"{"name":"a"}"#;
        assert!(!optional(b"", None).await.unwrap());
        assert!(!optional(b"", Some("text/plain")).await.unwrap());
        assert!(!optional(b"null", None).await.unwrap());
        assert!(optional(sample, None).await.unwrap());
        assert!(optional(sample, Some("application/json")).await.unwrap());
        assert!(
            optional(sample, Some("Application/JSON; charset=utf-8"))
                .await
                .unwrap()
        );
        assert!(
            optional(sample, Some("application/merge-patch+json"))
                .await
                .unwrap()
        );
        for content_type in [
            Some("text/plain"),
            Some("application/x-www-form-urlencoded"),
        ] {
            let body = body(optional(sample, content_type).await.unwrap_err());
            assert_eq!(body["detail"], "the body is not JSON");
        }
        let body = body(optional(b"{\"name\":", None).await.unwrap_err());
        assert_eq!(body["detail"], "malformed JSON body");
    }

    #[tokio::test]
    async fn no_query_and_no_body_refuse_anything_sent() {
        let empty =
            <NoBody as FromRequest<()>>::from_request(json_request(Vec::new(), None), &()).await;
        assert!(empty.is_ok());
        let refused =
            <NoBody as FromRequest<()>>::from_request(json_request(b"{}".to_vec(), None), &())
                .await
                .unwrap_err();
        assert_eq!(body(refused)["errors"][0]["field"], "body");
        for (uri, accepted) in [("/", true), ("/?", true), ("/?a=1", false), ("/?x", false)] {
            let (mut parts, ()) = axum::http::Request::builder()
                .uri(uri)
                .body(())
                .unwrap()
                .into_parts();
            let result =
                <NoQuery as FromRequestParts<()>>::from_request_parts(&mut parts, &()).await;
            assert_eq!(result.is_ok(), accepted, "{uri}");
        }
    }

    #[tokio::test]
    async fn json_over_the_limit_is_body_too_large() {
        use tower::ServiceExt;

        let router = axum::Router::new()
            .route(
                "/",
                axum::routing::post(|AdminJson(_): AdminJson<Sample>| async { StatusCode::OK }),
            )
            .layer(axum::extract::DefaultBodyLimit::max(MAX_JSON_BODY_BYTES));
        let name = "a".repeat(MAX_JSON_BODY_BYTES);
        let large = format!(r#"{{"name":"{name}"}}"#).into_bytes();
        let response = router
            .clone()
            .oneshot(json_request(large, Some("application/json")))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::PAYLOAD_TOO_LARGE);
        let small = br#"{"name":"a"}"#.to_vec();
        let response = router
            .oneshot(json_request(small, Some("application/json")))
            .await
            .unwrap();
        assert_eq!(response.status(), StatusCode::OK);
    }
}

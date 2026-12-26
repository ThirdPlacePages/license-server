//! The publication operations of the admin API (record 0027): upload, get,
//! list and withdraw.

use axum::Json;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use http_body_util::BodyExt;
use lcp_service::error::AdminError;
use lcp_service::publications::{AddPublication, IncomingPublication, PublicationSource};
use lcp_service::service::Service;
use tokio::io::AsyncWriteExt;
use utoipa_axum::router::OpenApiRouter;
use utoipa_axum::routes;

use crate::admin::dto::{
    AddPublicationQuery, AdminId, AdminProblem, AdminQuery, DEFAULT_PAGE, EncryptionJson,
    ProblemJson, PublicationJson, PublicationListQuery, PublicationPage, admin_problem,
};
use crate::problem::NO_STORE;

const PROBLEM: &str = "application/problem+json";

/// The publication routes, relative to `/admin/v1`.
pub(crate) fn routes() -> OpenApiRouter<Service> {
    OpenApiRouter::new()
        .routes(routes!(add_publication, list_publications))
        .routes(routes!(get_publication))
        .routes(routes!(withdraw_publication))
}

/// Adds a publication: the body is the EPUB or PDF, its format detected from
/// its first bytes, whatever the `Content-Type`.
#[utoipa::path(
    post,
    path = "/publications",
    tag = "publications",
    params(AddPublicationQuery),
    request_body(
        content = Vec<u8>,
        content_type = "application/octet-stream",
        description = "The EPUB or PDF file. Its format is detected from its first bytes."
    ),
    responses(
        (status = 201, description = "The publication was protected and stored.", body = PublicationJson,
            headers(("Location" = String, description = "The path of the publication."))),
        (status = 400, description = "A malformed query, or a value refused.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 409, description = "Another publication has the reference.", body = ProblemJson, content_type = PROBLEM),
        (status = 413, description = "The publication is larger than the limit.", body = ProblemJson, content_type = PROBLEM),
        (status = 422, description = "Not an EPUB or a PDF, hostile, over another limit or unreadable.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database or the files are not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn add_publication(
    State(service): State<Service>,
    AdminQuery(query): AdminQuery<AddPublicationQuery>,
    request: Request,
) -> Response {
    let limit = service.settings().publication_limits.max_input_bytes;
    if declared_length(&request).is_some_and(|length| length > limit) {
        return admin_problem(AdminError::PublicationTooLarge { limit });
    }
    let incoming = match receive(&service, request, limit).await {
        Ok(incoming) => incoming,
        Err(problem) => return problem.into_response(),
    };
    let added = match service
        .add_publication(AddPublication {
            source: PublicationSource::Incoming(incoming),
            reference: query.reference,
            title: query.title,
            file_name: query.filename,
            cover: None,
        })
        .await
    {
        Ok(added) => added,
        Err(error) => return admin_problem(error),
    };
    let protected = &added.protected;
    let json = PublicationJson::new(
        &added.record,
        Some(EncryptionJson {
            encrypted_resources: protected.encrypted_resources,
            clear_resources: protected.clear_resources,
            unlisted_clear_resources: protected.unlisted_clear_resources,
            number_of_pages: protected.number_of_pages,
        }),
    );
    let mut response = answer(StatusCode::CREATED, &json);
    if let Ok(location) =
        HeaderValue::from_str(&format!("/admin/v1/publications/{}", added.record.id))
    {
        response.headers_mut().insert(header::LOCATION, location);
    }
    response
}

/// The largest `Content-Length` of the request, when it declares one that
/// can be read.
fn declared_length(request: &Request) -> Option<u64> {
    request
        .headers()
        .get_all(header::CONTENT_LENGTH)
        .iter()
        .filter_map(|value| value.to_str().ok()?.trim().parse::<u64>().ok())
        .max()
}

/// Writes the body, frame by frame, to an incoming file, refusing it as soon
/// as it passes `limit` bytes; the file is removed on any refusal.
async fn receive(
    service: &Service,
    request: Request,
    limit: u64,
) -> Result<IncomingPublication, AdminProblem> {
    let files = || AdminProblem::from(AdminError::Unavailable { what: "files" });
    let mut incoming = service.incoming().await.map_err(AdminProblem::from)?;
    let handle = incoming
        .file()
        .map_err(AdminProblem::from)?
        .try_clone()
        .map_err(|_| files())?;
    let mut file = tokio::fs::File::from_std(handle);
    let mut body = request.into_body();
    let mut written: u64 = 0;
    while let Some(frame) = body.frame().await {
        let frame = frame.map_err(|_| AdminProblem::invalid("body", "could not be read"))?;
        let Ok(data) = frame.into_data() else {
            continue;
        };
        written = written.saturating_add(data.len() as u64);
        if written > limit {
            return Err(AdminProblem::from(AdminError::PublicationTooLarge {
                limit,
            }));
        }
        file.write_all(&data).await.map_err(|_| files())?;
    }
    file.flush().await.map_err(|_| files())?;
    file.sync_all().await.map_err(|_| files())?;
    Ok(incoming)
}

/// The publication with this id.
#[utoipa::path(
    get,
    path = "/publications/{id}",
    tag = "publications",
    params(("id" = String, Path, description = "The publication id.")),
    responses(
        (status = 200, description = "The publication.", body = PublicationJson),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No publication has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn get_publication(State(service): State<Service>, AdminId(id): AdminId) -> Response {
    match service.publication(&id).await {
        Ok(record) => answer(StatusCode::OK, &PublicationJson::new(&record, None)),
        Err(error) => id_problem(error),
    }
}

/// A page of publications in ascending id order, or, with `reference`, the
/// page of the publication that has it.
#[utoipa::path(
    get,
    path = "/publications",
    tag = "publications",
    params(PublicationListQuery),
    responses(
        (status = 200, description = "A page of publications.", body = PublicationPage),
        (status = 400, description = "A malformed query, or a value refused.", body = ProblemJson, content_type = PROBLEM),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn list_publications(
    State(service): State<Service>,
    AdminQuery(query): AdminQuery<PublicationListQuery>,
) -> Response {
    if let Some(reference) = query.reference {
        if query.after.is_some() || query.limit.is_some() {
            return AdminProblem::invalid("reference", "not with after or limit").into_response();
        }
        let items = match service.publication_by_reference(&reference).await {
            Ok(record) => vec![PublicationJson::new(&record, None)],
            Err(AdminError::NotFound { .. }) => Vec::new(),
            Err(error) => return admin_problem(error),
        };
        return answer(StatusCode::OK, &PublicationPage { items, next: None });
    }
    let limit = query.limit.unwrap_or(DEFAULT_PAGE);
    match service.list_publications(query.after, limit).await {
        Ok(records) => {
            let full = u32::try_from(records.len()).is_ok_and(|length| length == limit);
            let next = full
                .then(|| records.last().map(|record| record.id.clone()))
                .flatten();
            let items = records
                .iter()
                .map(|record| PublicationJson::new(record, None))
                .collect();
            answer(StatusCode::OK, &PublicationPage { items, next })
        }
        Err(error) => admin_problem(error),
    }
}

/// Withdraws a publication: it issues no new licence; its licences and file
/// stay served. Withdrawing again changes nothing.
#[utoipa::path(
    post,
    path = "/publications/{id}/withdraw",
    tag = "publications",
    params(("id" = String, Path, description = "The publication id.")),
    responses(
        (status = 200, description = "The publication, withdrawn.", body = PublicationJson),
        (status = 401, description = "No valid bearer token.", body = ProblemJson, content_type = PROBLEM),
        (status = 404, description = "No publication has this id.", body = ProblemJson, content_type = PROBLEM),
        (status = 500, description = "The server failed.", body = ProblemJson, content_type = PROBLEM),
        (status = 503, description = "The database is not available.", body = ProblemJson, content_type = PROBLEM),
    ),
    security(("bearer" = []))
)]
async fn withdraw_publication(State(service): State<Service>, AdminId(id): AdminId) -> Response {
    match service.withdraw_publication(&id).await {
        Ok(record) => answer(StatusCode::OK, &PublicationJson::new(&record, None)),
        Err(error) => id_problem(error),
    }
}

/// The answer to `error` for an id of a path: an id the store refuses as
/// text names no publication, so it is `not-found`.
fn id_problem(error: AdminError) -> Response {
    match error {
        AdminError::Invalid {
            field: "publication_id",
            ..
        } => admin_problem(AdminError::NotFound {
            resource: lcp_service::error::Resource::Publication,
        }),
        other => admin_problem(other),
    }
}

/// `body` as JSON with `status`, never stored.
fn answer<T: serde::Serialize>(status: StatusCode, body: &T) -> Response {
    (status, [(header::CACHE_CONTROL, NO_STORE)], Json(body)).into_response()
}

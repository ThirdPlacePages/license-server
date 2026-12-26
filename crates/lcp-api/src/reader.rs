//! The reader-facing routes: the Status Document and its interactions (LSD §2
//! and §3), the fresh licence (LSD §2.5) and the publication (LCP §3.5), as
//! record 0026 settles them.
//!
//! Each handler takes the path segment and the raw query and calls one
//! service method.

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::rejection::PathRejection;
use axum::extract::{Path, Request, State};
use axum::http::{HeaderValue, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post, put};
use lcp_license::render::CredentialChoice;
use lcp_protocol::license::LICENSE_MEDIA_TYPE;
use lcp_protocol::status::STATUS_MEDIA_TYPE;
use lcp_service::lifecycle::StatusView;
use lcp_service::publications::PublicationDelivery;
use lcp_service::service::Service;
use tower_http::services::ServeFile;

use crate::middleware::MAX_READER_BODY_BYTES;
use crate::problem::{NO_STORE, Reader, about_blank, server};

/// The routes of reading apps, without middleware or fallbacks.
pub(crate) fn routes(service: Service) -> Router {
    Router::new()
        .route("/lsd/{license_id}", get(status_document))
        .route("/lsd/{license_id}/register", post(register))
        .route("/lsd/{license_id}/renew", put(renew))
        .route("/lsd/{license_id}/return", put(return_license))
        .route("/licenses/{license_id}", get(fresh_license))
        .route("/publications/{publication_id}", get(publication))
        .with_state(service)
}

type Segment = Result<Path<String>, PathRejection>;

/// The path segment; a segment that cannot be read names nothing.
fn segment(path: Segment) -> Result<String, Response> {
    path.map(|Path(segment)| segment)
        .map_err(|_| about_blank(404))
}

fn document(media_type: &'static str, bytes: Vec<u8>) -> Response {
    let mut response = Response::new(Body::from(bytes));
    let headers = response.headers_mut();
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(media_type));
    headers.insert(header::CACHE_CONTROL, NO_STORE);
    response
}

fn status(result: Result<StatusView, lcp_service::error::ReaderError>) -> Response {
    match result {
        Ok(view) => document(STATUS_MEDIA_TYPE, view.bytes),
        Err(error) => Reader(error).into_response(),
    }
}

/// Reads and drops the body of an interaction, which carries nothing: one
/// over 4 KiB is refused, whether or not it declared its length.
async fn drain(body: Body) -> Result<Bytes, Response> {
    axum::body::to_bytes(body, MAX_READER_BODY_BYTES)
        .await
        .map_err(|_| about_blank(413))
}

async fn status_document(State(service): State<Service>, path: Segment) -> Response {
    match segment(path) {
        Ok(id) => status(service.status_document(&id).await),
        Err(response) => response,
    }
}

async fn register(State(service): State<Service>, path: Segment, uri: Uri, body: Body) -> Response {
    if let Err(response) = drain(body).await {
        return response;
    }
    match segment(path) {
        Ok(id) => status(service.register(&id, uri.query()).await),
        Err(response) => response,
    }
}

async fn renew(State(service): State<Service>, path: Segment, uri: Uri, body: Body) -> Response {
    if let Err(response) = drain(body).await {
        return response;
    }
    match segment(path) {
        Ok(id) => status(service.renew(&id, uri.query()).await),
        Err(response) => response,
    }
}

async fn return_license(
    State(service): State<Service>,
    path: Segment,
    uri: Uri,
    body: Body,
) -> Response {
    if let Err(response) = drain(body).await {
        return response;
    }
    match segment(path) {
        Ok(id) => status(service.return_license(&id, uri.query()).await),
        Err(response) => response,
    }
}

async fn fresh_license(State(service): State<Service>, path: Segment) -> Response {
    let id = match segment(path) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.fresh_license(&id).await {
        Ok(rendered) => {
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
            document(LICENSE_MEDIA_TYPE, rendered.bytes.to_vec())
        }
        Err(error) => Reader(error).into_response(),
    }
}

async fn publication(State(service): State<Service>, path: Segment, request: Request) -> Response {
    let id = match segment(path) {
        Ok(id) => id,
        Err(response) => return response,
    };
    match service.publication_delivery(&id).await {
        Ok(PublicationDelivery::Redirect { location }) => match HeaderValue::try_from(location) {
            Ok(location) => {
                let mut response = Response::new(Body::empty());
                *response.status_mut() = StatusCode::FOUND;
                let headers = response.headers_mut();
                headers.insert(header::LOCATION, location);
                headers.insert(header::CACHE_CONTROL, NO_STORE);
                response
            }
            Err(_) => server(500),
        },
        Ok(PublicationDelivery::File {
            path, media_type, ..
        }) => serve_file(path, media_type, request).await,
        Err(error) => Reader(error).into_response(),
    }
}

/// The stored file, with `HEAD`, `Range` and conditional requests answered
/// by `ServeFile`, and the record's media type. A stored file that is missing,
/// or cannot be read, is a failure of the server; a range that cannot be
/// satisfied and a failed precondition are `about:blank` problems, the first
/// with its `Content-Range`.
async fn serve_file(
    path: std::path::PathBuf,
    media_type: &'static str,
    request: Request,
) -> Response {
    let response = match ServeFile::new(path).try_call(request).await {
        Ok(response) => response,
        Err(_) => return server(500),
    };
    match response.status() {
        StatusCode::NOT_FOUND => return server(500),
        StatusCode::RANGE_NOT_SATISFIABLE => {
            let mut problem = about_blank(416);
            if let Some(range) = response.headers().get(header::CONTENT_RANGE) {
                problem
                    .headers_mut()
                    .insert(header::CONTENT_RANGE, range.clone());
            }
            return problem;
        }
        status if status.is_client_error() => return about_blank(status.as_u16()),
        status if status.is_server_error() => return server(500),
        _ => {}
    }
    let mut response = response.map(Body::new);
    if response.status().is_success() {
        response
            .headers_mut()
            .insert(header::CONTENT_TYPE, HeaderValue::from_static(media_type));
    }
    response
}

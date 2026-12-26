//! Problem Details answers (RFC 9457; LSD §3.1, record 0014).

use axum::body::Body;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::{IntoResponse, Response};
use lcp_protocol::problem::{LsdProblem, PROBLEM_MEDIA_TYPE, ProblemDetails};
use lcp_service::error::ReaderError;

pub(crate) const NO_STORE: HeaderValue = HeaderValue::from_static("no-store");

/// `details` with `status`, as `application/problem+json`, never stored.
pub(crate) fn problem(status: u16, details: &ProblemDetails) -> Response {
    problem_bytes(status, details.to_json_bytes())
}

fn problem_bytes(status: u16, bytes: Vec<u8>) -> Response {
    let mut response = Response::new(Body::from(bytes));
    *response.status_mut() =
        StatusCode::from_u16(status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
    let headers = response.headers_mut();
    headers.insert(
        header::CONTENT_TYPE,
        HeaderValue::from_static(PROBLEM_MEDIA_TYPE),
    );
    headers.insert(header::CACHE_CONTROL, NO_STORE);
    response
}

/// An `about:blank` problem with `status`, or the LSD `server` problem at 500
/// for a status that has no `about:blank` title.
pub(crate) fn about_blank(status: u16) -> Response {
    if let Some(details) = ProblemDetails::about_blank(status) {
        return problem(status, &details);
    }
    let title = match status {
        412 => "Precondition Failed",
        416 => "Range Not Satisfiable",
        _ => return server(500),
    };
    let body = serde_json::json!({"type": "about:blank", "title": title, "status": status});
    problem_bytes(status, body.to_string().into_bytes())
}

/// The LSD `server` problem with `status`, 500 or 503.
pub(crate) fn server(status: u16) -> Response {
    let details = match ProblemDetails::lsd(LsdProblem::Server).with_status(status) {
        Ok(details) => details,
        Err(details) => return problem(500, &details),
    };
    problem(status, &details)
}

/// The answer to a [`ReaderError`].
pub(crate) struct Reader(pub(crate) ReaderError);

impl IntoResponse for Reader {
    fn into_response(self) -> Response {
        problem(self.0.status(), self.0.problem())
    }
}

/// The fallback of a path that names no route: 404 `about:blank`.
pub(crate) async fn not_found() -> Response {
    about_blank(404)
}

/// The fallback of a route asked with a method it does not take: 405
/// `about:blank`, beside the `Allow` header the router sets.
pub(crate) async fn method_not_allowed() -> Response {
    about_blank(405)
}

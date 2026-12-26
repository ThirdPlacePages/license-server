//! The admin router (record 0027): `/health` and `/ready`, which need no
//! token, and the admin API under `/admin/v1`, which refuses a request
//! without a valid bearer token before anything else.

use std::sync::Arc;
use std::time::Duration;

use axum::Extension;
use axum::Router;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use lcp_service::service::Service;
use lcp_service::settings::ApiSettings;
use utoipa::OpenApi as _;
use utoipa_axum::router::OpenApiRouter;

use crate::health::{health, ready};
use crate::middleware::{catch_panic, log_requests};
use crate::problem::{method_not_allowed, not_found};

mod auth;
mod dto;
mod licences;
mod publications;

/// The prefix of the admin API.
const PREFIX: &str = "/admin/v1";

/// How long an upload may go without a frame of its body, and wait for a
/// permit to process a publication: `server.request_timeout_seconds`.
#[derive(Debug, Clone, Copy)]
pub(crate) struct UploadTimeout(pub(crate) Duration);

/// The routes of the admin listener, with their middleware.
pub(crate) fn router(service: Service, settings: &ApiSettings) -> Router {
    let tokens = Arc::new(settings.admin_tokens.clone());
    let (api, _) = api().split_for_parts();
    let api = api
        .fallback(api_not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(Extension(UploadTimeout(settings.request_timeout)))
        .layer(axum::middleware::from_fn_with_state(
            tokens,
            auth::require_token,
        ));
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .nest(PREFIX, api)
        .with_state(service)
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(catch_panic())
        .layer(axum::middleware::from_fn(log_requests))
}

/// The OpenAPI document of the routes under `/admin/v1`.
pub(crate) fn document() -> utoipa::openapi::OpenApi {
    OpenApiRouter::with_openapi(crate::openapi::ApiDoc::openapi())
        .nest(PREFIX, api())
        .into_openapi()
}

/// The admin API's routes, relative to `/admin/v1`.
fn api() -> OpenApiRouter<Service> {
    publications::routes().merge(licences::routes())
}

/// A path under `/admin/v1` that names no route.
async fn api_not_found() -> Response {
    dto::AdminProblem::new(dto::ProblemKind::NotFound).into_response()
}

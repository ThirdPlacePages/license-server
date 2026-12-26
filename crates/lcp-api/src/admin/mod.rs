//! The admin router: `/health`, `/ready` and, until the admin API is built,
//! nothing else.

use axum::Router;
use axum::routing::get;
use lcp_service::service::Service;
use lcp_service::settings::ApiSettings;

use crate::health::{health, ready};
use crate::middleware::{catch_panic, log_requests};
use crate::problem::{method_not_allowed, not_found};

/// The routes of the admin listener, with their middleware.
pub(crate) fn router(service: Service, _settings: &ApiSettings) -> Router {
    Router::new()
        .route("/health", get(health))
        .route("/ready", get(ready))
        .with_state(service)
        .fallback(not_found)
        .method_not_allowed_fallback(method_not_allowed)
        .layer(catch_panic())
        .layer(axum::middleware::from_fn(log_requests))
}

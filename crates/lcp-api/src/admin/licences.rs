//! The licence operations of the admin API (record 0027).

use lcp_service::service::Service;
use utoipa_axum::router::OpenApiRouter;

/// The licence routes, relative to `/admin/v1`.
pub(crate) fn routes() -> OpenApiRouter<Service> {
    OpenApiRouter::new()
}

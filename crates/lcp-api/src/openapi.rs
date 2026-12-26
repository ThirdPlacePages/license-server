//! The OpenAPI document of the admin API, generated from the route
//! declarations (record 0027). `crates/lcp-api/openapi.json` is its
//! committed snapshot, rewritten by `.agents/scripts/regen-openapi.sh`.

use utoipa::Modify;
use utoipa::openapi::security::{HttpAuthScheme, HttpBuilder, SecurityScheme};

#[derive(utoipa::OpenApi)]
#[openapi(
    info(
        title = "LCP server admin API",
        version = "1",
        description = "The operator's API of the LCP server: publications, licences and users. \
                       Every operation needs a bearer token. Problems are RFC 9457 Problem Details \
                       whose types are under https://lcp-server.invalid/problems/."
    ),
    modifiers(&BearerScheme),
    tags(
        (name = "publications", description = "Protected publications."),
        (name = "licences", description = "Licences and their status."),
        (name = "users", description = "A user's data.")
    )
)]
pub(crate) struct ApiDoc;

struct BearerScheme;

impl Modify for BearerScheme {
    fn modify(&self, openapi: &mut utoipa::openapi::OpenApi) {
        let components = openapi.components.get_or_insert_with(Default::default);
        components.add_security_scheme(
            "bearer",
            SecurityScheme::Http(HttpBuilder::new().scheme(HttpAuthScheme::Bearer).build()),
        );
    }
}

/// The OpenAPI document of the routes under `/admin/v1`.
pub fn document() -> utoipa::openapi::OpenApi {
    crate::admin::document()
}

/// The OpenAPI document as pretty JSON, without a final newline; `{}` should
/// it not serialise.
pub fn json() -> String {
    document()
        .to_pretty_json()
        .unwrap_or_else(|_| "{}".to_owned())
}

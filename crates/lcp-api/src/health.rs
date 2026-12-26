//! `GET /health`, on both listeners, and `GET /ready`, on the admin listener
//! only: it names the certificates and the state of what the service depends
//! on (record 0026).

use axum::Json;
use axum::extract::State;
use axum::http::{StatusCode, header};
use axum::response::{IntoResponse, Response};
use lcp_protocol::timestamp::Timestamp;
use lcp_service::service::{Check, Readiness, Service};
use serde_json::{Value, json};
use time::OffsetDateTime;

use crate::problem::NO_STORE;

/// 200 `{"status":"ok"}` while the process answers.
pub(crate) async fn health() -> Response {
    (
        [(header::CACHE_CONTROL, NO_STORE)],
        Json(json!({"status": "ok"})),
    )
        .into_response()
}

/// 200 when the service is ready, else 503, with what was checked.
pub(crate) async fn ready(State(service): State<Service>) -> Response {
    let readiness = service.readiness(OffsetDateTime::now_utc()).await;
    let status = if readiness.is_ready() {
        StatusCode::OK
    } else {
        StatusCode::SERVICE_UNAVAILABLE
    };
    (
        status,
        [(header::CACHE_CONTROL, NO_STORE)],
        Json(readiness_body(&readiness)),
    )
        .into_response()
}

fn readiness_body(readiness: &Readiness) -> Value {
    let check = |check: Check| match check {
        Check::Ok => "ok",
        Check::Failed => "failed",
    };
    let credentials: Vec<Value> = readiness
        .credentials
        .iter()
        .map(|credential| {
            json!({
                "certificate_sha256": hex::encode(credential.certificate_sha256),
                "not_after": rfc3339(credential.not_after),
                "days_left": credential.days_left,
            })
        })
        .collect();
    json!({
        "status": if readiness.is_ready() { "ready" } else { "not ready" },
        "database": check(readiness.database),
        "files": check(readiness.files),
        "credentials": credentials,
    })
}

/// `at` in RFC 3339, or `null` past the years a document can hold.
pub(crate) fn rfc3339(at: OffsetDateTime) -> Value {
    Timestamp::from_datetime(at).map_or(Value::Null, |timestamp| {
        Value::String(timestamp.to_string())
    })
}

//! The whole flow of a reading app over the reader router, shared by the
//! reader and log tests.

use axum::http::StatusCode;
use lcp_protocol::license::LICENSE_MEDIA_TYPE;
use lcp_protocol::status::STATUS_MEDIA_TYPE;

use crate::common::{TestApi, assert_problem, call, header, json, peer, request, validator};

const LSD: &str = "http://readium.org/license-status-document/error/";
pub const DEVICE_ID: &str = "device-4711";
pub const DEVICE_NAME: &str = "Throwaway-Phone";

/// The whole flow of a reading app; the licence id it used.
pub async fn flow(api: &TestApi) -> String {
    let issued = api.issue_loan().await;
    let id = issued.record.id.as_str().to_owned();
    let router = api.reader(peer("192.0.2.10"));
    let status_schema = validator("status.schema.json");

    let answer = call(&router, request("GET", &format!("/lsd/{id}"))).await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(header(&answer.1, "content-type"), STATUS_MEDIA_TYPE);
    assert_eq!(header(&answer.1, "cache-control"), "no-store");
    let document = json(&answer.2);
    assert!(status_schema.is_valid(&document), "{document}");
    assert_eq!(document["status"], "ready");

    let answer = call(
        &router,
        request(
            "POST",
            &format!("/lsd/{id}/register?id={DEVICE_ID}&name={DEVICE_NAME}"),
        ),
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    assert_eq!(header(&answer.1, "content-type"), STATUS_MEDIA_TYPE);
    let document = json(&answer.2);
    assert!(status_schema.is_valid(&document), "{document}");
    assert_eq!(document["status"], "active");

    let answer = call(
        &router,
        request(
            "PUT",
            &format!("/lsd/{id}/renew?id={DEVICE_ID}&name={DEVICE_NAME}"),
        ),
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    assert!(status_schema.is_valid(&json(&answer.2)));

    let answer = call(&router, request("GET", &format!("/licenses/{id}"))).await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(header(&answer.1, "content-type"), LICENSE_MEDIA_TYPE);
    assert_eq!(header(&answer.1, "cache-control"), "no-store");
    let licence = json(&answer.2);
    assert!(
        validator("license.schema.json").is_valid(&licence),
        "{licence}"
    );
    let report = api.verify(&answer.2);
    assert!(report.is_valid(), "{report:?}");
    let issued_at = licence["issued"].as_str().unwrap();
    let updated_at = licence["updated"].as_str().unwrap();
    assert!(updated_at > issued_at, "{updated_at} after {issued_at}");

    let answer = call(
        &router,
        request(
            "PUT",
            &format!("/lsd/{id}/return?id={DEVICE_ID}&name={DEVICE_NAME}"),
        ),
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    assert_eq!(json(&answer.2)["status"], "returned");

    let again = call(
        &router,
        request(
            "PUT",
            &format!("/lsd/{id}/return?id={DEVICE_ID}&name={DEVICE_NAME}"),
        ),
    )
    .await;
    assert_problem(&again, 403, &format!("{LSD}return/already"));
    id
}

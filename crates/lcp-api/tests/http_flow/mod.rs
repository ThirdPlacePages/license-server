//! The whole flow of a licence with only HTTP calls, on both listeners:
//! the operator's upload and issue on the admin router, then a reading app's
//! status, registration, renewal, fresh licence, publication and return on
//! the reader router. Shared by the flow and log tests.

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use lcp_protocol::license::LICENSE_MEDIA_TYPE;
use lcp_protocol::status::STATUS_MEDIA_TYPE;
use sha2::{Digest, Sha256};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

use crate::common::{
    TOKEN, TestApi, assert_problem, call, header, json, link, peer, request, user_key, validator,
};

const LSD: &str = "http://readium.org/license-status-document/error/";
pub const USER_ID: &str = "flow-user-5c1e";
pub const USER_NAME: &str = "Flow Reader Name";
pub const USER_EMAIL: &str = "flow.reader@example.org";
pub const DEVICE_ID: &str = "flow-device-93ab";
pub const DEVICE_NAME: &str = "Flow-Tablet";
pub const REFERENCE: &str = "order-flow-0042";

/// What the flow used, for the log test to look for.
#[allow(dead_code, reason = "read by the log test only")]
pub struct FlowValues {
    pub license_id: String,
    pub publication_id: String,
    pub queries: Vec<String>,
}

type Answer = (StatusCode, HeaderMap, Bytes);

async fn admin(api: &TestApi, method: &str, path: &str, json_body: Option<String>) -> Answer {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {TOKEN}"));
    let body = match json_body {
        Some(text) => {
            builder = builder.header("content-type", "application/json");
            Body::from(text)
        }
        None => Body::empty(),
    };
    call(&api.admin(), builder.body(body).unwrap()).await
}

fn rfc3339(time: OffsetDateTime) -> String {
    time.replace_nanosecond(0)
        .unwrap()
        .format(&Rfc3339)
        .unwrap()
}

/// The JSON of a loan to `USER_ID`, ending 14 days from now, renewable by 7
/// days up to 40 days from now, with the User Key in hex.
pub fn loan_json(publication_id: &str) -> String {
    let now = OffsetDateTime::now_utc();
    serde_json::json!({
        "publication_id": publication_id,
        "kind": "loan",
        "user_key": hex::encode(user_key().expose_secret()),
        "text_hint": "The flow passphrase",
        "hint_url": "https://provider.example/hint/{license_id}",
        "user": {"id": USER_ID, "name": USER_NAME, "email": USER_EMAIL},
        "rights": {
            "print": 10,
            "copy": 5000,
            "start": rfc3339(now - time::Duration::days(1)),
            "end": rfc3339(now + time::Duration::days(14)),
        },
        "renewal": {"max_end": rfc3339(now + time::Duration::days(40)), "period_days": 7},
        "reference": REFERENCE,
    })
    .to_string()
}

/// Runs the whole flow and checks every answer.
pub async fn full_flow(api: &TestApi) -> FlowValues {
    let epub = lcp_test_support::epub::EpubBuilder::epub3().build();
    let upload = call(
        &api.admin(),
        Request::builder()
            .method("POST")
            .uri("/admin/v1/publications")
            .header("authorization", format!("Bearer {TOKEN}"))
            .body(Body::from(epub))
            .unwrap(),
    )
    .await;
    assert_eq!(upload.0, StatusCode::CREATED, "{:?}", upload.2);
    let publication_id = json(&upload.2)["id"].as_str().unwrap().to_owned();

    let issued = admin(
        api,
        "POST",
        "/admin/v1/licenses",
        Some(loan_json(&publication_id)),
    )
    .await;
    assert_eq!(issued.0, StatusCode::CREATED, "{:?}", issued.2);
    assert_eq!(header(&issued.1, "content-type"), LICENSE_MEDIA_TYPE);
    let licence = json(&issued.2);
    let id = licence["id"].as_str().unwrap().to_owned();
    assert_eq!(
        header(&issued.1, "location"),
        format!("/admin/v1/licenses/{id}")
    );
    assert!(api.verify(&issued.2).is_valid());

    let reader = api.reader(peer("192.0.2.20"));
    let status_schema = validator("status.schema.json");
    let register_query = format!("id={DEVICE_ID}&name={DEVICE_NAME}");

    let answer = call(&reader, request("GET", &format!("/lsd/{id}"))).await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(header(&answer.1, "content-type"), STATUS_MEDIA_TYPE);
    let document = json(&answer.2);
    assert!(status_schema.is_valid(&document), "{document}");
    assert_eq!(document["status"], "ready");
    let licence_link = link(&document, "license");
    assert!(
        licence_link["href"]
            .as_str()
            .unwrap()
            .ends_with(&format!("/licenses/{id}"))
    );
    for rel in ["register", "renew", "return"] {
        assert_eq!(link(&document, rel)["type"], STATUS_MEDIA_TYPE, "{rel}");
    }
    let first_updated = document["updated"]["license"].as_str().unwrap().to_owned();

    let answer = call(
        &reader,
        request("POST", &format!("/lsd/{id}/register?{register_query}")),
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    assert_eq!(json(&answer.2)["status"], "active");

    let answer = call(
        &reader,
        request("PUT", &format!("/lsd/{id}/renew?{register_query}")),
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    let renewed = json(&answer.2);
    assert!(status_schema.is_valid(&renewed), "{renewed}");
    let renewed_updated = renewed["updated"]["license"].as_str().unwrap().to_owned();
    assert!(renewed_updated > first_updated);

    let answer = call(&reader, request("GET", &format!("/licenses/{id}"))).await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(header(&answer.1, "content-type"), LICENSE_MEDIA_TYPE);
    let fresh = json(&answer.2);
    assert!(validator("license.schema.json").is_valid(&fresh), "{fresh}");
    let report = api.verify(&answer.2);
    assert!(report.is_valid(), "{report:?}");
    assert_eq!(fresh["updated"], renewed_updated.as_str());
    assert!(fresh["rights"]["end"].as_str().unwrap() > licence["rights"]["end"].as_str().unwrap());

    let publication_link = link(&fresh, "publication");
    let path = format!("/publications/{publication_id}");
    assert!(publication_link["href"].as_str().unwrap().ends_with(&path));
    let served = call(&reader, request("GET", &path)).await;
    assert_eq!(served.0, StatusCode::OK);
    assert_eq!(publication_link["length"], served.2.len());
    assert_eq!(
        publication_link["hash"],
        BASE64_STANDARD.encode(Sha256::digest(&served.2))
    );

    let answer = call(
        &reader,
        request("PUT", &format!("/lsd/{id}/return?{register_query}")),
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    assert_eq!(json(&answer.2)["status"], "returned");
    let again = call(
        &reader,
        request("PUT", &format!("/lsd/{id}/return?{register_query}")),
    )
    .await;
    assert_problem(&again, 403, &format!("{LSD}return/already"));
    let late = call(
        &reader,
        request("PUT", &format!("/lsd/{id}/renew?{register_query}")),
    )
    .await;
    assert_problem(&late, 400, &format!("{LSD}renew"));

    let status = admin(api, "GET", &format!("/admin/v1/licenses/{id}/status"), None).await;
    assert_eq!(status.0, StatusCode::OK, "{:?}", status.2);
    let status = json(&status.2);
    assert_eq!(status["status_document"]["status"], "returned");
    assert_eq!(status["devices"][0]["id"], DEVICE_ID);
    assert_eq!(status["devices"][0]["name"], DEVICE_NAME);

    let user_query = format!("user={USER_ID}");
    let listed = admin(
        api,
        "GET",
        &format!("/admin/v1/licenses?{user_query}"),
        None,
    )
    .await;
    assert_eq!(listed.0, StatusCode::OK);
    assert_eq!(json(&listed.2)["items"][0]["id"], id.as_str());

    FlowValues {
        license_id: id,
        publication_id,
        queries: vec![register_query, user_query],
    }
}

//! Tests of the admin router's licence operations and user erasure (records
//! 0015, 0023 and 0027).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use common::{
    TOKEN, TestApi, admin_type, assert_problem, call, header, json, on_both_engines, peer, request,
    user_key, validator,
};
use lcp_protocol::license::LICENSE_MEDIA_TYPE;
use lcp_store::store::Engine;
use serde_json::{Value, json};
use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

on_both_engines!(
    issue_and_repeat,
    issue_validation,
    read_operations,
    erase_user_route,
    transitions_and_codes,
);

const UNKNOWN_ID: &str = "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c";
const LSD: &str = "http://readium.org/license-status-document/error/";

type Answer = (StatusCode, HeaderMap, Bytes);

fn assert_admin_problem(answer: &Answer, status: u16, kind: &str) -> Value {
    assert_problem(answer, status, &admin_type(kind));
    json(&answer.2)
}

fn assert_invalid(answer: &Answer, field: &str) {
    let body = assert_admin_problem(answer, 400, "validation");
    assert_eq!(body["errors"][0]["field"], field, "{body}");
}

async fn admin(api: &TestApi, method: &str, path: &str, body: Option<String>) -> Answer {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {TOKEN}"));
    let body = match body {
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

fn days(n: i64) -> String {
    rfc3339(OffsetDateTime::now_utc() + time::Duration::days(n))
}

fn hex_key() -> String {
    hex::encode(user_key().expose_secret())
}

async fn upload(api: &TestApi) -> String {
    let answer = call(
        &api.admin(),
        Request::builder()
            .method("POST")
            .uri("/admin/v1/publications")
            .header("authorization", format!("Bearer {TOKEN}"))
            .body(Body::from(
                lcp_test_support::epub::EpubBuilder::epub3().build(),
            ))
            .unwrap(),
    )
    .await;
    assert_eq!(answer.0, StatusCode::CREATED, "{:?}", answer.2);
    json(&answer.2)["id"].as_str().unwrap().to_owned()
}

/// A loan of `publication` to `user`, ending in 14 days, renewable by 7 days
/// up to 40 days from now.
fn loan(publication: &str, user: &str) -> Value {
    json!({
        "publication_id": publication,
        "kind": "loan",
        "user_key": hex_key(),
        "text_hint": "The throwaway passphrase",
        "hint_url": "https://provider.example/hint/{license_id}",
        "user": {"id": user, "name": "Throwaway Reader", "email": "reader@example.org"},
        "rights": {"start": days(-1), "end": days(14)},
        "renewal": {"max_end": days(40), "period_days": 7},
    })
}

async fn issue(api: &TestApi, body: &Value) -> Answer {
    admin(api, "POST", "/admin/v1/licenses", Some(body.to_string())).await
}

/// Issues `body` and answers the licence id.
async fn issued_id(api: &TestApi, body: &Value) -> String {
    let answer = issue(api, body).await;
    assert_eq!(answer.0, StatusCode::CREATED, "{:?}", answer.2);
    json(&answer.2)["id"].as_str().unwrap().to_owned()
}

async fn register(api: &TestApi, id: &str) {
    let answer = call(
        &api.reader(peer("192.0.2.30")),
        request(
            "POST",
            &format!("/lsd/{id}/register?id=device-1&name=Device-One"),
        ),
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
}

async fn issue_and_repeat(engine: Engine) {
    let api = TestApi::new(engine).await;
    let publication = upload(&api).await;
    let mut body = loan(&publication, "user-1");
    body["reference"] = json!("order-1");

    let first = issue(&api, &body).await;
    assert_eq!(first.0, StatusCode::CREATED, "{:?}", first.2);
    assert_eq!(header(&first.1, "content-type"), LICENSE_MEDIA_TYPE);
    assert_eq!(header(&first.1, "cache-control"), "no-store");
    let licence = json(&first.2);
    let id = licence["id"].as_str().unwrap();
    assert_eq!(
        header(&first.1, "location"),
        format!("/admin/v1/licenses/{id}")
    );
    assert!(
        validator("license.schema.json").is_valid(&licence),
        "{licence}"
    );
    let report = api.verify(&first.2);
    assert!(report.is_valid(), "{report:?}");

    let repeat = issue(&api, &body).await;
    assert_eq!(repeat.0, StatusCode::OK, "{:?}", repeat.2);
    assert_eq!(json(&repeat.2)["id"], id);
    assert_eq!(
        header(&repeat.1, "location"),
        format!("/admin/v1/licenses/{id}")
    );

    let mut other_user = body.clone();
    other_user["user"]["id"] = json!("user-2");
    assert_admin_problem(&issue(&api, &other_user).await, 409, "conflict");

    let withdrawn = upload(&api).await;
    let answer = admin(
        &api,
        "POST",
        &format!("/admin/v1/publications/{withdrawn}/withdraw"),
        None,
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_admin_problem(
        &issue(&api, &loan(&withdrawn, "user-1")).await,
        409,
        "conflict",
    );
    let mut unknown = loan(&publication, "user-1");
    unknown["publication_id"] = json!(UNKNOWN_ID);
    assert_admin_problem(&issue(&api, &unknown).await, 404, "not-found");

    let purchase = json!({
        "publication_id": publication,
        "kind": "purchase",
        "user_key": BASE64_STANDARD.encode(user_key().expose_secret()),
        "text_hint": "The throwaway passphrase",
        "hint_url": "https://provider.example/hint/{license_id}",
        "user": {"id": "user-3", "name": "Clear Reader", "email": "e@example.org", "clear": ["name"]},
    });
    let answer = issue(&api, &purchase).await;
    assert_eq!(answer.0, StatusCode::CREATED, "{:?}", answer.2);
    assert!(api.verify(&answer.2).is_valid());
    let licence = json(&answer.2);
    assert_eq!(licence["user"]["name"], "Clear Reader");
    let email = licence["user"]["email"].as_str().unwrap();
    assert_ne!(email, "e@example.org");
    let encrypted = licence["user"]["encrypted"].as_array().unwrap();
    assert!(encrypted.contains(&json!("email")));
    assert!(!encrypted.contains(&json!("name")));
    let id = licence["id"].as_str().unwrap();
    let stored = json(
        &admin(&api, "GET", &format!("/admin/v1/licenses/{id}"), None)
            .await
            .2,
    );
    assert_eq!(stored["kind"], "purchase");
    assert_eq!(stored["user"]["name"], "Clear Reader");
    assert!(stored["user"].get("email").is_none());
    assert_eq!(stored["user"]["encrypted"], json!(["email"]));
    assert!(stored.get("renewal").is_none());
}

async fn issue_validation(engine: Engine) {
    let api = TestApi::new(engine).await;
    let publication = upload(&api).await;
    let base = loan(&publication, "user-1");

    let mut bodies = Vec::new();
    for key in [
        "00".repeat(31),
        "00".repeat(33),
        BASE64_STANDARD.encode([0u8; 31]),
        BASE64_STANDARD.encode([0u8; 33]),
        "not a key at all".to_owned(),
    ] {
        let mut body = base.clone();
        body["user_key"] = json!(key);
        let answer = issue(&api, &body).await;
        assert_invalid(&answer, "user_key");
        bodies.push(answer.2);
    }

    let mut body = base.clone();
    body["user"]["name"] = json!("Tab\tName");
    let answer = issue(&api, &body).await;
    assert_invalid(&answer, "user.name");
    bodies.push(answer.2);

    let mut body = base.clone();
    body.as_object_mut().unwrap().remove("renewal");
    assert_invalid(&issue(&api, &body).await, "renewal");

    let mut body = base.clone();
    body["kind"] = json!("purchase");
    body["rights"].as_object_mut().unwrap().remove("end");
    assert_invalid(&issue(&api, &body).await, "renewal");

    let mut body = base.clone();
    body["rights"]["end"] = json!("next tuesday");
    assert_invalid(&issue(&api, &body).await, "rights.end");

    let mut body = base.clone();
    body["renewal"]["max_end"] = json!(days(7));
    assert_invalid(&issue(&api, &body).await, "renewal.max_end");

    let mut body = base.clone();
    body["renewal"]["period_days"] = json!(0);
    assert_invalid(&issue(&api, &body).await, "renewal.period_days");

    let mut body = base.clone();
    body["user"]["clear"] = json!(["name"]);
    body["user"].as_object_mut().unwrap().remove("name");
    assert_invalid(&issue(&api, &body).await, "user.clear");

    let mut body = base.clone();
    body["unknown"] = json!(true);
    let answer = issue(&api, &body).await;
    let problem = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(problem["detail"], "malformed JSON body");
    bodies.push(answer.2);

    let mut body = base.clone();
    body["text_hint"] = json!("a".repeat(70 * 1024));
    let answer = issue(&api, &body).await;
    assert_admin_problem(&answer, 413, "body-too-large");
    bodies.push(answer.2);

    let no_type = call(
        &api.admin(),
        Request::builder()
            .method("POST")
            .uri("/admin/v1/licenses")
            .header("authorization", format!("Bearer {TOKEN}"))
            .body(Body::from(base.to_string()))
            .unwrap(),
    )
    .await;
    assert_admin_problem(&no_type, 400, "validation");

    let key = hex_key();
    let key_base64 = BASE64_STANDARD.encode(user_key().expose_secret());
    for body in &bodies {
        let text = String::from_utf8_lossy(body);
        for secret in [key.as_str(), key_base64.as_str(), "Tab", "Throwaway Reader"] {
            assert!(!text.contains(secret), "{secret} in {text}");
        }
    }
}

async fn read_operations(engine: Engine) {
    let api = TestApi::new(engine).await;
    let publication = upload(&api).await;
    let other_publication = upload(&api).await;
    let mut body = loan(&publication, "user-1");
    body["reference"] = json!("order-read");
    let first = issue(&api, &body).await;
    assert_eq!(first.0, StatusCode::CREATED);
    let first_id = json(&first.2)["id"].as_str().unwrap().to_owned();
    let second_id = issued_id(&api, &loan(&publication, "user-2")).await;
    let third_id = issued_id(&api, &loan(&other_publication, "user-1")).await;

    let answer = admin(&api, "GET", &format!("/admin/v1/licenses/{first_id}"), None).await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(header(&answer.1, "cache-control"), "no-store");
    let licence = json(&answer.2);
    assert_eq!(licence["id"], first_id.as_str());
    assert_eq!(licence["publication_id"], publication.as_str());
    assert_eq!(licence["reference"], "order-read");
    assert_eq!(licence["kind"], "loan");
    assert_eq!(licence["status"], "ready");
    assert_eq!(licence["user"]["id"], "user-1");
    assert!(licence["user"].get("name").is_none());
    assert_eq!(licence["user"]["encrypted"], json!(["name", "email"]));
    assert_eq!(licence["renewal"]["period_days"], 7);
    assert_eq!(licence["devices"], 0);
    assert_eq!(licence["certificate_sha256"].as_str().unwrap().len(), 64);
    assert!(licence["version"].is_u64());

    let page = json(
        &admin(&api, "GET", "/admin/v1/licenses?reference=order-read", None)
            .await
            .2,
    );
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    assert_eq!(page["items"][0]["id"], first_id.as_str());
    assert!(page["items"][0].get("devices").is_none());
    assert!(page["items"][0].get("certificate_sha256").is_none());
    let page = json(
        &admin(&api, "GET", "/admin/v1/licenses?reference=none", None)
            .await
            .2,
    );
    assert_eq!(page["items"], json!([]));
    assert_admin_problem(
        &admin(
            &api,
            "GET",
            "/admin/v1/licenses?reference=order-read&limit=1",
            None,
        )
        .await,
        400,
        "validation",
    );

    let ids = |page: &Value| -> Vec<String> {
        page["items"]
            .as_array()
            .unwrap()
            .iter()
            .map(|item| item["id"].as_str().unwrap().to_owned())
            .collect()
    };
    let mut user_1 = vec![first_id.clone(), third_id.clone()];
    user_1.sort();
    let page = json(
        &admin(&api, "GET", "/admin/v1/licenses?user=user-1", None)
            .await
            .2,
    );
    assert_eq!(ids(&page), user_1);
    let mut by_publication = vec![first_id.clone(), second_id.clone()];
    by_publication.sort();
    let page = json(
        &admin(
            &api,
            "GET",
            &format!("/admin/v1/licenses?publication={publication}"),
            None,
        )
        .await
        .2,
    );
    assert_eq!(ids(&page), by_publication);
    let page = json(
        &admin(&api, "GET", "/admin/v1/licenses?status=ready", None)
            .await
            .2,
    );
    assert_eq!(ids(&page).len(), 3);

    register(&api, &first_id).await;
    let page = json(
        &admin(&api, "GET", "/admin/v1/licenses?status=active", None)
            .await
            .2,
    );
    assert_eq!(ids(&page), vec![first_id.clone()]);
    assert_eq!(page["items"][0]["status"], "active");
    let page = json(
        &admin(&api, "GET", "/admin/v1/licenses?status=ready", None)
            .await
            .2,
    );
    assert_eq!(ids(&page).len(), 2);
    assert_invalid(
        &admin(&api, "GET", "/admin/v1/licenses?status=Active", None).await,
        "status",
    );
    assert_admin_problem(
        &admin(&api, "GET", "/admin/v1/licenses?colour=red", None).await,
        400,
        "validation",
    );
    assert_admin_problem(
        &admin(&api, "GET", "/admin/v1/licenses?limit=0", None).await,
        400,
        "validation",
    );

    let mut all = [first_id.clone(), second_id.clone(), third_id.clone()];
    all.sort();
    let page = json(
        &admin(&api, "GET", "/admin/v1/licenses?limit=2", None)
            .await
            .2,
    );
    assert_eq!(ids(&page), all[..2].to_vec());
    let next = page["next"].as_str().unwrap().to_owned();
    let page = json(
        &admin(
            &api,
            "GET",
            &format!("/admin/v1/licenses?limit=2&after={next}"),
            None,
        )
        .await
        .2,
    );
    assert_eq!(ids(&page), all[2..].to_vec());
    assert!(page["next"].is_null());

    let answer = admin(
        &api,
        "GET",
        &format!("/admin/v1/licenses/{second_id}/document"),
        None,
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(header(&answer.1, "content-type"), LICENSE_MEDIA_TYPE);
    assert_eq!(json(&answer.2)["id"], second_id.as_str());
    assert!(api.verify(&answer.2).is_valid());
    let answer = admin(
        &api,
        "GET",
        &format!("/admin/v1/licenses/{first_id}/document"),
        None,
    )
    .await;
    assert!(api.verify(&answer.2).is_valid());

    let answer = admin(
        &api,
        "GET",
        &format!("/admin/v1/licenses/{first_id}/status"),
        None,
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK);
    let status = json(&answer.2);
    assert!(validator("status.schema.json").is_valid(&status["status_document"]));
    assert_eq!(status["status_document"]["status"], "active");
    assert_eq!(status["status_document"]["id"], first_id.as_str());
    assert_eq!(status["devices"].as_array().unwrap().len(), 1);
    assert_eq!(status["devices"][0]["id"], "device-1");
    assert_eq!(status["devices"][0]["name"], "Device-One");
    assert!(status["devices"][0]["first_registered"].is_string());
    let licence = json(
        &admin(&api, "GET", &format!("/admin/v1/licenses/{first_id}"), None)
            .await
            .2,
    );
    assert_eq!(licence["devices"], 1);
}

async fn erase_user_route(engine: Engine) {
    let api = TestApi::new(engine).await;
    let publication = upload(&api).await;
    let id = issued_id(&api, &loan(&publication, "erase-me")).await;
    register(&api, &id).await;
    let answer = admin(
        &api,
        "POST",
        &format!("/admin/v1/licenses/{id}/return"),
        None,
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);

    let answer = api
        .admin_call(
            "POST",
            "/admin/v1/users/erase-me/erase",
            None,
            Body::empty(),
        )
        .await;
    assert_admin_problem(&answer, 401, "unauthorized");

    let answer = admin(&api, "POST", "/admin/v1/users/erase-me/erase", None).await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    assert_eq!(header(&answer.1, "cache-control"), "no-store");
    let report = json(&answer.2);
    assert_eq!(report["licences"], 1);
    assert_eq!(report["devices"], 1);
    assert!(report["events"].as_u64().unwrap() >= 2, "{report}");
    assert!(report["wal_pending"].is_boolean());
    assert!(report.get("cleared").is_none());

    let licence = json(
        &admin(&api, "GET", &format!("/admin/v1/licenses/{id}"), None)
            .await
            .2,
    );
    assert!(licence["user"].get("id").is_none(), "{licence}");
    assert_eq!(licence["devices"], 0);
    let again = json(
        &admin(&api, "POST", "/admin/v1/users/erase-me/erase", None)
            .await
            .2,
    );
    assert_eq!(again["licences"], 0);

    let long = "u".repeat(300);
    let answer = admin(&api, "POST", &format!("/admin/v1/users/{long}/erase"), None).await;
    let body = assert_admin_problem(&answer, 400, "validation");
    assert!(!body.to_string().contains(&long));
}

async fn transitions_and_codes(engine: Engine) {
    let api = TestApi::new(engine).await;
    let publication = upload(&api).await;
    let id = issued_id(&api, &loan(&publication, "user-1")).await;
    let path = |action: &str| format!("/admin/v1/licenses/{id}/{action}");
    let end = |licence: &Value| {
        OffsetDateTime::parse(licence["rights"]["end"].as_str().unwrap(), &Rfc3339).unwrap()
    };

    let before = json(
        &admin(&api, "GET", &format!("/admin/v1/licenses/{id}"), None)
            .await
            .2,
    );
    let answer = admin(&api, "POST", &path("renew"), None).await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    let renewed = json(&answer.2);
    assert_eq!(end(&renewed) - end(&before), time::Duration::days(7));
    assert!(renewed["version"].as_u64() > before["version"].as_u64());
    let answer = admin(&api, "POST", &path("renew"), Some("null".to_owned())).await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    let renewed = json(&answer.2);
    assert_eq!(end(&renewed) - end(&before), time::Duration::days(14));

    let answer = admin(
        &api,
        "POST",
        &path("renew"),
        Some(json!({"end": days(-3)}).to_string()),
    )
    .await;
    assert_invalid(&answer, "end");
    let answer = admin(
        &api,
        "POST",
        &path("renew"),
        Some(json!({"end": "soon"}).to_string()),
    )
    .await;
    assert_invalid(&answer, "end");
    let answer = admin(
        &api,
        "POST",
        &path("renew"),
        Some(json!({"until": days(20)}).to_string()),
    )
    .await;
    assert_admin_problem(&answer, 400, "validation");

    let beyond = days(60);
    let answer = admin(
        &api,
        "POST",
        &path("renew"),
        Some(json!({"end": beyond, "beyond_maximum": true}).to_string()),
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    let renewed = json(&answer.2);
    assert_eq!(renewed["rights"]["end"], beyond.as_str());
    assert_eq!(renewed["renewal"]["max_end"], beyond.as_str());

    register(&api, &id).await;
    let answer = admin(&api, "POST", &path("cancel"), None).await;
    assert_admin_problem(&answer, 409, "conflict");
    let answer = admin(&api, "POST", &path("return"), None).await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    let returned = json(&answer.2);
    assert_eq!(returned["status"], "returned");
    assert!(returned["ended_at"].is_string());
    let answer = admin(&api, "POST", &path("return"), None).await;
    let problem = assert_admin_problem(&answer, 409, "conflict");
    assert!(
        problem["detail"]
            .as_str()
            .unwrap()
            .contains(&format!("{LSD}return/already")),
        "{problem}"
    );
    let answer = admin(&api, "POST", &path("revoke"), None).await;
    assert_admin_problem(&answer, 409, "conflict");

    let active = issued_id(&api, &loan(&publication, "user-2")).await;
    register(&api, &active).await;
    let revoke = format!("/admin/v1/licenses/{active}/revoke");
    let answer = admin(&api, "POST", &revoke, None).await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    let revoked = json(&answer.2);
    assert_eq!(revoked["status"], "revoked");
    let answer = admin(&api, "POST", &revoke, None).await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    let again = json(&answer.2);
    assert_eq!(again["status"], "revoked");
    assert_eq!(again["version"], revoked["version"]);

    let ready = issued_id(&api, &loan(&publication, "user-3")).await;
    let answer = admin(
        &api,
        "POST",
        &format!("/admin/v1/licenses/{ready}/cancel"),
        None,
    )
    .await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
    assert_eq!(json(&answer.2)["status"], "cancelled");

    for unknown in [UNKNOWN_ID, "not-a-licence-id", "%FF"] {
        for (method, suffix) in [
            ("GET", ""),
            ("GET", "/document"),
            ("GET", "/status"),
            ("POST", "/renew"),
            ("POST", "/return"),
            ("POST", "/revoke"),
            ("POST", "/cancel"),
        ] {
            let answer = admin(
                &api,
                method,
                &format!("/admin/v1/licenses/{unknown}{suffix}"),
                None,
            )
            .await;
            assert_admin_problem(&answer, 404, "not-found");
        }
    }
    let answer = admin(&api, "DELETE", &format!("/admin/v1/licenses/{id}"), None).await;
    assert_eq!(answer.0, StatusCode::METHOD_NOT_ALLOWED);
    let answer = api
        .admin_call(
            "GET",
            &format!("/admin/v1/licenses/{id}"),
            None,
            Body::empty(),
        )
        .await;
    assert_admin_problem(&answer, 401, "unauthorized");
}

/// Sends `body` with `content_type`, if any, and the token.
async fn send(
    api: &TestApi,
    method: &str,
    path: &str,
    content_type: Option<&str>,
    body: &str,
) -> Answer {
    let mut builder = Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", format!("Bearer {TOKEN}"));
    if let Some(content_type) = content_type {
        builder = builder.header("content-type", content_type);
    }
    call(
        &api.admin(),
        builder.body(Body::from(body.to_owned())).unwrap(),
    )
    .await
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn renew_bodies() {
    let api = TestApi::new(Engine::Sqlite).await;
    let publication = upload(&api).await;
    let id = issued_id(&api, &loan(&publication, "user-1")).await;
    let renew = format!("/admin/v1/licenses/{id}/renew");
    let end = |answer: &Answer| {
        assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
        json(&answer.2)["rights"]["end"]
            .as_str()
            .unwrap()
            .to_owned()
    };

    let target = days(20);
    let body = json!({"end": target}).to_string();
    assert_eq!(end(&send(&api, "POST", &renew, None, &body).await), target);
    let target = days(21);
    let body = json!({"end": target}).to_string();
    assert_eq!(
        end(&send(
            &api,
            "POST",
            &renew,
            Some("application/json; charset=utf-8"),
            &body
        )
        .await),
        target
    );

    let before = OffsetDateTime::parse(&target, &Rfc3339).unwrap();
    for content_type in [None, Some("text/plain")] {
        let after = end(&send(&api, "POST", &renew, content_type, "").await);
        let after = OffsetDateTime::parse(&after, &Rfc3339).unwrap();
        assert!(after > before, "{content_type:?}");
    }

    let unchanged = json(
        &admin(&api, "GET", &format!("/admin/v1/licenses/{id}"), None)
            .await
            .2,
    );
    let body = json!({"end": days(30)}).to_string();
    for content_type in ["text/plain", "application/x-www-form-urlencoded"] {
        let answer = send(&api, "POST", &renew, Some(content_type), &body).await;
        let problem = assert_admin_problem(&answer, 400, "validation");
        assert_eq!(problem["detail"], "the body is not JSON");
    }
    let answer = send(&api, "POST", &renew, None, "{\"end\":").await;
    let problem = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(problem["detail"], "malformed JSON body");
    let answer = send(&api, "POST", &renew, None, &"x".repeat(70_000)).await;
    assert_admin_problem(&answer, 413, "body-too-large");
    let after = json(
        &admin(&api, "GET", &format!("/admin/v1/licenses/{id}"), None)
            .await
            .2,
    );
    assert_eq!(after["version"], unchanged["version"]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn routes_without_query_or_body_refuse_them() {
    let api = TestApi::new(Engine::Sqlite).await;
    let publication = upload(&api).await;
    let id = issued_id(&api, &loan(&publication, "user-1")).await;
    let licence = format!("/admin/v1/licenses/{id}");
    let before = json(&admin(&api, "GET", &licence, None).await.2);

    for (method, path) in [
        ("GET", licence.clone()),
        ("GET", format!("{licence}/document")),
        ("GET", format!("{licence}/status")),
        ("POST", format!("{licence}/renew")),
        ("POST", format!("{licence}/return")),
        ("POST", format!("{licence}/revoke")),
        ("POST", format!("{licence}/cancel")),
        ("POST", "/admin/v1/users/user-1/erase".to_owned()),
    ] {
        let answer = admin(&api, method, &format!("{path}?reason=%3Cscript%3E"), None).await;
        let problem = assert_admin_problem(&answer, 400, "validation");
        assert_eq!(problem["detail"], "malformed query", "{method} {path}");
        assert!(!String::from_utf8_lossy(&answer.2).contains("script"));
    }
    let answer = send(
        &api,
        "POST",
        "/admin/v1/licenses?dry_run=1",
        Some("application/json"),
        &loan(&publication, "user-2").to_string(),
    )
    .await;
    assert_admin_problem(&answer, 400, "validation");

    for action in ["return", "revoke", "cancel"] {
        let path = format!("{licence}/{action}");
        for content_type in [None, Some("application/json")] {
            let answer = send(&api, "POST", &path, content_type, "{\"reason\":\"x\"}").await;
            let problem = assert_admin_problem(&answer, 400, "validation");
            assert_eq!(problem["errors"][0]["field"], "body", "{action}");
        }
        let answer = send(&api, "POST", &path, None, &"x".repeat(70_000)).await;
        assert_admin_problem(&answer, 413, "body-too-large");
    }
    let answer = send(&api, "POST", "/admin/v1/users/user-1/erase", None, "{}").await;
    let problem = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(problem["errors"][0]["field"], "body");

    let after = json(&admin(&api, "GET", &licence, None).await.2);
    assert_eq!(after["version"], before["version"]);
    assert_eq!(after["status"], "ready");
    assert_eq!(after["user"]["id"], "user-1");
    let answer = send(&api, "POST", &format!("{licence}/cancel"), None, "").await;
    assert_eq!(answer.0, StatusCode::OK, "{:?}", answer.2);
}

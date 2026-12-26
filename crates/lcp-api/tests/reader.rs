//! Tests of the reader router: the LSD routes, the fresh licence and the
//! publication over HTTP (LSD §2 and §3, LCP §3.5; record 0026).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;
mod flow;

use axum::http::StatusCode;
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use common::{
    Options, TestApi, assert_problem, call, header, json, link, on_both_engines, peer, request,
};
use flow::flow;
use lcp_store::store::Engine;
use sha2::{Digest, Sha256};

on_both_engines!(
    reader_flow,
    publication_download,
    publication_redirect,
    errors_are_problems,
    admin_routes_do_not_exist_here,
);

const LSD: &str = "http://readium.org/license-status-document/error/";
const UNKNOWN_ID: &str = "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c";

async fn reader_flow(engine: Engine) {
    let api = TestApi::new(engine).await;
    flow(&api).await;
}

async fn publication_download(engine: Engine) {
    let api = TestApi::new(engine).await;
    let issued = api.issue_loan().await;
    let router = api.reader(peer("192.0.2.10"));
    let licence = json(&issued.document.bytes);
    let publication = link(&licence, "publication");
    let href = publication["href"].as_str().unwrap();
    let path = href.strip_prefix(common::BASE).unwrap();

    let (status, headers, body) = call(&router, request("GET", path)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "application/epub+zip");
    assert_eq!(publication["type"], "application/epub+zip");
    assert_eq!(
        header(&headers, "content-length"),
        publication["length"].to_string()
    );
    assert_eq!(body.len() as u64, publication["length"].as_u64().unwrap());
    assert_eq!(
        BASE64_STANDARD.encode(Sha256::digest(&body)),
        publication["hash"]
    );

    let (status, headers, body) = call(&router, request("HEAD", path)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "content-type"), "application/epub+zip");
    assert_eq!(
        header(&headers, "content-length"),
        publication["length"].to_string()
    );
    assert!(body.is_empty());

    let ranged = axum::http::Request::builder()
        .uri(path)
        .header("range", "bytes=0-9")
        .body(axum::body::Body::empty())
        .unwrap();
    let (status, headers, body) = call(&router, ranged).await;
    assert_eq!(status, StatusCode::PARTIAL_CONTENT);
    assert_eq!(header(&headers, "content-type"), "application/epub+zip");
    assert_eq!(body.len(), 10);

    let length = publication["length"].as_u64().unwrap();
    let unsatisfiable = axum::http::Request::builder()
        .uri(path)
        .header("range", format!("bytes={}-", length + 10))
        .body(axum::body::Body::empty())
        .unwrap();
    let answer = call(&router, unsatisfiable).await;
    assert_problem(&answer, 416, "about:blank");
    assert_eq!(json(&answer.2)["title"], "Range Not Satisfiable");
    assert_eq!(
        header(&answer.1, "content-range"),
        format!("bytes */{length}")
    );

    let precondition = axum::http::Request::builder()
        .uri(path)
        .header("if-unmodified-since", "Mon, 01 Jan 1990 00:00:00 GMT")
        .body(axum::body::Body::empty())
        .unwrap();
    let answer = call(&router, precondition).await;
    assert_problem(&answer, 412, "about:blank");
    assert_eq!(json(&answer.2)["title"], "Precondition Failed");

    let answer = call(
        &router,
        request("GET", &format!("/publications/{UNKNOWN_ID}")),
    )
    .await;
    assert_problem(&answer, 404, "about:blank");
    let answer = call(&router, request("GET", "/publications/not-a-uuid")).await;
    assert_problem(&answer, 404, "about:blank");
}

async fn publication_redirect(engine: Engine) {
    let api = TestApi::with_options(
        engine,
        Options {
            service: "publication_redirect_base = \"https://storage.example.org/lcp\"".to_owned(),
            ..Options::default()
        },
    )
    .await;
    let issued = api.issue_loan().await;
    let router = api.reader(peer("192.0.2.10"));
    let licence = json(&issued.document.bytes);
    let href = link(&licence, "publication")["href"].as_str().unwrap();
    let path = href.strip_prefix(common::BASE).unwrap();
    let (status, headers, _) = call(&router, request("GET", path)).await;
    assert_eq!(status, StatusCode::FOUND);
    assert_eq!(header(&headers, "cache-control"), "no-store");
    let location = header(&headers, "location");
    assert!(
        location.starts_with("https://storage.example.org/lcp/"),
        "{location}"
    );
    assert!(location.len() > "https://storage.example.org/lcp/".len());
}

async fn errors_are_problems(engine: Engine) {
    let api = TestApi::new(engine).await;
    let issued = api.issue_loan().await;
    let id = issued.record.id.as_str().to_owned();
    let router = api.reader(peer("192.0.2.10"));
    let before = api.service.license(&id).await.unwrap().state.record.version;

    let answer = call(&router, request("GET", &format!("/lsd/{id}/register"))).await;
    assert_problem(&answer, 405, "about:blank");
    assert_eq!(header(&answer.1, "allow"), "POST");
    let answer = call(&router, request("DELETE", &format!("/lsd/{id}"))).await;
    assert_problem(&answer, 405, "about:blank");
    let allow = header(&answer.1, "allow").replace(' ', "");
    assert!(allow == "GET,HEAD" || allow == "HEAD,GET", "{allow}");
    let answer = call(&router, request("POST", &format!("/licenses/{id}"))).await;
    assert_problem(&answer, 405, "about:blank");

    let answer = call(&router, request("GET", &format!("/lsd/{UNKNOWN_ID}"))).await;
    assert_problem(&answer, 404, "about:blank");
    let answer = call(&router, request("GET", "/lsd/%FF%FE")).await;
    assert_problem(&answer, 404, "about:blank");
    let answer = call(
        &router,
        request("POST", &format!("/lsd/{UNKNOWN_ID}/register?id=a&name=b")),
    )
    .await;
    assert_problem(&answer, 404, &format!("{LSD}registration"));
    let answer = call(&router, request("GET", &format!("/licenses/{UNKNOWN_ID}"))).await;
    assert_problem(&answer, 404, "about:blank");
    let answer = call(&router, request("GET", "/nothing/here")).await;
    assert_problem(&answer, 404, "about:blank");
    let answer = call(
        &router,
        request("POST", &format!("/lsd/{id}/register?id=a")),
    )
    .await;
    assert_problem(&answer, 400, &format!("{LSD}registration"));

    let after = api.service.license(&id).await.unwrap().state.record.version;
    assert_eq!(before, after);
    let status = call(&router, request("GET", &format!("/lsd/{id}"))).await;
    assert_eq!(json(&status.2)["status"], "ready");
}

async fn admin_routes_do_not_exist_here(engine: Engine) {
    let api = TestApi::new(engine).await;
    let router = api.reader(peer("127.0.0.1"));
    let answer = call(&router, request("GET", "/admin/v1/publications")).await;
    assert_problem(&answer, 404, "about:blank");
    let issue = axum::http::Request::builder()
        .method("POST")
        .uri("/admin/v1/licenses")
        .header("authorization", "Bearer abc")
        .header("content-type", "application/json")
        .body(axum::body::Body::from("{}"))
        .unwrap();
    let answer = call(&router, issue).await;
    assert_problem(&answer, 404, "about:blank");
    let answer = call(&router, request("GET", "/ready")).await;
    assert_problem(&answer, 404, "about:blank");
    let (status, _, body) = call(&router, request("GET", "/health")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["status"], "ok");

    let admin = api.admin();
    let (status, headers, body) = call(&admin, request("GET", "/ready")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "cache-control"), "no-store");
    let body = json(&body);
    assert_eq!(body["status"], "ready");
    assert_eq!(body["database"], "ok");
    assert_eq!(body["files"], "ok");
    let credential = &body["credentials"][0];
    assert_eq!(credential["certificate_sha256"].as_str().unwrap().len(), 64);
    assert!(credential["days_left"].as_i64().unwrap() > 300);
    assert!(credential["not_after"].is_string());
    let (status, _, _) = call(&admin, request("GET", "/health")).await;
    assert_eq!(status, StatusCode::OK);
    let answer = call(&admin, request("GET", "/lsd/x")).await;
    assert_problem(&answer, 404, "about:blank");

    api.service.close().await;
    let (status, _, body) = call(&admin, request("GET", "/ready")).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let body = json(&body);
    assert_eq!(body["status"], "not ready");
    assert_eq!(body["database"], "failed");
}

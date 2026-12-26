//! Tests of the admin router's authentication and publication operations
//! (records 0015 and 0027).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use axum::body::{Body, Bytes};
use axum::http::{HeaderMap, Request, StatusCode};
use common::{
    Options, TOKEN, TOKEN_SHA256, TestApi, admin_type, assert_problem, call, header, json,
    on_both_engines, request,
};
use http_body_util::channel::Channel;
use lcp_service::publications::PublicationDelivery;
use lcp_store::store::Engine;
use lcp_test_support::epub::EpubBuilder;
use lcp_test_support::raw_zip::{RawEntry, RawZip};
use sha2::{Digest, Sha256};

on_both_engines!(
    token_is_required,
    upload_get_list_withdraw,
    publication_refusals,
    malformed_admin_input,
);

const UNKNOWN_ID: &str = "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c";
const LIMIT: usize = 16_384;

type Answer = (StatusCode, HeaderMap, Bytes);

fn with_authorization(method: &str, path: &str, value: &str, body: Body) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(path)
        .header("authorization", value)
        .body(body)
        .unwrap()
}

fn assert_admin_problem(answer: &Answer, status: u16, kind: &str) -> serde_json::Value {
    assert_problem(answer, status, &admin_type(kind));
    json(&answer.2)
}

async fn upload(api: &TestApi, query: &str, bytes: Vec<u8>) -> Answer {
    api.admin_call(
        "POST",
        &format!("/admin/v1/publications{query}"),
        Some(TOKEN),
        Body::from(bytes),
    )
    .await
}

async fn token_is_required(engine: Engine) {
    let api = TestApi::new(engine).await;
    let router = api.admin();
    let path = "/admin/v1/publications";

    let mut bodies = Vec::new();
    let missing = call(&router, request("GET", path)).await;
    bodies.push(missing);
    for value in [
        "Bearer wrong".to_owned(),
        format!("Basic {TOKEN}"),
        format!("Bearer{TOKEN}"),
        format!("Bearer  {TOKEN}"),
        format!("Bearer {TOKEN_SHA256}"),
        "Bearer ".to_owned(),
    ] {
        bodies.push(
            call(
                &router,
                with_authorization("GET", path, &value, Body::empty()),
            )
            .await,
        );
    }
    let upload = with_authorization(
        "POST",
        path,
        "Bearer wrong",
        Body::from(EpubBuilder::epub3().build()),
    );
    bodies.push(call(&router, upload).await);
    bodies.push(call(&router, request("GET", "/admin/v1/nothing")).await);
    bodies.push(
        call(
            &router,
            request("POST", &format!("{path}/{UNKNOWN_ID}/withdraw")),
        )
        .await,
    );
    let first = bodies[0].2.clone();
    for answer in &bodies {
        assert_admin_problem(answer, 401, "unauthorized");
        assert_eq!(header(&answer.1, "www-authenticate"), "Bearer");
        assert_eq!(answer.2, first);
    }
    assert!(api.incoming_names().is_empty());
    let (status, _, _) = api
        .admin_call("GET", path, Some("wrong"), Body::empty())
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

    let (status, headers, body) = api
        .admin_call("GET", path, Some(TOKEN), Body::empty())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "cache-control"), "no-store");
    assert_eq!(json(&body)["items"], serde_json::json!([]));
    let lower = call(
        &router,
        with_authorization("GET", path, &format!("bearer {TOKEN}"), Body::empty()),
    )
    .await;
    assert_eq!(lower.0, StatusCode::OK);

    let answer = api
        .admin_call("GET", "/admin/v1/nothing", Some(TOKEN), Body::empty())
        .await;
    assert_admin_problem(&answer, 404, "not-found");
    let answer = api
        .admin_call("DELETE", path, Some(TOKEN), Body::empty())
        .await;
    assert_problem(&answer, 405, "about:blank");
    assert!(header(&answer.1, "allow").contains("GET"));

    let (status, _, _) = call(&router, request("GET", "/health")).await;
    assert_eq!(status, StatusCode::OK);
    let (status, _, _) = call(&router, request("GET", "/ready")).await;
    assert_eq!(status, StatusCode::OK);
}

async fn upload_get_list_withdraw(engine: Engine) {
    let api = TestApi::new(engine).await;

    let epub = EpubBuilder::epub3().build();
    let (status, headers, body) = upload(&api, "?reference=order-1", epub).await;
    assert_eq!(status, StatusCode::CREATED, "{body:?}");
    assert_eq!(header(&headers, "content-type"), "application/json");
    let first = json(&body);
    let id = first["id"].as_str().unwrap().to_owned();
    assert_eq!(
        header(&headers, "location"),
        format!("/admin/v1/publications/{id}")
    );
    assert_eq!(first["kind"], "epub");
    assert_eq!(first["reference"], "order-1");
    assert_eq!(first["media_type"], "application/epub+zip");
    assert!(first["withdrawn_at"].is_null());
    assert!(first["created_at"].as_str().unwrap().ends_with('Z'));
    assert!(first["encryption"]["encrypted_resources"].as_u64().unwrap() > 0);
    let PublicationDelivery::File { path, size, .. } =
        api.service.publication_delivery(&id).await.unwrap()
    else {
        panic!("not served from a file");
    };
    let stored = std::fs::read(path).unwrap();
    assert_eq!(first["size"], size);
    assert_eq!(first["size"], stored.len() as u64);
    assert_eq!(first["sha256"], hex::encode(Sha256::digest(&stored)));

    let pdf = lcp_test_support::pdf::sample_pdf(2, None);
    let (status, _, body) = upload(&api, "?title=A%20PDF&filename=book.pdf", pdf).await;
    assert_eq!(status, StatusCode::CREATED, "{body:?}");
    let second = json(&body);
    assert_eq!(second["kind"], "pdf");
    assert_eq!(second["title"], "A PDF");
    assert_eq!(second["media_type"], "application/pdf+lcp");
    assert_eq!(second["encryption"]["number_of_pages"], 2);
    let second_id = second["id"].as_str().unwrap().to_owned();

    let (status, _, body) = api
        .admin_call(
            "GET",
            &format!("/admin/v1/publications/{id}"),
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let got = json(&body);
    assert_eq!(got["id"], first["id"]);
    assert_eq!(got["sha256"], first["sha256"]);
    assert!(got.get("encryption").is_none());

    let (_, _, body) = api
        .admin_call(
            "GET",
            "/admin/v1/publications?limit=1",
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    let page = json(&body);
    assert_eq!(page["items"].as_array().unwrap().len(), 1);
    let next = page["next"].as_str().unwrap().to_owned();
    assert_eq!(page["items"][0]["id"], next);
    let (_, _, body) = api
        .admin_call(
            "GET",
            &format!("/admin/v1/publications?limit=1&after={next}"),
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    let other = json(&body);
    assert_eq!(other["items"].as_array().unwrap().len(), 1);
    let mut ids = vec![
        page["items"][0]["id"].as_str().unwrap().to_owned(),
        other["items"][0]["id"].as_str().unwrap().to_owned(),
    ];
    ids.sort();
    let mut expected = vec![id.clone(), second_id];
    expected.sort();
    assert_eq!(ids, expected);
    let (_, _, body) = api
        .admin_call("GET", "/admin/v1/publications", Some(TOKEN), Body::empty())
        .await;
    let all = json(&body);
    assert_eq!(all["items"].as_array().unwrap().len(), 2);
    assert!(all["next"].is_null());

    let (_, _, body) = api
        .admin_call(
            "GET",
            "/admin/v1/publications?reference=order-1",
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    let by_reference = json(&body);
    assert_eq!(by_reference["items"].as_array().unwrap().len(), 1);
    assert_eq!(by_reference["items"][0]["id"], first["id"]);
    let (_, _, body) = api
        .admin_call(
            "GET",
            "/admin/v1/publications?reference=order-2",
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    assert_eq!(json(&body)["items"], serde_json::json!([]));

    let withdraw = format!("/admin/v1/publications/{id}/withdraw");
    let (status, _, body) = api
        .admin_call("POST", &withdraw, Some(TOKEN), Body::empty())
        .await;
    assert_eq!(status, StatusCode::OK);
    let withdrawn = json(&body);
    assert!(withdrawn["withdrawn_at"].is_string());
    let (status, _, body) = api
        .admin_call("POST", &withdraw, Some(TOKEN), Body::empty())
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(json(&body)["withdrawn_at"], withdrawn["withdrawn_at"]);
    assert!(api.incoming_names().is_empty());
}

async fn publication_refusals(engine: Engine) {
    let api = TestApi::with_options(
        engine,
        Options {
            service: format!("\n[publication_limits]\nmax_input_bytes = {LIMIT}\n"),
            ..Options::default()
        },
    )
    .await;
    let path = "/admin/v1/publications";
    let large = vec![b'P'; LIMIT + 1];

    let declared = Request::builder()
        .method("POST")
        .uri(path)
        .header("authorization", format!("Bearer {TOKEN}"))
        .header("content-length", large.len().to_string())
        .body(Body::from(large.clone()))
        .unwrap();
    let answer = call(&api.admin(), declared).await;
    assert_admin_problem(&answer, 413, "publication-too-large");
    assert!(api.incoming_names().is_empty());

    let streamed = chunked(large, false);
    let answer = api.admin_call("POST", path, Some(TOKEN), streamed).await;
    let body = assert_admin_problem(&answer, 413, "publication-too-large");
    assert!(
        body["detail"]
            .as_str()
            .unwrap()
            .contains(&LIMIT.to_string())
    );
    assert!(api.incoming_names().is_empty());

    let failing = chunked(EpubBuilder::epub3().build(), true);
    let answer = api.admin_call("POST", path, Some(TOKEN), failing).await;
    let body = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(body["errors"][0]["field"], "body");
    assert!(api.incoming_names().is_empty());

    let traversal = RawZip {
        entries: vec![
            RawEntry::stored("mimetype", "application/epub+zip"),
            RawEntry::stored("../evil", "x"),
        ],
        ..RawZip::default()
    }
    .build();
    let duplicate = RawZip {
        entries: vec![
            RawEntry::stored("mimetype", "application/epub+zip"),
            RawEntry::stored("OEBPS/a.xhtml", "x"),
            RawEntry::stored("OEBPS/a.xhtml", "y"),
        ],
        ..RawZip::default()
    }
    .build();
    for bytes in [traversal, duplicate, b"just some text".to_vec(), Vec::new()] {
        let answer = upload(&api, "", bytes).await;
        let body = assert_admin_problem(&answer, 422, "publication-rejected");
        assert!(!body["detail"].as_str().unwrap().contains("evil"));
    }
    assert!(api.incoming_names().is_empty());

    let epub = EpubBuilder::epub3().build();
    assert!(epub.len() <= LIMIT, "{}", epub.len());
    let (status, _, _) = upload(&api, "?reference=same", epub.clone()).await;
    assert_eq!(status, StatusCode::CREATED);
    let answer = upload(&api, "?reference=same", epub).await;
    assert_admin_problem(&answer, 409, "conflict");

    for id in [UNKNOWN_ID, "not-an-id", "%00", &"x".repeat(400)] {
        let answer = api
            .admin_call("GET", &format!("{path}/{id}"), Some(TOKEN), Body::empty())
            .await;
        assert_admin_problem(&answer, 404, "not-found");
        let answer = api
            .admin_call(
                "POST",
                &format!("{path}/{id}/withdraw"),
                Some(TOKEN),
                Body::empty(),
            )
            .await;
        assert_admin_problem(&answer, 404, "not-found");
    }
    assert!(api.incoming_names().is_empty());
}

/// A body without a length, sent in chunks of 1000 bytes, that fails at its
/// end when `fail` is set.
fn chunked(bytes: Vec<u8>, fail: bool) -> Body {
    let (mut sender, body) = Channel::<Bytes, std::io::Error>::new(4);
    tokio::spawn(async move {
        for chunk in bytes.chunks(1000) {
            if sender
                .send_data(Bytes::copy_from_slice(chunk))
                .await
                .is_err()
            {
                return;
            }
        }
        if fail {
            sender.abort(std::io::Error::other("the client went away"));
        }
    });
    Body::new(body)
}

async fn malformed_admin_input(engine: Engine) {
    let api = TestApi::new(engine).await;
    let list = "/admin/v1/publications";
    let script = "%3Cscript%3E";

    for query in [
        format!("?unknown={script}"),
        format!("?limit={script}"),
        "?limit=-1".to_owned(),
        "?limit=1&limit=2".to_owned(),
    ] {
        let answer = api
            .admin_call("GET", &format!("{list}{query}"), Some(TOKEN), Body::empty())
            .await;
        let body = assert_admin_problem(&answer, 400, "validation");
        assert_eq!(body["detail"], "malformed query");
        assert!(!String::from_utf8_lossy(&answer.2).contains("script"));
    }
    let answer = api
        .admin_call(
            "GET",
            &format!("{list}?after={}", "a".repeat(60_000)),
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    let body = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(body["errors"][0]["field"], "after");
    assert!(answer.2.len() < 1000);
    for limit in [0, 501] {
        let answer = api
            .admin_call(
                "GET",
                &format!("{list}?limit={limit}"),
                Some(TOKEN),
                Body::empty(),
            )
            .await;
        let body = assert_admin_problem(&answer, 400, "validation");
        assert_eq!(body["errors"][0]["field"], "limit");
    }
    let answer = api
        .admin_call(
            "GET",
            &format!("{list}?reference={script}&limit=1"),
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    let body = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(body["errors"][0]["field"], "reference");
    assert!(!String::from_utf8_lossy(&answer.2).contains("script"));
    let answer = api
        .admin_call(
            "GET",
            &format!("{list}?after=%3Cscript%3E%01"),
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    assert_admin_problem(&answer, 400, "validation");
    assert!(!String::from_utf8_lossy(&answer.2).contains("script"));

    let answer = upload(
        &api,
        &format!("?bogus={script}"),
        EpubBuilder::epub3().build(),
    )
    .await;
    let body = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(body["detail"], "malformed query");
    let answer = upload(
        &api,
        &format!("?reference={script}%01"),
        EpubBuilder::epub3().build(),
    )
    .await;
    let body = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(body["errors"][0]["field"], "reference");
    assert!(!String::from_utf8_lossy(&answer.2).contains("script"));
    assert!(api.incoming_names().is_empty());
}

/// `len` bytes that deflate cannot shrink.
fn noise(len: usize) -> Vec<u8> {
    let mut state: u64 = 0x9E37_79B9_7F4A_7C15;
    (0..len)
        .map(|_| {
            state = state
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (state >> 56) as u8
        })
        .collect()
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn upload_over_the_json_limit() {
    let api = TestApi::new(Engine::Sqlite).await;
    let epub = EpubBuilder::epub3()
        .item(
            "OEBPS/cover.png",
            "cover.png",
            "image/png",
            None,
            noise(200 * 1024),
        )
        .build();
    assert!(epub.len() > 3 * 65_536, "{}", epub.len());
    let (status, _, body) = upload(&api, "", epub.clone()).await;
    assert_eq!(status, StatusCode::CREATED, "{body:?}");
    let streamed = api
        .admin_call(
            "POST",
            "/admin/v1/publications",
            Some(TOKEN),
            chunked(epub, false),
        )
        .await;
    assert_eq!(streamed.0, StatusCode::CREATED, "{:?}", streamed.2);
    assert!(api.incoming_names().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn stalled_upload_is_dropped() {
    let api = TestApi::with_options(
        Engine::Sqlite,
        Options {
            service: "max_concurrent_publications = 1".to_owned(),
            server_lines: "request_timeout_seconds = 1".to_owned(),
            ..Options::default()
        },
    )
    .await;
    let path = "/admin/v1/publications";
    let (mut sender, body) = Channel::<Bytes, std::io::Error>::new(1);
    sender
        .send_data(Bytes::from_static(b"PK\x03\x04"))
        .await
        .unwrap();
    let started = std::time::Instant::now();
    let answer = api
        .admin_call("POST", path, Some(TOKEN), Body::new(body))
        .await;
    assert!(started.elapsed() < std::time::Duration::from_secs(10));
    let problem = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(problem["errors"][0]["field"], "body");
    assert!(api.incoming_names().is_empty());
    drop(sender);

    let (status, _, body) =
        upload(&api, "?reference=after-stall", EpubBuilder::epub3().build()).await;
    assert_eq!(status, StatusCode::CREATED, "{body:?}");

    let (_held, stalled) = Channel::<Bytes, std::io::Error>::new(1);
    let started = std::time::Instant::now();
    let answer = api
        .admin_call(
            "POST",
            "/admin/v1/publications?reference=after-stall",
            Some(TOKEN),
            Body::new(stalled),
        )
        .await;
    assert!(started.elapsed() < std::time::Duration::from_millis(900));
    assert_admin_problem(&answer, 409, "conflict");
    assert!(api.incoming_names().is_empty());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn id_routes_take_no_query_or_body() {
    let api = TestApi::new(Engine::Sqlite).await;
    let (_, _, body) = upload(&api, "", EpubBuilder::epub3().build()).await;
    let id = json(&body)["id"].as_str().unwrap().to_owned();
    for (method, path) in [
        ("GET", format!("/admin/v1/publications/{id}?x=%3Cscript%3E")),
        (
            "POST",
            format!("/admin/v1/publications/{id}/withdraw?force=1"),
        ),
    ] {
        let answer = api
            .admin_call(method, &path, Some(TOKEN), Body::empty())
            .await;
        let problem = assert_admin_problem(&answer, 400, "validation");
        assert_eq!(problem["detail"], "malformed query");
        assert!(!String::from_utf8_lossy(&answer.2).contains("script"));
    }
    let withdraw = format!("/admin/v1/publications/{id}/withdraw");
    let answer = api
        .admin_call("POST", &withdraw, Some(TOKEN), Body::from("{}"))
        .await;
    let problem = assert_admin_problem(&answer, 400, "validation");
    assert_eq!(problem["errors"][0]["field"], "body");
    let (_, _, body) = api
        .admin_call(
            "GET",
            &format!("/admin/v1/publications/{id}"),
            Some(TOKEN),
            Body::empty(),
        )
        .await;
    assert!(json(&body)["withdrawn_at"].is_null());
    let (status, _, _) = api
        .admin_call("POST", &format!("{withdraw}?"), Some(TOKEN), Body::empty())
        .await;
    assert_eq!(status, StatusCode::OK);
}

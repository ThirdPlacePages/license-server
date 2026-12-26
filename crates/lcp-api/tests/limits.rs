//! Tests of the limits of the reader router: queries, bodies and request
//! rates (record 0014, OD-70; record 0026). SQLite only: no storage
//! behaviour is under test.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use axum::Router;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Request, StatusCode};
use common::{Options, TestApi, assert_problem, call, header, peer, request};
use lcp_store::store::Engine;

const UNKNOWN_ID: &str = "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c";

async fn version(api: &TestApi, id: &str) -> (u64, usize) {
    let view = api.service.license(id).await.unwrap();
    (view.state.record.version, view.state.events.len())
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn query_over_8_kib_is_414() {
    let api = TestApi::new(Engine::Sqlite).await;
    let id = api.issue_loan().await.record.id.as_str().to_owned();
    let before = version(&api, &id).await;
    let router = api.reader(peer("192.0.2.10"));
    let long = format!("id=a&name={}", "n".repeat(8192));
    for (method, uri) in [
        ("POST", format!("/lsd/{id}/register?{long}")),
        ("PUT", format!("/lsd/{id}/renew?{long}")),
        ("PUT", format!("/lsd/{id}/return?{long}")),
        ("GET", format!("/lsd/{id}?{long}")),
    ] {
        let answer = call(&router, request(method, &uri)).await;
        assert_problem(&answer, 414, "about:blank");
    }
    let exact = format!("id=a&name={}", "n".repeat(8192 - "id=a&name=".len()));
    let answer = call(&router, request("GET", &format!("/lsd/{id}?{exact}"))).await;
    assert_eq!(answer.0, StatusCode::OK);
    assert_eq!(version(&api, &id).await, before);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn body_over_4_kib_is_413() {
    let api = TestApi::new(Engine::Sqlite).await;
    let id = api.issue_loan().await.record.id.as_str().to_owned();
    let before = version(&api, &id).await;
    let router = api.reader(peer("192.0.2.10"));
    let uri = format!("/lsd/{id}/register?id=a&name=b");

    let declared = Request::builder()
        .method("POST")
        .uri(&uri)
        .header("content-length", "4097")
        .body(Body::from(vec![b'x'; 4097]))
        .unwrap();
    assert_problem(&call(&router, declared).await, 413, "about:blank");

    let undeclared = Request::builder()
        .method("POST")
        .uri(&uri)
        .body(Body::from(vec![b'x'; 5 * 1024]))
        .unwrap();
    assert!(undeclared.headers().get("content-length").is_none());
    assert_problem(&call(&router, undeclared).await, 413, "about:blank");

    let bad_length = Request::builder()
        .method("PUT")
        .uri(format!("/lsd/{id}/return"))
        .header("content-length", "lots")
        .body(Body::empty())
        .unwrap();
    assert_problem(&call(&router, bad_length).await, 413, "about:blank");

    assert_eq!(version(&api, &id).await, before);

    let small = Request::builder()
        .method("POST")
        .uri(&uri)
        .body(Body::from(vec![b'x'; 4096]))
        .unwrap();
    assert_eq!(call(&router, small).await.0, StatusCode::OK);
}

async fn limited(per_minute: u32, burst: u32, trusted: &str) -> TestApi {
    TestApi::with_options(
        Engine::Sqlite,
        Options {
            server_lines: format!(
                "trusted_proxies = [{trusted}]\n[server.rate_limit]\nper_minute = {per_minute}\nburst = {burst}\n"
            ),
            ..Options::default()
        },
    )
    .await
}

/// A request to `uri` from `peer`, which the router's own peer gives way to.
fn from_peer(uri: &str, address: &str, forwarded_for: Option<&str>) -> Request<Body> {
    let mut builder = Request::builder().uri(uri);
    if let Some(value) = forwarded_for {
        builder = builder.header("x-forwarded-for", value);
    }
    let mut request = builder.body(Body::empty()).unwrap();
    request.extensions_mut().insert(ConnectInfo(peer(address)));
    request
}

async fn status_of(router: &Router, uri: &str, address: &str) -> StatusCode {
    call(router, from_peer(uri, address, None)).await.0
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rate_limit_per_address() {
    let api = limited(3, 3, "").await;
    let uri = format!("/lsd/{UNKNOWN_ID}");
    let router = api.reader(peer("127.0.0.1"));
    for _ in 0..3 {
        assert_eq!(
            status_of(&router, &uri, "192.0.2.1").await,
            StatusCode::NOT_FOUND
        );
    }
    let refused = call(&router, from_peer(&uri, "192.0.2.1", None)).await;
    assert_problem(&refused, 429, "about:blank");
    let retry: u64 = header(&refused.1, "retry-after").parse().unwrap();
    assert!((1..=60).contains(&retry), "{retry}");
    assert_eq!(
        status_of(&router, "/nothing", "192.0.2.1").await,
        StatusCode::TOO_MANY_REQUESTS
    );
    for _ in 0..5 {
        assert_eq!(
            status_of(&router, "/health", "192.0.2.1").await,
            StatusCode::OK
        );
    }
    assert_eq!(
        status_of(&router, &uri, "::ffff:192.0.2.1").await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        status_of(&router, &uri, "192.0.2.2").await,
        StatusCode::NOT_FOUND
    );

    for _ in 0..3 {
        assert_eq!(
            status_of(&router, &uri, "2001:db8::1").await,
            StatusCode::NOT_FOUND
        );
    }
    assert_eq!(
        status_of(&router, &uri, "2001:db8::2").await,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        status_of(&router, &uri, "2001:db8:0:1::1").await,
        StatusCode::NOT_FOUND
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn forwarded_for_only_from_trusted_proxy() {
    let api = limited(1, 1, "\"10.0.0.1\"").await;
    let uri = format!("/lsd/{UNKNOWN_ID}");
    let router = api.reader(peer("127.0.0.1"));
    let via_proxy = |client: &str| from_peer(&uri, "10.0.0.1", Some(client));
    assert_eq!(
        call(&router, via_proxy("198.51.100.1")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&router, via_proxy("198.51.100.2")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&router, via_proxy("198.51.100.1")).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
    assert_eq!(
        call(&router, via_proxy("203.0.113.9, 198.51.100.2"))
            .await
            .0,
        StatusCode::TOO_MANY_REQUESTS
    );

    let direct = |client: &str| from_peer(&uri, "192.0.2.50", Some(client));
    assert_eq!(
        call(&router, direct("198.51.100.3")).await.0,
        StatusCode::NOT_FOUND
    );
    assert_eq!(
        call(&router, direct("198.51.100.4")).await.0,
        StatusCode::TOO_MANY_REQUESTS
    );
}

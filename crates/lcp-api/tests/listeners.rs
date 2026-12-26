//! Tests over real sockets: two listeners, what each serves, a 405 with
//! `Allow`, a chunked body refused, and the shutdown and its bound (record
//! 0026).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::net::SocketAddr;

use common::{TestApi, basic_profiles};
use lcp_api::serve::Server;
use lcp_store::store::Engine;
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;

/// Sends `raw` and reads the answer until the server closes.
async fn exchange(address: SocketAddr, raw: &str) -> String {
    let mut stream = TcpStream::connect(address).await.unwrap();
    stream.write_all(raw.as_bytes()).await.unwrap();
    let mut answer = Vec::new();
    stream.read_to_end(&mut answer).await.unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

fn get(path: &str) -> String {
    format!("GET {path} HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\r\n")
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn two_listeners_serve_their_routes() {
    let mut api = TestApi::new(Engine::Sqlite).await;
    let id = api.issue_loan().await.record.id.as_str().to_owned();
    let settings = api.config.api.as_mut().unwrap();
    settings.reader_address = "127.0.0.1:0".parse().unwrap();
    settings.admin_address = "127.0.0.1:0".parse().unwrap();
    let server = Server::bind(&api.config, basic_profiles()).await.unwrap();
    let reader = server.reader_address();
    let admin = server.admin_address();
    assert_ne!(reader, admin);
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(server.run(async {
        let _ = stopped.await;
    }));

    for address in [reader, admin] {
        let answer = exchange(address, &get("/health")).await;
        assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
        assert!(answer.contains("{\"status\":\"ok\"}"), "{answer}");
    }

    let answer = exchange(reader, &get(&format!("/lsd/{id}/register"))).await;
    assert!(answer.starts_with("HTTP/1.1 405"), "{answer}");
    let lower = answer.to_ascii_lowercase();
    assert!(lower.contains("\r\nallow: post\r\n"), "{answer}");
    assert!(
        lower.contains("content-type: application/problem+json"),
        "{answer}"
    );
    assert!(answer.contains("\"type\":\"about:blank\""), "{answer}");

    let answer = exchange(reader, &get(&format!("/lsd/{id}"))).await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");
    let answer = exchange(admin, &get(&format!("/lsd/{id}"))).await;
    assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
    let answer = exchange(reader, &get("/ready")).await;
    assert!(answer.starts_with("HTTP/1.1 404"), "{answer}");
    let answer = exchange(admin, &get("/ready")).await;
    assert!(answer.starts_with("HTTP/1.1 200"), "{answer}");

    let chunk = "x".repeat(1024);
    let mut chunked = format!(
        "POST /lsd/{id}/register?id=a&name=b HTTP/1.1\r\nHost: test\r\nConnection: close\r\n\
         Transfer-Encoding: chunked\r\n\r\n"
    );
    for _ in 0..5 {
        chunked.push_str(&format!("400\r\n{chunk}\r\n"));
    }
    chunked.push_str("0\r\n\r\n");
    let answer = exchange(reader, &chunked).await;
    assert!(answer.starts_with("HTTP/1.1 413"), "{answer}");
    let status = api.service.license_status(&id).await.unwrap();
    assert!(status.devices.is_empty());

    stop.send(()).unwrap();
    running.await.unwrap().unwrap();
    assert!(TcpStream::connect(reader).await.is_err());
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shutdown_waits_at_most_the_request_timeout() {
    let mut api = TestApi::with_options(
        Engine::Sqlite,
        common::Options {
            server_lines: "request_timeout_seconds = 1".to_owned(),
            ..common::Options::default()
        },
    )
    .await;
    let settings = api.config.api.as_mut().unwrap();
    settings.reader_address = "127.0.0.1:0".parse().unwrap();
    settings.admin_address = "127.0.0.1:0".parse().unwrap();
    let server = Server::bind(&api.config, basic_profiles()).await.unwrap();
    let reader = server.reader_address();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let running = tokio::spawn(server.run(async {
        let _ = stopped.await;
    }));

    let mut stalled = TcpStream::connect(reader).await.unwrap();
    stalled
        .write_all(b"GET /health HTTP/1.1\r\nHost: test\r\n")
        .await
        .unwrap();
    tokio::time::sleep(std::time::Duration::from_millis(100)).await;
    let started = std::time::Instant::now();
    stop.send(()).unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(10), running)
        .await
        .expect("the shutdown is bounded")
        .unwrap()
        .unwrap();
    assert!(started.elapsed() >= std::time::Duration::from_millis(900));
    drop(stalled);
}

//! The throwaway PostgreSQL: where it listens, its name and its removal. It
//! needs Docker and its command line.
#![cfg(feature = "postgres")]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::{
    net::{SocketAddr, TcpStream},
    process::Command,
    sync::mpsc,
    thread,
    time::{Duration, Instant},
};

use lcp_test_support::postgres::{self, TestPostgres};

fn address(database: &TestPostgres) -> SocketAddr {
    database
        .url()
        .strip_prefix("postgres://postgres:postgres@")
        .and_then(|rest| rest.strip_suffix("/postgres"))
        .unwrap()
        .parse()
        .unwrap()
}

fn docker(arguments: &[&str]) -> String {
    let output = Command::new("docker").args(arguments).output().unwrap();
    assert!(output.status.success(), "docker {arguments:?}: {output:?}");
    String::from_utf8(output.stdout).unwrap().trim().to_owned()
}

fn assert_removed(name: &str, address: SocketAddr) {
    let deadline = Instant::now() + Duration::from_secs(10);
    while TcpStream::connect(address).is_ok() {
        assert!(Instant::now() < deadline, "{address} is still open");
        thread::sleep(Duration::from_millis(100));
    }
    let filter = format!("name={name}");
    assert_eq!(docker(&["ps", "--all", "--quiet", "--filter", &filter]), "");
}

#[tokio::test]
async fn starts_on_loopback() {
    let first = postgres::start().await;
    let second = postgres::start().await;

    assert!(
        first
            .url()
            .starts_with("postgres://postgres:postgres@127.0.0.1:")
    );
    TcpStream::connect(address(&first)).unwrap();
    assert_eq!(
        docker(&["port", first.name(), "5432/tcp"]),
        address(&first).to_string()
    );
    assert!(first.name().starts_with("tpp-lcp-test-"));
    assert_ne!(first.name(), second.name());
}

#[tokio::test]
async fn removed_on_drop() {
    let database = postgres::start().await;
    let (name, address) = (database.name().to_owned(), address(&database));

    drop(database);

    assert_removed(&name, address);
}

#[tokio::test]
async fn removed_when_its_holder_panics() {
    let (sender, receiver) = mpsc::channel();

    let holder = tokio::spawn(async move {
        let database = postgres::start().await;
        sender
            .send((database.name().to_owned(), address(&database)))
            .unwrap();
        panic!("as a failing test does");
    });

    assert!(holder.await.unwrap_err().is_panic());
    let (name, address) = receiver.recv().unwrap();
    assert_removed(&name, address);
}

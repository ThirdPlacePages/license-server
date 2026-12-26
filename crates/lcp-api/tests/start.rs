//! Tests of the `lcp-api` binary's start-up refusals: each ends the process
//! with code 1 and one line naming the setting (records 0014 and 0024).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::path::Path;
use std::process::{Command, Output};

use common::{KEK, Options, TestFiles};
use lcp_store::store::Engine;

fn run(config: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_lcp-api"))
        .env_clear()
        .arg("--config")
        .arg(config)
        .output()
        .unwrap()
}

/// Starts the binary with `options` and returns its standard error, which
/// is one line.
fn refused(files: &TestFiles, options: &Options) -> String {
    let output = run(&files.write_config(options));
    assert_eq!(output.status.code(), Some(1), "{output:?}");
    assert!(output.stdout.is_empty());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.starts_with("lcp-api: "), "{stderr}");
    assert_eq!(stderr.lines().count(), 1, "{stderr}");
    assert!(!stderr.contains(KEK), "{stderr}");
    assert!(!stderr.contains(&files.database_url), "{stderr}");
    assert!(!stderr.contains("postgres:postgres"), "{stderr}");
    stderr
}

async fn files() -> TestFiles {
    let files = TestFiles::new(Engine::Sqlite).await;
    files.migrate().await;
    files
}

#[tokio::test]
async fn refuses_basic_profile_without_allow_test_profile() {
    let files = files().await;
    let stderr = refused(
        &files,
        &Options {
            allow_test_profile: false,
            ..Options::default()
        },
    );
    assert!(stderr.contains("service.allow_test_profile"), "{stderr}");
}

#[tokio::test]
async fn refuses_kek_file_readable_by_others() {
    let files = files().await;
    let stderr = refused(
        &files,
        &Options {
            kek_mode: 0o644,
            ..Options::default()
        },
    );
    assert!(stderr.contains("keys.kek.path"), "{stderr}");
}

#[tokio::test]
async fn refuses_missing_kek() {
    let files = files().await;
    let stderr = refused(
        &files,
        &Options {
            kek: false,
            ..Options::default()
        },
    );
    assert!(stderr.contains("keys.kek"), "{stderr}");
}

#[tokio::test]
async fn refuses_missing_server_table() {
    let files = files().await;
    let stderr = refused(
        &files,
        &Options {
            server: false,
            ..Options::default()
        },
    );
    assert!(
        stderr.contains("the configuration has no [server] table"),
        "{stderr}"
    );
}

#[tokio::test]
async fn refuses_unmigrated_database() {
    let files = TestFiles::new(Engine::Sqlite).await;
    let stderr = refused(&files, &Options::default());
    assert!(stderr.contains("database"), "{stderr}");
}

#[test]
fn refuses_missing_configuration() {
    let output = Command::new(env!("CARGO_BIN_EXE_lcp-api"))
        .env_clear()
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert!(stderr.contains("LCP_CONFIG"), "{stderr}");
}

#[test]
fn openapi_prints_a_document() {
    let output = Command::new(env!("CARGO_BIN_EXE_lcp-api"))
        .env_clear()
        .arg("openapi")
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(0));
    let document: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(document.is_object());
}

#[tokio::test]
async fn database_password_is_never_printed() {
    let files = TestFiles::new(Engine::Sqlite).await;
    common::write(
        &files.dir.path().join("database-url"),
        b"postgres://lcp:s3cret-database-pw@127.0.0.1:1/lcp",
        0o600,
    );
    let stderr = refused(&files, &Options::default());
    assert!(stderr.contains("database"), "{stderr}");
    assert!(!stderr.contains("s3cret-database-pw"), "{stderr}");
}

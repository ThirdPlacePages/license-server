//! The logs of a whole reading-app flow hold the route templates and no
//! identifier (record 0015; record 0026). In a test binary of their own: the
//! captured subscriber is the thread's, and the tests of other binaries
//! would race its callsites.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;
mod flow;

use common::{TestApi, capture_logs, on_both_engines};
use flow::{DEVICE_ID, DEVICE_NAME, flow};
use lcp_store::store::Engine;

on_both_engines!(current_thread; logs_hold_no_identifier);

async fn logs_hold_no_identifier(engine: Engine) {
    let api = TestApi::new(engine).await;
    let (guard, logs) = capture_logs();
    let id = flow(&api).await;
    drop(guard);
    let text = logs.text();
    for route in [
        "/lsd/{license_id}",
        "/lsd/{license_id}/register",
        "/lsd/{license_id}/renew",
        "/lsd/{license_id}/return",
        "/licenses/{license_id}",
    ] {
        assert!(text.contains(&format!("\"route\":\"{route}\"")), "{text}");
    }
    for secret in [
        id.as_str(),
        DEVICE_ID,
        DEVICE_NAME,
        "name=",
        "user-1",
        "reader@example.org",
        "Throwaway Reader",
        common::PASSPHRASE,
    ] {
        assert!(!text.contains(secret), "{secret} in {text}");
    }
}

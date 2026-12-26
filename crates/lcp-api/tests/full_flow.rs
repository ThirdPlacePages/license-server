//! The whole flow of a licence with only HTTP calls, on both listeners and
//! both engines: issue, status, register, renew, fresh licence, return
//! (record 0027; LSD §2 and §3).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;
mod http_flow;

use common::{TestApi, on_both_engines};
use lcp_store::store::Engine;

on_both_engines!(full_flow_over_http);

async fn full_flow_over_http(engine: Engine) {
    let api = TestApi::new(engine).await;
    http_flow::full_flow(&api).await;
}

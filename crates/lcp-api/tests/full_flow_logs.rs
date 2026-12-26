//! The logs of the whole flow over HTTP, start-up included, hold the route
//! templates and no licence id, key, passphrase, token, user data, device
//! value or query (records 0015 and 0027). In a test binary of its own: the
//! captured subscriber is the thread's.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;
mod http_flow;

use axum::body::Body;
use axum::http::{Request, StatusCode};
use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use common::{PASSPHRASE, TOKEN, TestApi, call, capture_logs, on_both_engines, user_key};
use http_flow::{DEVICE_ID, DEVICE_NAME, REFERENCE, USER_EMAIL, USER_ID, USER_NAME};
use lcp_store::store::{Engine, Store};
use time::OffsetDateTime;

on_both_engines!(current_thread; logs_of_a_full_flow_hold_no_secret);

async fn logs_of_a_full_flow_hold_no_secret(engine: Engine) {
    let api = TestApi::new(engine).await;
    let readiness = api.service.readiness(OffsetDateTime::now_utc()).await;
    let (guard, logs) = capture_logs();
    lcp_api::serve::log_start(&api.config, &readiness);
    let values = http_flow::full_flow(&api).await;
    let refused = http_flow::loan_json(&values.publication_id).replace(USER_NAME, "Tab\tName");
    let answer = call(
        &api.admin(),
        Request::builder()
            .method("POST")
            .uri("/admin/v1/licenses")
            .header("authorization", format!("Bearer {TOKEN}"))
            .header("content-type", "application/json")
            .body(Body::from(refused))
            .unwrap(),
    )
    .await;
    assert_eq!(answer.0, StatusCode::BAD_REQUEST);
    drop(guard);
    let text = logs.text();

    for route in ["/lsd/{license_id}/register", "/admin/v1/licenses"] {
        assert!(text.contains(&format!("\"route\":\"{route}\"")), "{text}");
    }

    let keys = lcp_service::config::load_sealing_keys(&api.config.keys).unwrap();
    let store = Store::open(&api.config.database, keys).await.unwrap();
    let content_key = store
        .publication_content_key(&values.publication_id)
        .await
        .unwrap();
    store.close().await;
    let user_key = user_key();
    let mut secrets = vec![
        values.license_id.clone(),
        hex::encode(content_key.expose_secret()),
        BASE64_STANDARD.encode(content_key.expose_secret()),
        hex::encode(user_key.expose_secret()),
        BASE64_STANDARD.encode(user_key.expose_secret()),
        PASSPHRASE.to_owned(),
        format!("Bearer {TOKEN}"),
        USER_ID.to_owned(),
        USER_NAME.to_owned(),
        USER_EMAIL.to_owned(),
        DEVICE_ID.to_owned(),
        DEVICE_NAME.to_owned(),
        REFERENCE.to_owned(),
        "Tab\\tName".to_owned(),
    ];
    secrets.extend(values.queries.iter().cloned());
    for secret in &secrets {
        assert!(!text.contains(secret.as_str()), "{secret} in {text}");
    }
    assert!(
        !text.to_ascii_lowercase().contains("authorization"),
        "{text}"
    );
}

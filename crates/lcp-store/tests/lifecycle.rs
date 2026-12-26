//! A loan and a purchase through their whole lifecycle in the store, each Status Document and
//! licence checked against the Readium schemas, and a sweep of `Debug` and error messages for
//! values they must not show.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::licensing::{
    CONTENT_KEY, EMAIL, NAME, PASSPHRASE, TEXT_HINT, add_publication, basic_profiles, credential,
    license_schema, loan_request, purchase_request, schema_valid, settings, status_schema,
    user_key, user_key_bytes,
};
use common::{TestDb, at, now, on_both_engines};
use lcp_license::lifecycle::{Client, ClientValue, Policy};
use lcp_license::record::{LicenseId, LicenseRecord};
use lcp_license::render::render_license;
use lcp_license::status_document::{StatusSettings, render_status};
use lcp_license::transition::RenewRequest;
use lcp_store::error::StoreError;
use lcp_store::privacy::{ErasureReport, PurgeReport};
use lcp_store::store::{Engine, Store};
use lcp_store::transition::LicenseState;
use serde_json::Value;
use time::{Duration, OffsetDateTime};

const POLICY: Policy = Policy { max_devices: 3 };
const DEVICE_ID: &str = "device-lifecycle-1";
const DEVICE_NAME: &str = "Lifecycle Reader Device";
const USER_ID: &str = "user-lifecycle";
const REFERENCE: &str = "order-lifecycle-1";

fn status_settings() -> StatusSettings {
    StatusSettings {
        base_url: "https://lcp.example.org".into(),
    }
}

fn cv(value: &str) -> ClientValue {
    ClientValue::new(value).unwrap()
}

fn status_json(state: &LicenseState, t: OffsetDateTime) -> (Vec<u8>, Value) {
    let bytes = render_status(&state.record, &state.events, &status_settings(), at(t))
        .unwrap()
        .to_json_bytes();
    assert!(schema_valid(&status_schema(), &bytes));
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

fn rels(json: &Value) -> Vec<String> {
    json["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| link["rel"].as_str().unwrap().to_owned())
        .collect()
}

fn license_json(record: &LicenseRecord) -> (Vec<u8>, Value) {
    let bytes = render_license(
        record,
        record.default_profile().unwrap(),
        std::slice::from_ref(credential()),
    )
    .unwrap()
    .bytes;
    assert!(schema_valid(&license_schema(), &bytes));
    let json = serde_json::from_slice(&bytes).unwrap();
    (bytes, json)
}

fn without(mut json: Value, keys: &[&str]) -> Value {
    let object = json.as_object_mut().unwrap();
    for key in keys {
        object.remove(*key);
    }
    json
}

async fn issue(store: &Store, purchase: bool, t: OffsetDateTime) -> LicenseId {
    let publication = add_publication(store, t).await;
    let request = if purchase {
        purchase_request(&publication, Some(REFERENCE), USER_ID, t)
    } else {
        loan_request(&publication, Some(REFERENCE), USER_ID, t)
    };
    store
        .issue_license(request, &user_key(), &basic_profiles(), &settings(), at(t))
        .await
        .unwrap()
        .into_record()
        .id
}

/// Walks a loan from issue to return and gives every state it went through.
async fn walk_loan(store: &Store, t0: OffsetDateTime) -> (LicenseId, Vec<LicenseState>) {
    let id = issue(store, false, t0).await;
    let mut states = Vec::new();

    let ready = store.license_state(&id).await.unwrap().unwrap();
    let (_, json) = status_json(&ready, t0);
    assert_eq!(json["status"], "ready");
    assert_eq!(rels(&json), ["license", "register", "renew", "return"]);
    let (_, first_license) = license_json(&ready.record);
    states.push(ready);

    let t1 = t0 + Duration::hours(1);
    let active = store
        .register(&id, cv(DEVICE_ID), cv(DEVICE_NAME), POLICY, at(t1))
        .await
        .unwrap();
    let (_, json) = status_json(&active, t1);
    assert_eq!(json["status"], "active");
    assert_eq!(json["events"].as_array().unwrap().len(), 1);
    license_json(&active.record);
    states.push(active);

    let t2 = t0 + Duration::hours(2);
    let before = json["updated"]["license"].clone();
    let renewed = store
        .renew(
            &id,
            &RenewRequest {
                end: None,
                client: Client::default(),
                beyond_maximum: false,
            },
            at(t2),
        )
        .await
        .unwrap();
    let (_, json) = status_json(&renewed, t2);
    assert_eq!(json["status"], "active");
    assert_ne!(json["updated"]["license"], before);
    let (_, renewed_license) = license_json(&renewed.record);
    let changed = ["updated", "rights", "signature"];
    assert_ne!(renewed_license["rights"], first_license["rights"]);
    assert_eq!(
        without(renewed_license, &changed),
        without(first_license, &changed)
    );
    states.push(renewed);

    let t3 = t0 + Duration::hours(3);
    let returned = store
        .return_license(&id, Client::default(), at(t3))
        .await
        .unwrap();
    let (_, json) = status_json(&returned, t3);
    assert_eq!(json["status"], "returned");
    assert_eq!(rels(&json), ["license"]);
    license_json(&returned.record);
    states.push(returned);
    (id, states)
}

async fn whole_lifecycle(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t0 = now();
    let (id, states) = walk_loan(&store, t0).await;
    let t3 = t0 + Duration::hours(3);
    let last = store.license_state(&id).await.unwrap().unwrap();
    assert_eq!(Some(&last), states.last());
    let status_before = status_json(&last, t3).0;
    let license_before = license_json(&last.record).0;
    store.close().await;

    let store = db.open().await;
    let reopened = store.license_state(&id).await.unwrap().unwrap();
    assert_eq!(reopened, last);
    assert_eq!(status_json(&reopened, t3).0, status_before);
    assert_eq!(license_json(&reopened.record).0, license_before);
    store.close().await;
}

async fn purchase_lifecycle(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t0 = now();
    let id = issue(&store, true, t0).await;

    let ready = store.license_state(&id).await.unwrap().unwrap();
    let (_, json) = status_json(&ready, t0);
    assert_eq!(json["status"], "ready");
    assert_eq!(rels(&json), ["license", "register"]);
    let (_, license) = license_json(&ready.record);
    assert!(license["rights"].get("end").is_none());

    let t1 = t0 + Duration::hours(1);
    let active = store
        .register(&id, cv(DEVICE_ID), cv(DEVICE_NAME), POLICY, at(t1))
        .await
        .unwrap();
    let (_, json) = status_json(&active, t1);
    assert_eq!(json["status"], "active");
    assert_eq!(rels(&json), ["license", "register"]);

    let t2 = t0 + Duration::hours(2);
    let revoked = store.revoke(&id, at(t2)).await.unwrap();
    let (_, json) = status_json(&revoked, t2);
    assert_eq!(json["status"], "revoked");
    assert_eq!(rels(&json), ["license"]);
    let (_, license) = license_json(&revoked.record);
    assert!(license["rights"].get("end").is_some());
    store.close().await;
}

fn needles(id: &LicenseId, db: &TestDb) -> Vec<Vec<u8>> {
    let mut needles: Vec<Vec<u8>> = [
        id.as_str(),
        USER_ID,
        EMAIL,
        NAME,
        PASSPHRASE,
        TEXT_HINT,
        DEVICE_ID,
        DEVICE_NAME,
        REFERENCE,
    ]
    .iter()
    .map(|s| s.as_bytes().to_vec())
    .collect();
    for secret in [&CONTENT_KEY[..], &user_key_bytes()[..], &db.kek_bytes()[..]] {
        needles.extend(common::forms(secret));
    }
    needles
}

async fn debug_sweep(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t0 = now();
    let (id, states) = walk_loan(&store, t0).await;
    let t = at(t0 + Duration::hours(4));

    let mut errors: Vec<StoreError> = Vec::new();
    errors.push(
        store
            .return_license(&id, Client::default(), t)
            .await
            .unwrap_err(),
    );
    errors.push(store.cancel(&id, t).await.unwrap_err());
    errors.push(
        store
            .register(&id, cv(DEVICE_ID), cv(DEVICE_NAME), POLICY, t)
            .await
            .unwrap_err(),
    );
    errors.push(store.erase_user("", t).await.unwrap_err());
    errors.push(store.erase_user(&"u".repeat(256), t).await.unwrap_err());
    errors.push(
        store
            .purge_device_data(-Duration::SECOND, t)
            .await
            .unwrap_err(),
    );
    errors.push(
        store
            .purge_device_data(Duration::milliseconds(1500), t)
            .await
            .unwrap_err(),
    );
    let unknown = LicenseId::generate().unwrap();
    errors.push(store.revoke(&unknown, t).await.unwrap_err());

    let erased = store.erase_user(USER_ID, t).await.unwrap();
    assert_eq!(erased.cleared, 1);
    let purged = store.purge_device_data(Duration::ZERO, t).await.unwrap();

    let mut texts = vec![
        format!("{store:?}"),
        format!("{erased:?}"),
        format!("{purged:?}"),
        format!("{:?}", PurgeReport::default()),
        format!("{:?}", ErasureReport::default()),
    ];
    texts.extend(states.iter().map(|state| format!("{state:?}")));
    for error in &errors {
        texts.push(format!("{error}"));
        texts.push(format!("{error:?}"));
    }
    let needles = needles(&id, &db);
    for text in &texts {
        for needle in &needles {
            assert!(
                !common::contains(text.as_bytes(), needle),
                "{text} holds {}",
                String::from_utf8_lossy(needle)
            );
        }
    }
    store.close().await;
}

on_both_engines!(whole_lifecycle, purchase_lifecycle, debug_sweep);

//! Tests of the maintenance use cases: erasure of a user, purge of device
//! data and rotation of the key-encryption key (records 0012, 0015 and
//! 0023).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::io::Cursor;

use common::{TestService, TestSetup, at, loan_request, on_both_engines, verify_with_root};
use lcp_crypto::seal::{KeyEncryptionKey, KeyId};
use lcp_license::lifecycle::{Client, ClientValue, Policy};
use lcp_license::record::LicenseId;
use lcp_protocol::status::Status;
use lcp_publication::limits::Limits;
use lcp_service::error::AdminError;
use lcp_service::publications::{AddPublication, PublicationSource};
use lcp_service::service::Service;
use lcp_store::keys::SealingKeys;
use lcp_store::store::{Engine, Store};
use serde_json::Value;
use time::{Duration, OffsetDateTime};

on_both_engines!(
    erase_user_clears_the_users_licences,
    purge_removes_old_device_data,
    rotate_keys_reseals_everything,
);

fn events(bytes: &[u8]) -> usize {
    let document: Value = serde_json::from_slice(bytes).unwrap();
    document
        .get("events")
        .and_then(Value::as_array)
        .map_or(0, Vec::len)
}

fn assert_no_user(bytes: &[u8]) {
    let licence: Value = serde_json::from_slice(bytes).unwrap();
    let user = &licence["user"];
    assert!(user["id"].is_null(), "{user}");
    assert!(user["email"].is_null(), "{user}");
    assert!(user["name"].is_null(), "{user}");
    assert!(user["encrypted"].is_null(), "{user}");
}

async fn erase_user_clears_the_users_licences(engine: Engine) {
    let service = TestService::new(engine).await;
    let returned = service.issue_loan(None).await;
    let returned_id = returned.record.id.as_str();
    service
        .service
        .register(returned_id, Some("id=dev-1&name=Phone"))
        .await
        .unwrap();
    service
        .service
        .return_license(returned_id, None)
        .await
        .unwrap();
    let running = service.issue_loan(None).await;
    let running_id = running.record.id.as_str();
    service
        .service
        .register(running_id, Some("id=dev-2&name=Tablet"))
        .await
        .unwrap();
    let other = service.add_epub(None).await;
    let kept = service
        .service
        .issue_license(loan_request(
            &other.record.id,
            None,
            "user-2",
            OffsetDateTime::now_utc(),
        ))
        .await
        .unwrap();
    let before = service.service.license_document(running_id).await.unwrap();
    assert!(
        service
            .service
            .license_document(running_id)
            .await
            .unwrap()
            .cached
    );

    let report = service.service.erase_user("user-1").await.unwrap();
    assert_eq!((report.licences, report.devices, report.events), (2, 2, 3));

    let status = service.service.status_document(returned_id).await.unwrap();
    assert_eq!(status.status, Status::Returned);
    assert_eq!(events(&status.bytes), 0);
    let document = service.service.license_document(returned_id).await.unwrap();
    assert_no_user(&document.bytes);

    let admin = service.service.license_status(running_id).await.unwrap();
    assert_eq!(admin.status.status, Status::Active);
    assert!(admin.devices.is_empty());
    assert_eq!(events(&admin.status.bytes), 0);
    let fresh = service.service.fresh_license(running_id).await.unwrap();
    assert!(!fresh.cached);
    assert!(fresh.version > before.version);
    assert_no_user(&fresh.bytes);
    let report = service.verify(&fresh.bytes);
    assert!(report.is_valid(), "{report:?}");
    let view = service.service.license(running_id).await.unwrap();
    assert!(view.state.record.user.id.is_none());
    assert!(view.state.record.user.email.is_none());
    assert!(view.state.record.user.name.is_none());

    let untouched = service
        .service
        .license(kept.record.id.as_str())
        .await
        .unwrap();
    assert_eq!(untouched.state.record.user.id.as_deref(), Some("user-2"));

    let nobody = service.service.erase_user("user-1").await.unwrap();
    assert_eq!((nobody.licences, nobody.devices, nobody.events), (0, 0, 0));
    let unknown = service.service.erase_user("nobody").await.unwrap();
    assert_eq!(
        (unknown.licences, unknown.devices, unknown.events),
        (0, 0, 0)
    );
    for refused in ["", "line\nbreak"] {
        assert!(matches!(
            service.service.erase_user(refused).await.unwrap_err(),
            AdminError::Invalid {
                field: "user_id",
                ..
            }
        ));
    }
}

async fn purge_removes_old_device_data(engine: Engine) {
    let service = TestService::new(engine).await;
    let store = service.store().await;
    let now = OffsetDateTime::now_utc();
    let policy = Policy { max_devices: 10 };
    let device = |value: &str| ClientValue::new(value).unwrap();

    let old = service.issue_loan(None).await;
    let recent = service.issue_loan(None).await;
    for (record, days) in [(&old.record, 40), (&recent.record, 1)] {
        let past = now - Duration::days(days);
        store
            .register(
                &record.id,
                device("dev-1"),
                device("Phone"),
                policy,
                at(past),
            )
            .await
            .unwrap();
        store
            .return_license(&record.id, Client::default(), at(past + Duration::hours(1)))
            .await
            .unwrap();
    }
    let running = service.issue_loan(None).await;
    service
        .service
        .register(running.record.id.as_str(), Some("id=dev-1&name=Phone"))
        .await
        .unwrap();
    store.close().await;

    let report = service.service.purge().await.unwrap();
    assert_eq!((report.licences, report.devices, report.events), (1, 1, 2));

    let purged = service
        .service
        .license_status(old.record.id.as_str())
        .await
        .unwrap();
    assert_eq!(purged.status.status, Status::Returned);
    assert!(purged.devices.is_empty());
    assert_eq!(events(&purged.status.bytes), 0);
    for kept in [&recent.record.id, &running.record.id] {
        let status = service.service.license_status(kept.as_str()).await.unwrap();
        assert_eq!(status.devices.len(), 1);
        assert!(events(&status.status.bytes) > 0);
    }

    let again = service.service.purge().await.unwrap();
    assert_eq!((again.licences, again.devices, again.events), (0, 0, 0));
}

fn kek(name: &str, bytes: &[u8; 32]) -> KeyEncryptionKey {
    KeyEncryptionKey::from_slice(KeyId::new(name).unwrap(), bytes).unwrap()
}

fn random_kek_bytes() -> [u8; 32] {
    let mut bytes = [0u8; 32];
    lcp_crypto::random::fill(&mut bytes).unwrap();
    bytes
}

async fn open_with(setup: &TestSetup, sealing: SealingKeys) -> Service {
    let mut parts = setup.parts();
    parts.sealing = sealing;
    Service::open(parts).await.unwrap()
}

async fn rotate_keys_reseals_everything(engine: Engine) {
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    let first = random_kek_bytes();
    let second = random_kek_bytes();
    let root = setup.chain.root.certificate_der.clone();

    let service = open_with(
        &setup,
        SealingKeys::new(kek("kek-1", &first), vec![]).unwrap(),
    )
    .await;
    let input = setup.dir.path().join("input.epub");
    std::fs::write(&input, common::sample_epub()).unwrap();
    let publication = service
        .add_publication(AddPublication {
            source: PublicationSource::Path(input),
            reference: None,
            title: None,
            file_name: None,
            cover: None,
        })
        .await
        .unwrap();
    let publication_id = publication.record.id.clone();
    let now = OffsetDateTime::now_utc();
    let mut licences = Vec::new();
    let mut documents = Vec::new();
    for user in ["user-1", "user-2"] {
        let issued = service
            .issue_license(loan_request(&publication_id, None, user, now))
            .await
            .unwrap();
        licences.push(issued.record.id.as_str().to_owned());
        documents.push(issued.document.bytes);
    }
    let usage = service.key_usage().await.unwrap();
    assert_eq!(usage.len(), 1);
    assert_eq!(usage[0].key_id, "kek-1");
    assert_eq!(usage[0].publications, 1);
    assert_eq!(usage[0].materials, 2);
    service.close().await;

    let service = open_with(
        &setup,
        SealingKeys::new(kek("kek-2", &second), vec![kek("kek-1", &first)]).unwrap(),
    )
    .await;
    let report = service.rotate_keys().await.unwrap();
    assert_eq!((report.publications, report.materials), (1, 2));
    assert!(report.usage.iter().all(|usage| usage.key_id != "kek-1"));
    assert_eq!(report.usage.len(), 1);
    assert_eq!(report.usage[0].key_id, "kek-2");
    assert_eq!(
        (report.usage[0].publications, report.usage[0].materials),
        (1, 2)
    );
    for id in &licences {
        let document = service.license_document(id).await.unwrap();
        let verified = verify_with_root(&root, &document.bytes, OffsetDateTime::now_utc());
        assert!(verified.is_valid(), "{verified:?}");
    }
    let again = service.rotate_keys().await.unwrap();
    assert_eq!((again.publications, again.materials), (0, 0));
    service.close().await;

    let service = open_with(
        &setup,
        SealingKeys::new(kek("kek-2", &second), vec![]).unwrap(),
    )
    .await;
    for (id, before) in licences.iter().zip(&documents) {
        let document = service.license_document(id).await.unwrap();
        assert!(!document.cached);
        assert_eq!(&document.bytes, before);
        let verified = verify_with_root(&root, &document.bytes, OffsetDateTime::now_utc());
        assert!(verified.is_valid(), "{verified:?}");
    }
    let issued = service
        .issue_license(loan_request(&publication_id, None, "user-3", now))
        .await
        .unwrap();
    let verified = verify_with_root(&root, &issued.document.bytes, OffsetDateTime::now_utc());
    assert!(verified.is_valid(), "{verified:?}");
    service.close().await;

    let store = Store::open(
        &setup.db.options(),
        SealingKeys::new(kek("kek-2", &second), vec![]).unwrap(),
    )
    .await
    .unwrap();
    let key = store
        .publication_content_key(&publication_id)
        .await
        .unwrap();
    let stored = std::fs::read(setup.storage().join(&publication.record.file_key)).unwrap();
    let mut decrypted = Cursor::new(Vec::new());
    lcp_publication::epub::decrypt(
        Cursor::new(&stored),
        &key,
        &mut decrypted,
        &Limits::default(),
    )
    .unwrap();
    let id = LicenseId::parse(&licences[0]).unwrap();
    assert!(store.license_state(&id).await.unwrap().is_some());
    store.close().await;
}

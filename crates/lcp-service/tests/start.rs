//! Tests of the start of the service and of its readiness (record 0014,
//! OD-71; record 0025).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::time::{Duration, SystemTime};

use common::{TestService, TestSetup, credential_of, on_both_engines};
use lcp_crypto::profile::Profiles;
use lcp_service::service::{Check, Service, StartError};
use lcp_store::error::StoreError;
use lcp_store::store::Engine;
use lcp_test_support::certs::{ChainOptions, chain_with};
use time::OffsetDateTime;

on_both_engines!(
    refuses_basic_profile_without_allow_test_profile,
    refuses_unknown_default_profile,
    refuses_no_credential,
    refuses_unmigrated_database,
    refuses_missing_storage_directory,
    readiness_reports_checks_and_days,
    start_sweeps_stale_incoming,
);

async fn refuse(
    setup: &TestSetup,
    edit: impl FnOnce(&mut lcp_service::service::ServiceParts),
) -> StartError {
    let mut parts = setup.parts();
    edit(&mut parts);
    Service::open(parts).await.unwrap_err()
}

async fn refuses_basic_profile_without_allow_test_profile(engine: Engine) {
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    let error = refuse(&setup, |parts| parts.settings.allow_test_profile = false).await;
    assert!(
        matches!(error, StartError::TestProfileNotAllowed),
        "{error:?}"
    );
    assert!(
        error.to_string().contains("service.allow_test_profile"),
        "{error}"
    );
}

async fn refuses_unknown_default_profile(engine: Engine) {
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    let error = refuse(&setup, |parts| {
        parts.settings.default_profile = "http://example.org/unknown-profile".to_owned();
    })
    .await;
    assert!(
        matches!(error, StartError::UnknownDefaultProfile),
        "{error:?}"
    );
    let error = refuse(&setup, |parts| parts.profiles = Profiles::new()).await;
    assert!(
        matches!(error, StartError::UnknownDefaultProfile),
        "{error:?}"
    );
}

async fn refuses_no_credential(engine: Engine) {
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    let error = refuse(&setup, |parts| {
        let active = std::mem::take(&mut parts.credentials.active);
        parts.credentials.retired = active;
    })
    .await;
    assert!(matches!(error, StartError::NoCredential), "{error:?}");
}

async fn refuses_unmigrated_database(engine: Engine) {
    let setup = TestSetup::new(engine).await;
    let error = refuse(&setup, |_| {}).await;
    assert!(
        matches!(error, StartError::Store(StoreError::SchemaNotCurrent)),
        "{error:?}"
    );
}

async fn refuses_missing_storage_directory(engine: Engine) {
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    let missing = setup.dir.path().join("missing");
    let error = refuse(&setup, |parts| parts.storage_directory = missing).await;
    assert!(matches!(error, StartError::Storage(_)), "{error:?}");
    let file = setup.dir.path().join("a-file");
    std::fs::write(&file, b"x").unwrap();
    let error = refuse(&setup, |parts| parts.storage_directory = file).await;
    assert!(matches!(error, StartError::Storage(_)), "{error:?}");
}

async fn readiness_reports_checks_and_days(engine: Engine) {
    let test = TestService::new(engine).await;
    let now = OffsetDateTime::now_utc();
    let readiness = test.service.readiness(now).await;
    assert_eq!(readiness.database, Check::Ok);
    assert_eq!(readiness.files, Check::Ok);
    assert_eq!(readiness.credentials.len(), 1);
    assert!(readiness.credentials[0].days_left >= 363, "{readiness:?}");
    assert!(readiness.is_ready());
    assert!(test.incoming_names().is_empty());

    let expiring = chain_with(&ChainOptions {
        provider_not_before: now - time::Duration::days(1),
        provider_not_after: now + time::Duration::days(10),
    });
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    let mut parts = setup.parts();
    parts.credentials.active = vec![credential_of(&expiring)];
    let service = Service::open(parts).await.unwrap();
    let readiness = service.readiness(now).await;
    let days = readiness.credentials[0].days_left;
    assert!(days == 9 || days == 10, "{days}");
    assert_eq!(
        readiness.credentials[0].certificate_sha256,
        credential_of(&expiring).certificate_sha256()
    );
    assert!(readiness.is_ready());
    let later = service.readiness(now + time::Duration::days(11)).await;
    assert!(later.credentials[0].days_left < 0);
    assert!(!later.is_ready());

    service.close().await;
    let closed = service.readiness(now).await;
    assert_eq!(closed.database, Check::Failed);
    assert_eq!(closed.files, Check::Ok);
    assert!(!closed.is_ready());
}

async fn start_sweeps_stale_incoming(engine: Engine) {
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    let incoming = setup.storage().join("incoming");
    std::fs::create_dir(&incoming).unwrap();
    let old = std::fs::File::create(incoming.join("old.part")).unwrap();
    old.set_modified(SystemTime::now() - Duration::from_secs(2 * 24 * 3600))
        .unwrap();
    drop(old);
    std::fs::File::create(incoming.join("fresh.part")).unwrap();
    let test = setup.open(|_| {}).await;
    assert_eq!(test.incoming_names(), vec!["fresh.part"]);
}

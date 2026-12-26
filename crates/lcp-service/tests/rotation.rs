//! Tests of the signing credential order after a rotation: active
//! credentials first, retired ones only for what no active one covers, and a
//! refusal when none does (records 0010 and 0025).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use common::{
    TestService, TestSetup, at, basic_profiles, on_both_engines, purchase_request, user_key,
    verify_with_root,
};
use lcp_crypto::profile::BASIC_PROFILE_URI;
use lcp_crypto::signing::SigningCredential;
use lcp_license::issue::{IssueRequest, IssueSettings};
use lcp_license::record::{LicenseKind, LicenseRecord, PublicationLink};
use lcp_license::render::CredentialChoice;
use lcp_license::status_document::{StatusSettings, status_url_template};
use lcp_license::verify::{DateCheck, PathCheck, SignatureCheck};
use lcp_protocol::problem::{LsdProblem, ProblemType};
use lcp_service::error::AdminError;
use lcp_service::settings::Credentials;
use lcp_store::admin::{LicenseFilter, Page};
use lcp_store::store::Engine;
use lcp_store::transition::LicenseState;
use lcp_test_support::certs::{ChainOptions, TestChain, chain, chain_with};
use sha2::Digest;
use time::{Duration, OffsetDateTime};

on_both_engines!(
    retired_credential_signs_what_it_covers,
    active_is_preferred,
    fails_when_nothing_covers,
    retired_covering_both_beats_active_covering_updated,
    issue_is_refused_before_writing_without_an_active_credential,
);

fn chain_valid(from: Duration, to: Duration) -> TestChain {
    let now = OffsetDateTime::now_utc();
    chain_with(&ChainOptions {
        provider_not_before: now + from,
        provider_not_after: now + to,
    })
}

fn load(chain: &TestChain, at: OffsetDateTime) -> SigningCredential {
    SigningCredential::from_pem_or_der(
        chain.provider.certificate_pem.as_bytes(),
        chain.provider.private_key_pkcs8_pem.as_bytes(),
        at,
    )
    .unwrap()
}

fn fingerprint(chain: &TestChain) -> [u8; 32] {
    sha2::Sha256::digest(&chain.provider.certificate_der).into()
}

/// A service with `active` as its one active credential and `retired`,
/// loaded at `retired_at`, as its one retired credential.
async fn service_with(
    engine: Engine,
    active: &TestChain,
    retired: &TestChain,
    retired_at: OffsetDateTime,
) -> TestService {
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    setup
        .open_with_credentials(Credentials {
            active: vec![load(active, OffsetDateTime::now_utc())],
            retired: vec![load(retired, retired_at)],
        })
        .await
}

/// Issues a purchase through the store, at `when`, as the service would
/// have then.
async fn purchase_issued_at(service: &TestService, when: OffsetDateTime) -> LicenseRecord {
    let publication = service.add_epub(None).await.record;
    let request = purchase_request(&publication.id, None, "user-1");
    let status = StatusSettings::new("https://lcp.example.org").unwrap();
    let settings = IssueSettings {
        provider: "https://provider.example".to_owned(),
        status_url: Some(status_url_template(&status)),
        default_profile: BASIC_PROFILE_URI.to_owned(),
        allow_test_profile: true,
    };
    let issue = IssueRequest {
        publication_id: publication.id.clone(),
        publication: PublicationLink {
            href: format!("https://lcp.example.org/publications/{}", publication.id),
            media_type: publication.media_type,
            title: publication.title,
            length: publication.size,
            sha256: publication.sha256,
        },
        kind: LicenseKind::Purchase,
        rights: request.rights,
        user: request.user,
        text_hint: request.text_hint,
        hint_url: request.hint_url,
        reference: None,
    };
    service
        .store()
        .await
        .issue_license(issue, &user_key(), &basic_profiles(), &settings, at(when))
        .await
        .unwrap()
        .into_record()
}

async fn state_of(service: &TestService, record: &LicenseRecord) -> LicenseState {
    service
        .store()
        .await
        .license_state(&record.id)
        .await
        .unwrap()
        .unwrap()
}

async fn retired_credential_signs_what_it_covers(engine: Engine) {
    let now = OffsetDateTime::now_utc();
    let old = chain_valid(-Duration::days(30), -Duration::days(10));
    let new = chain();
    let service = service_with(engine, &new, &old, now - Duration::days(20)).await;
    let record = purchase_issued_at(&service, now - Duration::days(20)).await;
    let before = state_of(&service, &record).await;
    let id = record.id.as_str();

    let first = service.service.license_document(id).await.unwrap();
    assert!(first.retired);
    assert!(!first.cached);
    assert_eq!(first.credential, CredentialChoice::IssuedAndUpdated);
    assert_eq!(first.certificate_sha256, fingerprint(&old));
    assert_eq!(first.version, record.version);
    let second = service.service.fresh_license(id).await.unwrap();
    assert!(second.cached);
    assert!(second.retired);
    assert_eq!(second.bytes, first.bytes);

    let after = state_of(&service, &record).await;
    assert_eq!(after.record, before.record);
    assert_eq!(after.record.updated, None);
    assert_eq!(after.record.version, record.version);
    assert_eq!(after.certificate_sha256, Some(fingerprint(&old)));

    let report = verify_with_root(
        &old.root.certificate_der,
        &first.bytes,
        record.issued.as_datetime(),
    );
    assert!(matches!(report.signature, SignatureCheck::Valid(_)));
    assert_eq!(report.certificate_path, PathCheck::Valid);
    assert_eq!(report.certificate_at_signing, DateCheck::Valid);
    assert_eq!(report.certificate_at_issue, DateCheck::Valid);
}

async fn active_is_preferred(engine: Engine) {
    let now = OffsetDateTime::now_utc();
    let old = chain_valid(-Duration::days(30), Duration::days(30));
    let new = chain();
    let service = service_with(engine, &new, &old, now).await;

    let covered_by_both = purchase_issued_at(&service, now - Duration::hours(12)).await;
    let document = service
        .service
        .license_document(covered_by_both.id.as_str())
        .await
        .unwrap();
    assert!(!document.retired);
    assert_eq!(document.certificate_sha256, fingerprint(&new));
    assert!(verify_with_root(&new.root.certificate_der, &document.bytes, now).is_valid());

    let only_old = purchase_issued_at(&service, now - Duration::days(20)).await;
    let document = service
        .service
        .license_document(only_old.id.as_str())
        .await
        .unwrap();
    assert!(document.retired);
    assert_eq!(document.certificate_sha256, fingerprint(&old));

    let publication = service.add_epub(None).await;
    let issued = service
        .service
        .issue_license(purchase_request(&publication.record.id, None, "user-3"))
        .await
        .unwrap();
    assert!(!issued.document.retired);
    assert_eq!(issued.document.certificate_sha256, fingerprint(&new));
    assert_eq!(
        state_of(&service, &issued.record).await.certificate_sha256,
        Some(fingerprint(&new))
    );
}

async fn fails_when_nothing_covers(engine: Engine) {
    let now = OffsetDateTime::now_utc();
    let old = chain_valid(-Duration::days(30), -Duration::days(10));
    let new = chain();
    let service = service_with(engine, &new, &old, now - Duration::days(20)).await;
    let record = purchase_issued_at(&service, now - Duration::days(40)).await;
    let before = state_of(&service, &record).await;
    let id = record.id.as_str();

    let error = service.service.license_document(id).await.unwrap_err();
    assert!(
        matches!(
            error,
            AdminError::Unavailable {
                what: "signing",
                ..
            }
        ),
        "{error:?}"
    );
    let error = service.service.fresh_license(id).await.unwrap_err();
    assert_eq!(error.status(), 503);
    assert_eq!(error.problem().status(), Some(503));
    assert_eq!(
        error.problem().problem_type(),
        &ProblemType::Lsd(LsdProblem::Server)
    );

    let after = state_of(&service, &record).await;
    assert_eq!(after, before);
    assert_eq!(after.certificate_sha256, None);
}

async fn retired_covering_both_beats_active_covering_updated(engine: Engine) {
    let now = OffsetDateTime::now_utc();
    let old = chain_valid(-Duration::days(30), Duration::days(30));
    let new = chain();
    let service = service_with(engine, &new, &old, now).await;
    let record = purchase_issued_at(&service, now - Duration::days(20)).await;
    let id = record.id.as_str();
    let before = service.service.license_document(id).await.unwrap();
    assert!(before.retired);

    let erased = service.service.erase_user("user-1").await.unwrap();
    assert_eq!(erased.licences, 1);
    let updated = state_of(&service, &record).await.record;
    assert!(updated.updated.is_some());
    let document = service.service.license_document(id).await.unwrap();
    assert!(document.retired);
    assert_eq!(document.credential, CredentialChoice::IssuedAndUpdated);
    assert_eq!(document.certificate_sha256, fingerprint(&old));
    let report = verify_with_root(
        &old.root.certificate_der,
        &document.bytes,
        updated.issued.as_datetime(),
    );
    assert_eq!(report.certificate_at_issue, DateCheck::Valid);
    assert_eq!(report.certificate_at_signing, DateCheck::Valid);
}

async fn issue_is_refused_before_writing_without_an_active_credential(engine: Engine) {
    let now = OffsetDateTime::now_utc();
    let expired = chain_valid(-Duration::days(30), -Duration::days(10));
    let current = chain();
    let setup = TestSetup::new(engine).await;
    setup.migrate().await;
    let service = setup
        .open_with_credentials(Credentials {
            active: vec![load(&expired, now - Duration::days(20))],
            retired: vec![load(&current, now)],
        })
        .await;
    let publication = service.add_epub(None).await;
    for reference in [None, Some("ref-1")] {
        let error = service
            .service
            .issue_license(purchase_request(
                &publication.record.id,
                reference,
                "user-1",
            ))
            .await
            .unwrap_err();
        assert!(
            matches!(
                error,
                AdminError::Unavailable {
                    what: "signing",
                    ..
                }
            ),
            "{error:?}"
        );
    }
    let store = service.store().await;
    let licences = store
        .list_licenses(
            &LicenseFilter::default(),
            &Page {
                after: None,
                limit: 500,
            },
            at(now),
        )
        .await
        .unwrap();
    store.close().await;
    assert!(licences.is_empty());
}

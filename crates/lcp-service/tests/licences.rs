//! Tests of the licence use cases: issue with a repeated reference, get, list
//! and render with the cache and the fingerprint (records 0010, 0011, 0014
//! and 0015).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use base64::Engine as _;
use common::{
    TestService, at, link, loan_request, on_both_engines, purchase_request, schema_valid,
};
use lcp_license::issue::UserField;
use lcp_license::lifecycle::status_at;
use lcp_license::record::LicenseId;
use lcp_license::render::CredentialChoice;
use lcp_license::verify::KeyCheck;
use lcp_protocol::problem::ProblemType;
use lcp_protocol::status::Status;
use lcp_service::error::{AdminError, ConflictReason, Resource};
use lcp_service::licences::KindRequest;
use lcp_service::publications::PublicationDelivery;
use lcp_store::admin::LicenseFilter;
use lcp_store::store::Engine;
use serde_json::Value;
use sha2::Digest;
use time::{Duration, OffsetDateTime};

on_both_engines!(
    issues_a_loan_that_verifies,
    issues_a_purchase,
    repeated_reference,
    withdrawn_or_unknown_publication,
    invalid_requests,
    renders_from_cache_and_records_fingerprint,
    get_by_id_reference_and_list,
    fresh_license_not_found,
);

const UNKNOWN_ID: &str = "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c";

async fn issues_a_loan_that_verifies(engine: Engine) {
    let service = TestService::new(engine).await;
    let publication = service.add_epub(None).await;
    let issued = service
        .service
        .issue_license(loan_request(
            &publication.record.id,
            Some("order-1"),
            "user-1",
            OffsetDateTime::now_utc(),
        ))
        .await
        .unwrap();
    assert!(issued.created);
    assert!(!issued.document.cached);
    assert!(!issued.document.retired);
    assert_eq!(
        issued.document.credential,
        CredentialChoice::IssuedAndUpdated
    );
    assert_eq!(issued.document.version, issued.record.version);
    let bytes = &issued.document.bytes;
    assert!(schema_valid(bytes));

    let report = service.verify(bytes);
    assert!(report.is_valid(), "{report:?}");
    assert_eq!(report.key_check, KeyCheck::Valid);

    let document: Value = serde_json::from_slice(bytes).unwrap();
    let id = issued.record.id.as_str();
    assert_eq!(document["id"], id);
    let publication_link = link(&document, "publication");
    assert_eq!(
        publication_link["href"],
        format!(
            "https://lcp.example.org/publications/{}",
            publication.record.id
        )
    );
    let PublicationDelivery::File { path, size, .. } = service
        .service
        .publication_delivery(&publication.record.id)
        .await
        .unwrap()
    else {
        panic!("a file is delivered");
    };
    let stored = std::fs::read(path).unwrap();
    assert_eq!(size, stored.len() as u64);
    assert_eq!(publication_link["length"], stored.len() as u64);
    assert_eq!(
        publication_link["hash"],
        base64::engine::general_purpose::STANDARD.encode(sha2::Sha256::digest(&stored))
    );
    assert_eq!(
        link(&document, "status")["href"],
        format!("https://lcp.example.org/lsd/{id}")
    );
    assert_eq!(
        link(&document, "hint")["href"],
        format!("https://provider.example/hint/{id}")
    );
    assert!(document["rights"]["end"].is_string());
}

async fn issues_a_purchase(engine: Engine) {
    let service = TestService::new(engine).await;
    let publication = service.add_epub(None).await;
    let issued = service
        .service
        .issue_license(purchase_request(&publication.record.id, None, "user-2"))
        .await
        .unwrap();
    assert!(issued.created);
    let bytes = &issued.document.bytes;
    assert!(schema_valid(bytes));
    assert!(service.verify(bytes).is_valid());
    let document: Value = serde_json::from_slice(bytes).unwrap();
    assert!(document["rights"].get("end").is_none());
    assert_eq!(document["user"]["email"], "buyer@example.org");
    let encrypted = document["user"]["encrypted"].as_array().unwrap();
    assert!(encrypted.iter().any(|field| field == "name"));
    assert!(!encrypted.iter().any(|field| field == "email"));
}

async fn repeated_reference(engine: Engine) {
    let service = TestService::new(engine).await;
    let first = service.issue_loan(Some("order-7")).await;
    let publication_id = first.record.publication_id.clone();
    let now = OffsetDateTime::now_utc();

    let again = service
        .service
        .issue_license(loan_request(
            &publication_id,
            Some("order-7"),
            "user-1",
            now,
        ))
        .await
        .unwrap();
    assert!(!again.created);
    assert_eq!(again.record.id, first.record.id);
    assert_eq!(again.document.bytes, first.document.bytes);

    let other_user = service
        .service
        .issue_license(loan_request(
            &publication_id,
            Some("order-7"),
            "user-9",
            now,
        ))
        .await
        .unwrap_err();
    assert!(matches!(
        other_user,
        AdminError::Conflict {
            reason: ConflictReason::ReferenceConflict
        }
    ));
    let other_publication = service.add_epub(None).await;
    let error = service
        .service
        .issue_license(loan_request(
            &other_publication.record.id,
            Some("order-7"),
            "user-1",
            now,
        ))
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AdminError::Conflict {
            reason: ConflictReason::ReferenceConflict
        }
    ));
}

async fn withdrawn_or_unknown_publication(engine: Engine) {
    let service = TestService::new(engine).await;
    let now = OffsetDateTime::now_utc();
    let publication = service.add_epub(None).await;
    service
        .service
        .withdraw_publication(&publication.record.id)
        .await
        .unwrap();
    let error = service
        .service
        .issue_license(loan_request(&publication.record.id, None, "user-1", now))
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AdminError::Conflict {
            reason: ConflictReason::PublicationWithdrawn
        }
    ));
    let error = service
        .service
        .issue_license(loan_request(UNKNOWN_ID, None, "user-1", now))
        .await
        .unwrap_err();
    assert!(matches!(
        error,
        AdminError::NotFound {
            resource: Resource::Publication
        }
    ));
}

async fn invalid_requests(engine: Engine) {
    let service = TestService::new(engine).await;
    let now = OffsetDateTime::now_utc();
    let publication = service.add_epub(None).await;
    let id = &publication.record.id;

    let mut tab = loan_request(id, None, "user-1", now);
    tab.user.name = Some(UserField::encrypted("Throwaway\tReader"));
    let error = service.service.issue_license(tab).await.unwrap_err();
    assert!(
        matches!(
            error,
            AdminError::Invalid {
                field: "user.name",
                ..
            }
        ),
        "{error:?}"
    );

    let mut short = loan_request(id, None, "user-1", now);
    short.kind = KindRequest::Loan {
        max_end: at(now + Duration::days(2)),
        renew_period: Duration::days(7),
    };
    let error = service.service.issue_license(short).await.unwrap_err();
    assert!(matches!(
        error,
        AdminError::Invalid {
            field: "renewal.max_end",
            ..
        }
    ));

    let mut purchase = purchase_request(id, None, "user-1");
    purchase.rights.end = Some(at(now + Duration::days(3)));
    let error = service.service.issue_license(purchase).await.unwrap_err();
    assert!(matches!(error, AdminError::Invalid { .. }), "{error:?}");

    let store = service.store().await;
    let listed = store
        .list_licenses(
            &LicenseFilter::default(),
            &lcp_store::admin::Page {
                after: None,
                limit: 10,
            },
            at(now),
        )
        .await
        .unwrap();
    assert!(listed.is_empty());
}

async fn renders_from_cache_and_records_fingerprint(engine: Engine) {
    let service = TestService::new(engine).await;
    let issued = service.issue_loan(None).await;
    let id = issued.record.id.as_str();

    let first = service.service.license_document(id).await.unwrap();
    assert!(first.cached);
    assert_eq!(first.bytes, issued.document.bytes);
    let second = service.service.license_document(id).await.unwrap();
    assert!(second.cached);
    assert_eq!(second.bytes, first.bytes);
    let fresh = service.service.fresh_license(id).await.unwrap();
    assert!(fresh.cached);
    assert_eq!(fresh.bytes, first.bytes);

    let fingerprint: [u8; 32] =
        sha2::Sha256::digest(&service.chain.provider.certificate_der).into();
    assert_eq!(first.certificate_sha256, fingerprint);
    let store = service.store().await;
    let state = store
        .license_state(&LicenseId::parse(id).unwrap())
        .await
        .unwrap()
        .unwrap();
    assert_eq!(state.certificate_sha256, Some(fingerprint));

    let restarted = service.reopen().await;
    let rendered = restarted.service.license_document(id).await.unwrap();
    assert!(!rendered.cached);
    assert_eq!(rendered.bytes, issued.document.bytes);
}

async fn get_by_id_reference_and_list(engine: Engine) {
    let service = TestService::new(engine).await;
    let now = OffsetDateTime::now_utc();
    let first = service.issue_loan(Some("order-a")).await;
    let publication_id = first.record.publication_id.clone();
    let second = service
        .service
        .issue_license(purchase_request(&publication_id, Some("order-b"), "user-2"))
        .await
        .unwrap();
    let other = service.issue_loan(None).await;

    let view = service
        .service
        .license(first.record.id.as_str())
        .await
        .unwrap();
    assert_eq!(view.state.record, first.record);
    assert_eq!(view.status, Status::Ready);
    assert_eq!(view.status_updated, first.record.status_updated);
    let by_reference = service
        .service
        .license_by_reference("order-b")
        .await
        .unwrap();
    assert_eq!(by_reference.state.record.id, second.record.id);
    assert!(matches!(
        service.service.license_by_reference("order-z").await,
        Err(AdminError::NotFound {
            resource: Resource::License
        })
    ));
    for id in [
        "not-a-licence",
        UNKNOWN_ID,
        "0B9A4C2E-1F3D-4E5A-8B6C-7D8E9F0A1B2C",
    ] {
        assert!(matches!(
            service.service.license(id).await,
            Err(AdminError::NotFound {
                resource: Resource::License
            })
        ));
        assert!(matches!(
            service.service.license_document(id).await,
            Err(AdminError::NotFound {
                resource: Resource::License
            })
        ));
    }

    let all = service
        .service
        .list_licenses(LicenseFilter::default(), None, 10)
        .await
        .unwrap();
    assert_eq!(all.len(), 3);
    let mut ids: Vec<&str> = all.iter().map(|s| s.record.id.as_str()).collect();
    let sorted = {
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted
    };
    assert_eq!(ids, sorted);
    for summary in &all {
        assert_eq!(summary.status, status_at(&summary.record, at(now)));
    }

    let of_user = service
        .service
        .list_licenses(
            LicenseFilter {
                user_id: Some("user-2".to_owned()),
                ..LicenseFilter::default()
            },
            None,
            10,
        )
        .await
        .unwrap();
    assert_eq!(of_user.len(), 1);
    assert_eq!(of_user[0].record.id, second.record.id);

    let of_publication = service
        .service
        .list_licenses(
            LicenseFilter {
                publication_id: Some(publication_id.clone()),
                ..LicenseFilter::default()
            },
            None,
            10,
        )
        .await
        .unwrap();
    ids = of_publication
        .iter()
        .map(|s| s.record.id.as_str())
        .collect();
    assert_eq!(ids.len(), 2);
    assert!(!ids.contains(&other.record.id.as_str()));

    let ready = service
        .service
        .list_licenses(
            LicenseFilter {
                status: Some(Status::Ready),
                ..LicenseFilter::default()
            },
            None,
            10,
        )
        .await
        .unwrap();
    assert_eq!(ready.len(), 3);
    let revoked = service
        .service
        .list_licenses(
            LicenseFilter {
                status: Some(Status::Revoked),
                ..LicenseFilter::default()
            },
            None,
            10,
        )
        .await
        .unwrap();
    assert!(revoked.is_empty());

    let page = service
        .service
        .list_licenses(LicenseFilter::default(), Some(sorted[0].to_owned()), 1)
        .await
        .unwrap();
    assert_eq!(page.len(), 1);
    assert_eq!(page[0].record.id.as_str(), sorted[1]);
    assert!(matches!(
        service
            .service
            .list_licenses(LicenseFilter::default(), None, 0)
            .await,
        Err(AdminError::Invalid { .. })
    ));
}

async fn fresh_license_not_found(engine: Engine) {
    let service = TestService::new(engine).await;
    let issued = service.issue_loan(None).await;
    let fresh = service
        .service
        .fresh_license(issued.record.id.as_str())
        .await
        .unwrap();
    assert_eq!(fresh.bytes, issued.document.bytes);
    for id in [
        UNKNOWN_ID,
        "not-a-licence",
        "",
        "../../../../../../../../etc/passwd00",
        "0B9A4C2E-1F3D-4E5A-8B6C-7D8E9F0A1B2C",
    ] {
        let error = service.service.fresh_license(id).await.unwrap_err();
        assert_eq!(error.status(), 404);
        assert_eq!(error.problem().problem_type(), &ProblemType::AboutBlank);
        assert_eq!(error.problem().status(), Some(404));
    }
}

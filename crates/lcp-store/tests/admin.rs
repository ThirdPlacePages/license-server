//! Lists with filters and pages, re-sealing under a new key-encryption key, key usage and the
//! readiness ping.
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
    add_publication, basic_profiles, content_key, credential, loan_request, settings, two_profiles,
    user_key,
};
use common::{TestDb, at, now, on_both_engines};
use lcp_crypto::seal::{KeyEncryptionKey, KeyId};
use lcp_license::issue::IssueRequest;
use lcp_license::lifecycle::{Client, ClientValue, Policy};
use lcp_license::record::{LicenseId, LicenseRecord};
use lcp_license::render::render_license;
use lcp_protocol::status::Status;
use lcp_store::admin::{KeyUsage, LicenseFilter, MAX_PAGE, Page, ResealReport};
use lcp_store::error::{DatabaseFailure, StoreError};
use lcp_store::keys::SealingKeys;
use lcp_store::store::{Engine, Store};
use time::{Duration, OffsetDateTime};

const POLICY: Policy = Policy { max_devices: 3 };

fn cv(value: &str) -> ClientValue {
    ClientValue::new(value).unwrap()
}

fn page(after: Option<&str>, limit: u32) -> Page {
    Page {
        after: after.map(str::to_owned),
        limit,
    }
}

async fn issue(store: &Store, request: IssueRequest, t: OffsetDateTime) -> LicenseRecord {
    store
        .issue_license(request, &user_key(), &basic_profiles(), &settings(), at(t))
        .await
        .unwrap()
        .into_record()
}

async fn register(store: &Store, id: &LicenseId, t: OffsetDateTime) {
    store
        .register(id, cv("device-1"), cv("Throwaway device"), POLICY, at(t))
        .await
        .unwrap();
}

fn sorted(ids: &[&LicenseId]) -> Vec<String> {
    let mut ids: Vec<String> = ids.iter().map(|id| id.as_str().to_owned()).collect();
    ids.sort();
    ids
}

async fn listed(store: &Store, filter: LicenseFilter, t: OffsetDateTime) -> Vec<String> {
    store
        .list_licenses(&filter, &page(None, MAX_PAGE), at(t))
        .await
        .unwrap()
        .into_iter()
        .map(|record| record.id.as_str().to_owned())
        .collect()
}

fn filter(user: Option<&str>, publication: Option<&str>, status: Option<Status>) -> LicenseFilter {
    LicenseFilter {
        user_id: user.map(str::to_owned),
        publication_id: publication.map(str::to_owned),
        status,
    }
}

async fn lists_licences(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let a = add_publication(&store, t - Duration::days(30)).await;
    let b = add_publication(&store, t - Duration::days(30)).await;

    let ready = issue(&store, loan_request(&a, None, "user-1", t), t)
        .await
        .id;
    let active = issue(&store, loan_request(&b, None, "user-1", t), t)
        .await
        .id;
    register(&store, &active, t).await;
    let returned = issue(&store, loan_request(&a, None, "user-2", t), t)
        .await
        .id;
    register(&store, &returned, t).await;
    store
        .return_license(&returned, Client::default(), at(t))
        .await
        .unwrap();
    let revoked = issue(&store, loan_request(&b, None, "user-2", t), t)
        .await
        .id;
    register(&store, &revoked, t).await;
    store.revoke(&revoked, at(t)).await.unwrap();
    let past = t - Duration::days(20);
    let expired = issue(&store, loan_request(&a, None, "user-1", past), past)
        .await
        .id;
    register(&store, &expired, past + Duration::days(1)).await;

    let all = sorted(&[&ready, &active, &returned, &revoked, &expired]);
    assert_eq!(listed(&store, LicenseFilter::default(), t).await, all);
    let cases = [
        (
            filter(Some("user-1"), None, None),
            vec![&ready, &active, &expired],
        ),
        (
            filter(Some("user-2"), None, None),
            vec![&returned, &revoked],
        ),
        (filter(Some("user-3"), None, None), vec![]),
        (
            filter(None, Some(&a.id), None),
            vec![&ready, &returned, &expired],
        ),
        (filter(None, Some(&b.id), None), vec![&active, &revoked]),
        (filter(None, None, Some(Status::Ready)), vec![&ready]),
        (filter(None, None, Some(Status::Active)), vec![&active]),
        (filter(None, None, Some(Status::Expired)), vec![&expired]),
        (filter(None, None, Some(Status::Returned)), vec![&returned]),
        (filter(None, None, Some(Status::Revoked)), vec![&revoked]),
        (filter(None, None, Some(Status::Cancelled)), vec![]),
        (
            filter(Some("user-1"), Some(&a.id), None),
            vec![&ready, &expired],
        ),
        (
            filter(Some("user-1"), Some(&a.id), Some(Status::Expired)),
            vec![&expired],
        ),
        (
            filter(Some("user-2"), Some(&b.id), Some(Status::Revoked)),
            vec![&revoked],
        ),
        (
            filter(Some("user-2"), Some(&a.id), Some(Status::Ready)),
            vec![],
        ),
    ];
    for (filter, expected) in cases {
        let debug = format!("{filter:?}");
        assert_eq!(
            listed(&store, filter, t).await,
            sorted(&expected),
            "{debug}"
        );
    }

    let mut walked = Vec::new();
    let mut after: Option<String> = None;
    let mut pages = 0;
    loop {
        let records = store
            .list_licenses(&LicenseFilter::default(), &page(after.as_deref(), 2), at(t))
            .await
            .unwrap();
        if records.is_empty() {
            break;
        }
        pages += 1;
        assert!(records.len() <= 2);
        after = records.last().map(|r| r.id.as_str().to_owned());
        walked.extend(records.into_iter().map(|r| r.id.as_str().to_owned()));
    }
    assert_eq!(pages, 3);
    assert_eq!(walked, all);

    for limit in [0, MAX_PAGE + 1] {
        assert!(matches!(
            store
                .list_licenses(&LicenseFilter::default(), &page(None, limit), at(t))
                .await,
            Err(StoreError::ValueOutOfRange { field: "limit" })
        ));
    }
    assert!(matches!(
        store
            .list_licenses(&filter(Some("user\n1"), None, None), &page(None, 2), at(t))
            .await,
        Err(StoreError::InvalidText { field: "user_id" })
    ));
    assert!(matches!(
        store
            .list_licenses(&filter(None, Some(""), None), &page(None, 2), at(t))
            .await,
        Err(StoreError::InvalidText {
            field: "publication_id"
        })
    ));
    assert!(matches!(
        store
            .list_licenses(
                &LicenseFilter::default(),
                &page(Some(&"x".repeat(256)), 2),
                at(t)
            )
            .await,
        Err(StoreError::TooLong { field: "after" })
    ));
    let hostile = filter(Some("' OR 1=1 --"), Some("x' OR '1'='1"), None);
    assert!(listed(&store, hostile, t).await.is_empty());
    store.close().await;
}

async fn lists_publications(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let mut ids = Vec::new();
    for _ in 0..3 {
        ids.push(add_publication(&store, t).await.id);
    }
    ids.sort();

    let first = store.list_publications(&page(None, 2)).await.unwrap();
    let second = store
        .list_publications(&page(Some(&first[1].id), 2))
        .await
        .unwrap();
    let third = store
        .list_publications(&page(Some(&second[0].id), 2))
        .await
        .unwrap();
    assert_eq!(first.len(), 2);
    assert_eq!(second.len(), 1);
    assert!(third.is_empty());
    let walked: Vec<String> = first.iter().chain(&second).map(|p| p.id.clone()).collect();
    assert_eq!(walked, ids);
    assert_eq!(
        store.publication(&first[0].id).await.unwrap().as_ref(),
        Some(&first[0])
    );
    assert!(matches!(
        store.list_publications(&page(None, 0)).await,
        Err(StoreError::ValueOutOfRange { field: "limit" })
    ));
    assert!(matches!(
        store.list_publications(&page(Some("a\u{2028}"), 2)).await,
        Err(StoreError::InvalidText { field: "after" })
    ));
    store.close().await;
}

fn k1(db: &TestDb) -> KeyEncryptionKey {
    KeyEncryptionKey::from_slice(KeyId::new("test-1").unwrap(), &db.kek_bytes()).unwrap()
}

fn k2() -> KeyEncryptionKey {
    KeyEncryptionKey::new(KeyId::new("test-2").unwrap(), [0x5a; 32]).unwrap()
}

fn rendered(record: &LicenseRecord) -> Vec<u8> {
    render_license(
        record,
        record.default_profile().unwrap(),
        std::slice::from_ref(credential()),
    )
    .unwrap()
    .bytes
}

async fn reseal(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let p1 = add_publication(&store, t).await;
    let p2 = add_publication(&store, t).await;
    let mut licences = Vec::new();
    for (publication, user) in [(&p1, "user-1"), (&p2, "user-2"), (&p1, "user-3")] {
        licences.push(issue(&store, loan_request(publication, None, user, t), t).await);
    }
    let before: Vec<Vec<u8>> = licences.iter().map(rendered).collect();
    store.close().await;

    let keys = SealingKeys::new(k2(), vec![k1(&db)]).unwrap();
    let rotated = Store::open(&db.options(), keys).await.unwrap();
    assert_eq!(
        rotated.key_usage().await.unwrap(),
        [KeyUsage {
            key_id: "test-1".to_owned(),
            publications: 2,
            materials: 3,
        }]
    );
    assert!(matches!(
        rotated.reseal(0).await,
        Err(StoreError::ValueOutOfRange { field: "batch" })
    ));
    assert!(matches!(
        rotated.reseal(MAX_PAGE + 1).await,
        Err(StoreError::ValueOutOfRange { field: "batch" })
    ));
    assert_eq!(
        rotated.reseal(2).await.unwrap(),
        ResealReport {
            publications: 2,
            materials: 2,
            remaining: 1,
        }
    );
    assert_eq!(
        rotated.key_usage().await.unwrap(),
        [
            KeyUsage {
                key_id: "test-1".to_owned(),
                publications: 0,
                materials: 1,
            },
            KeyUsage {
                key_id: "test-2".to_owned(),
                publications: 2,
                materials: 2,
            },
        ]
    );
    assert_eq!(
        rotated.reseal(2).await.unwrap(),
        ResealReport {
            publications: 0,
            materials: 1,
            remaining: 0,
        }
    );
    assert_eq!(rotated.reseal(2).await.unwrap(), ResealReport::default());
    assert_eq!(
        rotated.key_usage().await.unwrap(),
        [KeyUsage {
            key_id: "test-2".to_owned(),
            publications: 2,
            materials: 3,
        }]
    );
    rotated.close().await;

    let only_new = SealingKeys::new(k2(), vec![]).unwrap();
    let reopened = Store::open(&db.options(), only_new).await.unwrap();
    for publication in [&p1, &p2] {
        let key = reopened
            .publication_content_key(&publication.id)
            .await
            .unwrap();
        assert_eq!(key.expose_secret(), content_key().expose_secret());
    }
    for (record, bytes) in licences.iter().zip(&before) {
        let read = reopened.license(&record.id).await.unwrap().unwrap();
        assert_eq!(&read, record);
        assert_eq!(read.version, record.version);
        assert_eq!(&rendered(&read), bytes);
    }
    reopened.close().await;

    let only_old = SealingKeys::new(k1(&db), vec![]).unwrap();
    let old = Store::open(&db.options(), only_old).await.unwrap();
    assert!(matches!(
        old.publication_content_key(&p1.id).await,
        Err(StoreError::UnknownKeyId)
    ));
    old.close().await;
}

async fn reseal_against_transitions(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let mut ids = Vec::new();
    for n in 0..5 {
        let publication = add_publication(&store, t).await;
        let user = format!("user-{n}");
        ids.push(
            issue(&store, loan_request(&publication, None, &user, t), t)
                .await
                .id,
        );
    }
    store.close().await;

    let keys = SealingKeys::new(k2(), vec![k1(&db)]).unwrap();
    let rotated = Store::open(&db.options(), keys).await.unwrap();
    let reseal = {
        let store = rotated.clone();
        tokio::spawn(async move { store.reseal(MAX_PAGE).await })
    };
    let registrations: Vec<_> = ids
        .iter()
        .map(|id| {
            let store = rotated.clone();
            let id = id.clone();
            tokio::spawn(async move {
                store
                    .register(&id, cv("device-1"), cv("Throwaway device"), POLICY, at(t))
                    .await
            })
        })
        .collect();
    let report = reseal.await.unwrap().unwrap();
    assert_eq!(report.remaining, 0);
    assert_eq!(report.publications, 5);
    assert_eq!(report.materials, 5);
    for registration in registrations {
        let state = registration.await.unwrap().unwrap();
        assert_eq!(state.devices.len(), 1);
    }
    rotated.close().await;

    let only_new = SealingKeys::new(k2(), vec![]).unwrap();
    let reopened = Store::open(&db.options(), only_new).await.unwrap();
    for id in &ids {
        let state = reopened.license_state(id).await.unwrap().unwrap();
        assert_eq!(state.devices.len(), 1);
    }
    reopened.close().await;
}

async fn status_boundaries(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    let ready = issue(&store, loan_request(&publication, None, "user-1", t), t)
        .await
        .id;
    let active = issue(&store, loan_request(&publication, None, "user-1", t), t)
        .await
        .id;
    register(&store, &active, t).await;
    let end = t + Duration::days(14);
    let before_end = end - Duration::SECOND;
    let cases = [
        (before_end, Status::Ready, vec![&ready]),
        (before_end, Status::Active, vec![&active]),
        (before_end, Status::Expired, vec![]),
        (end, Status::Ready, vec![]),
        (end, Status::Active, vec![]),
        (end, Status::Expired, vec![&ready, &active]),
    ];
    for (at_time, status, expected) in cases {
        assert_eq!(
            listed(&store, filter(None, None, Some(status)), at_time).await,
            sorted(&expected),
            "{status:?} at {at_time}"
        );
    }
    store.close().await;
}

async fn reseal_two_profiles(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let publication = add_publication(&store, t).await;
    let record = store
        .issue_license(
            loan_request(&publication, None, "user-1", t),
            &user_key(),
            &two_profiles(),
            &settings(),
            at(t),
        )
        .await
        .unwrap()
        .into_record();
    assert_eq!(record.materials.len(), 2);
    let render = |record: &LicenseRecord, profile: &str| {
        render_license(record, profile, std::slice::from_ref(credential()))
            .unwrap()
            .bytes
    };
    let before: Vec<Vec<u8>> = record
        .materials
        .iter()
        .map(|m| render(&record, &m.profile))
        .collect();
    store.close().await;

    let keys = SealingKeys::new(k2(), vec![k1(&db)]).unwrap();
    let rotated = Store::open(&db.options(), keys).await.unwrap();
    assert_eq!(
        rotated.reseal(1).await.unwrap(),
        ResealReport {
            publications: 1,
            materials: 2,
            remaining: 0,
        }
    );
    rotated.close().await;

    let only_new = SealingKeys::new(k2(), vec![]).unwrap();
    let reopened = Store::open(&db.options(), only_new).await.unwrap();
    let read = reopened.license(&record.id).await.unwrap().unwrap();
    assert_eq!(read, record);
    for (material, bytes) in read.materials.iter().zip(&before) {
        assert_eq!(&render(&read, &material.profile), bytes);
    }
    reopened.close().await;
}

async fn reseal_beside_withdraw_and_issue(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = now();
    let mut publications = Vec::new();
    for _ in 0..4 {
        let publication = add_publication(&store, t).await;
        issue(&store, loan_request(&publication, None, "user-1", t), t).await;
        publications.push(publication);
    }
    store.close().await;

    let keys = SealingKeys::new(k2(), vec![k1(&db)]).unwrap();
    let rotated = Store::open(&db.options(), keys).await.unwrap();
    let resealing = {
        let store = rotated.clone();
        tokio::spawn(async move { store.reseal(MAX_PAGE).await })
    };
    let withdrawals: Vec<_> = publications[..2]
        .iter()
        .map(|p| {
            let store = rotated.clone();
            let id = p.id.clone();
            tokio::spawn(async move { store.withdraw_publication(&id, at(t)).await })
        })
        .collect();
    let issues: Vec<_> = publications
        .iter()
        .map(|p| {
            let store = rotated.clone();
            let request = loan_request(p, None, "user-2", t);
            tokio::spawn(async move {
                store
                    .issue_license(request, &user_key(), &basic_profiles(), &settings(), at(t))
                    .await
            })
        })
        .collect();
    let report = resealing.await.unwrap().unwrap();
    assert_eq!(report.publications, 4);
    for withdrawal in withdrawals {
        assert!(withdrawal.await.unwrap().unwrap().withdrawn_at.is_some());
    }
    let mut issued = Vec::new();
    for (index, task) in issues.into_iter().enumerate() {
        match task.await.unwrap() {
            Ok(record) => issued.push(record.into_record()),
            Err(StoreError::PublicationWithdrawn) => assert!(index < 2),
            Err(other) => panic!("{other:?}"),
        }
    }
    assert!(issued.len() >= 2);
    assert_eq!(rotated.reseal(MAX_PAGE).await.unwrap().remaining, 0);
    rotated.close().await;

    let only_new = SealingKeys::new(k2(), vec![]).unwrap();
    let reopened = Store::open(&db.options(), only_new).await.unwrap();
    for publication in &publications {
        let key = reopened
            .publication_content_key(&publication.id)
            .await
            .unwrap();
        assert_eq!(key.expose_secret(), content_key().expose_secret());
    }
    for record in &issued {
        assert_eq!(
            reopened.license(&record.id).await.unwrap().as_ref(),
            Some(record)
        );
    }
    let all = reopened
        .list_licenses(&LicenseFilter::default(), &page(None, MAX_PAGE), at(t))
        .await
        .unwrap();
    assert_eq!(all.len(), 4 + issued.len());
    reopened.close().await;
}

async fn ping(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    store.ping().await.unwrap();
    store.close().await;
    assert!(matches!(
        store.ping().await,
        Err(StoreError::Database {
            kind: DatabaseFailure::Connection,
            ..
        })
    ));
}

async fn debug_redacts(_engine: Engine) {
    let filter = LicenseFilter {
        user_id: Some("user-1".to_owned()),
        publication_id: Some("publication-1".to_owned()),
        status: Some(Status::Expired),
    };
    let debug = format!("{filter:?}");
    assert!(!debug.contains("user-1"), "{debug}");
    assert!(!debug.contains("publication-1"), "{debug}");
    assert!(debug.contains("Expired"), "{debug}");
    let debug = format!("{:?}", page(Some("user-1"), 2));
    assert!(!debug.contains("user-1"), "{debug}");
    let reports = format!(
        "{:?} {:?}",
        ResealReport {
            publications: 1,
            materials: 2,
            remaining: 3,
        },
        KeyUsage {
            key_id: "test-1".to_owned(),
            publications: 1,
            materials: 2,
        }
    );
    assert!(!reports.contains("user-1"), "{reports}");
    let error = StoreError::InvalidText { field: "user_id" };
    assert!(!format!("{error:?} {error}").contains("user-1"));
}

on_both_engines!(
    lists_licences,
    lists_publications,
    reseal,
    reseal_against_transitions,
    status_boundaries,
    reseal_two_profiles,
    reseal_beside_withdraw_and_issue,
    ping,
    debug_redacts,
);

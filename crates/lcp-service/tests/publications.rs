//! Tests of the publication use cases: protect on upload, get, list, withdraw
//! and delivery (records 0011, 0013 and 0015).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

mod common;

use std::io::{Cursor, Write};
use std::time::Duration;

use common::{TestService, on_both_engines, sample_epub, sample_pdf_bytes};
use lcp_protocol::problem::ProblemType;
use lcp_publication::limits::Limits;
use lcp_publication::pdf::CoverType;
use lcp_service::error::{AdminError, ConflictReason, Resource};
use lcp_service::publications::{
    AddPublication, CoverInput, PublicationAdded, PublicationDelivery, PublicationSource,
};
use lcp_service::service::Service;
use lcp_store::admin::Page;
use lcp_store::publication::PublicationKind;
use lcp_store::store::Engine;
use lcp_test_support::epub::{EpubBuilder, Method};
use lcp_test_support::raw_zip::{RawEntry, RawZip};
use sha2::Digest;

on_both_engines!(
    adds_an_epub,
    adds_an_upload,
    adds_a_pdf_with_cover_and_title,
    cover_on_epub_is_invalid,
    refuses_hostile_publications,
    refuses_oversized_publication,
    refuses_unknown_format,
    repeated_reference_is_a_conflict,
    withdraw_is_idempotent,
    lists_and_pages,
    delivery_serves_file_or_redirect,
    concurrent_uploads_are_bounded,
    add_survives_a_dropped_caller,
);

fn by_path(test: &TestService, name: &str, bytes: &[u8]) -> AddPublication {
    AddPublication {
        source: PublicationSource::Path(test.write_input(name, bytes)),
        reference: None,
        title: None,
        file_name: None,
        cover: None,
    }
}

async fn upload(service: &Service, bytes: &[u8]) -> Result<PublicationAdded, AdminError> {
    let mut incoming = service.incoming().await?;
    incoming.file()?.write_all(bytes).unwrap();
    service
        .add_publication(AddPublication {
            source: PublicationSource::Incoming(incoming),
            reference: None,
            title: None,
            file_name: None,
            cover: None,
        })
        .await
}

async fn row_count(test: &TestService) -> usize {
    let store = test.store().await;
    let rows = store
        .list_publications(&Page {
            after: None,
            limit: 500,
        })
        .await
        .unwrap();
    store.close().await;
    rows.len()
}

async fn adds_an_epub(engine: Engine) {
    let test = TestService::new(engine).await;
    let added = test.add_epub(Some("ref-1")).await;
    let record = &added.record;
    assert_eq!(record.kind, PublicationKind::Epub);
    assert_eq!(record.media_type, "application/epub+zip");
    assert_eq!(record.reference.as_deref(), Some("ref-1"));
    assert!(record.file_key.ends_with(".epub"));
    assert!(record.withdrawn_at.is_none());
    assert!(added.protected.encrypted_resources > 0);

    let stored = std::fs::read(test.storage().join(&record.file_key)).unwrap();
    assert_eq!(record.size, stored.len() as u64);
    assert_eq!(
        record.sha256.as_slice(),
        sha2::Sha256::digest(&stored).as_slice()
    );
    assert_eq!(
        test.stored_names(),
        vec![record.file_key.clone(), "incoming".to_owned()]
    );
    assert!(test.incoming_names().is_empty());
    assert!(test.dir.path().join("input.epub").exists());

    let store = test.store().await;
    let key = store.publication_content_key(&record.id).await.unwrap();
    let mut decrypted = Cursor::new(Vec::new());
    lcp_publication::epub::decrypt(
        Cursor::new(&stored),
        &key,
        &mut decrypted,
        &Limits::default(),
    )
    .unwrap();
    store.close().await;

    assert_eq!(&test.service.publication(&record.id).await.unwrap(), record);
    assert_eq!(
        &test
            .service
            .publication_by_reference("ref-1")
            .await
            .unwrap(),
        record
    );
    assert!(matches!(
        test.service
            .publication("0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c")
            .await,
        Err(AdminError::NotFound {
            resource: Resource::Publication
        })
    ));
    assert!(matches!(
        test.service.publication_by_reference("no-such-ref").await,
        Err(AdminError::NotFound { .. })
    ));
}

async fn adds_an_upload(engine: Engine) {
    let test = TestService::new(engine).await;
    let added = upload(&test.service, &sample_epub()).await.unwrap();
    let stored = std::fs::read(test.storage().join(&added.record.file_key)).unwrap();
    assert_eq!(added.record.size, stored.len() as u64);
    assert!(test.incoming_names().is_empty());
}

async fn adds_a_pdf_with_cover_and_title(engine: Engine) {
    let test = TestService::new(engine).await;
    let mut request = by_path(&test, "input.pdf", &sample_pdf_bytes());
    request.title = Some("The Operator's Title".to_owned());
    request.file_name = Some("upload.pdf".to_owned());
    request.cover = Some(CoverInput {
        media_type: CoverType::Png,
        bytes: lcp_test_support::png::png_1x1(),
    });
    let added = test.service.add_publication(request).await.unwrap();
    let record = &added.record;
    assert_eq!(record.kind, PublicationKind::Pdf);
    assert_eq!(record.media_type, "application/pdf+lcp");
    assert_eq!(record.title.as_deref(), Some("The Operator's Title"));
    assert!(record.file_key.ends_with(".lcpdf"));

    let stored = std::fs::read(test.storage().join(&record.file_key)).unwrap();
    assert_eq!(record.size, stored.len() as u64);
    assert_eq!(
        record.sha256.as_slice(),
        sha2::Sha256::digest(&stored).as_slice()
    );
    let inspection =
        lcp_publication::pdf::inspect(Cursor::new(&stored), &Limits::default()).unwrap();
    assert_eq!(inspection.title.as_deref(), Some("The Operator's Title"));
    assert!(inspection.cover.is_some());

    let untitled = test
        .service
        .add_publication(AddPublication {
            file_name: Some("dir/from-the-name.pdf".to_owned()),
            ..by_path(&test, "untitled.pdf", &sample_pdf_bytes())
        })
        .await
        .unwrap();
    assert_eq!(untitled.record.title.as_deref(), Some("from-the-name"));
}

async fn cover_on_epub_is_invalid(engine: Engine) {
    let test = TestService::new(engine).await;
    let mut request = by_path(&test, "input.epub", &sample_epub());
    request.cover = Some(CoverInput {
        media_type: CoverType::Png,
        bytes: lcp_test_support::png::png_1x1(),
    });
    assert!(matches!(
        test.service.add_publication(request).await,
        Err(AdminError::Invalid { field: "cover", .. })
    ));
    assert_eq!(test.stored_names(), vec!["incoming"]);
    assert_eq!(row_count(&test).await, 0);
}

async fn refuses_hostile_publications(engine: Engine) {
    let test = TestService::new(engine).await;
    let traversal = RawZip {
        entries: vec![
            RawEntry::stored("mimetype", "application/epub+zip"),
            RawEntry::stored("../evil", "x"),
        ],
        ..RawZip::default()
    }
    .build();
    let duplicate = RawZip {
        entries: vec![
            RawEntry::stored("mimetype", "application/epub+zip"),
            RawEntry::stored("OEBPS/a.xhtml", "x"),
            RawEntry::stored("OEBPS/a.xhtml", "y"),
        ],
        ..RawZip::default()
    }
    .build();
    let bomb = EpubBuilder::epub3()
        .entry(
            "OEBPS/text/chapter1.xhtml",
            vec![0u8; 8 << 20],
            Method::Deflated,
        )
        .build();
    assert!(bomb.len() < 1 << 20);
    let password = lcp_test_support::pdf::password_protected_pdf();
    let cases: [(&str, &[u8], &str); 4] = [
        ("traversal", &traversal, "unsafe entry name"),
        ("duplicate", &duplicate, "two entry names"),
        ("bomb", &bomb, "inflation ratio"),
        ("password", &password, "password"),
    ];
    for (name, bytes, expected) in cases {
        let by_path = test
            .service
            .add_publication(by_path(&test, name, bytes))
            .await;
        let uploaded = upload(&test.service, bytes).await;
        for result in [by_path, uploaded] {
            match result {
                Err(AdminError::PublicationRejected { reason }) => {
                    assert!(reason.contains(expected), "{name}: {reason}");
                    assert!(
                        !reason.contains("evil") && !reason.contains("a.xhtml"),
                        "{reason}"
                    );
                }
                other => panic!("{name}: {other:?}"),
            }
        }
    }
    assert_eq!(test.stored_names(), vec!["incoming"]);
    assert!(test.incoming_names().is_empty());
    assert_eq!(row_count(&test).await, 0);
}

async fn refuses_oversized_publication(engine: Engine) {
    let test = TestService::with_settings(engine, |settings| {
        settings.publication_limits.max_input_bytes = 1024;
    })
    .await;
    let epub = sample_epub();
    assert!(epub.len() > 1024);
    let by_path = test
        .service
        .add_publication(by_path(&test, "big.epub", &epub))
        .await;
    let uploaded = upload(&test.service, &epub).await;
    for result in [by_path, uploaded] {
        assert!(
            matches!(result, Err(AdminError::PublicationTooLarge { limit: 1024 })),
            "{result:?}"
        );
    }
    assert_eq!(test.stored_names(), vec!["incoming"]);
    assert!(test.incoming_names().is_empty());
    assert_eq!(row_count(&test).await, 0);
}

async fn refuses_unknown_format(engine: Engine) {
    let test = TestService::new(engine).await;
    for bytes in [&b"just some text, not a publication"[..], b"", b"PK"] {
        let result = test
            .service
            .add_publication(by_path(&test, "input.txt", bytes))
            .await;
        match result {
            Err(AdminError::PublicationRejected { reason }) => {
                assert_eq!(reason, "not an EPUB or a PDF");
            }
            other => panic!("{other:?}"),
        }
    }
    assert!(matches!(
        test.service
            .add_publication(AddPublication {
                source: PublicationSource::Path(test.dir.path().join("missing.epub")),
                reference: None,
                title: None,
                file_name: None,
                cover: None,
            })
            .await,
        Err(AdminError::Invalid { field: "file", .. })
    ));
    assert!(matches!(
        test.service
            .add_publication(AddPublication {
                source: PublicationSource::Path(test.dir.path().to_owned()),
                reference: None,
                title: None,
                file_name: None,
                cover: None,
            })
            .await,
        Err(AdminError::Invalid {
            field: "file",
            reason: "not a regular file"
        })
    ));
    assert_eq!(test.stored_names(), vec!["incoming"]);
    assert_eq!(row_count(&test).await, 0);
}

async fn repeated_reference_is_a_conflict(engine: Engine) {
    let test = TestService::new(engine).await;
    let first = test.add_epub(Some("same-ref")).await;
    let mut second = by_path(&test, "second.epub", &sample_epub());
    second.reference = Some("same-ref".to_owned());
    assert!(matches!(
        test.service.add_publication(second).await,
        Err(AdminError::Conflict {
            reason: ConflictReason::PublicationReferenceTaken
        })
    ));
    assert_eq!(
        test.stored_names(),
        vec![first.record.file_key.clone(), "incoming".to_owned()]
    );
    assert!(test.incoming_names().is_empty());
    assert_eq!(row_count(&test).await, 1);

    let mut invalid = by_path(&test, "third.epub", &sample_epub());
    invalid.reference = Some("bad\nref".to_owned());
    assert!(matches!(
        test.service.add_publication(invalid).await,
        Err(AdminError::Invalid {
            field: "reference",
            ..
        })
    ));
    assert_eq!(test.stored_names().len(), 2);
}

async fn withdraw_is_idempotent(engine: Engine) {
    let test = TestService::new(engine).await;
    let added = test.add_epub(None).await;
    let first = test
        .service
        .withdraw_publication(&added.record.id)
        .await
        .unwrap();
    let withdrawn_at = first.withdrawn_at.expect("withdrawn");
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let second = test
        .service
        .withdraw_publication(&added.record.id)
        .await
        .unwrap();
    assert_eq!(second.withdrawn_at, Some(withdrawn_at));
    assert!(test.storage().join(&added.record.file_key).exists());
    assert!(matches!(
        test.service
            .withdraw_publication("0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c")
            .await,
        Err(AdminError::NotFound { .. })
    ));
}

async fn lists_and_pages(engine: Engine) {
    let test = TestService::new(engine).await;
    let mut ids = Vec::new();
    for index in 0..3 {
        ids.push(test.add_epub(Some(&format!("ref-{index}"))).await.record.id);
    }
    ids.sort();
    let first = test.service.list_publications(None, 2).await.unwrap();
    assert_eq!(
        first.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
        ids[..2]
    );
    let rest = test
        .service
        .list_publications(Some(ids[1].clone()), 2)
        .await
        .unwrap();
    assert_eq!(
        rest.iter().map(|r| r.id.clone()).collect::<Vec<_>>(),
        ids[2..]
    );
    for limit in [0, 501] {
        assert!(matches!(
            test.service.list_publications(None, limit).await,
            Err(AdminError::Invalid { field: "limit", .. })
        ));
    }
}

async fn delivery_serves_file_or_redirect(engine: Engine) {
    let test = TestService::new(engine).await;
    let added = test.add_epub(None).await;
    let record = &added.record;
    let expected = PublicationDelivery::File {
        path: test.storage().join(&record.file_key),
        media_type: "application/epub+zip",
        size: record.size,
    };
    assert_eq!(
        test.service.publication_delivery(&record.id).await.unwrap(),
        expected
    );
    test.service.withdraw_publication(&record.id).await.unwrap();
    assert_eq!(
        test.service.publication_delivery(&record.id).await.unwrap(),
        expected
    );
    for id in [
        "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c",
        &record.id.to_uppercase(),
        "../../etc/passwd",
        "",
        &record.file_key,
    ] {
        let error = test.service.publication_delivery(id).await.unwrap_err();
        assert_eq!(error.status(), 404, "{id}");
        assert_eq!(error.problem().problem_type(), &ProblemType::AboutBlank);
    }

    let redirected = TestService::with_settings(engine, |settings| {
        settings.publication_redirect_base = Some("https://cdn.example.org/books".to_owned());
    })
    .await;
    let added = redirected.add_epub(None).await;
    assert_eq!(
        redirected
            .service
            .publication_delivery(&added.record.id)
            .await
            .unwrap(),
        PublicationDelivery::Redirect {
            location: format!("https://cdn.example.org/books/{}", added.record.file_key),
        }
    );
}

async fn concurrent_uploads_are_bounded(engine: Engine) {
    let test = TestService::with_settings(engine, |settings| {
        settings.max_concurrent_publications = 1;
    })
    .await;
    let short = Duration::from_millis(300);
    let first = test.service.incoming().await.unwrap();
    assert!(
        tokio::time::timeout(short, test.service.incoming())
            .await
            .is_err()
    );
    drop(first);
    let mut second = tokio::time::timeout(short, test.service.incoming())
        .await
        .expect("a permit once the first upload is dropped")
        .unwrap();
    assert!(
        tokio::time::timeout(
            short,
            test.service
                .add_publication(by_path(&test, "p.epub", &sample_epub()))
        )
        .await
        .is_err()
    );
    second.file().unwrap().write_all(&sample_epub()).unwrap();
    test.service
        .add_publication(AddPublication {
            source: PublicationSource::Incoming(second),
            reference: None,
            title: None,
            file_name: None,
            cover: None,
        })
        .await
        .unwrap();
    let third = tokio::time::timeout(short, test.service.incoming())
        .await
        .expect("a permit once the second upload is consumed")
        .unwrap();
    drop(third);

    let uploads: Vec<_> = (0..4)
        .map(|_| {
            let service = test.service.clone();
            tokio::spawn(async move { upload(&service, &sample_epub()).await })
        })
        .collect();
    for upload in uploads {
        upload.await.unwrap().unwrap();
    }
    assert_eq!(row_count(&test).await, 5);
    assert!(test.incoming_names().is_empty());
}

async fn add_survives_a_dropped_caller(engine: Engine) {
    let test = TestService::with_settings(engine, |settings| {
        settings.max_concurrent_publications = 1;
    })
    .await;
    let add = test
        .service
        .add_publication(by_path(&test, "p.epub", &sample_epub()));
    assert!(
        tokio::time::timeout(Duration::from_millis(1), add)
            .await
            .is_err()
    );
    let permit = tokio::time::timeout(Duration::from_secs(30), test.service.incoming())
        .await
        .expect("a permit once the abandoned addition has finished")
        .unwrap();
    drop(permit);
    let store = test.store().await;
    let rows = store
        .list_publications(&Page {
            after: None,
            limit: 500,
        })
        .await
        .unwrap();
    store.close().await;
    assert_eq!(rows.len(), 1);
    assert_eq!(
        test.stored_names(),
        vec![rows[0].file_key.clone(), "incoming".to_owned()]
    );
    assert!(test.incoming_names().is_empty());
}

//! Publications: adding, reading, withdrawing, and the Content Key sealed at rest.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::{RawDb, TestDb, at, contains, forms, now, on_both_engines};
use lcp_crypto::seal::{KeyEncryptionKey, KeyId};
use lcp_crypto::secret::ContentKey;
use lcp_protocol::timestamp::Timestamp;
use lcp_store::error::StoreError;
use lcp_store::keys::SealingKeys;
use lcp_store::publication::{NewPublication, PublicationKind};
use lcp_store::store::{Engine, Store};
use time::Duration;

fn sample(reference: Option<&str>, kind: PublicationKind) -> NewPublication {
    NewPublication {
        reference: reference.map(str::to_owned),
        kind,
        title: Some("A Title".to_owned()),
        media_type: "application/epub+zip".to_owned(),
        file_key: "files/sample-file-key.epub".to_owned(),
        size: 123_456,
        sha256: [7; 32],
    }
}

fn key(byte: u8) -> ContentKey {
    ContentKey::from_bytes([byte; 32])
}

fn kek(id: &str, byte: u8) -> KeyEncryptionKey {
    KeyEncryptionKey::new(KeyId::new(id).unwrap(), [byte; 32]).unwrap()
}

fn later(t: Timestamp, seconds: i64) -> Timestamp {
    at(t.as_datetime() + Duration::seconds(seconds))
}

async fn publication_count(db: &TestDb) -> i64 {
    db.row_counts()
        .await
        .into_iter()
        .find(|(table, _)| *table == "publications")
        .unwrap()
        .1
}

const KEK_ID: &str = "SELECT content_key_kek_id FROM publications WHERE id = $1";
const SEALED: &str = "SELECT content_key_kek_id, content_key_nonce, content_key_sealed \
    FROM publications WHERE id = $1";
const MOVE: &str = "UPDATE publications SET content_key_kek_id = $1, content_key_nonce = $2, \
    content_key_sealed = $3 WHERE id = $4";

async fn kek_id(raw: &RawDb, id: &str) -> String {
    match raw {
        RawDb::Postgres(pool) => sqlx::query_scalar(KEK_ID).bind(id).fetch_one(pool).await,
        RawDb::Sqlite(pool) => sqlx::query_scalar(KEK_ID).bind(id).fetch_one(pool).await,
    }
    .unwrap()
}

async fn move_sealed_key(raw: &RawDb, from: &str, to: &str) {
    let (kek_id, nonce, sealed): (String, Vec<u8>, Vec<u8>) = match raw {
        RawDb::Postgres(pool) => sqlx::query_as(SEALED).bind(from).fetch_one(pool).await,
        RawDb::Sqlite(pool) => sqlx::query_as(SEALED).bind(from).fetch_one(pool).await,
    }
    .unwrap();
    let changed = match raw {
        RawDb::Postgres(pool) => sqlx::query(MOVE)
            .bind(kek_id)
            .bind(nonce)
            .bind(sealed)
            .bind(to)
            .execute(pool)
            .await
            .map(|r| r.rows_affected()),
        RawDb::Sqlite(pool) => sqlx::query(MOVE)
            .bind(kek_id)
            .bind(nonce)
            .bind(sealed)
            .bind(to)
            .execute(pool)
            .await
            .map(|r| r.rows_affected()),
    }
    .unwrap();
    assert_eq!(changed, 1);
}

async fn add_and_read(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = at(now());

    let added = store
        .add_publication(sample(Some("ref-1"), PublicationKind::Epub), &key(1), t)
        .await
        .unwrap();
    let groups: Vec<&str> = added.id.split('-').collect();
    assert_eq!(
        groups.iter().map(|g| g.len()).collect::<Vec<_>>(),
        [8, 4, 4, 4, 12]
    );
    assert!(groups[2].starts_with('4'), "{}", added.id);
    assert!(groups[3].starts_with(['8', '9', 'a', 'b']), "{}", added.id);
    assert_eq!(added.reference.as_deref(), Some("ref-1"));
    assert_eq!(added.kind, PublicationKind::Epub);
    assert_eq!(added.title.as_deref(), Some("A Title"));
    assert_eq!(added.media_type, "application/epub+zip");
    assert_eq!(added.file_key, "files/sample-file-key.epub");
    assert_eq!(added.size, 123_456);
    assert_eq!(added.sha256, [7; 32]);
    assert_eq!(added.created_at, t);
    assert_eq!(added.withdrawn_at, None);

    assert_eq!(
        store.publication(&added.id).await.unwrap(),
        Some(added.clone())
    );
    assert_eq!(
        store.publication_by_reference("ref-1").await.unwrap(),
        Some(added.clone())
    );
    assert_eq!(
        store
            .publication("00000000-0000-4000-8000-000000000000")
            .await
            .unwrap(),
        None
    );
    assert_eq!(store.publication_by_reference("ref-2").await.unwrap(), None);

    let mut pdf = sample(None, PublicationKind::Pdf);
    pdf.title = None;
    pdf.media_type = "application/pdf".to_owned();
    let pdf = store.add_publication(pdf, &key(2), t).await.unwrap();
    let read = store.publication(&pdf.id).await.unwrap().unwrap();
    assert_eq!(read.kind, PublicationKind::Pdf);
    assert_eq!(read.title, None);
    assert_eq!(read.reference, None);
    assert_eq!(read, pdf);

    assert_eq!(
        store
            .publication_content_key(&added.id)
            .await
            .unwrap()
            .expose_secret(),
        &[1; 32]
    );
    assert_eq!(
        store
            .publication_content_key(&pdf.id)
            .await
            .unwrap()
            .expose_secret(),
        &[2; 32]
    );
    assert!(matches!(
        store
            .publication_content_key("00000000-0000-4000-8000-000000000000")
            .await,
        Err(StoreError::PublicationNotFound)
    ));
    store.close().await;
}

async fn reference_is_unique(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = at(now());
    store
        .add_publication(sample(Some("same"), PublicationKind::Epub), &key(1), t)
        .await
        .unwrap();
    assert!(matches!(
        store
            .add_publication(sample(Some("same"), PublicationKind::Pdf), &key(2), t)
            .await,
        Err(StoreError::PublicationReferenceTaken)
    ));
    let a = store
        .add_publication(sample(None, PublicationKind::Epub), &key(3), t)
        .await
        .unwrap();
    let b = store
        .add_publication(sample(None, PublicationKind::Epub), &key(4), t)
        .await
        .unwrap();
    assert_ne!(a.id, b.id);
    store.close().await;
    assert_eq!(publication_count(&db).await, 3);
}

async fn admin_strings_refused(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = at(now());

    let mut cases = Vec::new();
    let mut p = sample(Some("a\nb"), PublicationKind::Epub);
    cases.push((p.clone(), "reference", true));
    p = sample(None, PublicationKind::Epub);
    p.title = Some("line\u{2028}break".to_owned());
    cases.push((p.clone(), "title", true));
    p = sample(None, PublicationKind::Epub);
    p.media_type = String::new();
    cases.push((p.clone(), "media_type", true));
    p = sample(Some(&"r".repeat(256)), PublicationKind::Epub);
    cases.push((p.clone(), "reference", false));
    p = sample(None, PublicationKind::Epub);
    p.file_key = "f".repeat(2049);
    cases.push((p, "file_key", false));

    for (publication, expected, invalid) in cases {
        let error = store
            .add_publication(publication, &key(1), t)
            .await
            .unwrap_err();
        match error {
            StoreError::InvalidText { field } if invalid => assert_eq!(field, expected),
            StoreError::TooLong { field } if !invalid => assert_eq!(field, expected),
            other => panic!("{expected}: {other:?}"),
        }
    }
    assert!(matches!(
        store.publication_by_reference("a\u{7}b").await,
        Err(StoreError::InvalidText { field: "reference" })
    ));
    store.close().await;
    assert_eq!(publication_count(&db).await, 0);
}

async fn withdraw(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = at(now());
    let added = store
        .add_publication(sample(Some("w"), PublicationKind::Epub), &key(1), t)
        .await
        .unwrap();

    let first = later(t, 10);
    let withdrawn = store.withdraw_publication(&added.id, first).await.unwrap();
    assert_eq!(withdrawn.withdrawn_at, Some(first));
    assert_eq!(withdrawn.created_at, t);

    let again = store
        .withdraw_publication(&added.id, later(t, 20))
        .await
        .unwrap();
    assert_eq!(again.withdrawn_at, Some(first));
    assert_eq!(
        store
            .publication(&added.id)
            .await
            .unwrap()
            .unwrap()
            .withdrawn_at,
        Some(first)
    );

    assert!(matches!(
        store
            .withdraw_publication("00000000-0000-4000-8000-000000000000", t)
            .await,
        Err(StoreError::PublicationNotFound)
    ));
    store.close().await;
}

const CORRUPT_CREATED_AT: &str = "UPDATE publications SET created_at = $1 WHERE id = $2";
const WITHDRAWN_AT: &str = "SELECT withdrawn_at FROM publications WHERE id = $1";

async fn a_row_that_cannot_be_read_is_not_withdrawn(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = at(now());
    let added = store
        .add_publication(sample(None, PublicationKind::Epub), &key(1), t)
        .await
        .unwrap();
    let raw = db.raw().await;
    let changed = match &raw {
        RawDb::Postgres(pool) => sqlx::query(CORRUPT_CREATED_AT)
            .bind(i64::MAX)
            .bind(added.id.as_str())
            .execute(pool)
            .await
            .map(|r| r.rows_affected()),
        RawDb::Sqlite(pool) => sqlx::query(CORRUPT_CREATED_AT)
            .bind(i64::MAX)
            .bind(added.id.as_str())
            .execute(pool)
            .await
            .map(|r| r.rows_affected()),
    }
    .unwrap();
    assert_eq!(changed, 1);

    assert!(matches!(
        store.withdraw_publication(&added.id, t).await,
        Err(StoreError::CorruptValue {
            column: "publications.created_at"
        })
    ));
    let withdrawn_at: Option<i64> = match &raw {
        RawDb::Postgres(pool) => {
            sqlx::query_scalar(WITHDRAWN_AT)
                .bind(added.id.as_str())
                .fetch_one(pool)
                .await
        }
        RawDb::Sqlite(pool) => {
            sqlx::query_scalar(WITHDRAWN_AT)
                .bind(added.id.as_str())
                .fetch_one(pool)
                .await
        }
    }
    .unwrap();
    assert_eq!(withdrawn_at, None);
    raw.close().await;
    store.close().await;
}

async fn content_key_sealed_at_rest(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let secret = [0x5a_u8, 0x17, 0xc3, 0x99, 0x01, 0xee, 0x42, 0x7d]
        .into_iter()
        .cycle()
        .take(32)
        .collect::<Vec<u8>>();
    let content_key = ContentKey::from_slice(&secret).unwrap();
    store
        .add_publication(
            sample(Some("sealed"), PublicationKind::Epub),
            &content_key,
            at(now()),
        )
        .await
        .unwrap();
    store.close().await;

    let contents = db.database_contents().await;
    assert!(contains(&contents, b"files/sample-file-key.epub"));
    for form in forms(&secret) {
        assert!(
            !contains(&contents, &form),
            "{}",
            String::from_utf8_lossy(&form)
        );
    }
    for form in forms(&db.kek_bytes()) {
        assert!(!contains(&contents, &form));
    }
}

async fn moved_content_key_does_not_open(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = at(now());
    let first = store
        .add_publication(sample(None, PublicationKind::Epub), &key(1), t)
        .await
        .unwrap();
    let second = store
        .add_publication(sample(None, PublicationKind::Epub), &key(2), t)
        .await
        .unwrap();

    let raw = db.raw().await;
    move_sealed_key(&raw, &first.id, &second.id).await;
    raw.close().await;

    assert!(matches!(
        store.publication_content_key(&second.id).await,
        Err(StoreError::SealedValueDoesNotOpen)
    ));
    assert_eq!(
        store
            .publication_content_key(&first.id)
            .await
            .unwrap()
            .expose_secret(),
        &[1; 32]
    );
    store.close().await;
}

async fn retired_key_opens(engine: Engine) {
    let db = TestDb::new(engine).await;
    let t = at(now());

    let old = Store::open(
        &db.options(),
        SealingKeys::new(kek("k1", 1), vec![]).unwrap(),
    )
    .await
    .unwrap();
    let sealed_by_k1 = old
        .add_publication(sample(None, PublicationKind::Epub), &key(1), t)
        .await
        .unwrap();
    old.close().await;

    let rotated = Store::open(
        &db.options(),
        SealingKeys::new(kek("k2", 2), vec![kek("k1", 1)]).unwrap(),
    )
    .await
    .unwrap();
    assert_eq!(
        rotated
            .publication_content_key(&sealed_by_k1.id)
            .await
            .unwrap()
            .expose_secret(),
        &[1; 32]
    );
    let sealed_by_k2 = rotated
        .add_publication(sample(None, PublicationKind::Epub), &key(2), t)
        .await
        .unwrap();
    rotated.close().await;

    let raw = db.raw().await;
    assert_eq!(kek_id(&raw, &sealed_by_k1.id).await, "k1");
    assert_eq!(kek_id(&raw, &sealed_by_k2.id).await, "k2");
    raw.close().await;

    let k1_dropped = Store::open(
        &db.options(),
        SealingKeys::new(kek("k2", 2), vec![]).unwrap(),
    )
    .await
    .unwrap();
    assert!(matches!(
        k1_dropped.publication_content_key(&sealed_by_k1.id).await,
        Err(StoreError::UnknownKeyId)
    ));
    assert_eq!(
        k1_dropped
            .publication_content_key(&sealed_by_k2.id)
            .await
            .unwrap()
            .expose_secret(),
        &[2; 32]
    );
    k1_dropped.close().await;
}

async fn concurrent_withdrawals(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let t = at(now());
    let added = store
        .add_publication(sample(None, PublicationKind::Epub), &key(1), t)
        .await
        .unwrap();

    let tasks: Vec<_> = (0..8)
        .map(|i| {
            let store = store.clone();
            let id = added.id.clone();
            tokio::spawn(async move { store.withdraw_publication(&id, later(t, 1 + i)).await })
        })
        .collect();
    let mut times = Vec::new();
    for task in tasks {
        times.push(task.await.unwrap().unwrap().withdrawn_at.unwrap());
    }
    assert!(times.iter().all(|w| *w == times[0]), "{times:?}");
    assert_eq!(
        store
            .publication(&added.id)
            .await
            .unwrap()
            .unwrap()
            .withdrawn_at,
        Some(times[0])
    );
    store.close().await;
}

async fn debug_redacts(engine: Engine) {
    let db = TestDb::new(engine).await;
    let store = db.open().await;
    let content_key = key(0xab);
    let new = sample(Some("secret-reference"), PublicationKind::Epub);
    let record = store
        .add_publication(new.clone(), &content_key, at(now()))
        .await
        .unwrap();
    let key_hex = hex::encode(content_key.expose_secret());
    for debug in [format!("{new:?}"), format!("{record:?}")] {
        assert!(!debug.contains("sample-file-key"), "{debug}");
        assert!(!debug.contains("secret-reference"), "{debug}");
        assert!(!debug.contains(&key_hex), "{debug}");
        assert!(!debug.contains("A Title"), "{debug}");
        assert!(debug.contains("application/epub+zip"), "{debug}");
    }
    assert!(format!("{record:?}").contains(&record.id));
    store.close().await;
}

on_both_engines!(
    add_and_read,
    reference_is_unique,
    admin_strings_refused,
    withdraw,
    a_row_that_cannot_be_read_is_not_withdrawn,
    content_key_sealed_at_rest,
    moved_content_key_does_not_open,
    retired_key_opens,
    concurrent_withdrawals,
    debug_redacts,
);

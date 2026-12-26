//! Publications and their sealed Content Keys.
//!
//! A publication's Content Key is sealed under the current key-encryption key
//! with the publication id as associated data (record 0012, Keys at rest), in
//! the format of record 0022. Withdrawing a publication sets `withdrawn_at`
//! once, under the publication row's lock that Issue also takes (record 0015).
//! No record of this module holds the Content Key.

use std::fmt;

use lcp_crypto::seal::{KeyId, SealedValue};
use lcp_crypto::secret::ContentKey;
use lcp_license::record::PublicationLink;
use lcp_protocol::timestamp::Timestamp;

use crate::engine::{
    LONG_TEXT, SHORT_TEXT, Tx, by_engine, check_text, on_pool, on_tx, time_from_i64, time_to_i64,
    to_i64, to_u64,
};
use crate::error::{self, StoreError};
use crate::keys::SealingKeys;
use crate::store::Store;

/// The format of a publication: the `publications.kind` column.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PublicationKind {
    /// An EPUB publication.
    Epub,
    /// A PDF publication.
    Pdf,
}

impl PublicationKind {
    /// The stored name: `epub` or `pdf`.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Epub => "epub",
            Self::Pdf => "pdf",
        }
    }

    fn from_stored(value: &str) -> Result<Self, StoreError> {
        match value {
            "epub" => Ok(Self::Epub),
            "pdf" => Ok(Self::Pdf),
            _ => Err(StoreError::CorruptValue {
                column: "publications.kind",
            }),
        }
    }
}

/// A publication to add.
///
/// `Debug` shows `media_type` and `size` only.
#[derive(Clone, PartialEq, Eq)]
pub struct NewPublication {
    /// The operator's reference, unique among publications.
    pub reference: Option<String>,
    /// The format.
    pub kind: PublicationKind,
    /// The title.
    pub title: Option<String>,
    /// The media type of the protected file.
    pub media_type: String,
    /// Where the protected file is kept; its meaning is the caller's.
    pub file_key: String,
    /// The size of the protected file in bytes: the licence's `length`
    /// (LCP-3.5-8).
    pub size: u64,
    /// The SHA-256 of the protected file: the licence's `hash` (LCP-3.5-9).
    pub sha256: [u8; 32],
}

impl fmt::Debug for NewPublication {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewPublication")
            .field("media_type", &self.media_type)
            .field("size", &self.size)
            .finish_non_exhaustive()
    }
}

/// A stored publication. It never holds the Content Key.
///
/// `Debug` shows `id`, `kind`, `media_type`, `size`, `created_at` and
/// `withdrawn_at` only.
#[derive(Clone, PartialEq, Eq)]
pub struct PublicationRecord {
    /// The publication id: a random UUID version 4.
    pub id: String,
    /// The operator's reference.
    pub reference: Option<String>,
    /// The format.
    pub kind: PublicationKind,
    /// The title.
    pub title: Option<String>,
    /// The media type of the protected file.
    pub media_type: String,
    /// Where the protected file is kept.
    pub file_key: String,
    /// The size of the protected file in bytes.
    pub size: u64,
    /// The SHA-256 of the protected file.
    pub sha256: [u8; 32],
    /// When the publication was added.
    pub created_at: Timestamp,
    /// When the publication was withdrawn, if it was.
    pub withdrawn_at: Option<Timestamp>,
}

impl fmt::Debug for PublicationRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicationRecord")
            .field("id", &self.id)
            .field("kind", &self.kind)
            .field("media_type", &self.media_type)
            .field("size", &self.size)
            .field("created_at", &self.created_at)
            .field("withdrawn_at", &self.withdrawn_at)
            .finish_non_exhaustive()
    }
}

#[derive(sqlx::FromRow)]
pub(crate) struct PublicationRow {
    pub(crate) id: String,
    pub(crate) reference: Option<String>,
    pub(crate) kind: String,
    pub(crate) title: Option<String>,
    pub(crate) media_type: String,
    pub(crate) file_key: String,
    pub(crate) size: i64,
    pub(crate) sha256: Vec<u8>,
    pub(crate) content_key_kek_id: String,
    pub(crate) content_key_nonce: Vec<u8>,
    pub(crate) content_key_sealed: Vec<u8>,
    pub(crate) created_at: i64,
    pub(crate) withdrawn_at: Option<i64>,
}

macro_rules! publication_columns {
    () => {
        "id, reference, kind, title, media_type, file_key, size, sha256, \
         content_key_kek_id, content_key_nonce, content_key_sealed, created_at, withdrawn_at"
    };
}
pub(crate) use publication_columns;

const INSERT: &str = concat!(
    "INSERT INTO publications (",
    publication_columns!(),
    ") VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, NULL)"
);
pub(crate) const BY_ID: &str = concat!(
    "SELECT ",
    publication_columns!(),
    " FROM publications WHERE id = $1"
);
const BY_REFERENCE: &str = concat!(
    "SELECT ",
    publication_columns!(),
    " FROM publications WHERE reference = $1"
);
const LOCK_POSTGRES: &str = concat!(
    "SELECT ",
    publication_columns!(),
    " FROM publications WHERE id = $1 FOR UPDATE"
);
const WITHDRAW: &str =
    "UPDATE publications SET withdrawn_at = $1 WHERE id = $2 AND withdrawn_at IS NULL";

const CONTENT_KEY_LABEL: &[u8] = b"lcp-store content-key v1";

pub(crate) fn content_key_ad(publication_id: &str) -> Vec<u8> {
    let mut ad = Vec::with_capacity(CONTENT_KEY_LABEL.len() + 1 + publication_id.len());
    ad.extend_from_slice(CONTENT_KEY_LABEL);
    ad.push(0);
    ad.extend_from_slice(publication_id.as_bytes());
    ad
}

fn new_id() -> Result<String, StoreError> {
    let mut bytes = [0u8; 16];
    lcp_crypto::random::fill(&mut bytes)?;
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    let (time_low, rest) = bytes.split_at(4);
    let (time_mid, rest) = rest.split_at(2);
    let (time_high, rest) = rest.split_at(2);
    let (clock, node) = rest.split_at(2);
    Ok([time_low, time_mid, time_high, clock, node]
        .map(hex::encode)
        .join("-"))
}

pub(crate) fn to_record(row: PublicationRow) -> Result<PublicationRecord, StoreError> {
    let sha256 =
        <[u8; 32]>::try_from(row.sha256.as_slice()).map_err(|_| StoreError::CorruptValue {
            column: "publications.sha256",
        })?;
    Ok(PublicationRecord {
        kind: PublicationKind::from_stored(&row.kind)?,
        size: to_u64(row.size, "publications.size")?,
        created_at: time_from_i64(row.created_at, "publications.created_at")?,
        withdrawn_at: row
            .withdrawn_at
            .map(|t| time_from_i64(t, "publications.withdrawn_at"))
            .transpose()?,
        id: row.id,
        reference: row.reference,
        title: row.title,
        media_type: row.media_type,
        file_key: row.file_key,
        sha256,
    })
}

pub(crate) async fn lock_publication(
    tx: &mut Tx,
    id: &str,
) -> Result<Option<PublicationRow>, StoreError> {
    let sql = by_engine(tx.engine(), LOCK_POSTGRES, BY_ID);
    Ok(on_tx!(tx, |conn| sqlx::query_as::<_, PublicationRow>(sql)
        .bind(id)
        .fetch_optional(&mut *conn)
        .await)?)
}

pub(crate) fn open_content_key(
    keys: &SealingKeys,
    row: &PublicationRow,
) -> Result<ContentKey, StoreError> {
    let key_id = KeyId::new(&row.content_key_kek_id).map_err(|_| StoreError::CorruptValue {
        column: "publications.content_key_kek_id",
    })?;
    let nonce = <[u8; 12]>::try_from(row.content_key_nonce.as_slice()).map_err(|_| {
        StoreError::CorruptValue {
            column: "publications.content_key_nonce",
        }
    })?;
    let sealed = SealedValue {
        key_id,
        nonce,
        ciphertext: row.content_key_sealed.clone(),
    };
    let opened = keys.open(&sealed, &content_key_ad(&row.id))?;
    ContentKey::from_slice(&opened).map_err(|_| StoreError::CorruptValue {
        column: "publications.content_key_sealed",
    })
}

pub(crate) fn is_withdrawn(row: &PublicationRow) -> bool {
    row.withdrawn_at.is_some()
}

pub(crate) fn link_matches(row: &PublicationRow, link: &PublicationLink) -> bool {
    link.media_type == row.media_type
        && i64::try_from(link.length).ok() == Some(row.size)
        && link.sha256.as_slice() == row.sha256.as_slice()
}

impl Store {
    /// Adds a publication with its Content Key, sealed under the current
    /// key-encryption key with the new publication id as associated data
    /// (record 0022).
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidText`] or [`StoreError::TooLong`] for a
    /// `reference`, `media_type`, `title` or `file_key` refused before any SQL;
    /// [`StoreError::ValueOutOfRange`] for a `size` over `i64::MAX`;
    /// [`StoreError::PublicationReferenceTaken`] when another publication has
    /// the reference; [`StoreError::Crypto`] when sealing fails;
    /// [`StoreError::Database`] when the database fails.
    pub async fn add_publication(
        &self,
        publication: NewPublication,
        content_key: &ContentKey,
        now: Timestamp,
    ) -> Result<PublicationRecord, StoreError> {
        if let Some(reference) = &publication.reference {
            check_text(reference, "reference", SHORT_TEXT)?;
        }
        check_text(&publication.media_type, "media_type", SHORT_TEXT)?;
        if let Some(title) = &publication.title {
            check_text(title, "title", LONG_TEXT)?;
        }
        check_text(&publication.file_key, "file_key", LONG_TEXT)?;
        let size = to_i64(publication.size, "size")?;

        let id = new_id()?;
        let sealed = self
            .keys
            .seal(content_key.expose_secret(), &content_key_ad(&id))?;
        let has_reference = publication.reference.is_some();
        let result = on_pool!(&self.pool, |executor| sqlx::query(INSERT)
            .bind(id.as_str())
            .bind(publication.reference.as_deref())
            .bind(publication.kind.as_str())
            .bind(publication.title.as_deref())
            .bind(publication.media_type.as_str())
            .bind(publication.file_key.as_str())
            .bind(size)
            .bind(publication.sha256.to_vec())
            .bind(sealed.key_id.as_str())
            .bind(sealed.nonce.to_vec())
            .bind(sealed.ciphertext.as_slice())
            .bind(time_to_i64(now))
            .execute(executor)
            .await
            .map(|_| ()));
        result.map_err(|e| {
            if has_reference && error::is_unique_violation(&e) {
                StoreError::PublicationReferenceTaken
            } else {
                StoreError::from(e)
            }
        })?;

        Ok(PublicationRecord {
            id,
            reference: publication.reference,
            kind: publication.kind,
            title: publication.title,
            media_type: publication.media_type,
            file_key: publication.file_key,
            size: publication.size,
            sha256: publication.sha256,
            created_at: now,
            withdrawn_at: None,
        })
    }

    /// The publication with this id, if there is one.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidText`] or [`StoreError::TooLong`] for an id
    /// refused before any SQL; [`StoreError::CorruptValue`] for a row that
    /// cannot be read; [`StoreError::Database`] when the database fails.
    pub async fn publication(&self, id: &str) -> Result<Option<PublicationRecord>, StoreError> {
        check_text(id, "publication_id", SHORT_TEXT)?;
        self.publication_row(BY_ID, id)
            .await?
            .map(to_record)
            .transpose()
    }

    /// The publication with this operator reference, if there is one.
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidText`] or [`StoreError::TooLong`] for a reference
    /// refused before any SQL; [`StoreError::CorruptValue`] for a row that
    /// cannot be read; [`StoreError::Database`] when the database fails.
    pub async fn publication_by_reference(
        &self,
        reference: &str,
    ) -> Result<Option<PublicationRecord>, StoreError> {
        check_text(reference, "reference", SHORT_TEXT)?;
        self.publication_row(BY_REFERENCE, reference)
            .await?
            .map(to_record)
            .transpose()
    }

    /// The Content Key of a publication, opened.
    ///
    /// For the service that encrypts and issues only: the Content Key never
    /// leaves the server (record 0015).
    ///
    /// # Errors
    ///
    /// [`StoreError::PublicationNotFound`] when no publication has the id;
    /// [`StoreError::UnknownKeyId`] when the value names a key ID the store
    /// does not hold; [`StoreError::SealedValueDoesNotOpen`] when it does not
    /// open with its row's associated data; [`StoreError::CorruptValue`],
    /// [`StoreError::InvalidText`], [`StoreError::TooLong`] and
    /// [`StoreError::Database`] as for [`Store::publication`].
    pub async fn publication_content_key(&self, id: &str) -> Result<ContentKey, StoreError> {
        check_text(id, "publication_id", SHORT_TEXT)?;
        let row = self
            .publication_row(BY_ID, id)
            .await?
            .ok_or(StoreError::PublicationNotFound)?;
        open_content_key(&self.keys, &row)
    }

    /// Withdraws a publication: it issues no new licence, and existing
    /// licences stay served (record 0015).
    ///
    /// The publication row is locked as Issue locks it. `withdrawn_at` is set
    /// once: withdrawing again keeps the first time. Returns the publication
    /// as it is after; a row that cannot be read is not withdrawn.
    ///
    /// # Errors
    ///
    /// [`StoreError::PublicationNotFound`] when no publication has the id;
    /// [`StoreError::CorruptValue`], [`StoreError::InvalidText`],
    /// [`StoreError::TooLong`] and [`StoreError::Database`] as for
    /// [`Store::publication`].
    pub async fn withdraw_publication(
        &self,
        id: &str,
        now: Timestamp,
    ) -> Result<PublicationRecord, StoreError> {
        check_text(id, "publication_id", SHORT_TEXT)?;
        let mut tx = self.pool.begin_write().await?;
        let Some(mut row) = lock_publication(&mut tx, id).await? else {
            drop(tx);
            return Err(StoreError::PublicationNotFound);
        };
        if !is_withdrawn(&row) {
            let at = time_to_i64(now);
            on_tx!(&mut tx, |conn| sqlx::query(WITHDRAW)
                .bind(at)
                .bind(id)
                .execute(&mut *conn)
                .await
                .map(|_| ()))?;
            row.withdrawn_at = Some(at);
        }
        let record = to_record(row)?;
        tx.commit().await?;
        Ok(record)
    }

    async fn publication_row(
        &self,
        sql: &'static str,
        value: &str,
    ) -> Result<Option<PublicationRow>, StoreError> {
        Ok(on_pool!(&self.pool, |executor| sqlx::query_as::<
            _,
            PublicationRow,
        >(sql)
        .bind(value)
        .fetch_optional(executor)
        .await)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_uuid_version_4() {
        let id = new_id().unwrap();
        assert_eq!(id.len(), 36);
        let groups: Vec<&str> = id.split('-').collect();
        assert_eq!(
            groups.iter().map(|g| g.len()).collect::<Vec<_>>(),
            [8, 4, 4, 4, 12]
        );
        assert!(groups[2].starts_with('4'));
        assert!(groups[3].starts_with(['8', '9', 'a', 'b']));
        assert!(
            id.chars()
                .all(|c| c == '-' || matches!(c, '0'..='9' | 'a'..='f'))
        );
        assert_ne!(new_id().unwrap(), id);
    }

    #[test]
    fn content_key_associated_data() {
        assert_eq!(content_key_ad("p-1"), b"lcp-store content-key v1\0p-1");
    }

    fn keys() -> SealingKeys {
        let kek =
            lcp_crypto::seal::KeyEncryptionKey::new(KeyId::new("k-1").unwrap(), [9; 32]).unwrap();
        SealingKeys::new(kek, vec![]).unwrap()
    }

    fn row(keys: &SealingKeys, content_key: &[u8]) -> PublicationRow {
        let sealed = keys.seal(content_key, &content_key_ad("p-1")).unwrap();
        PublicationRow {
            id: "p-1".to_owned(),
            reference: None,
            kind: "epub".to_owned(),
            title: None,
            media_type: "application/epub+zip".to_owned(),
            file_key: "f".to_owned(),
            size: 1,
            sha256: vec![0; 32],
            content_key_kek_id: sealed.key_id.as_str().to_owned(),
            content_key_nonce: sealed.nonce.to_vec(),
            content_key_sealed: sealed.ciphertext,
            created_at: 0,
            withdrawn_at: None,
        }
    }

    fn corrupt_column(result: Result<ContentKey, StoreError>) -> &'static str {
        match result {
            Err(StoreError::CorruptValue { column }) => column,
            other => panic!("not corrupt: {:?}", other.map(|_| ())),
        }
    }

    #[test]
    fn content_key_rows_that_cannot_be_read() {
        let keys = keys();
        assert!(open_content_key(&keys, &row(&keys, &[7; 32])).is_ok());

        let mut bad_id = row(&keys, &[7; 32]);
        bad_id.content_key_kek_id = "no spaces".to_owned();
        assert_eq!(
            corrupt_column(open_content_key(&keys, &bad_id)),
            "publications.content_key_kek_id"
        );

        let mut short_nonce = row(&keys, &[7; 32]);
        short_nonce.content_key_nonce.pop();
        assert_eq!(
            corrupt_column(open_content_key(&keys, &short_nonce)),
            "publications.content_key_nonce"
        );

        for length in [0, 16, 31, 33] {
            assert_eq!(
                corrupt_column(open_content_key(&keys, &row(&keys, &vec![7; length]))),
                "publications.content_key_sealed",
                "{length}"
            );
        }
    }

    #[test]
    fn the_link_must_match_the_row() {
        let keys = keys();
        let row = row(&keys, &[7; 32]);
        let link = PublicationLink {
            href: "https://p.example/p-1.epub".to_owned(),
            media_type: "application/epub+zip".to_owned(),
            title: None,
            length: 1,
            sha256: [0; 32],
        };
        assert!(link_matches(&row, &link));
        let changes: [fn(&mut PublicationLink); 4] = [
            |l| l.media_type = "application/pdf".to_owned(),
            |l| l.length = 2,
            |l| l.length = u64::MAX,
            |l| l.sha256[31] = 1,
        ];
        for change in changes {
            let mut other = link.clone();
            change(&mut other);
            assert!(!link_matches(&row, &other));
        }
    }
}

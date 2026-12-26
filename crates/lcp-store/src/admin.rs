//! Lists, key rotation, key usage and readiness.
//!
//! The lists page by id in ascending order. The licence list filters on the
//! derived status, `expired` included: a stored `ready` or `active` licence
//! whose `rights.end` has passed (records 0014 and 0021). Re-sealing opens
//! the values sealed under a retired key-encryption key and seals them again
//! under the current one with the same associated data (records 0012 and
//! 0022), locking the licence rows in ascending id order (record 0023).
//! Every filter is bound as a parameter of one constant statement.

use std::collections::BTreeMap;
use std::fmt;

use lcp_license::record::{LicenseId, LicenseRecord};
use lcp_protocol::status::Status;
use lcp_protocol::timestamp::Timestamp;

use crate::engine::{SHORT_TEXT, Tx, by_engine, check_text, on_pool, on_tx, time_to_i64, to_u64};
use crate::error::StoreError;
use crate::license;
use crate::publication::{self, PublicationRecord, PublicationRow, publication_columns};
use crate::store::Store;

/// The most entries of one page, and the largest re-sealing batch.
pub const MAX_PAGE: u32 = 500;

/// One page of a list: the entries whose id comes after `after`, in
/// ascending id order, at most `limit` of them.
///
/// The next page starts after the last id of this one. `Debug` shows whether
/// `after` is set, not its value.
#[derive(Clone, PartialEq, Eq)]
pub struct Page {
    /// The id the page starts after; `None` for the first page.
    pub after: Option<String>,
    /// The most entries of the page, 1 to [`MAX_PAGE`].
    pub limit: u32,
}

impl fmt::Debug for Page {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Page")
            .field("after", &self.after.is_some())
            .field("limit", &self.limit)
            .finish()
    }
}

/// Which licences [`Store::list_licenses`] lists: those that match every
/// filter set.
///
/// `Debug` shows which of `user_id` and `publication_id` are set, and the
/// status.
#[derive(Clone, Default, PartialEq, Eq)]
pub struct LicenseFilter {
    /// The licence's `user.id`.
    pub user_id: Option<String>,
    /// The id of the licence's publication.
    pub publication_id: Option<String>,
    /// The licence's status at the time of the list, `expired` derived.
    pub status: Option<Status>,
}

impl fmt::Debug for LicenseFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LicenseFilter")
            .field("user_id", &self.user_id.is_some())
            .field("publication_id", &self.publication_id.is_some())
            .field("status", &self.status)
            .finish()
    }
}

/// What one call of [`Store::reseal`] did, and what is left.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ResealReport {
    /// Publications whose Content Key was sealed again.
    pub publications: u64,
    /// `license_material` rows sealed again.
    pub materials: u64,
    /// Values still sealed under a key other than the current one.
    pub remaining: u64,
}

/// How many stored values one key ID seals. Key IDs are not secret.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeyUsage {
    /// The key ID.
    pub key_id: String,
    /// Publications whose Content Key it seals.
    pub publications: u64,
    /// `license_material` rows it seals.
    pub materials: u64,
}

macro_rules! license_filter {
    ($user:literal, $publication:literal, $after:literal, $status:literal, $now:literal) => {
        concat!(
            "SELECT id FROM licenses WHERE (",
            $user,
            " IS NULL OR user_id = ",
            $user,
            ") AND (",
            $publication,
            " IS NULL OR publication_id = ",
            $publication,
            ") AND (",
            $after,
            " IS NULL OR id > ",
            $after,
            ") AND (",
            $status,
            " IS NULL OR (",
            $status,
            " = 'expired' AND status IN ('ready', 'active') AND rights_end IS NOT NULL \
             AND rights_end <= ",
            $now,
            ") OR (",
            $status,
            " IN ('ready', 'active') AND status = ",
            $status,
            " AND (rights_end IS NULL OR rights_end > ",
            $now,
            ")) OR (",
            $status,
            " IN ('returned', 'cancelled', 'revoked') AND status = ",
            $status,
            ")) ORDER BY id LIMIT $4"
        )
    };
}

const LIST_LICENSES_POSTGRES: &str =
    license_filter!("$1::text", "$2::text", "$3::text", "$5::text", "$6::bigint");
const LIST_LICENSES_SQLITE: &str = license_filter!("$1", "$2", "$3", "$5", "$6");
const LIST_PUBLICATIONS_POSTGRES: &str = concat!(
    "SELECT ",
    publication_columns!(),
    " FROM publications WHERE ($1::text IS NULL OR id > $1::text) ORDER BY id LIMIT $2"
);
const LIST_PUBLICATIONS_SQLITE: &str = concat!(
    "SELECT ",
    publication_columns!(),
    " FROM publications WHERE ($1 IS NULL OR id > $1) ORDER BY id LIMIT $2"
);

macro_rules! publications_to_reseal {
    ($lock:literal) => {
        concat!(
            "SELECT ",
            publication_columns!(),
            " FROM publications WHERE content_key_kek_id <> $1 ORDER BY id LIMIT $2",
            $lock
        )
    };
}

macro_rules! licenses_to_reseal {
    ($lock:literal) => {
        concat!(
            "SELECT id FROM licenses WHERE id IN \
             (SELECT license_id FROM license_material WHERE kek_id <> $1) \
             ORDER BY id LIMIT $2",
            $lock
        )
    };
}

const PUBLICATIONS_TO_RESEAL_POSTGRES: &str = publications_to_reseal!(" FOR UPDATE");
const PUBLICATIONS_TO_RESEAL_SQLITE: &str = publications_to_reseal!("");
const LICENSES_TO_RESEAL_POSTGRES: &str = licenses_to_reseal!(" FOR UPDATE");
const LICENSES_TO_RESEAL_SQLITE: &str = licenses_to_reseal!("");
const RESEAL_PUBLICATION: &str = "UPDATE publications SET content_key_kek_id = $1, \
    content_key_nonce = $2, content_key_sealed = $3 WHERE id = $4";
const REMAINING: &str = "SELECT (SELECT count(*) FROM publications WHERE content_key_kek_id <> $1) \
    + (SELECT count(*) FROM license_material WHERE kek_id <> $1)";
const PUBLICATION_KEYS: &str = "SELECT content_key_kek_id, count(*) FROM publications \
    GROUP BY content_key_kek_id";
const MATERIAL_KEYS: &str = "SELECT kek_id, count(*) FROM license_material GROUP BY kek_id";

fn check_page(page: &Page) -> Result<i64, StoreError> {
    if !(1..=MAX_PAGE).contains(&page.limit) {
        return Err(StoreError::ValueOutOfRange { field: "limit" });
    }
    if let Some(after) = &page.after {
        check_text(after, "after", SHORT_TEXT)?;
    }
    Ok(i64::from(page.limit))
}

fn parse_license_id(id: &str) -> Result<LicenseId, StoreError> {
    LicenseId::parse(id).map_err(|_| StoreError::CorruptValue {
        column: "licenses.id",
    })
}

async fn reseal_publications(
    store: &Store,
    tx: &mut Tx,
    current: &str,
    batch: i64,
) -> Result<u64, StoreError> {
    let sql = by_engine(
        tx.engine(),
        PUBLICATIONS_TO_RESEAL_POSTGRES,
        PUBLICATIONS_TO_RESEAL_SQLITE,
    );
    let rows = on_tx!(tx, |conn| sqlx::query_as::<_, PublicationRow>(sql)
        .bind(current)
        .bind(batch)
        .fetch_all(&mut *conn)
        .await)?;
    let mut resealed = 0;
    for row in &rows {
        let content_key = publication::open_content_key(&store.keys, row)?;
        let ad = publication::content_key_ad(&row.id);
        let sealed = store.keys.seal(content_key.expose_secret(), &ad)?;
        on_tx!(tx, |conn| sqlx::query(RESEAL_PUBLICATION)
            .bind(sealed.key_id.as_str())
            .bind(sealed.nonce.to_vec())
            .bind(sealed.ciphertext.as_slice())
            .bind(row.id.as_str())
            .execute(&mut *conn)
            .await
            .map(|_| ()))?;
        let stored = on_tx!(tx, |conn| sqlx::query_as::<_, PublicationRow>(
            publication::BY_ID
        )
        .bind(row.id.as_str())
        .fetch_optional(&mut *conn)
        .await)?
        .ok_or(StoreError::ConcurrentUpdate)?;
        let reopened = publication::open_content_key(&store.keys, &stored)?;
        if stored.content_key_kek_id != store.keys.current_id().as_str()
            || reopened.expose_secret() != content_key.expose_secret()
        {
            return Err(StoreError::CorruptValue {
                column: "publications.content_key_sealed",
            });
        }
        resealed += 1;
    }
    Ok(resealed)
}

async fn reseal_materials(
    store: &Store,
    tx: &mut Tx,
    current: &str,
    batch: i64,
) -> Result<u64, StoreError> {
    let sql = by_engine(
        tx.engine(),
        LICENSES_TO_RESEAL_POSTGRES,
        LICENSES_TO_RESEAL_SQLITE,
    );
    let ids: Vec<String> = on_tx!(tx, |conn| sqlx::query_scalar(sql)
        .bind(current)
        .bind(batch)
        .fetch_all(&mut *conn)
        .await)?;
    let mut resealed = 0;
    for id in &ids {
        let id = parse_license_id(id)?;
        let record = load(store, tx, &id).await?;
        license::replace_materials(tx, &store.keys, &record).await?;
        if load(store, tx, &id).await? != record {
            return Err(StoreError::CorruptValue {
                column: "license_material.sealed",
            });
        }
        resealed += u64::try_from(record.materials.len())
            .map_err(|_| StoreError::ValueOutOfRange { field: "materials" })?;
    }
    Ok(resealed)
}

async fn load(store: &Store, tx: &mut Tx, id: &LicenseId) -> Result<LicenseRecord, StoreError> {
    license::load_license(tx, &store.keys, id, false)
        .await?
        .map(|stored| stored.record)
        .ok_or(StoreError::ConcurrentUpdate)
}

impl Store {
    /// One page of the licences that match `filter`, in ascending id order
    /// (`GET /admin/v1/licenses`).
    ///
    /// A `status` filter compares the status at `now`: `expired` lists the
    /// stored `ready` and `active` licences whose `rights.end` is not after
    /// `now`, and `ready` and `active` leave them out, as
    /// [`lifecycle::status_at`](lcp_license::lifecycle::status_at) derives
    /// it (records 0014 and 0021). The page is read in one read transaction.
    ///
    /// # Errors
    ///
    /// [`StoreError::ValueOutOfRange`] for a `limit` outside 1 to
    /// [`MAX_PAGE`]; [`StoreError::InvalidText`] or [`StoreError::TooLong`]
    /// for a `user_id`, `publication_id` or `after` refused before any SQL;
    /// [`StoreError::UnknownKeyId`], [`StoreError::SealedValueDoesNotOpen`]
    /// and [`StoreError::CorruptValue`] for stored values that cannot be
    /// read; [`StoreError::Database`] when the database fails.
    pub async fn list_licenses(
        &self,
        filter: &LicenseFilter,
        page: &Page,
        now: Timestamp,
    ) -> Result<Vec<LicenseRecord>, StoreError> {
        let limit = check_page(page)?;
        if let Some(user_id) = &filter.user_id {
            check_text(user_id, "user_id", SHORT_TEXT)?;
        }
        if let Some(publication_id) = &filter.publication_id {
            check_text(publication_id, "publication_id", SHORT_TEXT)?;
        }
        let status = filter.status.map(Status::as_str);
        let mut tx = self.pool.begin_read().await?;
        let sql = by_engine(tx.engine(), LIST_LICENSES_POSTGRES, LIST_LICENSES_SQLITE);
        let ids: Vec<String> = on_tx!(&mut tx, |conn| sqlx::query_scalar(sql)
            .bind(filter.user_id.as_deref())
            .bind(filter.publication_id.as_deref())
            .bind(page.after.as_deref())
            .bind(limit)
            .bind(status)
            .bind(time_to_i64(now))
            .fetch_all(&mut *conn)
            .await)?;
        let mut records = Vec::with_capacity(ids.len());
        for id in &ids {
            let id = parse_license_id(id)?;
            if let Some(stored) = license::load_license(&mut tx, &self.keys, &id, false).await? {
                records.push(stored.record);
            }
        }
        tx.commit().await?;
        Ok(records)
    }

    /// One page of the publications, withdrawn ones included, in ascending
    /// id order (`GET /admin/v1/publications`), read in one statement. No
    /// record holds a Content Key.
    ///
    /// # Errors
    ///
    /// [`StoreError::ValueOutOfRange`] for a `limit` outside 1 to
    /// [`MAX_PAGE`]; [`StoreError::InvalidText`] or [`StoreError::TooLong`]
    /// for an `after` refused before any SQL; [`StoreError::CorruptValue`]
    /// for a row that cannot be read; [`StoreError::Database`] when the
    /// database fails.
    pub async fn list_publications(
        &self,
        page: &Page,
    ) -> Result<Vec<PublicationRecord>, StoreError> {
        let limit = check_page(page)?;
        let sql = by_engine(
            self.engine(),
            LIST_PUBLICATIONS_POSTGRES,
            LIST_PUBLICATIONS_SQLITE,
        );
        let rows = on_pool!(&self.pool, |executor| sqlx::query_as::<_, PublicationRow>(
            sql
        )
        .bind(page.after.as_deref())
        .bind(limit)
        .fetch_all(executor)
        .await)?;
        rows.into_iter().map(publication::to_record).collect()
    }

    /// Seals again, under the current key-encryption key, up to `batch`
    /// publications' Content Keys and the material of up to `batch` licences
    /// that are sealed under another key, in one write transaction.
    ///
    /// Each value is opened with the key its row names and sealed again with
    /// the same associated data (record 0022), then read back from the
    /// database and opened again before the transaction commits; the publication rows and then the licence rows
    /// are locked in ascending id order (record 0023). No licence field
    /// changes and `version` stays: the licence renders the same bytes. The
    /// operator command calls it until [`ResealReport::remaining`] is 0; a
    /// retired key ID may then be removed from the settings, as nothing
    /// refers to it (record 0012, Keys at rest).
    ///
    /// # Errors
    ///
    /// [`StoreError::ValueOutOfRange`] for a `batch` outside 1 to
    /// [`MAX_PAGE`]; [`StoreError::UnknownKeyId`] when a value names a key ID
    /// the store does not hold; [`StoreError::SealedValueDoesNotOpen`] and
    /// [`StoreError::CorruptValue`] for stored values that cannot be read;
    /// [`StoreError::ConcurrentUpdate`] should a locked licence disappear;
    /// [`StoreError::Crypto`] when sealing fails; [`StoreError::Database`]
    /// when the database fails. On any error nothing is written.
    pub async fn reseal(&self, batch: u32) -> Result<ResealReport, StoreError> {
        if !(1..=MAX_PAGE).contains(&batch) {
            return Err(StoreError::ValueOutOfRange { field: "batch" });
        }
        let batch = i64::from(batch);
        let current = self.keys.current_id().as_str().to_owned();
        let mut tx = self.pool.begin_write().await?;
        let publications = reseal_publications(self, &mut tx, &current, batch).await?;
        let materials = reseal_materials(self, &mut tx, &current, batch).await?;
        let remaining: i64 = on_tx!(&mut tx, |conn| sqlx::query_scalar(REMAINING)
            .bind(current.as_str())
            .fetch_one(&mut *conn)
            .await)?;
        tx.commit().await?;
        Ok(ResealReport {
            publications,
            materials,
            remaining: to_u64(remaining, "remaining")?,
        })
    }

    /// How many publications and `license_material` rows each key ID seals,
    /// ordered by key ID, read in one read transaction.
    ///
    /// # Errors
    ///
    /// [`StoreError::CorruptValue`] for a count that cannot be one;
    /// [`StoreError::Database`] when the database fails.
    pub async fn key_usage(&self) -> Result<Vec<KeyUsage>, StoreError> {
        let mut tx = self.pool.begin_read().await?;
        let publications: Vec<(String, i64)> =
            on_tx!(&mut tx, |conn| sqlx::query_as(PUBLICATION_KEYS)
                .fetch_all(&mut *conn)
                .await)?;
        let materials: Vec<(String, i64)> = on_tx!(&mut tx, |conn| sqlx::query_as(MATERIAL_KEYS)
            .fetch_all(&mut *conn)
            .await)?;
        tx.commit().await?;
        let mut usage: BTreeMap<String, (u64, u64)> = BTreeMap::new();
        for (key_id, count) in publications {
            usage.entry(key_id).or_default().0 = to_u64(count, "publications.content_key_kek_id")?;
        }
        for (key_id, count) in materials {
            usage.entry(key_id).or_default().1 = to_u64(count, "license_material.kek_id")?;
        }
        Ok(usage
            .into_iter()
            .map(|(key_id, (publications, materials))| KeyUsage {
                key_id,
                publications,
                materials,
            })
            .collect())
    }

    /// Checks that the database answers, for the readiness route
    /// (`GET /ready`).
    ///
    /// # Errors
    ///
    /// [`StoreError::Database`] when the database does not answer or the
    /// store is closed.
    pub async fn ping(&self) -> Result<(), StoreError> {
        on_pool!(&self.pool, |executor| sqlx::query("SELECT 1")
            .execute(executor)
            .await
            .map(|_| ()))?;
        Ok(())
    }
}

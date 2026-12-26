//! Purge of device data and erasure of a user (records 0015 and 0023).
//!
//! [`Store::purge_device_data`] deletes the devices and events of every
//! licence that ended at least the retention period ago, and
//! [`Store::erase_user`] deletes a user's devices and events and clears the
//! user fields of every licence of the user. Each is one write transaction
//! that locks the licence rows it changes in ascending id order; on SQLite
//! each ends with a WAL checkpoint, so that with `secure_delete` the deleted
//! values leave the database files.

use lcp_license::lifecycle::license_updated;
use lcp_license::record::{LicenseId, LicenseRecord, UserRecord};
use lcp_protocol::timestamp::Timestamp;
use time::Duration;

use crate::engine::{SHORT_TEXT, Tx, by_engine, check_text, on_tx, time_to_i64};
use crate::error::StoreError;
use crate::license;
use crate::store::Store;

/// What [`Store::purge_device_data`] removed: the licences that lost a row,
/// and the `devices` and `events` rows deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct PurgeReport {
    /// Licences whose devices or events were deleted.
    pub licences: u64,
    /// `devices` rows deleted.
    pub devices: u64,
    /// `events` rows deleted.
    pub events: u64,
    /// Whether the deleted values may still be in the SQLite WAL file: the
    /// checkpoint after the commit failed or could not truncate it, as when a
    /// reader holds an older snapshot. The deletion is committed either way;
    /// the next purge, erasure or checkpoint removes them. Always false on
    /// PostgreSQL.
    pub wal_pending: bool,
}

/// What [`Store::erase_user`] changed: the user's licences, all of which lost
/// their user fields, and the `devices` and `events` rows deleted.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ErasureReport {
    /// Licences whose `user.id` was the erased user's: each lost `user.id`,
    /// `user.email` and `user.name`.
    pub licences: u64,
    /// `devices` rows deleted.
    pub devices: u64,
    /// `events` rows deleted.
    pub events: u64,
    /// Whether the deleted values may still be in the SQLite WAL file, as for
    /// [`PurgeReport::wal_pending`].
    pub wal_pending: bool,
}

macro_rules! ended_with_rows {
    ($lock:literal) => {
        concat!(
            "SELECT id, version FROM licenses WHERE \
             ((status IN ('returned', 'revoked', 'cancelled') \
             AND COALESCE(ended_at, status_updated) <= $1) \
             OR (status IN ('ready', 'active') AND rights_end IS NOT NULL AND rights_end <= $1)) \
             AND (EXISTS (SELECT 1 FROM devices WHERE devices.license_id = licenses.id) \
             OR EXISTS (SELECT 1 FROM events WHERE events.license_id = licenses.id)) \
             ORDER BY id",
            $lock
        )
    };
}

const ENDED_SQLITE: &str = ended_with_rows!("");
const ENDED_POSTGRES: &str = ended_with_rows!(" FOR UPDATE");
const OF_USER_SQLITE: &str = "SELECT id FROM licenses WHERE user_id = $1 ORDER BY id";
const OF_USER_POSTGRES: &str = "SELECT id FROM licenses WHERE user_id = $1 ORDER BY id FOR UPDATE";
const DELETE_DEVICES: &str = "DELETE FROM devices WHERE license_id = $1";
const DELETE_EVENTS: &str = "DELETE FROM events WHERE license_id = $1";
const MOVE_STATUS: &str = "UPDATE licenses SET status_updated = CASE \
    WHEN status_updated < $1 THEN $1 \
    WHEN status_updated < $2 THEN status_updated + 1 \
    ELSE status_updated END, version = version + 1 WHERE id = $3 AND version = $4";

const LAST_SECOND: i64 = 253_402_300_799;

fn moved(previous: Timestamp, now: Timestamp) -> Timestamp {
    let next = previous
        .as_datetime()
        .checked_add(Duration::SECOND)
        .and_then(|t| Timestamp::from_datetime(t).ok())
        .unwrap_or(previous);
    now.max(next)
}

fn cutoff(retention: Duration, now: Timestamp) -> Result<i64, StoreError> {
    let out_of_range = StoreError::ValueOutOfRange { field: "retention" };
    if retention.is_negative() || retention.subsec_nanoseconds() != 0 {
        return Err(out_of_range);
    }
    time_to_i64(now)
        .checked_sub(retention.whole_seconds())
        .ok_or(out_of_range)
}

fn parse_id(id: &str) -> Result<LicenseId, StoreError> {
    LicenseId::parse(id).map_err(|_| StoreError::CorruptValue {
        column: "licenses.id",
    })
}

async fn delete_rows(tx: &mut Tx, sql: &'static str, id: &str) -> Result<u64, StoreError> {
    let deleted = on_tx!(tx, |conn| sqlx::query(sql)
        .bind(id)
        .execute(&mut *conn)
        .await
        .map(|r| r.rows_affected()))?;
    Ok(deleted)
}

fn without_user(record: &LicenseRecord, now: Timestamp) -> LicenseRecord {
    let mut next = record.clone();
    next.user = UserRecord::default();
    for material in &mut next.materials {
        material.email = None;
        material.name = None;
    }
    next.updated = Some(moved(license_updated(record), now));
    next.status_updated = moved(record.status_updated, now);
    next.version = record.version.saturating_add(1);
    next
}

impl Store {
    /// Deletes the devices and events of every licence that ended at least
    /// `retention` before `now` (record 0015, Device data; record 0023).
    ///
    /// A licence ended when it became `returned`, `revoked` or `cancelled`, or
    /// at its `rights.end` once it expired, as
    /// [`lifecycle::ended_at`](lcp_license::lifecycle::ended_at) says; it is
    /// purged when that end plus `retention` is not after `now`. Only the
    /// licences that still have a device or an event are selected and
    /// locked, so a licence already purged is not walked again. Licences,
    /// their material and their user fields stay. Each licence that lost a
    /// row moves `updated.status` strictly forward and raises `version`, as
    /// its Status Document changed (record 0021, Time). A purchase that was
    /// never revoked never ends, so its device data stays.
    ///
    /// The SQLite checkpoint that follows the commit never fails the call: a
    /// WAL it could not truncate is [`PurgeReport::wal_pending`].
    ///
    /// # Errors
    ///
    /// [`StoreError::ValueOutOfRange`] for a negative `retention` or one with
    /// a fraction of a second; [`StoreError::ConcurrentUpdate`] should a
    /// licence change under its lock; [`StoreError::Database`] when the
    /// database fails, with [`DatabaseFailure::Timeout`] for a lock not
    /// obtained within the lock timeout.
    ///
    /// [`DatabaseFailure::Timeout`]: crate::error::DatabaseFailure::Timeout
    pub async fn purge_device_data(
        &self,
        retention: Duration,
        now: Timestamp,
    ) -> Result<PurgeReport, StoreError> {
        let cutoff = cutoff(retention, now)?;
        let mut tx = self.pool.begin_write().await?;
        let sql = by_engine(tx.engine(), ENDED_POSTGRES, ENDED_SQLITE);
        let rows: Vec<(String, i64)> = on_tx!(&mut tx, |conn| sqlx::query_as(sql)
            .bind(cutoff)
            .fetch_all(&mut *conn)
            .await)?;
        let mut report = PurgeReport::default();
        for (id, version) in &rows {
            let devices = delete_rows(&mut tx, DELETE_DEVICES, id).await?;
            let events = delete_rows(&mut tx, DELETE_EVENTS, id).await?;
            if devices == 0 && events == 0 {
                continue;
            }
            let changed = on_tx!(&mut tx, |conn| sqlx::query(MOVE_STATUS)
                .bind(time_to_i64(now))
                .bind(LAST_SECOND)
                .bind(id.as_str())
                .bind(*version)
                .execute(&mut *conn)
                .await
                .map(|r| r.rows_affected()))?;
            if changed != 1 {
                return Err(StoreError::ConcurrentUpdate);
            }
            report.licences += 1;
            report.devices += devices;
            report.events += events;
        }
        tx.commit().await?;
        report.wal_pending = self.pool.checkpoint_pending().await;
        Ok(report)
    }

    /// Erases the data of the user whose `user.id` is `user_id` (record 0015;
    /// record 0023).
    ///
    /// For each of the user's licences, ended or running, it deletes the
    /// devices and events, clears `user.id`, `user.email` and `user.name`,
    /// values in clear and encrypted ones, seals the material again without
    /// the encrypted user fields, and moves `updated` strictly forward, so a
    /// client sees a new licence (LSD §3.2). LCP §3.7 makes `user` optional,
    /// so the licence still opens with the user's passphrase. Each licence
    /// also moves `updated.status` strictly forward and raises `version`
    /// (record 0021, Time). A licence that has no `user.id` is not found by
    /// it. `reference` and `text_hint` stay: they are the operator's.
    ///
    /// The SQLite checkpoint that follows the commit never fails the call: a
    /// WAL it could not truncate is [`ErasureReport::wal_pending`].
    ///
    /// # Errors
    ///
    /// [`StoreError::InvalidText`] or [`StoreError::TooLong`] for a `user_id`
    /// refused before any SQL; [`StoreError::ConcurrentUpdate`] should the
    /// licence change under its lock; [`StoreError::UnknownKeyId`],
    /// [`StoreError::SealedValueDoesNotOpen`] and
    /// [`StoreError::CorruptValue`] for stored values that cannot be read;
    /// [`StoreError::Crypto`] when sealing fails; [`StoreError::Database`]
    /// when the database fails, with
    /// [`DatabaseFailure::Timeout`](crate::error::DatabaseFailure::Timeout)
    /// for a lock not obtained within the lock timeout.
    pub async fn erase_user(
        &self,
        user_id: &str,
        now: Timestamp,
    ) -> Result<ErasureReport, StoreError> {
        check_text(user_id, "user_id", SHORT_TEXT)?;
        let mut tx = self.pool.begin_write().await?;
        let sql = by_engine(tx.engine(), OF_USER_POSTGRES, OF_USER_SQLITE);
        let ids: Vec<String> = on_tx!(&mut tx, |conn| sqlx::query_scalar(sql)
            .bind(user_id)
            .fetch_all(&mut *conn)
            .await)?;
        let mut report = ErasureReport::default();
        for id in &ids {
            let license_id = parse_id(id)?;
            report.devices += delete_rows(&mut tx, DELETE_DEVICES, id).await?;
            report.events += delete_rows(&mut tx, DELETE_EVENTS, id).await?;
            let Some(stored) =
                license::load_license(&mut tx, &self.keys, &license_id, false).await?
            else {
                return Err(StoreError::ConcurrentUpdate);
            };
            let next = without_user(&stored.record, now);
            license::update_license(&mut tx, &next, stored.record.version).await?;
            license::replace_materials(&mut tx, &self.keys, &next).await?;
            report.licences += 1;
        }
        tx.commit().await?;
        report.wal_pending = self.pool.checkpoint_pending().await;
        Ok(report)
    }
}

#[cfg(test)]
mod tests {
    use time::OffsetDateTime;

    use super::*;

    fn at(seconds: i64) -> Timestamp {
        Timestamp::from_datetime(OffsetDateTime::from_unix_timestamp(seconds).unwrap()).unwrap()
    }

    #[test]
    fn timestamps_move_strictly_forward() {
        assert_eq!(moved(at(100), at(200)), at(200));
        assert_eq!(moved(at(200), at(200)), at(201));
        assert_eq!(moved(at(300), at(200)), at(301));
        assert_eq!(moved(at(LAST_SECOND), at(200)), at(LAST_SECOND));
    }

    #[test]
    fn retention_periods() {
        let now = at(1_000_000);
        assert_eq!(cutoff(Duration::ZERO, now).unwrap(), 1_000_000);
        assert_eq!(cutoff(Duration::days(1), now).unwrap(), 913_600);
        for bad in [Duration::seconds(-1), Duration::milliseconds(1500)] {
            assert!(matches!(
                cutoff(bad, now),
                Err(StoreError::ValueOutOfRange { field: "retention" })
            ));
        }
    }
}

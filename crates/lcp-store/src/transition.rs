//! The lifecycle transitions of a stored licence: register, renew and return,
//! which a reading app asks for (LSD §3.3 to §3.5), and revoke and cancel,
//! which the provider takes (LSD §2.3).
//!
//! Each transition is one write transaction (record 0014, Concurrency): it
//! locks the licence row (`SELECT … FOR UPDATE` on PostgreSQL, `BEGIN
//! IMMEDIATE` on SQLite), reads what the decision needs, among it the device
//! count, which is counted in the database so that the cap holds across
//! instances (record 0015), calls the pure function of
//! [`lcp_license::transition`] with the current time, writes the row with the
//! new `version` and inserts the device and the event (architecture proposal,
//! Transaction boundaries). The store takes no decision of its own.

use std::fmt;

use lcp_license::lifecycle::{
    Client, ClientValue, Device, LicenseEvent, Policy, Refusal, Registrations, Transition,
};
use lcp_license::record::{LicenseId, LicenseRecord};
use lcp_license::transition::{self, RenewRequest};
use lcp_protocol::status::EventType;
use lcp_protocol::timestamp::Timestamp;

use crate::engine::{Tx, on_tx, time_from_i64, time_to_i64};
use crate::error::StoreError;
use crate::license;
use crate::store::Store;

/// A licence as one transaction saw it: what rendering needs (`record`), what
/// the Status Document lists (`events`, oldest first) and what the admin status
/// view shows (`devices`, in the order they first registered).
///
/// `Debug` shows the record's own `Debug`, which leaves out the licence id and
/// the user, and only the number of events and of devices.
#[derive(Clone, PartialEq, Eq)]
pub struct LicenseState {
    /// The licence.
    pub record: LicenseRecord,
    /// Its events, oldest first.
    pub events: Vec<LicenseEvent>,
    /// Its registered devices, by first registration.
    pub devices: Vec<Device>,
    /// The SHA-256 of the certificate that last signed it, when recorded.
    pub certificate_sha256: Option<[u8; 32]>,
}

impl fmt::Debug for LicenseState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LicenseState")
            .field("record", &self.record)
            .field("events", &self.events.len())
            .field("devices", &self.devices.len())
            .finish_non_exhaustive()
    }
}

const EVENTS: &str = "SELECT event_type, device_id, device_name, occurred_at FROM events \
    WHERE license_id = $1 ORDER BY id";
const DEVICES: &str = "SELECT device_id, device_name, first_registered FROM devices \
    WHERE license_id = $1 ORDER BY first_registered, device_id";
const DEVICE_COUNT: &str = "SELECT count(*) FROM devices WHERE license_id = $1";
const DEVICE_KNOWN: &str = "SELECT count(*) FROM devices WHERE license_id = $1 AND device_id = $2";
const INSERT_DEVICE: &str = "INSERT INTO devices (license_id, device_id, device_name, \
    first_registered) VALUES ($1, $2, $3, $4)";
const INSERT_EVENT: &str = "INSERT INTO events (license_id, event_type, device_id, device_name, \
    occurred_at) VALUES ($1, $2, $3, $4, $5)";

#[derive(sqlx::FromRow)]
struct EventRow {
    event_type: String,
    device_id: Option<String>,
    device_name: Option<String>,
    occurred_at: i64,
}

#[derive(sqlx::FromRow)]
struct DeviceRow {
    device_id: String,
    device_name: String,
    first_registered: i64,
}

fn event_type_from_name(name: &str) -> Result<EventType, StoreError> {
    match name {
        "register" => Ok(EventType::Register),
        "renew" => Ok(EventType::Renew),
        "return" => Ok(EventType::Return),
        "revoke" => Ok(EventType::Revoke),
        "cancel" => Ok(EventType::Cancel),
        _ => Err(StoreError::CorruptValue {
            column: "events.event_type",
        }),
    }
}

fn client_value(value: String, column: &'static str) -> Result<ClientValue, StoreError> {
    ClientValue::new(value).map_err(|_| StoreError::CorruptValue { column })
}

fn optional_client_value(
    value: Option<String>,
    column: &'static str,
) -> Result<Option<ClientValue>, StoreError> {
    value.map(|v| client_value(v, column)).transpose()
}

fn event_from_row(row: EventRow) -> Result<LicenseEvent, StoreError> {
    Ok(LicenseEvent {
        event_type: event_type_from_name(&row.event_type)?,
        timestamp: time_from_i64(row.occurred_at, "events.occurred_at")?,
        client: Client {
            id: optional_client_value(row.device_id, "events.device_id")?,
            name: optional_client_value(row.device_name, "events.device_name")?,
        },
    })
}

fn device_from_row(row: DeviceRow) -> Result<Device, StoreError> {
    Ok(Device {
        id: client_value(row.device_id, "devices.device_id")?,
        name: client_value(row.device_name, "devices.device_name")?,
        first_registered: time_from_i64(row.first_registered, "devices.first_registered")?,
    })
}

fn device_count(count: i64) -> Result<u32, StoreError> {
    if count < 0 {
        return Err(StoreError::CorruptValue {
            column: "devices.count",
        });
    }
    Ok(u32::try_from(count).unwrap_or(u32::MAX))
}

async fn events_of(tx: &mut Tx, id: &LicenseId) -> Result<Vec<LicenseEvent>, StoreError> {
    let rows = on_tx!(tx, |conn| sqlx::query_as::<_, EventRow>(EVENTS)
        .bind(id.as_str())
        .fetch_all(&mut *conn)
        .await)?;
    rows.into_iter().map(event_from_row).collect()
}

async fn devices_of(tx: &mut Tx, id: &LicenseId) -> Result<Vec<Device>, StoreError> {
    let rows = on_tx!(tx, |conn| sqlx::query_as::<_, DeviceRow>(DEVICES)
        .bind(id.as_str())
        .fetch_all(&mut *conn)
        .await)?;
    rows.into_iter().map(device_from_row).collect()
}

async fn registrations(
    tx: &mut Tx,
    id: &LicenseId,
    device_id: &ClientValue,
) -> Result<Registrations, StoreError> {
    let count: i64 = on_tx!(tx, |conn| sqlx::query_scalar(DEVICE_COUNT)
        .bind(id.as_str())
        .fetch_one(&mut *conn)
        .await)?;
    let known: i64 = on_tx!(tx, |conn| sqlx::query_scalar(DEVICE_KNOWN)
        .bind(id.as_str())
        .bind(device_id.as_str())
        .fetch_one(&mut *conn)
        .await)?;
    Ok(Registrations {
        count: device_count(count)?,
        known: known > 0,
    })
}

async fn insert_device(tx: &mut Tx, id: &LicenseId, device: &Device) -> Result<(), StoreError> {
    on_tx!(tx, |conn| sqlx::query(INSERT_DEVICE)
        .bind(id.as_str())
        .bind(device.id.as_str())
        .bind(device.name.as_str())
        .bind(time_to_i64(device.first_registered))
        .execute(&mut *conn)
        .await
        .map(|_| ()))?;
    Ok(())
}

async fn insert_event(tx: &mut Tx, id: &LicenseId, event: &LicenseEvent) -> Result<(), StoreError> {
    on_tx!(tx, |conn| sqlx::query(INSERT_EVENT)
        .bind(id.as_str())
        .bind(event.event_type.as_str())
        .bind(event.client.id.as_ref().map(ClientValue::as_str))
        .bind(event.client.name.as_ref().map(ClientValue::as_str))
        .bind(time_to_i64(event.timestamp))
        .execute(&mut *conn)
        .await
        .map(|_| ()))?;
    Ok(())
}

async fn write(tx: &mut Tx, transition: &Transition, old_version: u64) -> Result<(), StoreError> {
    let id = &transition.record.id;
    license::update_license(tx, &transition.record, old_version).await?;
    if let Some(device) = &transition.new_device {
        insert_device(tx, id, device).await?;
    }
    if let Some(event) = &transition.event {
        insert_event(tx, id, event).await?;
    }
    Ok(())
}

impl Store {
    async fn apply(
        &self,
        id: &LicenseId,
        device: Option<&ClientValue>,
        decide: impl FnOnce(&LicenseRecord, Registrations) -> Result<Transition, Refusal>,
    ) -> Result<LicenseState, StoreError> {
        let mut tx = self.pool.begin_write().await?;
        let Some(stored) = license::load_license(&mut tx, &self.keys, id, true).await? else {
            tx.rollback().await?;
            return Err(StoreError::LicenseNotFound);
        };
        let registrations = match device {
            Some(device_id) => registrations(&mut tx, id, device_id).await?,
            None => Registrations::default(),
        };
        let transition = match decide(&stored.record, registrations) {
            Ok(transition) => transition,
            Err(refusal) => {
                tx.rollback().await?;
                return Err(StoreError::Refused(refusal));
            }
        };
        if transition.changed {
            write(&mut tx, &transition, stored.record.version).await?;
        }
        let events = events_of(&mut tx, id).await?;
        let devices = devices_of(&mut tx, id).await?;
        tx.commit().await?;
        Ok(LicenseState {
            record: transition.record,
            events,
            devices,
            certificate_sha256: stored.certificate_sha256,
        })
    }

    /// The licence with this id, its events and its devices, read in one read
    /// transaction so that they are one state, if there is such a licence.
    ///
    /// It takes no lock: it serves the Status Document, the admin status view
    /// and the freshly rendered licence.
    ///
    /// # Errors
    ///
    /// [`StoreError::UnknownKeyId`], [`StoreError::SealedValueDoesNotOpen`]
    /// and [`StoreError::CorruptValue`] for stored values that cannot be read;
    /// [`StoreError::Database`] when the database fails.
    pub async fn license_state(&self, id: &LicenseId) -> Result<Option<LicenseState>, StoreError> {
        let mut tx = self.pool.begin_read().await?;
        let Some(stored) = license::load_license(&mut tx, &self.keys, id, false).await? else {
            tx.rollback().await?;
            return Ok(None);
        };
        let events = events_of(&mut tx, id).await?;
        let devices = devices_of(&mut tx, id).await?;
        tx.rollback().await?;
        Ok(Some(LicenseState {
            record: stored.record,
            events,
            devices,
            certificate_sha256: stored.certificate_sha256,
        }))
    }

    /// Registers the device `device_id`, called `device_name` (LSD §3.3), as
    /// [`transition::register`] decides with the devices counted under the
    /// licence's lock.
    ///
    /// A new device adds a `devices` row and a `register` event; a known one
    /// only moves `updated.status`. A refused transition writes nothing.
    ///
    /// # Errors
    ///
    /// [`StoreError::Refused`] with [`Refusal::Interaction`] carrying
    /// `registration` when the licence is not `ready` or `active` at `now` or
    /// the device is new and `policy.max_devices` are registered;
    /// [`StoreError::LicenseNotFound`], answered with
    /// [`Interaction::not_found`](lcp_license::lifecycle::Interaction::not_found)
    /// (record 0014); [`StoreError::CorruptValue`] and
    /// [`StoreError::Database`] as for [`Store::license_state`].
    pub async fn register(
        &self,
        id: &LicenseId,
        device_id: ClientValue,
        device_name: ClientValue,
        policy: Policy,
        now: Timestamp,
    ) -> Result<LicenseState, StoreError> {
        let registering = device_id.clone();
        self.apply(id, Some(&registering), move |record, registrations| {
            transition::register(record, device_id, device_name, registrations, policy, now)
        })
        .await
    }

    /// Renews a loan (LSD §3.5), as [`transition::renew`] decides, with a
    /// `renew` event. A refused transition writes nothing.
    ///
    /// # Errors
    ///
    /// [`StoreError::Refused`] with [`Refusal::Interaction`] carrying `renew`,
    /// `renew/date` or `server`, as [`transition::renew`] says;
    /// [`StoreError::LicenseNotFound`], answered with
    /// [`Interaction::not_found`](lcp_license::lifecycle::Interaction::not_found)
    /// on an interaction and 404 on the admin API (record 0014);
    /// [`StoreError::CorruptValue`] and [`StoreError::Database`] as for
    /// [`Store::license_state`].
    pub async fn renew(
        &self,
        id: &LicenseId,
        request: &RenewRequest,
        now: Timestamp,
    ) -> Result<LicenseState, StoreError> {
        self.apply(id, None, |record, _| {
            transition::renew(record, request, now)
        })
        .await
    }

    /// Returns a loan (LSD §3.4), as [`transition::return_license`] decides,
    /// with a `return` event holding what `client` sent. A refused transition
    /// writes nothing.
    ///
    /// # Errors
    ///
    /// [`StoreError::Refused`] with [`Refusal::Interaction`] carrying
    /// `return`, `return/already` or `return/expired`, as
    /// [`transition::return_license`] says; [`StoreError::LicenseNotFound`],
    /// answered with
    /// [`Interaction::not_found`](lcp_license::lifecycle::Interaction::not_found)
    /// (record 0014); [`StoreError::CorruptValue`] and
    /// [`StoreError::Database`] as for [`Store::license_state`].
    pub async fn return_license(
        &self,
        id: &LicenseId,
        client: Client,
        now: Timestamp,
    ) -> Result<LicenseState, StoreError> {
        self.apply(id, None, move |record, _| {
            transition::return_license(record, client, now)
        })
        .await
    }

    /// Revokes a licence at the provider's decision (LSD §2.3), as
    /// [`transition::revoke`] decides: a `revoke` or `cancel` event, or
    /// nothing written for a licence already `revoked`.
    ///
    /// # Errors
    ///
    /// [`StoreError::Refused`] with [`Refusal::Conflict`] (409) on an
    /// `expired`, `returned` or `cancelled` licence, which writes nothing;
    /// [`StoreError::LicenseNotFound`], answered with 404 on the admin API
    /// (record 0014); [`StoreError::CorruptValue`] and
    /// [`StoreError::Database`] as for [`Store::license_state`].
    pub async fn revoke(&self, id: &LicenseId, now: Timestamp) -> Result<LicenseState, StoreError> {
        self.apply(id, None, |record, _| transition::revoke(record, now))
            .await
    }

    /// Cancels a licence no device has registered (LSD §2.3), as
    /// [`transition::cancel`] decides, with a `cancel` event.
    ///
    /// # Errors
    ///
    /// [`StoreError::Refused`] with [`Refusal::Conflict`] (409) unless the
    /// licence is `ready`, which writes nothing;
    /// [`StoreError::LicenseNotFound`], answered with 404 on the admin API
    /// (record 0014); [`StoreError::CorruptValue`] and
    /// [`StoreError::Database`] as for [`Store::license_state`].
    pub async fn cancel(&self, id: &LicenseId, now: Timestamp) -> Result<LicenseState, StoreError> {
        self.apply(id, None, |record, _| transition::cancel(record, now))
            .await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn event_type_names() {
        for event_type in [
            EventType::Register,
            EventType::Renew,
            EventType::Return,
            EventType::Revoke,
            EventType::Cancel,
        ] {
            assert_eq!(
                event_type_from_name(event_type.as_str()).unwrap(),
                event_type
            );
        }
        for bad in ["", "Register", "expire", "renew "] {
            assert!(matches!(
                event_type_from_name(bad),
                Err(StoreError::CorruptValue {
                    column: "events.event_type"
                })
            ));
        }
    }

    #[test]
    fn device_counts() {
        assert_eq!(device_count(0).unwrap(), 0);
        assert_eq!(device_count(3).unwrap(), 3);
        assert_eq!(device_count(i64::MAX).unwrap(), u32::MAX);
        assert!(matches!(
            device_count(-1),
            Err(StoreError::CorruptValue {
                column: "devices.count"
            })
        ));
    }

    #[test]
    fn stored_client_values_are_checked() {
        assert!(client_value("device-1".to_owned(), "c").is_ok());
        for bad in [String::new(), "a\nb".to_owned(), "x".repeat(256)] {
            assert!(matches!(
                client_value(bad, "c"),
                Err(StoreError::CorruptValue { column: "c" })
            ));
        }
        let row = EventRow {
            event_type: "register".to_owned(),
            device_id: Some("\u{0}".to_owned()),
            device_name: None,
            occurred_at: 0,
        };
        assert!(matches!(
            event_from_row(row),
            Err(StoreError::CorruptValue {
                column: "events.device_id"
            })
        ));
        let row = DeviceRow {
            device_id: "d".to_owned(),
            device_name: "n".to_owned(),
            first_registered: i64::MAX,
        };
        assert!(matches!(
            device_from_row(row),
            Err(StoreError::CorruptValue {
                column: "devices.first_registered"
            })
        ));
    }
}

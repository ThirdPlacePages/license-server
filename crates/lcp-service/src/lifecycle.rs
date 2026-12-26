//! The licence lifecycle and maintenance: the Status Document, the
//! interactions of reading apps, the operator's transitions, purge, erasure
//! and key rotation (LSD §2 and §3; records 0014, 0021 and 0023).
//!
//! A reading app's request is checked in this order, and a refusal at any
//! step writes nothing: the licence id (a malformed one is answered as an
//! unknown one, without a lookup), then the query string, then the store's
//! transition, which runs last. Every answer is a Status Document or the LSD
//! Problem Details of record 0014.
//!
//! The query string is taken as received, after `?` and undecoded, and is
//! never held in an error.

use std::fmt;
use std::sync::PoisonError;

use lcp_license::interaction::{QueryRefusal, parse_query};
use lcp_license::lifecycle::{Client, Device, Interaction, Policy, status_at, status_updated_at};
use lcp_license::record::LicenseId;
use lcp_license::status_document::{StatusError, render_status};
use lcp_license::transition::RenewRequest;
use lcp_protocol::status::Status;
use lcp_protocol::timestamp::Timestamp;
use lcp_store::admin::{KeyUsage, MAX_PAGE};
use lcp_store::privacy::{ErasureReport, PurgeReport};
use lcp_store::transition::LicenseState;

use crate::error::{AdminError, ReaderError, Resource, admin_from_store, reader_from_store};
use crate::licences::LicenseView;
use crate::service::{Service, now};

/// A Status Document, served with the media type
/// [`STATUS_MEDIA_TYPE`](lcp_protocol::status::STATUS_MEDIA_TYPE).
///
/// `Debug` shows the status and the length only: the document holds the
/// licence id and the devices' values.
#[derive(Clone, PartialEq, Eq)]
pub struct StatusView {
    /// The Status Document, compact JSON.
    pub bytes: Vec<u8>,
    /// Its status, `expired` derived (record 0014).
    pub status: Status,
}

impl fmt::Debug for StatusView {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("StatusView")
            .field("status", &self.status)
            .field("bytes", &self.bytes.len())
            .finish()
    }
}

/// What the operator's status lookup gives: the Status Document as a reading
/// app gets it, and the stored devices.
#[derive(Debug, Clone)]
pub struct AdminStatus {
    /// The Status Document.
    pub status: StatusView,
    /// The registered devices, by first registration.
    pub devices: Vec<Device>,
}

/// What [`Service::rotate_keys`] did: the values sealed again under the
/// current key-encryption key, and how many values each key ID seals after.
///
/// A retired key ID may be removed from the settings once it is absent from
/// `usage`, as nothing refers to it (record 0012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RotationReport {
    /// Publications whose Content Key was sealed again.
    pub publications: u64,
    /// Licence materials sealed again.
    pub materials: u64,
    /// The values each key ID seals, by key ID.
    pub usage: Vec<KeyUsage>,
}

/// How many values of each kind one round of [`Service::rotate_keys`] seals
/// again.
const RESEAL_BATCH: u32 = MAX_PAGE;

const LICENSE_NOT_FOUND: AdminError = AdminError::NotFound {
    resource: Resource::License,
};

impl Service {
    /// The Status Document of the licence with this id, as a reading app
    /// gets it (`GET /lsd/{id}`, LSD §2).
    ///
    /// # Errors
    ///
    /// [`ReaderError::not_found`] (404 `about:blank`) for an unknown id, and
    /// for a malformed one without a lookup; 503 when the database is
    /// unavailable; 500 otherwise.
    pub async fn status_document(&self, id: &str) -> Result<StatusView, ReaderError> {
        let id = LicenseId::parse(id).map_err(|_| ReaderError::not_found())?;
        let state = self
            .inner
            .store
            .license_state(&id)
            .await
            .map_err(|error| reader_from_store(error, None))?
            .ok_or_else(ReaderError::not_found)?;
        let at = now().map_err(|_| ReaderError::server())?;
        self.status_view(&state, at)
            .map_err(|_| ReaderError::server())
    }

    /// Registers a device (LSD §3.3) from the raw query string, which must
    /// carry `id` and `name`, and answers with the Status Document.
    ///
    /// # Errors
    ///
    /// 404 `registration` for an unknown or malformed id; 414 `about:blank`
    /// for a query over 8 KiB; 400 `registration` for a query that breaks a
    /// rule of record 0021, a licence that is not `ready` or `active`, or a
    /// new device over `max_devices`; 503 when the database is unavailable;
    /// 500 otherwise.
    pub async fn register(&self, id: &str, query: Option<&str>) -> Result<StatusView, ReaderError> {
        self.interact(Interaction::Register, id, query).await
    }

    /// Renews a loan (LSD §3.5) from the raw query string, with an optional
    /// `end`, and answers with the Status Document.
    ///
    /// # Errors
    ///
    /// 404 `renew` for an unknown or malformed id; 414 `about:blank` for a
    /// query over 8 KiB; 400 `renew` for a query that breaks a rule, a
    /// purchase, a licence that is not `ready` or `active` or a loan at its
    /// maximum; 403 `renew/date` for an `end` refused by record 0021; 503
    /// when the database is unavailable; 500 otherwise.
    pub async fn renew(&self, id: &str, query: Option<&str>) -> Result<StatusView, ReaderError> {
        self.interact(Interaction::Renew, id, query).await
    }

    /// Returns a loan (LSD §3.4) from the raw query string and answers with
    /// the Status Document. A loan no device has registered is cancelled
    /// (LSD-3.4-10).
    ///
    /// # Errors
    ///
    /// 404 `return` for an unknown or malformed id; 414 `about:blank` for a
    /// query over 8 KiB; 400 `return` for a query that breaks a rule, a
    /// purchase or a revoked licence; 403 `return/already` or
    /// `return/expired` as record 0014 says; 503 when the database is
    /// unavailable; 500 otherwise.
    pub async fn return_license(
        &self,
        id: &str,
        query: Option<&str>,
    ) -> Result<StatusView, ReaderError> {
        self.interact(Interaction::Return, id, query).await
    }

    /// The licence's Status Document as a reading app gets it, and its
    /// stored devices.
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] for an unknown or malformed id; database
    /// failures; [`AdminError::Internal`] when the document cannot be built.
    pub async fn license_status(&self, id: &str) -> Result<AdminStatus, AdminError> {
        let id = LicenseId::parse(id).map_err(|_| LICENSE_NOT_FOUND)?;
        let state = self
            .inner
            .store
            .license_state(&id)
            .await
            .map_err(admin_from_store)?
            .ok_or(LICENSE_NOT_FOUND)?;
        let at = now()?;
        let status = self
            .status_view(&state, at)
            .map_err(|_| AdminError::Internal {
                what: "status document",
            })?;
        Ok(AdminStatus {
            status,
            devices: state.devices,
        })
    }

    /// Renews a loan at the operator's decision: to `end`, or by its renewal
    /// period without one. With `beyond_maximum` the new end may pass the
    /// loan's maximum, which then rises to it (records 0014 and 0021).
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] for an unknown or malformed id;
    /// [`AdminError::Invalid`] on `end` when record 0021 refuses it
    /// (`renew/date`); [`AdminError::Conflict`] with
    /// [`ConflictReason::Status`](crate::error::ConflictReason::Status) of
    /// `renew` for a purchase, a licence that is not `ready` or `active`, a
    /// loan at its maximum without `beyond_maximum`, or an end outside the
    /// years 0000 to 9999; database failures.
    pub async fn admin_renew(
        &self,
        id: &str,
        end: Option<Timestamp>,
        beyond_maximum: bool,
    ) -> Result<LicenseView, AdminError> {
        let id = LicenseId::parse(id).map_err(|_| LICENSE_NOT_FOUND)?;
        let at = now()?;
        let request = RenewRequest {
            end,
            client: Client::default(),
            beyond_maximum,
        };
        let state = self
            .inner
            .store
            .renew(&id, &request, at)
            .await
            .map_err(admin_from_store)?;
        Ok(view(state, at))
    }

    /// Returns a loan at the operator's decision: `active` becomes
    /// `returned`, `ready` becomes `cancelled` (record 0014).
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] for an unknown or malformed id;
    /// [`AdminError::Conflict`] with
    /// [`ConflictReason::Status`](crate::error::ConflictReason::Status) of
    /// `return`, `return/already` or `return/expired` as record 0014 says;
    /// database failures.
    pub async fn admin_return(&self, id: &str) -> Result<LicenseView, AdminError> {
        let id = LicenseId::parse(id).map_err(|_| LICENSE_NOT_FOUND)?;
        let at = now()?;
        let state = self
            .inner
            .store
            .return_license(&id, Client::default(), at)
            .await
            .map_err(admin_from_store)?;
        Ok(view(state, at))
    }

    /// Revokes a licence: `active` becomes `revoked`, `ready` becomes
    /// `cancelled`, and a revoked licence stays as it is (LSD §2.3, record
    /// 0014).
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] for an unknown or malformed id;
    /// [`AdminError::Conflict`] with
    /// [`ConflictReason::StatusForbids`](crate::error::ConflictReason::StatusForbids)
    /// for an `expired`, `returned` or `cancelled` licence; database failures.
    pub async fn revoke(&self, id: &str) -> Result<LicenseView, AdminError> {
        let id = LicenseId::parse(id).map_err(|_| LICENSE_NOT_FOUND)?;
        let at = now()?;
        let state = self
            .inner
            .store
            .revoke(&id, at)
            .await
            .map_err(admin_from_store)?;
        Ok(view(state, at))
    }

    /// Cancels a licence no device has registered: `ready` becomes
    /// `cancelled` (LSD §2.3, record 0014).
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] for an unknown or malformed id;
    /// [`AdminError::Conflict`] with
    /// [`ConflictReason::StatusForbids`](crate::error::ConflictReason::StatusForbids)
    /// unless the licence is `ready`; database failures.
    pub async fn cancel(&self, id: &str) -> Result<LicenseView, AdminError> {
        let id = LicenseId::parse(id).map_err(|_| LICENSE_NOT_FOUND)?;
        let at = now()?;
        let state = self
            .inner
            .store
            .cancel(&id, at)
            .await
            .map_err(admin_from_store)?;
        Ok(view(state, at))
    }

    /// Erases the data of the user whose `user.id` is `user_id` from every
    /// licence of the user, ended or running: devices and events are
    /// deleted, `user.id`, `user.email` and `user.name` cleared, and each
    /// licence's `updated` moves (record 0023). The licences still open with
    /// the user's passphrase.
    ///
    /// When a licence was cleared, the cache of renderings is emptied, so no
    /// rendering that names the user stays in memory; the licences' raised
    /// `version` already keeps such a rendering from being served.
    ///
    /// # Errors
    ///
    /// [`AdminError::Invalid`] on `user_id` for an empty or over-long id or
    /// one with a control character; database failures.
    pub async fn erase_user(&self, user_id: &str) -> Result<ErasureReport, AdminError> {
        let at = now()?;
        let report = self
            .inner
            .store
            .erase_user(user_id, at)
            .await
            .map_err(admin_from_store)?;
        if report.licences > 0 {
            self.inner
                .cache
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clear();
        }
        Ok(report)
    }

    /// Deletes the devices and events of every licence that ended at least
    /// the `device_retention` setting ago (records 0015 and 0023).
    ///
    /// # Errors
    ///
    /// Database failures, [`AdminError::Unavailable`] for a lock not
    /// obtained in time.
    pub async fn purge(&self) -> Result<PurgeReport, AdminError> {
        let at = now()?;
        self.inner
            .store
            .purge_device_data(self.inner.settings.device_retention, at)
            .await
            .map_err(admin_from_store)
    }

    /// Seals again, under the current key-encryption key, every value sealed
    /// under a retired one, in rounds of at most [`MAX_PAGE`] values of each
    /// kind, then reports what each key ID still seals (record 0012).
    ///
    /// # Errors
    ///
    /// [`AdminError::Internal`] with `rotation made no progress` when a round
    /// seals nothing while values remain, and with `rotation did not
    /// converge` when values remain after one round more than the first
    /// round's remaining values need, as another instance with another
    /// current key would cause; [`AdminError::Internal`] for a
    /// value sealed under a key ID the settings do not hold; database
    /// failures.
    pub async fn rotate_keys(&self) -> Result<RotationReport, AdminError> {
        let (mut publications, mut materials) = (0u64, 0u64);
        let mut rounds_left: Option<u64> = None;
        loop {
            let round = self
                .inner
                .store
                .reseal(RESEAL_BATCH)
                .await
                .map_err(admin_from_store)?;
            publications = publications.saturating_add(round.publications);
            materials = materials.saturating_add(round.materials);
            if round.remaining == 0 {
                break;
            }
            if round.publications == 0 && round.materials == 0 {
                return Err(AdminError::Internal {
                    what: "rotation made no progress",
                });
            }
            let left = rounds_left.unwrap_or_else(|| {
                round
                    .remaining
                    .div_ceil(u64::from(RESEAL_BATCH))
                    .saturating_add(1)
            });
            if left == 0 {
                return Err(AdminError::Internal {
                    what: "rotation did not converge",
                });
            }
            rounds_left = Some(left.saturating_sub(1));
        }
        Ok(RotationReport {
            publications,
            materials,
            usage: self.key_usage().await?,
        })
    }

    /// How many publications and licence materials each key ID seals, by key
    /// ID.
    ///
    /// # Errors
    ///
    /// Database failures.
    pub async fn key_usage(&self) -> Result<Vec<KeyUsage>, AdminError> {
        self.inner.store.key_usage().await.map_err(admin_from_store)
    }

    async fn interact(
        &self,
        interaction: Interaction,
        id: &str,
        query: Option<&str>,
    ) -> Result<StatusView, ReaderError> {
        let id = LicenseId::parse(id).map_err(|_| ReaderError::not_found_for(interaction))?;
        let query = parse_query(interaction, query).map_err(ReaderError::from_query)?;
        let at = now().map_err(|_| ReaderError::server())?;
        let store = &self.inner.store;
        let result = match interaction {
            Interaction::Register => {
                let (Some(device_id), Some(device_name)) = (query.client.id, query.client.name)
                else {
                    return Err(ReaderError::from_query(QueryRefusal::Invalid(
                        Interaction::Register,
                    )));
                };
                let policy = Policy {
                    max_devices: self.inner.settings.max_devices,
                };
                store
                    .register(&id, device_id, device_name, policy, at)
                    .await
            }
            Interaction::Renew => {
                let request = RenewRequest {
                    end: query.end,
                    client: query.client,
                    beyond_maximum: false,
                };
                store.renew(&id, &request, at).await
            }
            Interaction::Return => store.return_license(&id, query.client, at).await,
        };
        let state = result.map_err(|error| reader_from_store(error, Some(interaction)))?;
        self.status_view(&state, at)
            .map_err(|_| ReaderError::server())
    }

    fn status_view(&self, state: &LicenseState, at: Timestamp) -> Result<StatusView, StatusError> {
        let document = render_status(&state.record, &state.events, &self.inner.status, at)?;
        Ok(StatusView {
            bytes: document.to_json_bytes(),
            status: status_at(&state.record, at),
        })
    }
}

fn view(state: LicenseState, at: Timestamp) -> LicenseView {
    LicenseView {
        status: status_at(&state.record, at),
        status_updated: status_updated_at(&state.record, at),
        state,
    }
}

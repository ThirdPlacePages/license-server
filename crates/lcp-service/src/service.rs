//! The service itself: its parts, how it starts and whether it is ready.
//!
//! [`Service::open`] takes typed [`ServiceParts`] and reads no file of the
//! configuration; [`config::open_service`](crate::config::open_service) builds
//! them from the operator's configuration. A [`Service`] is cheap to clone:
//! every clone shares the same store, files and credentials.

use std::fmt;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use lcp_crypto::profile::{BASIC_PROFILE_URI, Profiles};
use lcp_license::issue::IssueSettings;
use lcp_license::status_document::{StatusSettings, status_url_template};
use lcp_protocol::timestamp::Timestamp;
use lcp_store::error::StoreError;
use lcp_store::files::{FileStore, FileStoreError};
use lcp_store::keys::SealingKeys;
use lcp_store::options::StoreOptions;
use lcp_store::store::Store;
use lru::LruCache;
use time::OffsetDateTime;
use tokio::sync::Semaphore;

use crate::error::AdminError;
use crate::licences::{CacheKey, RenderedDocument};
use crate::settings::{Credentials, ServiceSettings};

/// How old an incoming file must be for the start to remove it: an upload or
/// a protection that has run this long is dead.
const STALE_INCOMING: Duration = Duration::from_secs(24 * 60 * 60);

const SECONDS_PER_DAY: i64 = 24 * 60 * 60;

/// What a [`Service`] is made of, built by the caller.
#[derive(Debug)]
pub struct ServiceParts {
    /// The settings of the service.
    pub settings: ServiceSettings,
    /// The options of the database.
    pub database: StoreOptions,
    /// The directory of the protected publication files.
    pub storage_directory: PathBuf,
    /// The keys that seal Content Keys and licence material at rest.
    pub sealing: SealingKeys,
    /// The signing credentials (record 0025).
    pub credentials: Credentials,
    /// The registered encryption profiles.
    pub profiles: Profiles,
}

/// The LCP and LSD service: every use case of the server.
///
/// `Debug` shows the engine and the number of credentials and profiles only.
#[derive(Clone)]
pub struct Service {
    pub(crate) inner: Arc<Inner>,
}

pub(crate) struct Inner {
    pub(crate) settings: ServiceSettings,
    pub(crate) store: Store,
    pub(crate) files: FileStore,
    pub(crate) credentials: Credentials,
    pub(crate) profiles: Profiles,
    #[allow(dead_code)]
    pub(crate) issue: IssueSettings,
    #[allow(dead_code)]
    pub(crate) status: StatusSettings,
    pub(crate) permits: Arc<Semaphore>,
    pub(crate) cache: Mutex<LruCache<CacheKey, RenderedDocument>>,
}

impl fmt::Debug for Service {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Service")
            .field("engine", &self.inner.store.engine())
            .field("active_credentials", &self.inner.credentials.active.len())
            .field("retired_credentials", &self.inner.credentials.retired.len())
            .field("profiles", &self.inner.profiles.len())
            .finish_non_exhaustive()
    }
}

/// Why the service did not start.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum StartError {
    /// `service.default_profile` names no registered profile.
    #[error("service.default_profile names no registered encryption profile")]
    UnknownDefaultProfile,
    /// The default profile is not one that existing readers support, or is
    /// experimental.
    #[error("service.default_profile must be a legacy profile that is not experimental")]
    DefaultProfileNotLegacy,
    /// The basic profile is registered and `allow_test_profile` is off
    /// (record 0014, OD-71).
    #[error(
        "the basic profile is for test only; set service.allow_test_profile = true to issue it"
    )]
    TestProfileNotAllowed,
    /// No signing credential is active.
    #[error("keys.signing holds no active signing credential")]
    NoCredential,
    /// A setting cannot be used.
    #[error("{key} is not valid: {reason}")]
    InvalidSetting {
        /// The setting.
        key: &'static str,
        /// What is wrong with it.
        reason: &'static str,
    },
    /// The storage directory cannot be used.
    #[error("the storage directory cannot be used")]
    Storage(#[from] FileStoreError),
    /// The database cannot be opened.
    #[error("the database cannot be opened")]
    Store(#[from] StoreError),
}

/// Whether the service can answer: what the readiness route reports.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Readiness {
    /// Whether the database answers.
    pub database: Check,
    /// Whether files can be written.
    pub files: Check,
    /// Each active credential, in the order of the settings.
    pub credentials: Vec<CredentialReadiness>,
}

impl Readiness {
    /// Whether both checks pass and an active credential has not expired.
    pub fn is_ready(&self) -> bool {
        self.database == Check::Ok
            && self.files == Check::Ok
            && self
                .credentials
                .iter()
                .any(|credential| credential.days_left >= 0)
    }
}

/// The outcome of one readiness check.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Check {
    /// It passed.
    Ok,
    /// It failed.
    Failed,
}

/// The expiry of an active signing credential.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CredentialReadiness {
    /// The SHA-256 of the certificate in DER.
    pub certificate_sha256: [u8; 32],
    /// The end of the certificate's validity.
    pub not_after: OffsetDateTime,
    /// The whole days from the time of the check to `not_after`, rounded
    /// down: negative once it has passed.
    pub days_left: i64,
}

impl Service {
    /// Starts the service from its parts.
    ///
    /// Checks, in order: the default profile is registered, legacy and not
    /// experimental; the basic profile is not registered unless
    /// `allow_test_profile` is set (record 0014, OD-71); a signing
    /// credential is active; the public base URL and the number of
    /// publications processed at once can be used; the storage directory
    /// opens, and its incoming files older than a day are removed; the
    /// database is at the current schema.
    ///
    /// # Errors
    ///
    /// The [`StartError`] of the first check that fails.
    pub async fn open(parts: ServiceParts) -> Result<Service, StartError> {
        let ServiceParts {
            settings,
            database,
            storage_directory,
            sealing,
            credentials,
            profiles,
        } = parts;
        let default = profiles
            .get(&settings.default_profile)
            .ok_or(StartError::UnknownDefaultProfile)?;
        if !default.spec().legacy || default.spec().experimental {
            return Err(StartError::DefaultProfileNotLegacy);
        }
        if profiles.get(BASIC_PROFILE_URI).is_some() && !settings.allow_test_profile {
            return Err(StartError::TestProfileNotAllowed);
        }
        if credentials.active.is_empty() {
            return Err(StartError::NoCredential);
        }
        let status = StatusSettings::new(&settings.public_base_url).map_err(|_| {
            StartError::InvalidSetting {
                key: "service.public_base_url",
                reason: "not an http or https URL with a host and without a query, a fragment or a brace",
            }
        })?;
        let permits = settings.max_concurrent_publications;
        if !(1..=Semaphore::MAX_PERMITS).contains(&permits) {
            return Err(StartError::InvalidSetting {
                key: "service.max_concurrent_publications",
                reason: "out of range",
            });
        }
        let files = tokio::task::spawn_blocking(move || {
            let files = FileStore::open(storage_directory)?;
            files.remove_stale_incoming(STALE_INCOMING)?;
            Ok::<_, FileStoreError>(files)
        })
        .await
        .map_err(|error| FileStoreError::Io {
            operation: "open the storage directory",
            source: std::io::Error::other(error),
        })??;
        let store = Store::open(&database, sealing).await?;
        let rendered_cache_entries = settings.rendered_cache_entries;
        let issue = IssueSettings {
            provider: settings.provider.clone(),
            status_url: Some(status_url_template(&status)),
            default_profile: settings.default_profile.clone(),
            allow_test_profile: settings.allow_test_profile,
        };
        Ok(Service {
            inner: Arc::new(Inner {
                settings,
                store,
                files,
                credentials,
                profiles,
                issue,
                status,
                permits: Arc::new(Semaphore::new(permits)),
                cache: Mutex::new(LruCache::new(rendered_cache_entries)),
            }),
        })
    }

    /// The settings the service was opened with.
    pub fn settings(&self) -> &ServiceSettings {
        &self.inner.settings
    }

    /// Whether the database answers, files can be written, and how long each
    /// active credential has left at `now`. Retired credentials, which sign
    /// only old licences, are not listed.
    pub async fn readiness(&self, now: OffsetDateTime) -> Readiness {
        let database = match self.inner.store.ping().await {
            Ok(()) => Check::Ok,
            Err(_) => Check::Failed,
        };
        let inner = Arc::clone(&self.inner);
        let files = match tokio::task::spawn_blocking(move || inner.files.probe()).await {
            Ok(Ok(())) => Check::Ok,
            Ok(Err(_)) | Err(_) => Check::Failed,
        };
        let credentials = self
            .inner
            .credentials
            .active
            .iter()
            .map(|credential| {
                let not_after = credential.not_after();
                CredentialReadiness {
                    certificate_sha256: credential.certificate_sha256(),
                    not_after,
                    days_left: (not_after - now)
                        .whole_seconds()
                        .div_euclid(SECONDS_PER_DAY),
                }
            })
            .collect();
        Readiness {
            database,
            files,
            credentials,
        }
    }

    /// Closes the database connections of every clone of the service.
    pub async fn close(&self) {
        self.inner.store.close().await;
    }
}

/// Now, as the service records it.
pub(crate) fn now() -> Result<Timestamp, AdminError> {
    Timestamp::from_datetime(OffsetDateTime::now_utc())
        .map_err(|_| AdminError::Internal { what: "clock" })
}

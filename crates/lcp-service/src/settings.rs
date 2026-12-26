//! The typed settings of the service and of the apps, with their defaults
//! (record 0024).
//!
//! These are plain values: [`config`](crate::config) builds them from the
//! configuration file and the environment, and an application that embeds the
//! service may build them itself.

use std::fmt;
use std::net::{IpAddr, SocketAddr};
use std::num::{NonZeroU32, NonZeroUsize};

use lcp_crypto::signing::SigningCredential;
use lcp_publication::limits::Limits;

use crate::auth::AdminTokens;

/// The most devices a licence can have registered, unless set (record 0015).
pub const DEFAULT_MAX_DEVICES: u32 = 10;

/// The days device data is kept after a licence ended, unless set (record
/// 0015).
pub const DEFAULT_DEVICE_RETENTION_DAYS: u32 = 30;

/// The number of publications processed at once, unless set.
pub const DEFAULT_MAX_CONCURRENT_PUBLICATIONS: usize = 2;

/// The number of rendered licences kept in memory, unless set.
pub const DEFAULT_RENDERED_CACHE_ENTRIES: usize = 1000;

/// The address of the admin listener, unless set: loopback (record 0015).
pub const DEFAULT_ADMIN_ADDRESS: &str = "127.0.0.1:8081";

/// The requests a minute allowed to one client address, unless set.
pub const DEFAULT_RATE_PER_MINUTE: u32 = 120;

/// The requests one client address may make at once, unless set.
pub const DEFAULT_RATE_BURST: u32 = 60;

/// The seconds a reader request may take, unless set.
pub const DEFAULT_REQUEST_TIMEOUT_SECONDS: u64 = 30;

/// What the service needs beside its database, files and keys.
#[derive(Debug, Clone)]
pub struct ServiceSettings {
    /// The public base URL of the reader-facing routes, without a trailing `/`.
    pub public_base_url: String,
    /// The URI that identifies the provider: a licence's `provider`.
    pub provider: String,
    /// The URI of the default encryption profile.
    pub default_profile: String,
    /// Whether the basic profile, for test only (LCP §6.1), may be issued.
    pub allow_test_profile: bool,
    /// The most devices a licence can have registered.
    pub max_devices: u32,
    /// How long device data is kept after a licence ended.
    pub device_retention: time::Duration,
    /// The limits a publication is read within.
    pub publication_limits: Limits,
    /// The most publications processed at once.
    pub max_concurrent_publications: usize,
    /// The most rendered licences kept in memory.
    pub rendered_cache_entries: NonZeroUsize,
    /// The base URL of the operator's storage that publication downloads are
    /// redirected to, without a trailing `/`; `None` when this server serves
    /// them.
    pub publication_redirect_base: Option<String>,
}

/// What the HTTP API needs beside the service.
#[derive(Debug)]
pub struct ApiSettings {
    /// The address of the reader-facing listener.
    pub reader_address: SocketAddr,
    /// The address of the admin listener.
    pub admin_address: SocketAddr,
    /// The tokens that open the admin API.
    pub admin_tokens: AdminTokens,
    /// The addresses of the proxies whose forwarding header is believed.
    pub trusted_proxies: Vec<IpAddr>,
    /// The request rate allowed to one client address.
    pub rate_limit: RateLimit,
    /// How long a reader request may take.
    pub request_timeout: std::time::Duration,
}

/// The request rate allowed to one client address.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RateLimit {
    /// The requests a minute.
    pub per_minute: NonZeroU32,
    /// The requests that may come at once.
    pub burst: NonZeroU32,
}

/// What the apps log and how.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogSettings {
    /// The least severe level logged.
    pub level: LogLevel,
    /// The form of a log line.
    pub format: LogFormat,
}

/// The least severe level that is logged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LogLevel {
    /// Failures only.
    Error,
    /// Failures and warnings.
    Warn,
    /// What `Warn` logs and the requests and events of normal running.
    Info,
    /// Everything.
    Debug,
}

/// The form of a log line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LogFormat {
    /// Text for a person.
    Text,
    /// One JSON object per line.
    Json,
}

/// The signing credentials, loaded and checked (records 0010 and 0025).
///
/// `Debug` shows the certificate fingerprints only.
pub struct Credentials {
    /// The credentials that sign, in the order of the settings.
    pub active: Vec<SigningCredential>,
    /// The retired credentials, which sign only a licence whose signing time
    /// their certificate covers when no active one covers it (record 0025).
    pub retired: Vec<SigningCredential>,
}

impl fmt::Debug for Credentials {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let fingerprints = |credentials: &[SigningCredential]| -> Vec<String> {
            credentials
                .iter()
                .map(|credential| hex::encode(credential.certificate_sha256()))
                .collect()
        };
        f.debug_struct("Credentials")
            .field("active", &fingerprints(&self.active))
            .field("retired", &fingerprints(&self.retired))
            .finish()
    }
}

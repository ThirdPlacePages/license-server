//! The configuration loader that both apps call (record 0024): one TOML file,
//! each scalar value overridable by an `LCP_` environment variable, and every
//! secret read from a file that only its owner can use.
//!
//! Every key, its type, default and variable is listed in
//! `docs/operations/configuration.md`. No error holds a value of the file, of a
//! variable or of a file the settings name, nor the path of one.

use std::fmt;
use std::fs::{self, File};
use std::io::Read;
use std::net::{IpAddr, SocketAddr};
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::time::Duration;

use iri_string::types::UriStr;
use lcp_crypto::pki::{PkiError, certificate_validity};
use lcp_crypto::profile::BASIC_PROFILE_URI;
use lcp_crypto::seal::{KeyEncryptionKey, KeyId};
use lcp_crypto::signing::{CredentialError, SigningCredential, certificate_der};
use lcp_license::status_document::StatusSettings;
use lcp_publication::limits::{Limits, MAX_XML_DEPTH_CEILING};
use lcp_store::keys::SealingKeys;
use lcp_store::options::StoreOptions;
use serde::Deserialize;
use time::OffsetDateTime;
use zeroize::Zeroizing;

use crate::auth::{AdminTokens, AuthError};
use crate::settings::{
    ApiSettings, Credentials, DEFAULT_ADMIN_ADDRESS, DEFAULT_DEVICE_RETENTION_DAYS,
    DEFAULT_MAX_CONCURRENT_PUBLICATIONS, DEFAULT_MAX_DEVICES, DEFAULT_RATE_BURST,
    DEFAULT_RATE_PER_MINUTE, DEFAULT_RENDERED_CACHE_ENTRIES, DEFAULT_REQUEST_TIMEOUT_SECONDS,
    LogFormat, LogLevel, LogSettings, RateLimit, ServiceSettings,
};

const MAX_FILE_BYTES: u64 = 1 << 20;
const MAX_REQUEST_TIMEOUT_SECONDS: u64 = 3600;
const MAX_DEVICE_RETENTION_DAYS: u32 = 36_500;
const MAX_DATABASE_CONNECTIONS: u32 = 10_000;
const MAX_LOCK_TIMEOUT_SECONDS: u64 = i32::MAX as u64 / 1000;
const MAX_RENDERED_CACHE_ENTRIES: usize = 1_000_000;

const VARIABLE_PREFIX: &str = "LCP_";
const CONFIG_VARIABLE: &str = "LCP_CONFIG";

#[derive(Clone, Copy)]
enum Kind {
    Text,
    Integer,
    Boolean,
    List,
}

const OVERRIDABLE: &[(&str, &[(&str, Kind)])] = &[
    (
        "service",
        &[
            ("public_base_url", Kind::Text),
            ("provider", Kind::Text),
            ("default_profile", Kind::Text),
            ("allow_test_profile", Kind::Boolean),
            ("max_devices", Kind::Integer),
            ("device_retention_days", Kind::Integer),
            ("max_concurrent_publications", Kind::Integer),
            ("rendered_cache_entries", Kind::Integer),
            ("publication_redirect_base", Kind::Text),
        ],
    ),
    (
        "publication_limits",
        &[
            ("max_input_bytes", Kind::Integer),
            ("max_entries", Kind::Integer),
            ("max_entry_bytes", Kind::Integer),
            ("max_total_bytes", Kind::Integer),
            ("max_ratio", Kind::Integer),
            ("max_document_bytes", Kind::Integer),
            ("max_xml_depth", Kind::Integer),
            ("max_xml_attributes", Kind::Integer),
            ("max_xml_nodes", Kind::Integer),
        ],
    ),
    (
        "database",
        &[
            ("url", Kind::Text),
            ("url_file", Kind::Text),
            ("max_connections", Kind::Integer),
            ("lock_timeout_seconds", Kind::Integer),
        ],
    ),
    ("storage", &[("directory", Kind::Text)]),
    ("keys", &[("current_kek", Kind::Text)]),
    (
        "server",
        &[
            ("reader_address", Kind::Text),
            ("admin_address", Kind::Text),
            ("admin_token_sha256", Kind::List),
            ("trusted_proxies", Kind::List),
            ("request_timeout_seconds", Kind::Integer),
        ],
    ),
    (
        "server.rate_limit",
        &[("per_minute", Kind::Integer), ("burst", Kind::Integer)],
    ),
    ("log", &[("level", Kind::Text), ("format", Kind::Text)]),
];

/// The settings read from the configuration file and the environment.
pub struct Config {
    /// What the service needs beside its database, files and keys.
    pub service: ServiceSettings,
    /// How to reach the database. Its URL may hold a password.
    pub database: StoreOptions,
    /// The directory of the protected publication files.
    pub storage_directory: PathBuf,
    /// Where the key files are.
    pub keys: KeyFiles,
    /// What the HTTP API needs; `None` without a `[server]` table.
    pub api: Option<ApiSettings>,
    /// What the apps log and how.
    pub log: LogSettings,
    /// The settings that are accepted and that an operator should look at.
    pub warnings: Vec<ConfigWarning>,
}

impl fmt::Debug for Config {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Config")
            .field("service", &self.service)
            // `StoreOptions` never shows its URL.
            .field("database", &self.database)
            .field("storage_directory", &self.storage_directory)
            .field("keys", &self.keys)
            .field("api", &self.api)
            .field("log", &self.log)
            .field("warnings", &self.warnings)
            .finish()
    }
}

/// Where the key-encryption keys and the signing credentials are.
#[derive(Debug, Clone)]
pub struct KeyFiles {
    /// The ID of the key-encryption key that seals new values.
    pub current_kek: KeyId,
    /// The key-encryption keys, the current one among them.
    pub keks: Vec<KekFile>,
    /// The signing credentials, at least one of them not retired.
    pub signing: Vec<CredentialFiles>,
}

/// A key-encryption key and its file.
#[derive(Debug, Clone)]
pub struct KekFile {
    /// The ID stored beside the values the key sealed.
    pub id: KeyId,
    /// The file holding the key as 64 hex digits.
    pub path: PathBuf,
}

/// A provider certificate and the file of its private key.
#[derive(Debug, Clone)]
pub struct CredentialFiles {
    /// The certificate, PEM or DER.
    pub certificate: PathBuf,
    /// The private key, unencrypted PKCS#8 or PKCS#1, PEM or DER.
    pub private_key: PathBuf,
    /// Whether the credential is kept only to sign licences whose signing time
    /// its certificate covers (record 0025).
    pub retired: bool,
}

/// A setting that is accepted and that an operator should look at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ConfigWarning {
    /// `service.public_base_url` is an `http` URL: the Status Document should
    /// not be served over an insecure connection (LSD-2.1-5).
    InsecureBaseUrl,
    /// `server.admin_address` is not a loopback address.
    AdminNotLoopback,
}

impl fmt::Display for ConfigWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::InsecureBaseUrl => {
                "service.public_base_url is an http URL: the Status Document should be served over https"
            }
            Self::AdminNotLoopback => "server.admin_address is not a loopback address",
        })
    }
}

/// Why the settings or a file they name were refused.
///
/// No variant holds a value of a setting, a path or the content of a file.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ConfigError {
    /// Neither a path nor `LCP_CONFIG` was given.
    #[error("no configuration file: give its path or set LCP_CONFIG")]
    NoConfigFile,
    /// A file could not be opened or read.
    #[error("{key}: the file cannot be read")]
    Read {
        /// The setting that names the file, or `config`.
        key: &'static str,
    },
    /// A file is larger than 1 MiB.
    #[error("{key}: the file is larger than 1 MiB")]
    TooLarge {
        /// The setting that names the file, or `config`.
        key: &'static str,
    },
    /// The configuration file is not TOML in UTF-8.
    #[error("the configuration file is not valid TOML{}", at_line(*.line))]
    Syntax {
        /// The line of the failure, from 1, when known.
        line: Option<usize>,
    },
    /// The configuration file has an unknown key or a value of the wrong type.
    #[error("the configuration file has an unknown key or a value of the wrong type{}", at_line(*.line))]
    Shape {
        /// The line of the failure, from 1, when known.
        line: Option<usize>,
    },
    /// An `LCP_` variable names no setting.
    #[error("{name} names no setting")]
    UnknownVariable {
        /// The name of the variable.
        name: String,
    },
    /// An `LCP_` variable does not hold a value of its setting's type.
    #[error("{name} does not hold a value of its setting's type")]
    InvalidVariable {
        /// The name of the variable.
        name: String,
    },
    /// A required setting is not set.
    #[error("{key} is not set")]
    Missing {
        /// The setting.
        key: &'static str,
    },
    /// A setting does not hold an acceptable value.
    #[error("{key}: {reason}")]
    Invalid {
        /// The setting.
        key: &'static str,
        /// What is wrong.
        reason: &'static str,
    },
    /// A setting, or the file it names, would put a secret or the server at
    /// risk.
    #[error("{key} is unsafe: {reason}")]
    Unsafe {
        /// The setting.
        key: &'static str,
        /// What is unsafe.
        reason: &'static str,
    },
    /// The content of a key-encryption key file was refused.
    #[error("keys.kek[{index}]: {reason}")]
    Kek {
        /// The position of the key in `keys.kek`, from 0.
        index: usize,
        /// What is wrong.
        reason: &'static str,
    },
    /// A file named by an entry of a list of settings was refused.
    #[error("{list}[{index}]")]
    Entry {
        /// The list: `keys.kek` or `keys.signing`.
        list: &'static str,
        /// The position of the entry in the list, from 0.
        index: usize,
        /// Why.
        #[source]
        source: Box<ConfigError>,
    },
    /// A signing credential was refused.
    #[error("keys.signing[{index}]: the signing credential was refused")]
    Credential {
        /// The position of the credential in `keys.signing`, from 0.
        index: usize,
        /// Why.
        #[source]
        source: CredentialError,
    },
}

fn at_line(line: Option<usize>) -> String {
    line.map(|line| format!(" (line {line})"))
        .unwrap_or_default()
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawConfig {
    service: Option<RawService>,
    publication_limits: Option<RawLimits>,
    database: Option<RawDatabase>,
    storage: Option<RawStorage>,
    keys: Option<RawKeys>,
    server: Option<RawServer>,
    log: Option<RawLog>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawService {
    public_base_url: Option<String>,
    provider: Option<String>,
    default_profile: Option<String>,
    allow_test_profile: Option<bool>,
    max_devices: Option<i64>,
    device_retention_days: Option<i64>,
    max_concurrent_publications: Option<i64>,
    rendered_cache_entries: Option<i64>,
    publication_redirect_base: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLimits {
    max_input_bytes: Option<i64>,
    max_entries: Option<i64>,
    max_entry_bytes: Option<i64>,
    max_total_bytes: Option<i64>,
    max_ratio: Option<i64>,
    max_document_bytes: Option<i64>,
    max_xml_depth: Option<i64>,
    max_xml_attributes: Option<i64>,
    max_xml_nodes: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawDatabase {
    url: Option<String>,
    url_file: Option<String>,
    max_connections: Option<i64>,
    lock_timeout_seconds: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawStorage {
    directory: Option<String>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKeys {
    current_kek: Option<String>,
    #[serde(default)]
    kek: Vec<RawKek>,
    #[serde(default)]
    signing: Vec<RawSigning>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawKek {
    id: Option<String>,
    path: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawSigning {
    certificate: Option<String>,
    private_key: Option<String>,
    #[serde(default)]
    retired: bool,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawServer {
    reader_address: Option<String>,
    admin_address: Option<String>,
    admin_token_sha256: Option<Vec<String>>,
    trusted_proxies: Option<Vec<String>>,
    request_timeout_seconds: Option<i64>,
    rate_limit: Option<RawRateLimit>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawRateLimit {
    per_minute: Option<i64>,
    burst: Option<i64>,
}

#[derive(Default, Deserialize)]
#[serde(deny_unknown_fields)]
struct RawLog {
    level: Option<String>,
    format: Option<String>,
}

/// The configuration file to read: `argument`, else the `LCP_CONFIG` variable
/// of `env`.
///
/// # Errors
///
/// [`ConfigError::NoConfigFile`] when neither gives a path.
pub fn config_path(
    argument: Option<PathBuf>,
    env: &[(String, String)],
) -> Result<PathBuf, ConfigError> {
    argument
        .or_else(|| {
            env.iter()
                .find(|(name, _)| name == CONFIG_VARIABLE)
                .map(|(_, value)| PathBuf::from(value))
        })
        .filter(|path| !path.as_os_str().is_empty())
        .ok_or(ConfigError::NoConfigFile)
}

/// Reads and checks the configuration file at `path`, with the variables of
/// `env` over its values. Relative paths in the settings are resolved against
/// the file's directory.
///
/// The key files are not read: [`load_sealing_keys`] and [`load_credentials`]
/// do that. The file of `database.url_file` is.
///
/// # Errors
///
/// The [`ConfigError`] of the first failure.
pub fn load(path: &Path, env: &[(String, String)]) -> Result<Config, ConfigError> {
    let contents = read_public_file(path, "config")?;
    let text = std::str::from_utf8(&contents).map_err(|error| ConfigError::Syntax {
        line: line_at(&contents, error.valid_up_to()),
    })?;
    load_from_str(text, path.parent().unwrap_or(Path::new("")), env)
}

/// As [`load`], for the text of a configuration file whose relative paths are
/// resolved against `base`.
///
/// # Errors
///
/// The [`ConfigError`] of the first failure.
pub fn load_from_str(
    text: &str,
    base: &Path,
    env: &[(String, String)],
) -> Result<Config, ConfigError> {
    // No message of `toml` or serde is kept: both can quote a value.
    let mut table: toml::Table = toml::from_str(text).map_err(|error| ConfigError::Syntax {
        line: line_of(text, &error),
    })?;
    // The text is read once into the typed shape for the line of a refusal,
    // which a table no longer knows.
    toml::from_str::<RawConfig>(text).map_err(|error| ConfigError::Shape {
        line: line_of(text, &error),
    })?;
    apply_variables(&mut table, env)?;
    let raw = table
        .try_into()
        .map_err(|_| ConfigError::Shape { line: None })?;
    build(raw, base)
}

/// The content of a file that holds a secret: a regular file of at most 1 MiB
/// that, on Unix, neither group nor others can read, write or execute (records
/// 0010 and 0024). `key` is the setting that names the file.
///
/// # Errors
///
/// [`ConfigError::Read`], [`ConfigError::TooLarge`] or [`ConfigError::Unsafe`].
pub fn read_secret_file(path: &Path, key: &'static str) -> Result<Zeroizing<Vec<u8>>, ConfigError> {
    let (file, metadata) = open_regular(path, key)?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        if metadata.permissions().mode() & 0o077 != 0 {
            return Err(ConfigError::Unsafe {
                key,
                reason: "readable or writable by group or others",
            });
        }
    }
    read_bounded(file, key)
}

/// The key-encryption keys of `keys`, each read from its file as 64 hex digits
/// with whitespace around them ignored (record 0024).
///
/// # Errors
///
/// What [`read_secret_file`] refuses, in a [`ConfigError::Entry`] that names
/// the key, [`ConfigError::Kek`] for a file that does
/// not hold a key, and [`ConfigError::Missing`] or [`ConfigError::Invalid`] for
/// a `keys` without a current key or with an ID used twice.
pub fn load_sealing_keys(keys: &KeyFiles) -> Result<SealingKeys, ConfigError> {
    if keys.keks.is_empty() {
        return Err(ConfigError::Missing { key: "keys.kek" });
    }
    let mut current = None;
    let mut retired = Vec::new();
    for (index, file) in keys.keks.iter().enumerate() {
        let contents =
            read_secret_file(&file.path, "keys.kek.path").map_err(entry("keys.kek", index))?;
        let mut bytes = Zeroizing::new([0; 32]);
        hex::decode_to_slice(contents.trim_ascii(), bytes.as_mut_slice()).map_err(|_| {
            ConfigError::Kek {
                index,
                reason: "not 64 hex digits",
            }
        })?;
        let key =
            KeyEncryptionKey::from_slice(file.id.clone(), bytes.as_slice()).map_err(|_| {
                ConfigError::Kek {
                    index,
                    reason: "not usable as a key",
                }
            })?;
        if current.is_none() && file.id == keys.current_kek {
            current = Some(key);
        } else {
            retired.push(key);
        }
    }
    let current = current.ok_or(invalid("keys.current_kek", "names no keys.kek id"))?;
    SealingKeys::new(current, retired).map_err(|_| invalid("keys.kek.id", "used twice"))
}

/// The signing credentials of `keys`, checked at `now` (record 0010, Private
/// key loading), in the order of the settings.
///
/// A retired credential is checked at a time within its certificate's
/// validity, so its expiry does not refuse it (record 0025).
///
/// # Errors
///
/// In a [`ConfigError::Entry`] that names the credential, what
/// [`read_secret_file`] refuses of a private key, [`ConfigError::Read`],
/// [`ConfigError::TooLarge`] or [`ConfigError::Unsafe`] for a certificate file,
/// and [`ConfigError::Invalid`] for a retired certificate whose `notBefore` is
/// after its `notAfter`; [`ConfigError::Credential`] for a credential that fails
/// another check, and
/// [`ConfigError::Missing`] without a credential that is not retired.
pub fn load_credentials(keys: &KeyFiles, now: OffsetDateTime) -> Result<Credentials, ConfigError> {
    let mut active = Vec::new();
    let mut retired = Vec::new();
    for (index, files) in keys.signing.iter().enumerate() {
        let in_entry = entry("keys.signing", index);
        let certificate =
            read_public_file(&files.certificate, "keys.signing.certificate").map_err(in_entry)?;
        let private_key =
            read_secret_file(&files.private_key, "keys.signing.private_key").map_err(in_entry)?;
        let refused = |source| ConfigError::Credential { index, source };
        let at = if files.retired {
            let der = certificate_der(&certificate).map_err(refused)?;
            certificate_validity(&der)
                .map_err(|error| match error {
                    PkiError::InvertedValidity => in_entry(invalid(
                        "keys.signing.certificate",
                        "notBefore is after notAfter",
                    )),
                    _ => refused(CredentialError::CertificateUnreadable),
                })?
                .clamp(now)
        } else {
            now
        };
        let credential =
            SigningCredential::from_pem_or_der(&certificate, &private_key, at).map_err(refused)?;
        if files.retired {
            retired.push(credential);
        } else {
            active.push(credential);
        }
    }
    if active.is_empty() {
        return Err(ConfigError::Missing {
            key: "keys.signing",
        });
    }
    Ok(Credentials { active, retired })
}

fn entry(list: &'static str, index: usize) -> impl Fn(ConfigError) -> ConfigError + Copy {
    move |source| ConfigError::Entry {
        list,
        index,
        source: Box::new(source),
    }
}

fn read_public_file(path: &Path, key: &'static str) -> Result<Zeroizing<Vec<u8>>, ConfigError> {
    let (file, _) = open_regular(path, key)?;
    read_bounded(file, key)
}

/// `path` opened, once its metadata, read before and after opening, shows a
/// regular file: opening a FIFO would block.
fn open_regular(path: &Path, key: &'static str) -> Result<(File, fs::Metadata), ConfigError> {
    let unreadable = |_| ConfigError::Read { key };
    let not_a_file = ConfigError::Unsafe {
        key,
        reason: "not a regular file",
    };
    if !fs::metadata(path).map_err(unreadable)?.is_file() {
        return Err(not_a_file);
    }
    let file = File::open(path).map_err(unreadable)?;
    let metadata = file.metadata().map_err(unreadable)?;
    if !metadata.is_file() {
        return Err(not_a_file);
    }
    Ok((file, metadata))
}

fn read_bounded(file: File, key: &'static str) -> Result<Zeroizing<Vec<u8>>, ConfigError> {
    let length = file
        .metadata()
        .map_err(|_| ConfigError::Read { key })?
        .len();
    // Sized ahead, so that reading a secret leaves no copy behind in a buffer
    // that was grown.
    let capacity = usize::try_from(length.min(MAX_FILE_BYTES)).unwrap_or_default() + 32;
    let mut contents = Zeroizing::new(Vec::with_capacity(capacity));
    file.take(MAX_FILE_BYTES + 1)
        .read_to_end(&mut contents)
        .map_err(|_| ConfigError::Read { key })?;
    if u64::try_from(contents.len()).map_or(true, |length| length > MAX_FILE_BYTES) {
        return Err(ConfigError::TooLarge { key });
    }
    Ok(contents)
}

fn line_of(text: &str, error: &toml::de::Error) -> Option<usize> {
    line_at(text.as_bytes(), error.span()?.start)
}

fn line_at(text: &[u8], offset: usize) -> Option<usize> {
    let before = text.get(..offset)?;
    Some(before.iter().filter(|byte| **byte == b'\n').count() + 1)
}

fn apply_variables(table: &mut toml::Table, env: &[(String, String)]) -> Result<(), ConfigError> {
    for (name, text) in env {
        if !name.starts_with(VARIABLE_PREFIX) || name == CONFIG_VARIABLE {
            continue;
        }
        let (path, key, kind) =
            setting(name).ok_or_else(|| ConfigError::UnknownVariable { name: name.clone() })?;
        let value =
            typed(kind, text).ok_or_else(|| ConfigError::InvalidVariable { name: name.clone() })?;
        let mut current = &mut *table;
        for part in path.split('.') {
            current = current
                .entry(part)
                .or_insert_with(|| toml::Value::Table(toml::Table::new()))
                .as_table_mut()
                .ok_or(ConfigError::Shape { line: None })?;
        }
        current.insert(key.to_owned(), value);
    }
    Ok(())
}

fn setting(variable: &str) -> Option<(&'static str, &'static str, Kind)> {
    OVERRIDABLE
        .iter()
        .flat_map(|(path, keys)| keys.iter().map(move |(key, kind)| (*path, *key, *kind)))
        .find(|(path, key, _)| {
            let name = format!("{VARIABLE_PREFIX}{}_{key}", path.replace('.', "_"));
            name.to_ascii_uppercase() == variable
        })
}

fn typed(kind: Kind, text: &str) -> Option<toml::Value> {
    match kind {
        Kind::Text => Some(toml::Value::String(text.to_owned())),
        Kind::Integer => text.parse().ok().map(toml::Value::Integer),
        Kind::Boolean => text.parse().ok().map(toml::Value::Boolean),
        Kind::List if text.trim().is_empty() => Some(toml::Value::Array(Vec::new())),
        Kind::List => Some(toml::Value::Array(
            text.split(',')
                .map(|item| toml::Value::String(item.trim().to_owned()))
                .collect(),
        )),
    }
}

fn build(raw: RawConfig, base: &Path) -> Result<Config, ConfigError> {
    let mut warnings = Vec::new();
    let service = service_settings(
        raw.service.unwrap_or_default(),
        raw.publication_limits.unwrap_or_default(),
        &mut warnings,
    )?;
    let database = store_options(raw.database.unwrap_or_default(), base)?;
    let storage_directory = required_path(
        base,
        raw.storage.unwrap_or_default().directory,
        "storage.directory",
    )?;
    let keys = key_files(raw.keys.unwrap_or_default(), base)?;
    let api = raw
        .server
        .map(|server| api_settings(server, &mut warnings))
        .transpose()?;
    let log = log_settings(&raw.log.unwrap_or_default())?;
    Ok(Config {
        service,
        database,
        storage_directory,
        keys,
        api,
        log,
        warnings,
    })
}

fn service_settings(
    raw: RawService,
    limits: RawLimits,
    warnings: &mut Vec<ConfigWarning>,
) -> Result<ServiceSettings, ConfigError> {
    let key = "service.public_base_url";
    let public_base_url = web_url(&required(raw.public_base_url, key)?, key)?;
    if has_scheme(&public_base_url, "http") {
        warnings.push(ConfigWarning::InsecureBaseUrl);
    }
    let provider = required(raw.provider, "service.provider")?;
    if UriStr::new(&provider).is_err() {
        return Err(invalid("service.provider", "not an absolute URI"));
    }
    let publication_redirect_base = raw
        .publication_redirect_base
        .map(|value| {
            let key = "service.publication_redirect_base";
            let url = web_url(&value, key)?;
            if has_scheme(&url, "https") {
                Ok(url)
            } else {
                Err(invalid(key, "not an https URL"))
            }
        })
        .transpose()?;
    let retention_days = count(
        raw.device_retention_days,
        DEFAULT_DEVICE_RETENTION_DAYS,
        MAX_DEVICE_RETENTION_DAYS,
        "service.device_retention_days",
    )?;
    let key = "service.rendered_cache_entries";
    let rendered_cache_entries = count(
        raw.rendered_cache_entries,
        DEFAULT_RENDERED_CACHE_ENTRIES,
        MAX_RENDERED_CACHE_ENTRIES,
        key,
    )?;
    Ok(ServiceSettings {
        public_base_url,
        provider,
        default_profile: raw
            .default_profile
            .unwrap_or_else(|| BASIC_PROFILE_URI.to_owned()),
        allow_test_profile: raw.allow_test_profile.unwrap_or(false),
        max_devices: count(
            raw.max_devices,
            DEFAULT_MAX_DEVICES,
            u32::MAX,
            "service.max_devices",
        )?,
        device_retention: time::Duration::days(retention_days.into()),
        publication_limits: publication_limits(limits)?,
        max_concurrent_publications: count(
            raw.max_concurrent_publications,
            DEFAULT_MAX_CONCURRENT_PUBLICATIONS,
            tokio::sync::Semaphore::MAX_PERMITS,
            "service.max_concurrent_publications",
        )?,
        rendered_cache_entries: NonZeroUsize::new(rendered_cache_entries)
            .ok_or(invalid(key, "must be at least 1"))?,
        publication_redirect_base,
    })
}

fn publication_limits(raw: RawLimits) -> Result<Limits, ConfigError> {
    let default = Limits::default();
    Ok(Limits {
        max_input_bytes: count(
            raw.max_input_bytes,
            default.max_input_bytes,
            u64::MAX,
            "publication_limits.max_input_bytes",
        )?,
        max_entries: count(
            raw.max_entries,
            default.max_entries,
            usize::MAX,
            "publication_limits.max_entries",
        )?,
        max_entry_bytes: count(
            raw.max_entry_bytes,
            default.max_entry_bytes,
            u64::MAX,
            "publication_limits.max_entry_bytes",
        )?,
        max_total_bytes: count(
            raw.max_total_bytes,
            default.max_total_bytes,
            u64::MAX,
            "publication_limits.max_total_bytes",
        )?,
        max_ratio: count(
            raw.max_ratio,
            default.max_ratio,
            u64::MAX,
            "publication_limits.max_ratio",
        )?,
        max_document_bytes: count(
            raw.max_document_bytes,
            default.max_document_bytes,
            u64::MAX,
            "publication_limits.max_document_bytes",
        )?,
        max_xml_depth: count(
            raw.max_xml_depth,
            default.max_xml_depth,
            MAX_XML_DEPTH_CEILING,
            "publication_limits.max_xml_depth",
        )?,
        max_xml_attributes: count(
            raw.max_xml_attributes,
            default.max_xml_attributes,
            usize::MAX,
            "publication_limits.max_xml_attributes",
        )?,
        max_xml_nodes: count(
            raw.max_xml_nodes,
            default.max_xml_nodes,
            usize::MAX,
            "publication_limits.max_xml_nodes",
        )?,
    })
}

fn store_options(raw: RawDatabase, base: &Path) -> Result<StoreOptions, ConfigError> {
    let url = match (raw.url, raw.url_file) {
        (Some(url), None) => {
            if holds_password(&url) {
                return Err(ConfigError::Unsafe {
                    key: "database.url",
                    reason: "holds a password; put the URL in database.url_file",
                });
            }
            url
        }
        (None, Some(file)) => {
            let key = "database.url_file";
            let contents = read_secret_file(&required_path(base, Some(file), key)?, key)?;
            std::str::from_utf8(contents.trim_ascii())
                .map_err(|_| invalid(key, "not UTF-8"))?
                .to_owned()
        }
        _ => return Err(invalid("database", "set exactly one of url and url_file")),
    };
    let mut options = StoreOptions::new(url);
    options
        .engine()
        .map_err(|_| invalid("database.url", "not a postgres or sqlite URL"))?;
    options.max_connections = count(
        raw.max_connections,
        options.max_connections,
        MAX_DATABASE_CONNECTIONS,
        "database.max_connections",
    )?;
    options.lock_timeout = Duration::from_secs(count(
        raw.lock_timeout_seconds,
        options.lock_timeout.as_secs(),
        MAX_LOCK_TIMEOUT_SECONDS,
        "database.lock_timeout_seconds",
    )?);
    Ok(options)
}

/// Whether the URL holds a password, in its user information or in the query
/// parameter the PostgreSQL driver also reads it from.
fn holds_password(url: &str) -> bool {
    // A URL parser drops tabs and line breaks before it reads the URL.
    let url: String = url
        .chars()
        .filter(|c| !matches!(c, '\t' | '\n' | '\r'))
        .collect();
    let in_user_information = authority(&url)
        .and_then(|authority| authority.rsplit_once('@'))
        .is_some_and(|(user_information, _)| user_information.contains(':'));
    let in_query = url.split_once('?').is_some_and(|(_, query)| {
        query
            .split('&')
            .filter_map(|pair| pair.split('=').next())
            .any(|name| percent_decoded(name) == b"password")
    });
    in_user_information || in_query
}

fn percent_decoded(text: &str) -> Vec<u8> {
    let mut parts = text.split('%');
    let mut decoded = parts.next().unwrap_or_default().as_bytes().to_vec();
    for part in parts {
        let mut byte = [0];
        match part.as_bytes().split_at_checked(2) {
            Some((digits, rest)) if hex::decode_to_slice(digits, &mut byte).is_ok() => {
                decoded.extend_from_slice(&byte);
                decoded.extend_from_slice(rest);
            }
            _ => {
                decoded.push(b'%');
                decoded.extend_from_slice(part.as_bytes());
            }
        }
    }
    decoded
}

fn key_files(raw: RawKeys, base: &Path) -> Result<KeyFiles, ConfigError> {
    let key = "keys.current_kek";
    let current_kek = key_id(&required(raw.current_kek, key)?, key)?;
    if raw.kek.is_empty() {
        return Err(ConfigError::Missing { key: "keys.kek" });
    }
    let mut keks: Vec<KekFile> = Vec::with_capacity(raw.kek.len());
    for kek in raw.kek {
        let key = "keys.kek.id";
        let id = key_id(&required(kek.id, key)?, key)?;
        if keks.iter().any(|other| other.id == id) {
            return Err(invalid(key, "used twice"));
        }
        let path = required_path(base, kek.path, "keys.kek.path")?;
        keks.push(KekFile { id, path });
    }
    if !keks.iter().any(|kek| kek.id == current_kek) {
        return Err(invalid("keys.current_kek", "names no keys.kek id"));
    }
    let signing = raw
        .signing
        .into_iter()
        .map(|credential| {
            Ok(CredentialFiles {
                certificate: required_path(
                    base,
                    credential.certificate,
                    "keys.signing.certificate",
                )?,
                private_key: required_path(
                    base,
                    credential.private_key,
                    "keys.signing.private_key",
                )?,
                retired: credential.retired,
            })
        })
        .collect::<Result<Vec<_>, ConfigError>>()?;
    if signing.iter().all(|credential| credential.retired) {
        return Err(ConfigError::Missing {
            key: "keys.signing",
        });
    }
    Ok(KeyFiles {
        current_kek,
        keks,
        signing,
    })
}

fn api_settings(
    raw: RawServer,
    warnings: &mut Vec<ConfigWarning>,
) -> Result<ApiSettings, ConfigError> {
    let key = "server.reader_address";
    let reader_address = socket_address(&required(raw.reader_address, key)?, key)?;
    let key = "server.admin_address";
    let admin_address = socket_address(
        raw.admin_address
            .as_deref()
            .unwrap_or(DEFAULT_ADMIN_ADDRESS),
        key,
    )?;
    if overlap(admin_address, reader_address) {
        return Err(invalid(key, "overlaps server.reader_address"));
    }
    if !admin_address.ip().to_canonical().is_loopback() {
        warnings.push(ConfigWarning::AdminNotLoopback);
    }
    let key = "server.admin_token_sha256";
    let admin_tokens = AdminTokens::from_hex_hashes(&required(raw.admin_token_sha256, key)?)
        .map_err(|error| match error {
            AuthError::NoToken => ConfigError::Missing { key },
            AuthError::InvalidHash { .. } => invalid(key, "not a SHA-256 in 64 hex digits"),
        })?;
    let trusted_proxies = raw
        .trusted_proxies
        .unwrap_or_default()
        .iter()
        .map(|address| {
            address
                .parse::<IpAddr>()
                .map_err(|_| invalid("server.trusted_proxies", "not an IP address"))
        })
        .collect::<Result<_, _>>()?;
    let rate_limit = raw.rate_limit.unwrap_or_default();
    Ok(ApiSettings {
        reader_address,
        admin_address,
        admin_tokens,
        trusted_proxies,
        rate_limit: RateLimit {
            per_minute: non_zero(
                rate_limit.per_minute,
                DEFAULT_RATE_PER_MINUTE,
                "server.rate_limit.per_minute",
            )?,
            burst: non_zero(
                rate_limit.burst,
                DEFAULT_RATE_BURST,
                "server.rate_limit.burst",
            )?,
        },
        request_timeout: Duration::from_secs(count(
            raw.request_timeout_seconds,
            DEFAULT_REQUEST_TIMEOUT_SECONDS,
            MAX_REQUEST_TIMEOUT_SECONDS,
            "server.request_timeout_seconds",
        )?),
    })
}

/// Whether listening on both would clash: the same address, or the same
/// non-zero port where the addresses are equal or one is unspecified.
fn overlap(one: SocketAddr, other: SocketAddr) -> bool {
    let (one_ip, other_ip) = (one.ip().to_canonical(), other.ip().to_canonical());
    one_ip == other_ip && one.port() == other.port()
        || one.port() != 0
            && one.port() == other.port()
            && (one_ip.is_unspecified() || other_ip.is_unspecified())
}

fn log_settings(raw: &RawLog) -> Result<LogSettings, ConfigError> {
    let level = match raw.level.as_deref() {
        Some("error") => LogLevel::Error,
        Some("warn") => LogLevel::Warn,
        None | Some("info") => LogLevel::Info,
        Some("debug") => LogLevel::Debug,
        Some(_) => return Err(invalid("log.level", "not error, warn, info or debug")),
    };
    let format = match raw.format.as_deref() {
        None | Some("text") => LogFormat::Text,
        Some("json") => LogFormat::Json,
        Some(_) => return Err(invalid("log.format", "not text or json")),
    };
    Ok(LogSettings { level, format })
}

fn invalid(key: &'static str, reason: &'static str) -> ConfigError {
    ConfigError::Invalid { key, reason }
}

fn required<T>(value: Option<T>, key: &'static str) -> Result<T, ConfigError> {
    value.ok_or(ConfigError::Missing { key })
}

fn required_path(
    base: &Path,
    value: Option<String>,
    key: &'static str,
) -> Result<PathBuf, ConfigError> {
    let value = required(value, key)?;
    if value.is_empty() {
        return Err(invalid(key, "an empty path"));
    }
    Ok(base.join(value))
}

/// An integer setting from 1 to `max`, or `default` when it is not set.
fn count<T>(value: Option<i64>, default: T, max: T, key: &'static str) -> Result<T, ConfigError>
where
    T: TryFrom<i64> + PartialOrd,
{
    let Some(value) = value else {
        return Ok(default);
    };
    if value < 1 {
        return Err(invalid(key, "must be at least 1"));
    }
    T::try_from(value)
        .ok()
        .filter(|value| *value <= max)
        .ok_or(invalid(key, "too large"))
}

fn non_zero(
    value: Option<i64>,
    default: u32,
    key: &'static str,
) -> Result<NonZeroU32, ConfigError> {
    NonZeroU32::new(count(value, default, u32::MAX, key)?).ok_or(invalid(key, "must be at least 1"))
}

fn key_id(text: &str, key: &'static str) -> Result<KeyId, ConfigError> {
    KeyId::new(text).map_err(|_| invalid(key, "not a key ID"))
}

fn socket_address(text: &str, key: &'static str) -> Result<SocketAddr, ConfigError> {
    text.parse()
        .map_err(|_| invalid(key, "not an IP address and a port"))
}

/// An `http` or `https` URL that links are built on, without a trailing `/`.
fn web_url(value: &str, key: &'static str) -> Result<String, ConfigError> {
    if StatusSettings::new(value).is_err() {
        return Err(invalid(
            key,
            "not an http or https URL with a host and without a query, a fragment or a brace",
        ));
    }
    // Every licence would publish it, and RFC 9110 §4.2.4 deprecates it.
    if authority(value).is_some_and(|authority| authority.contains('@')) {
        return Err(invalid(key, "holds user information"));
    }
    Ok(value.trim_end_matches('/').to_owned())
}

fn has_scheme(url: &str, scheme: &str) -> bool {
    url.split_once(':')
        .is_some_and(|(found, _)| found.eq_ignore_ascii_case(scheme))
}

fn authority(url: &str) -> Option<&str> {
    url.split_once("://")
        .and_then(|(_, rest)| rest.split(['/', '?', '#']).next())
}

/// Why [`open_service`] did not open the service.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum OpenError {
    /// A key file could not be loaded.
    #[error(transparent)]
    Config(#[from] ConfigError),
    /// The service refused to start.
    #[error(transparent)]
    Start(#[from] crate::service::StartError),
}

/// Loads the sealing keys and the signing credentials of `config`, checked at
/// `now`, and starts the service with `profiles`.
///
/// # Errors
///
/// [`OpenError::Config`] with what [`load_sealing_keys`] or
/// [`load_credentials`] refuses; [`OpenError::Start`] with what
/// [`Service::open`](crate::service::Service::open) refuses.
pub async fn open_service(
    config: &Config,
    profiles: lcp_crypto::profile::Profiles,
    now: OffsetDateTime,
) -> Result<crate::service::Service, OpenError> {
    let sealing = load_sealing_keys(&config.keys)?;
    let credentials = load_credentials(&config.keys, now)?;
    let service = crate::service::Service::open(crate::service::ServiceParts {
        settings: config.service.clone(),
        database: config.database.clone(),
        storage_directory: config.storage_directory.clone(),
        sealing,
        credentials,
        profiles,
    })
    .await?;
    Ok(service)
}

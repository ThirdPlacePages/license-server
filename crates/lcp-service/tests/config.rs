//! Tests of the configuration loader: the file, the variables, the start-up
//! refusals and the key files (records 0010, 0012, 0024 and 0025).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::error::Error as _;
use std::fs;
use std::net::IpAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

use lcp_crypto::signing::CredentialError;
use lcp_publication::limits::Limits;
use lcp_service::config::{
    Config, ConfigError, ConfigWarning, config_path, load, load_credentials, load_from_str,
    load_sealing_keys, read_secret_file,
};
use lcp_service::settings::{LogFormat, LogLevel};
use lcp_store::store::Engine;
use lcp_test_support::certs::{ChainOptions, chain, chain_with, shared_chain};
use proptest::prelude::*;
use time::OffsetDateTime;

static DIRS: AtomicU64 = AtomicU64::new(0);

const BASIC_PROFILE: &str = "http://readium.org/lcp/basic-profile";
const KEK: &str = "8f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";
const PASSWORD: &str = "s3cret-database-password";
const HASH: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

const MINIMAL: &str = r#"
[service]
public_base_url = "https://lcp.example.org"
provider = "https://provider.example.org"

[database]
url = "sqlite:///var/lib/lcp/lcp.sqlite"

[storage]
directory = "publications"

[keys]
current_kek = "kek-1"

[[keys.kek]]
id = "kek-1"
path = "kek-1.hex"

[[keys.signing]]
certificate = "provider.pem"
private_key = "provider-key.pem"
"#;

const SERVER: &str = r#"
[server]
reader_address = "0.0.0.0:8080"
admin_token_sha256 = ["ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"]
"#;

/// A directory holding the files the minimal configuration names, removed when
/// dropped.
struct Dir(PathBuf);

impl Dir {
    fn empty() -> Self {
        let path = std::env::temp_dir().join(format!(
            "lcp-service-config-{}-{}-{}",
            std::process::id(),
            OffsetDateTime::now_utc().unix_timestamp_nanos(),
            DIRS.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir(&path).unwrap();
        Self(path)
    }

    fn new() -> Self {
        let dir = Self::empty();
        let provider = &shared_chain().provider;
        dir.write("kek-1.hex", KEK.as_bytes(), 0o600);
        dir.write("provider.pem", provider.certificate_pem.as_bytes(), 0o644);
        dir.write(
            "provider-key.pem",
            provider.private_key_pkcs8_pem.as_bytes(),
            0o600,
        );
        dir
    }

    fn path(&self) -> &Path {
        &self.0
    }

    fn write(&self, name: &str, contents: &[u8], mode: u32) -> PathBuf {
        let path = self.0.join(name);
        let _ = fs::remove_file(&path);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        std::io::Write::write_all(&mut options.open(&path).unwrap(), contents).unwrap();
        // Set after writing, so the umask has no say.
        #[cfg(unix)]
        fs::set_permissions(&path, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
        #[cfg(not(unix))]
        let _ = mode;
        path
    }

    fn load(&self, text: &str) -> Result<Config, ConfigError> {
        load_from_str(text, self.path(), &[])
    }

    fn load_with(&self, text: &str, variables: &[(&str, &str)]) -> Result<Config, ConfigError> {
        load_from_str(text, self.path(), &env(variables))
    }
}

impl Drop for Dir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn env(variables: &[(&str, &str)]) -> Vec<(String, String)> {
    variables
        .iter()
        .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
        .collect()
}

fn replaced(text: &str, old: &str, new: &str) -> String {
    assert!(text.contains(old), "{old}");
    text.replacen(old, new, 1)
}

fn minimal(old: &str, new: &str) -> String {
    replaced(MINIMAL, old, new)
}

fn with_server(old: &str, new: &str) -> String {
    replaced(&format!("{MINIMAL}{SERVER}"), old, new)
}

fn in_table(table: &str, line: &str) -> String {
    let header = format!("[{table}]\n");
    minimal(&header, &format!("{header}{line}\n"))
}

#[track_caller]
fn assert_missing(result: Result<Config, ConfigError>, expected: &str) {
    match result {
        Err(ConfigError::Missing { key }) => assert_eq!(key, expected),
        other => panic!("expected {expected} to be missing: {other:?}"),
    }
}

#[track_caller]
fn assert_invalid(result: Result<Config, ConfigError>, expected: &str) {
    match result {
        Err(ConfigError::Invalid { key, .. }) => assert_eq!(key, expected),
        other => panic!("expected {expected} to be invalid: {other:?}"),
    }
}

#[track_caller]
fn assert_unsafe(result: Result<Config, ConfigError>, expected: &str) {
    match result {
        Err(ConfigError::Unsafe { key, .. }) => assert_eq!(key, expected),
        other => panic!("expected {expected} to be unsafe: {other:?}"),
    }
}

#[test]
fn loads_a_minimal_file() {
    let dir = Dir::new();
    let file = dir.write("lcp.toml", MINIMAL.as_bytes(), 0o644);
    let path = config_path(Some(file), &[]).unwrap();
    let config = load(&path, &[]).unwrap();

    let service = &config.service;
    assert_eq!(service.public_base_url, "https://lcp.example.org");
    assert_eq!(service.provider, "https://provider.example.org");
    assert_eq!(service.default_profile, BASIC_PROFILE);
    assert!(!service.allow_test_profile);
    assert_eq!(service.max_devices, 10);
    assert_eq!(service.device_retention, time::Duration::days(30));
    assert_eq!(service.publication_limits, Limits::default());
    assert_eq!(service.max_concurrent_publications, 2);
    assert_eq!(service.rendered_cache_entries.get(), 1000);
    assert_eq!(service.publication_redirect_base, None);

    assert_eq!(config.database.url, "sqlite:///var/lib/lcp/lcp.sqlite");
    assert_eq!(config.database.engine().unwrap(), Engine::Sqlite);
    assert_eq!(config.database.max_connections, 10);
    assert_eq!(config.database.lock_timeout, Duration::from_secs(5));
    assert_eq!(config.storage_directory, dir.path().join("publications"));
    assert_eq!(config.keys.current_kek.as_str(), "kek-1");
    assert_eq!(config.keys.keks.len(), 1);
    assert_eq!(config.keys.keks[0].path, dir.path().join("kek-1.hex"));
    assert_eq!(config.keys.signing.len(), 1);
    assert!(!config.keys.signing[0].retired);
    assert!(config.api.is_none());
    assert_eq!(config.log.level, LogLevel::Info);
    assert_eq!(config.log.format, LogFormat::Text);
    assert!(config.warnings.is_empty());
}

#[test]
fn loads_the_server_table_with_its_defaults() {
    let dir = Dir::new();
    let api = dir
        .load(&format!("{MINIMAL}{SERVER}"))
        .unwrap()
        .api
        .unwrap();
    assert_eq!(api.reader_address, "0.0.0.0:8080".parse().unwrap());
    assert_eq!(api.admin_address, "127.0.0.1:8081".parse().unwrap());
    assert_eq!(api.admin_tokens.len(), 1);
    assert!(api.admin_tokens.verify("abc"));
    assert!(api.trusted_proxies.is_empty());
    assert_eq!(api.rate_limit.per_minute.get(), 120);
    assert_eq!(api.rate_limit.burst.get(), 60);
    assert_eq!(api.request_timeout, Duration::from_secs(30));
}

#[test]
fn resolves_config_path() {
    let variables = env(&[("LCP_CONFIG", "/etc/lcp/lcp.toml")]);
    assert_eq!(
        config_path(None, &variables).unwrap(),
        PathBuf::from("/etc/lcp/lcp.toml")
    );
    assert_eq!(
        config_path(Some("here.toml".into()), &variables).unwrap(),
        PathBuf::from("here.toml")
    );
    assert!(matches!(
        config_path(None, &[]),
        Err(ConfigError::NoConfigFile)
    ));
    assert!(matches!(
        config_path(None, &env(&[("LCP_CONFIG", "")])),
        Err(ConfigError::NoConfigFile)
    ));
}

#[test]
fn variables_override_each_kind() {
    let dir = Dir::new();
    let tokens = format!("{HASH}, {}", "0".repeat(64));
    let config = dir
        .load_with(
            MINIMAL,
            &[
                ("LCP_CONFIG", "/ignored"),
                ("PATH", "/ignored"),
                ("LCP_SERVICE_PROVIDER", "urn:example:provider"),
                ("LCP_SERVICE_MAX_DEVICES", "3"),
                ("LCP_SERVICE_ALLOW_TEST_PROFILE", "true"),
                ("LCP_SERVER_READER_ADDRESS", "[::]:9000"),
                ("LCP_SERVER_ADMIN_TOKEN_SHA256", &tokens),
                ("LCP_SERVER_TRUSTED_PROXIES", "10.0.0.1,::1"),
                ("LCP_SERVER_RATE_LIMIT_PER_MINUTE", "7"),
            ],
        )
        .unwrap();
    assert_eq!(config.service.provider, "urn:example:provider");
    assert_eq!(config.service.max_devices, 3);
    assert!(config.service.allow_test_profile);
    let api = config.api.unwrap();
    assert_eq!(api.admin_tokens.len(), 2);
    assert_eq!(
        api.trusted_proxies,
        ["10.0.0.1", "::1"].map(|a| a.parse::<IpAddr>().unwrap())
    );
    assert_eq!(api.rate_limit.per_minute.get(), 7);

    let empty_list = dir
        .load_with(
            &format!("{MINIMAL}{SERVER}trusted_proxies = [\"10.0.0.1\"]\n"),
            &[("LCP_SERVER_TRUSTED_PROXIES", "")],
        )
        .unwrap();
    assert!(empty_list.api.unwrap().trusted_proxies.is_empty());
}

#[test]
fn every_scalar_setting_has_a_variable() {
    let dir = Dir::new();
    dir.write("kek-2.hex", KEK.as_bytes(), 0o600);
    let text = format!("{MINIMAL}\n[[keys.kek]]\nid = \"kek-2\"\npath = \"kek-2.hex\"\n");
    let config = dir
        .load_with(
            &text,
            &[
                ("LCP_SERVICE_PUBLIC_BASE_URL", "https://other.example.org/"),
                ("LCP_SERVICE_PROVIDER", "urn:example:provider"),
                ("LCP_SERVICE_DEFAULT_PROFILE", "urn:example:profile"),
                ("LCP_SERVICE_ALLOW_TEST_PROFILE", "false"),
                ("LCP_SERVICE_MAX_DEVICES", "1"),
                ("LCP_SERVICE_DEVICE_RETENTION_DAYS", "2"),
                ("LCP_SERVICE_MAX_CONCURRENT_PUBLICATIONS", "3"),
                ("LCP_SERVICE_RENDERED_CACHE_ENTRIES", "4"),
                (
                    "LCP_SERVICE_PUBLICATION_REDIRECT_BASE",
                    "https://files.example.org/lcp/",
                ),
                ("LCP_PUBLICATION_LIMITS_MAX_INPUT_BYTES", "5"),
                ("LCP_PUBLICATION_LIMITS_MAX_ENTRIES", "6"),
                ("LCP_PUBLICATION_LIMITS_MAX_ENTRY_BYTES", "7"),
                ("LCP_PUBLICATION_LIMITS_MAX_TOTAL_BYTES", "8"),
                ("LCP_PUBLICATION_LIMITS_MAX_RATIO", "9"),
                ("LCP_PUBLICATION_LIMITS_MAX_DOCUMENT_BYTES", "10"),
                ("LCP_PUBLICATION_LIMITS_MAX_XML_DEPTH", "11"),
                ("LCP_PUBLICATION_LIMITS_MAX_XML_ATTRIBUTES", "12"),
                ("LCP_PUBLICATION_LIMITS_MAX_XML_NODES", "13"),
                ("LCP_DATABASE_URL", "postgres://lcp@localhost/lcp"),
                ("LCP_DATABASE_MAX_CONNECTIONS", "14"),
                ("LCP_DATABASE_LOCK_TIMEOUT_SECONDS", "15"),
                ("LCP_STORAGE_DIRECTORY", "elsewhere"),
                ("LCP_KEYS_CURRENT_KEK", "kek-2"),
                ("LCP_SERVER_READER_ADDRESS", "127.0.0.1:1"),
                ("LCP_SERVER_ADMIN_ADDRESS", "127.0.0.1:2"),
                ("LCP_SERVER_ADMIN_TOKEN_SHA256", HASH),
                ("LCP_SERVER_TRUSTED_PROXIES", "127.0.0.1"),
                ("LCP_SERVER_REQUEST_TIMEOUT_SECONDS", "16"),
                ("LCP_SERVER_RATE_LIMIT_PER_MINUTE", "17"),
                ("LCP_SERVER_RATE_LIMIT_BURST", "18"),
                ("LCP_LOG_LEVEL", "debug"),
                ("LCP_LOG_FORMAT", "json"),
            ],
        )
        .unwrap();

    let service = &config.service;
    assert_eq!(service.public_base_url, "https://other.example.org");
    assert_eq!(service.default_profile, "urn:example:profile");
    assert_eq!(service.max_devices, 1);
    assert_eq!(service.device_retention, time::Duration::days(2));
    assert_eq!(service.max_concurrent_publications, 3);
    assert_eq!(service.rendered_cache_entries.get(), 4);
    assert_eq!(
        service.publication_redirect_base.as_deref(),
        Some("https://files.example.org/lcp")
    );
    assert_eq!(
        service.publication_limits,
        Limits {
            max_input_bytes: 5,
            max_entries: 6,
            max_entry_bytes: 7,
            max_total_bytes: 8,
            max_ratio: 9,
            max_document_bytes: 10,
            max_xml_depth: 11,
            max_xml_attributes: 12,
            max_xml_nodes: 13,
        }
    );
    assert_eq!(config.database.engine().unwrap(), Engine::Postgres);
    assert_eq!(config.database.max_connections, 14);
    assert_eq!(config.database.lock_timeout, Duration::from_secs(15));
    assert_eq!(config.storage_directory, dir.path().join("elsewhere"));
    assert_eq!(config.keys.current_kek.as_str(), "kek-2");
    let api = config.api.unwrap();
    assert_eq!(api.reader_address.port(), 1);
    assert_eq!(api.admin_address.port(), 2);
    assert_eq!(api.request_timeout, Duration::from_secs(16));
    assert_eq!(api.rate_limit.per_minute.get(), 17);
    assert_eq!(api.rate_limit.burst.get(), 18);
    assert_eq!(config.log.level, LogLevel::Debug);
    assert_eq!(config.log.format, LogFormat::Json);

    dir.write("database-url", b"sqlite:lcp.sqlite\n", 0o600);
    let text = minimal("url = \"sqlite:///var/lib/lcp/lcp.sqlite\"\n", "");
    let config = dir
        .load_with(&text, &[("LCP_DATABASE_URL_FILE", "database-url")])
        .unwrap();
    assert_eq!(config.database.url, "sqlite:lcp.sqlite");
}

#[test]
fn refuses_unknown_key() {
    let dir = Dir::new();
    for text in [
        in_table("service", "max_device = 5"),
        in_table("storage", "path = \"x\""),
        format!("{MINIMAL}\n[sevice]\nmax_devices = 5\n"),
        format!("{MINIMAL}\n[[keys.kek]]\nid = \"b\"\npath = \"b\"\nkey = \"00\"\n"),
        format!("{MINIMAL}{SERVER}admin_tokens = []\n"),
    ] {
        assert!(
            matches!(dir.load(&text), Err(ConfigError::Shape { line: Some(_) })),
            "{text}"
        );
    }
    let text = in_table("service", "max_devices = \"ten\"");
    assert!(matches!(
        dir.load(&text),
        Err(ConfigError::Shape { line: Some(3) })
    ));
    assert!(matches!(
        dir.load("[service]\nprovider = \n"),
        Err(ConfigError::Syntax { line: Some(2) })
    ));
}

#[test]
fn refuses_unknown_variable() {
    let dir = Dir::new();
    for name in ["LCP_DATABSE_URL", "LCP_", "LCP_KEYS_KEK", "LCP_DATABASE"] {
        match dir.load_with(MINIMAL, &[(name, "x")]) {
            Err(ConfigError::UnknownVariable { name: found }) => assert_eq!(found, name),
            other => panic!("{name}: {other:?}"),
        }
    }
}

#[test]
fn refuses_invalid_variable() {
    let dir = Dir::new();
    for (name, value) in [
        ("LCP_SERVICE_MAX_DEVICES", "ten"),
        ("LCP_SERVICE_MAX_DEVICES", ""),
        ("LCP_SERVICE_ALLOW_TEST_PROFILE", "yes"),
        ("LCP_DATABASE_MAX_CONNECTIONS", "99999999999999999999"),
    ] {
        match dir.load_with(MINIMAL, &[(name, value)]) {
            Err(ConfigError::InvalidVariable { name: found }) => assert_eq!(found, name),
            other => panic!("{name}={value}: {other:?}"),
        }
    }
}

#[test]
fn refuses_missing_required_keys() {
    let dir = Dir::new();
    for (line, key) in [
        (
            "public_base_url = \"https://lcp.example.org\"\n",
            "service.public_base_url",
        ),
        (
            "provider = \"https://provider.example.org\"\n",
            "service.provider",
        ),
        ("directory = \"publications\"\n", "storage.directory"),
        ("current_kek = \"kek-1\"\n", "keys.current_kek"),
        ("id = \"kek-1\"\n", "keys.kek.id"),
        ("path = \"kek-1.hex\"\n", "keys.kek.path"),
        (
            "certificate = \"provider.pem\"\n",
            "keys.signing.certificate",
        ),
        (
            "private_key = \"provider-key.pem\"\n",
            "keys.signing.private_key",
        ),
    ] {
        assert_missing(dir.load(&minimal(line, "")), key);
    }
    assert_missing(dir.load(""), "service.public_base_url");
    assert_invalid(
        dir.load(&minimal("\"publications\"", "\"\"")),
        "storage.directory",
    );
}

#[test]
fn database_takes_exactly_one_of_url_and_url_file() {
    let dir = Dir::new();
    let line = "url = \"sqlite:///var/lib/lcp/lcp.sqlite\"\n";
    assert_invalid(dir.load(&minimal(line, "")), "database");
    assert_invalid(
        dir.load(&minimal(line, &format!("{line}url_file = \"x\"\n"))),
        "database",
    );
}

#[test]
fn refuses_a_password_in_the_url() {
    let dir = Dir::new();
    for url in [
        "postgres://lcp:secret@localhost/lcp",
        "postgresql://lcp:@localhost/lcp",
        "postgres://lcp:se@cret@localhost:5432/lcp",
        "postgres://lcp@localhost/lcp?password=secret",
        "postgres://lcp@localhost/lcp?sslmode=disable&pass%77ord=secret",
    ] {
        assert_unsafe(
            dir.load_with(MINIMAL, &[("LCP_DATABASE_URL", url)]),
            "database.url",
        );
    }
    for url in [
        "postgres://lcp@localhost:5432/lcp",
        "postgres://localhost:5432/lcp?application_name=a@b",
        "postgres://[::1]:5432/lcp",
        "sqlite::memory:",
    ] {
        dir.load_with(MINIMAL, &[("LCP_DATABASE_URL", url)])
            .unwrap();
    }
}

#[test]
fn takes_a_password_from_url_file() {
    let dir = Dir::new();
    let url = format!("postgres://lcp:{PASSWORD}@localhost/lcp");
    dir.write("database-url", format!(" {url}\n").as_bytes(), 0o600);
    let text = minimal(
        "url = \"sqlite:///var/lib/lcp/lcp.sqlite\"",
        "url_file = \"database-url\"",
    );
    let config = dir.load(&text).unwrap();
    assert_eq!(config.database.url, url);
    assert!(!format!("{config:?}").contains(PASSWORD));
}

#[test]
fn refuses_a_url_of_no_engine() {
    let dir = Dir::new();
    for url in ["mysql://localhost/lcp", "lcp.sqlite", ""] {
        assert_invalid(
            dir.load_with(MINIMAL, &[("LCP_DATABASE_URL", url)]),
            "database.url",
        );
    }
    dir.write("database-url", b"\xff\xfe", 0o600);
    let text = minimal(
        "url = \"sqlite:///var/lib/lcp/lcp.sqlite\"",
        "url_file = \"database-url\"",
    );
    assert_invalid(dir.load(&text), "database.url_file");
}

#[test]
fn refuses_a_bad_base_url() {
    let dir = Dir::new();
    for url in [
        "",
        "lcp.example.org",
        "ftp://lcp.example.org",
        "https://",
        "https:///lcp",
        "https://lcp.example.org?a=b",
        "https://lcp.example.org#top",
        "https://lcp.example.org/{id}",
        "https://lcp.example.org/a b",
        "https://lcp.example.org/\u{7}",
        "https://user@lcp.example.org",
        "https://user:pass@lcp.example.org",
    ] {
        for (variable, key) in [
            ("LCP_SERVICE_PUBLIC_BASE_URL", "service.public_base_url"),
            (
                "LCP_SERVICE_PUBLICATION_REDIRECT_BASE",
                "service.publication_redirect_base",
            ),
        ] {
            assert_invalid(dir.load_with(MINIMAL, &[(variable, url)]), key);
        }
    }
    assert_invalid(
        dir.load_with(
            MINIMAL,
            &[(
                "LCP_SERVICE_PUBLICATION_REDIRECT_BASE",
                "http://files.example.org",
            )],
        ),
        "service.publication_redirect_base",
    );
}

#[test]
fn refuses_a_provider_that_is_no_uri() {
    let dir = Dir::new();
    for provider in ["", "provider.example.org", "/provider", "urn:a b"] {
        assert_invalid(
            dir.load_with(MINIMAL, &[("LCP_SERVICE_PROVIDER", provider)]),
            "service.provider",
        );
    }
}

#[test]
fn refuses_zero_and_negative_values() {
    let dir = Dir::new();
    for (variable, key) in [
        ("LCP_SERVICE_MAX_DEVICES", "service.max_devices"),
        (
            "LCP_SERVICE_DEVICE_RETENTION_DAYS",
            "service.device_retention_days",
        ),
        (
            "LCP_SERVICE_MAX_CONCURRENT_PUBLICATIONS",
            "service.max_concurrent_publications",
        ),
        (
            "LCP_SERVICE_RENDERED_CACHE_ENTRIES",
            "service.rendered_cache_entries",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_INPUT_BYTES",
            "publication_limits.max_input_bytes",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_ENTRIES",
            "publication_limits.max_entries",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_ENTRY_BYTES",
            "publication_limits.max_entry_bytes",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_TOTAL_BYTES",
            "publication_limits.max_total_bytes",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_RATIO",
            "publication_limits.max_ratio",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_DOCUMENT_BYTES",
            "publication_limits.max_document_bytes",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_XML_DEPTH",
            "publication_limits.max_xml_depth",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_XML_ATTRIBUTES",
            "publication_limits.max_xml_attributes",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_XML_NODES",
            "publication_limits.max_xml_nodes",
        ),
        ("LCP_DATABASE_MAX_CONNECTIONS", "database.max_connections"),
        (
            "LCP_DATABASE_LOCK_TIMEOUT_SECONDS",
            "database.lock_timeout_seconds",
        ),
        (
            "LCP_SERVER_REQUEST_TIMEOUT_SECONDS",
            "server.request_timeout_seconds",
        ),
        (
            "LCP_SERVER_RATE_LIMIT_PER_MINUTE",
            "server.rate_limit.per_minute",
        ),
        ("LCP_SERVER_RATE_LIMIT_BURST", "server.rate_limit.burst"),
    ] {
        for value in ["0", "-1"] {
            assert_invalid(
                dir.load_with(&format!("{MINIMAL}{SERVER}"), &[(variable, value)]),
                key,
            );
        }
    }
}

#[test]
fn refuses_values_over_their_ceilings() {
    let dir = Dir::new();
    for (variable, highest, over, key) in [
        (
            "LCP_SERVICE_DEVICE_RETENTION_DAYS",
            "36500",
            "36501",
            "service.device_retention_days",
        ),
        (
            "LCP_SERVICE_RENDERED_CACHE_ENTRIES",
            "1000000",
            "1000001",
            "service.rendered_cache_entries",
        ),
        (
            "LCP_SERVICE_MAX_DEVICES",
            "4294967295",
            "4294967296",
            "service.max_devices",
        ),
        (
            "LCP_PUBLICATION_LIMITS_MAX_XML_DEPTH",
            "256",
            "257",
            "publication_limits.max_xml_depth",
        ),
        (
            "LCP_DATABASE_MAX_CONNECTIONS",
            "10000",
            "10001",
            "database.max_connections",
        ),
        (
            "LCP_DATABASE_LOCK_TIMEOUT_SECONDS",
            "2147483",
            "2147484",
            "database.lock_timeout_seconds",
        ),
    ] {
        dir.load_with(MINIMAL, &[(variable, highest)]).unwrap();
        assert_invalid(dir.load_with(MINIMAL, &[(variable, over)]), key);
    }
    let server = format!("{MINIMAL}{SERVER}");
    let variable = "LCP_SERVER_REQUEST_TIMEOUT_SECONDS";
    let api = dir.load_with(&server, &[(variable, "3600")]).unwrap().api;
    assert_eq!(api.unwrap().request_timeout, Duration::from_secs(3600));
    assert_invalid(
        dir.load_with(&server, &[(variable, "3601")]),
        "server.request_timeout_seconds",
    );
    assert_invalid(
        dir.load_with(
            MINIMAL,
            &[(
                "LCP_SERVICE_MAX_CONCURRENT_PUBLICATIONS",
                "9223372036854775807",
            )],
        ),
        "service.max_concurrent_publications",
    );
}

#[test]
fn refuses_bad_kek_settings() {
    let dir = Dir::new();
    assert_invalid(
        dir.load(&minimal(
            "current_kek = \"kek-1\"",
            "current_kek = \"kek-2\"",
        )),
        "keys.current_kek",
    );
    assert_invalid(
        dir.load(&minimal("current_kek = \"kek-1\"", "current_kek = \"a b\"")),
        "keys.current_kek",
    );
    assert_invalid(
        dir.load(&minimal("id = \"kek-1\"", "id = \"a b\"")),
        "keys.kek.id",
    );
    let duplicate = format!("{MINIMAL}\n[[keys.kek]]\nid = \"kek-1\"\npath = \"other\"\n");
    assert_invalid(dir.load(&duplicate), "keys.kek.id");
}

#[test]
fn missing_kek_is_refused() {
    let dir = Dir::new();
    let without = minimal("[[keys.kek]]\nid = \"kek-1\"\npath = \"kek-1.hex\"\n", "");
    assert_missing(dir.load(&without), "keys.kek");

    let config = dir.load(&minimal("kek-1.hex", "absent.hex")).unwrap();
    let error = load_sealing_keys(&config.keys).unwrap_err();
    assert!(matches!(
        &error,
        ConfigError::Entry { list: "keys.kek", index: 0, source }
            if matches!(**source, ConfigError::Read { key: "keys.kek.path" })
    ));
    assert_eq!(error.to_string(), "keys.kek[0]");
}

#[test]
fn refuses_no_signing_credential() {
    let dir = Dir::new();
    let signing =
        "[[keys.signing]]\ncertificate = \"provider.pem\"\nprivate_key = \"provider-key.pem\"\n";
    assert_missing(dir.load(&minimal(signing, "")), "keys.signing");
    let retired = minimal(signing, &format!("{signing}retired = true\n"));
    assert_missing(dir.load(&retired), "keys.signing");
}

#[test]
fn refuses_bad_server_settings() {
    let dir = Dir::new();
    assert_missing(
        dir.load(&with_server("reader_address = \"0.0.0.0:8080\"\n", "")),
        "server.reader_address",
    );
    assert_missing(
        dir.load(&format!(
            "{MINIMAL}\n[server]\nreader_address = \"0.0.0.0:8080\"\n"
        )),
        "server.admin_token_sha256",
    );
    assert_missing(
        dir.load(&with_server(
            "[\"ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad\"]",
            "[]",
        )),
        "server.admin_token_sha256",
    );
    assert_invalid(
        dir.load(&with_server("\"ba7816bf", "\"xx7816bf")),
        "server.admin_token_sha256",
    );
    assert_invalid(
        dir.load(&with_server("0.0.0.0:8080", "localhost:8080")),
        "server.reader_address",
    );
    for (reader, admin) in [
        ("127.0.0.1:8081", "127.0.0.1:8081"),
        ("0.0.0.0:8081", "127.0.0.1:8081"),
        ("[::]:8081", "127.0.0.1:8081"),
        ("127.0.0.1:8081", "0.0.0.0:8081"),
        ("[::1]:8081", "[::]:8081"),
        ("127.0.0.1:0", "127.0.0.1:0"),
        ("[::ffff:127.0.0.1]:8081", "127.0.0.1:8081"),
    ] {
        assert_invalid(
            dir.load_with(
                &with_server("0.0.0.0:8080", reader),
                &[("LCP_SERVER_ADMIN_ADDRESS", admin)],
            ),
            "server.admin_address",
        );
    }
    for (reader, admin) in [
        ("0.0.0.0:8080", "127.0.0.1:8081"),
        ("127.0.0.1:8081", "127.0.0.2:8081"),
        ("0.0.0.0:0", "127.0.0.1:0"),
    ] {
        dir.load_with(
            &with_server("0.0.0.0:8080", reader),
            &[("LCP_SERVER_ADMIN_ADDRESS", admin)],
        )
        .unwrap();
    }
    assert_invalid(
        dir.load_with(
            &format!("{MINIMAL}{SERVER}"),
            &[("LCP_SERVER_ADMIN_ADDRESS", "127.0.0.1")],
        ),
        "server.admin_address",
    );
    assert_invalid(
        dir.load_with(
            &format!("{MINIMAL}{SERVER}"),
            &[("LCP_SERVER_TRUSTED_PROXIES", "10.0.0.0/8")],
        ),
        "server.trusted_proxies",
    );
}

#[test]
fn refuses_bad_log_settings() {
    let dir = Dir::new();
    assert_invalid(
        dir.load_with(MINIMAL, &[("LCP_LOG_LEVEL", "trace")]),
        "log.level",
    );
    assert_invalid(
        dir.load_with(MINIMAL, &[("LCP_LOG_FORMAT", "xml")]),
        "log.format",
    );
}

#[test]
fn warns_on_http_base_and_open_admin() {
    let dir = Dir::new();
    let config = dir
        .load_with(
            &format!("{MINIMAL}{SERVER}"),
            &[
                ("LCP_SERVICE_PUBLIC_BASE_URL", "HTTP://lcp.example.org"),
                ("LCP_SERVER_ADMIN_ADDRESS", "0.0.0.0:8081"),
            ],
        )
        .unwrap();
    assert_eq!(
        config.warnings,
        [
            ConfigWarning::InsecureBaseUrl,
            ConfigWarning::AdminNotLoopback
        ]
    );
    assert_eq!(
        config.warnings[1].to_string(),
        "server.admin_address is not a loopback address"
    );
    assert!(config.warnings[0].to_string().contains("https"));
    for loopback in ["[::1]:8081", "[::ffff:127.0.0.1]:8081", "127.9.9.9:8081"] {
        let config = dir
            .load_with(
                &format!("{MINIMAL}{SERVER}"),
                &[("LCP_SERVER_ADMIN_ADDRESS", loopback)],
            )
            .unwrap();
        assert!(config.warnings.is_empty(), "{loopback}");
    }
}

#[cfg(unix)]
#[test]
fn key_file_readable_by_others_is_refused() {
    let dir = Dir::new();
    let config = dir.load(MINIMAL).unwrap();
    let now = OffsetDateTime::now_utc();
    let key = shared_chain().provider.private_key_pkcs8_pem.as_bytes();
    for mode in [0o644, 0o640, 0o620, 0o604, 0o601] {
        dir.write("kek-1.hex", KEK.as_bytes(), mode);
        assert!(
            matches!(
                load_sealing_keys(&config.keys),
                Err(ConfigError::Entry { list: "keys.kek", index: 0, source })
                    if matches!(*source, ConfigError::Unsafe { key: "keys.kek.path", .. })
            ),
            "{mode:o}"
        );
        dir.write("provider-key.pem", key, mode);
        assert!(
            matches!(
                load_credentials(&config.keys, now),
                Err(ConfigError::Entry { list: "keys.signing", index: 0, source })
                    if matches!(
                        *source,
                        ConfigError::Unsafe { key: "keys.signing.private_key", .. }
                    )
            ),
            "{mode:o}"
        );
        dir.write("database-url", b"sqlite:lcp.sqlite", mode);
        let text = minimal(
            "url = \"sqlite:///var/lib/lcp/lcp.sqlite\"",
            "url_file = \"database-url\"",
        );
        assert_unsafe(dir.load(&text), "database.url_file");
    }
    for mode in [0o600, 0o400] {
        dir.write("kek-1.hex", KEK.as_bytes(), mode);
        dir.write("provider-key.pem", key, mode);
        load_sealing_keys(&config.keys).unwrap();
        load_credentials(&config.keys, now).unwrap();
    }
}

#[test]
fn secret_file_must_be_a_regular_file_of_at_most_1_mib() {
    let dir = Dir::empty();
    assert!(matches!(
        read_secret_file(dir.path(), "k"),
        Err(ConfigError::Unsafe { key: "k", .. })
    ));
    let exact = dir.write("exact", &vec![b'a'; 1 << 20], 0o600);
    assert_eq!(read_secret_file(&exact, "k").unwrap().len(), 1 << 20);
    let over = dir.write("over", &vec![b'a'; (1 << 20) + 1], 0o600);
    assert!(matches!(
        read_secret_file(&over, "k"),
        Err(ConfigError::TooLarge { key: "k" })
    ));
    assert!(matches!(
        read_secret_file(&dir.path().join("absent"), "k"),
        Err(ConfigError::Read { key: "k" })
    ));
    assert!(matches!(
        load(&over, &[]),
        Err(ConfigError::TooLarge { key: "config" })
    ));
    assert!(matches!(
        load(&dir.path().join("absent"), &[]),
        Err(ConfigError::Read { key: "config" })
    ));
    assert!(matches!(
        load(dir.path(), &[]),
        Err(ConfigError::Unsafe { key: "config", .. })
    ));
    let binary = dir.write("binary", b"a = 1\n\xff", 0o644);
    assert!(matches!(
        load(&binary, &[]),
        Err(ConfigError::Syntax { line: Some(2) })
    ));
}

#[test]
fn kek_file_must_be_64_hex_digits() {
    let dir = Dir::new();
    let config = dir.load(MINIMAL).unwrap();
    let not_hex = KEK.replace('f', "g");
    for contents in [
        &KEK.as_bytes()[..63],
        format!("{KEK}0").as_bytes(),
        format!("{KEK}00").as_bytes(),
        not_hex.as_bytes(),
        &[7; 32],
        b"",
    ] {
        dir.write("kek-1.hex", contents, 0o600);
        assert!(
            matches!(
                load_sealing_keys(&config.keys),
                Err(ConfigError::Kek {
                    index: 0,
                    reason: "not 64 hex digits"
                })
            ),
            "{}",
            contents.len()
        );
    }
    for contents in [format!("{KEK}\n"), format!(" {}\r\n", KEK.to_uppercase())] {
        dir.write("kek-1.hex", contents.as_bytes(), 0o600);
        load_sealing_keys(&config.keys).unwrap();
    }
}

#[test]
fn sealing_keys_take_the_current_one() {
    let dir = Dir::new();
    dir.write("kek-2.hex", KEK.replace('8', "9").as_bytes(), 0o600);
    let text = format!(
        "{}\n[[keys.kek]]\nid = \"kek-2\"\npath = \"kek-2.hex\"\n",
        minimal("current_kek = \"kek-1\"", "current_kek = \"kek-2\"")
    );
    let keys = load_sealing_keys(&dir.load(&text).unwrap().keys).unwrap();
    assert_eq!(keys.current_id().as_str(), "kek-2");
    assert_eq!(
        keys.ids().map(|id| id.as_str()).collect::<Vec<_>>(),
        ["kek-2", "kek-1"]
    );

    dir.write("kek-2.hex", b"short", 0o600);
    assert!(matches!(
        load_sealing_keys(&dir.load(&text).unwrap().keys),
        Err(ConfigError::Kek { index: 1, .. })
    ));
}

fn expired() -> ChainOptions {
    let now = OffsetDateTime::now_utc();
    ChainOptions {
        provider_not_before: now - time::Duration::days(30),
        provider_not_after: now - time::Duration::days(1),
    }
}

#[test]
fn credentials_load_and_refuse() {
    let dir = Dir::new();
    let config = dir.load(MINIMAL).unwrap();
    let now = OffsetDateTime::now_utc();

    let credentials = load_credentials(&config.keys, now).unwrap();
    assert_eq!(credentials.active.len(), 1);
    assert!(credentials.retired.is_empty());
    assert_eq!(
        credentials.active[0].certificate_der(),
        shared_chain().provider.certificate_der
    );
    let debug = format!("{credentials:?}");
    assert!(debug.contains(&hex::encode(credentials.active[0].certificate_sha256())));

    let old = chain_with(&expired()).provider;
    dir.write("provider.pem", old.certificate_pem.as_bytes(), 0o644);
    dir.write(
        "provider-key.pem",
        old.private_key_pkcs8_pem.as_bytes(),
        0o600,
    );
    assert!(matches!(
        load_credentials(&config.keys, now),
        Err(ConfigError::Credential {
            index: 0,
            source: CredentialError::Expired
        })
    ));

    let other = chain().provider;
    dir.write(
        "provider.pem",
        shared_chain().provider.certificate_pem.as_bytes(),
        0o644,
    );
    dir.write(
        "provider-key.pem",
        other.private_key_pkcs8_pem.as_bytes(),
        0o600,
    );
    assert!(matches!(
        load_credentials(&config.keys, now),
        Err(ConfigError::Credential {
            index: 0,
            source: CredentialError::KeyMismatch
        })
    ));

    dir.write("provider.pem", b"not a certificate", 0o644);
    assert!(matches!(
        load_credentials(&config.keys, now),
        Err(ConfigError::Credential {
            index: 0,
            source: CredentialError::CertificateUnreadable
        })
    ));
    fs::remove_file(dir.path().join("provider.pem")).unwrap();
    assert!(matches!(
        load_credentials(&config.keys, now),
        Err(ConfigError::Entry { list: "keys.signing", index: 0, source })
            if matches!(*source, ConfigError::Read { key: "keys.signing.certificate" })
    ));
    fs::create_dir(dir.path().join("provider.pem")).unwrap();
    assert!(matches!(
        load_credentials(&config.keys, now),
        Err(ConfigError::Entry { list: "keys.signing", index: 0, source })
            if matches!(
                *source,
                ConfigError::Unsafe { key: "keys.signing.certificate", reason: "not a regular file" }
            )
    ));
}

#[test]
fn retired_credentials() {
    let dir = Dir::new();
    let old = chain_with(&expired()).provider;
    dir.write("old.pem", old.certificate_pem.as_bytes(), 0o644);
    dir.write("old-key.pem", old.private_key_pkcs8_pem.as_bytes(), 0o600);
    let text = format!(
        "{MINIMAL}\n[[keys.signing]]\ncertificate = \"old.pem\"\nprivate_key = \"old-key.pem\"\nretired = true\n"
    );
    let mut config = dir.load(&text).unwrap();
    let now = OffsetDateTime::now_utc();

    let credentials = load_credentials(&config.keys, now).unwrap();
    assert_eq!(credentials.active.len(), 1);
    assert_eq!(credentials.retired.len(), 1);
    let retired = &credentials.retired[0];
    assert_eq!(retired.certificate_der(), old.certificate_der);
    assert!(retired.is_valid_at(now - time::Duration::days(2)));
    assert!(!retired.is_valid_at(now));

    dir.write(
        "old-key.pem",
        shared_chain().provider.private_key_pkcs8_pem.as_bytes(),
        0o600,
    );
    assert!(matches!(
        load_credentials(&config.keys, now),
        Err(ConfigError::Credential {
            index: 1,
            source: CredentialError::KeyMismatch
        })
    ));

    dir.write("old.pem", b"not a certificate", 0o644);
    assert!(matches!(
        load_credentials(&config.keys, now),
        Err(ConfigError::Credential {
            index: 1,
            source: CredentialError::CertificateUnreadable
        })
    ));

    dir.write("old.pem", old.certificate_pem.as_bytes(), 0o644);
    dir.write("old-key.pem", old.private_key_pkcs8_pem.as_bytes(), 0o600);
    config.keys.signing.remove(0);
    assert!(matches!(
        load_credentials(&config.keys, now),
        Err(ConfigError::Missing {
            key: "keys.signing"
        })
    ));
}

#[test]
fn errors_hold_no_secret() {
    let dir = Dir::new();
    let now = OffsetDateTime::now_utc();
    let other = chain().provider;
    let url = format!("postgres://lcp:{PASSWORD}@localhost/lcp");
    let mut secrets: Vec<String> = vec![PASSWORD.to_owned(), KEK[..16].to_owned()];
    secrets.extend(
        other
            .private_key_pkcs8_pem
            .lines()
            .filter(|line| !line.starts_with("-----"))
            .map(str::to_owned),
    );
    let url_file = minimal(
        "url = \"sqlite:///var/lib/lcp/lcp.sqlite\"",
        "url_file = \"database-url\"",
    );
    let mut errors = Vec::new();

    errors.push(dir.load(&minimal("sqlite:///var/lib/lcp/lcp.sqlite", &url)));
    errors.push(dir.load_with(MINIMAL, &[("LCP_DATABASE_URL", &url)]));
    errors.push(dir.load_with(MINIMAL, &[("LCP_DATABASE_MAX_CONNECTIONS", PASSWORD)]));
    errors.push(dir.load(&in_table(
        "database",
        &format!("max_connections = \"{url}\""),
    )));
    errors.push(dir.load(&in_table("database", &format!("password = \"{PASSWORD}\""))));
    errors.push(dir.load(&in_table(
        "database",
        &format!("max_connections = {PASSWORD}"),
    )));
    errors.push(dir.load(&in_table(
        "database",
        &format!("{PASSWORD} = 1\n{PASSWORD} = 2"),
    )));
    dir.write("database-url", format!("mysql://{url}").as_bytes(), 0o600);
    errors.push(dir.load(&url_file));
    dir.write("database-url", url.as_bytes(), 0o644);
    errors.push(dir.load(&url_file));
    let mut errors: Vec<ConfigError> = errors.into_iter().map(Result::unwrap_err).collect();

    dir.write("database-url", url.as_bytes(), 0o600);
    let config = dir.load(&url_file).unwrap();
    let debug = format!("{config:?}");

    for (contents, mode) in [(format!("{KEK}ab"), 0o600), (KEK.to_owned(), 0o644)] {
        dir.write("kek-1.hex", contents.as_bytes(), mode);
        errors.push(load_sealing_keys(&config.keys).err().unwrap());
    }
    for mode in [0o600, 0o644] {
        dir.write(
            "provider-key.pem",
            other.private_key_pkcs8_pem.as_bytes(),
            mode,
        );
        errors.push(load_credentials(&config.keys, now).unwrap_err());
    }
    dir.write(
        "provider.pem",
        other.private_key_pkcs8_pem.as_bytes(),
        0o644,
    );
    dir.write(
        "provider-key.pem",
        other.private_key_pkcs8_pem.as_bytes(),
        0o600,
    );
    errors.push(load_credentials(&config.keys, now).unwrap_err());

    let mut shown = vec![debug];
    for error in &errors {
        shown.push(format!("{error}"));
        shown.push(format!("{error:?}"));
        let mut source = error.source();
        while let Some(cause) = source {
            shown.push(format!("{cause} {cause:?}"));
            source = cause.source();
        }
    }
    for text in &shown {
        for secret in &secrets {
            assert!(!text.contains(secret.as_str()), "{text}");
        }
    }
}

#[test]
fn deeply_nested_input_is_refused() {
    let dir = Dir::empty();
    for text in [
        format!("a = {}", "[".repeat(100_000)),
        format!("a = {}", "{a=".repeat(100_000)),
        format!("{}a = 1", "a.".repeat(100_000)),
        format!("[{}a]", "a.".repeat(100_000)),
    ] {
        assert!(dir.load(&text).is_err());
    }
}

fn value() -> impl Strategy<Value = String> {
    prop_oneof![
        any::<i64>().prop_map(|number| number.to_string()),
        "\"\\PC{0,24}\"",
        "\\[\"\\PC{0,8}\"\\]",
        Just("true".to_owned()),
        Just("\"sqlite:lcp\"".to_owned()),
        Just("\"https://lcp.example.org\"".to_owned()),
    ]
}

fn line() -> impl Strategy<Value = String> {
    let table = prop::sample::select(vec![
        "[service]",
        "[publication_limits]",
        "[database]",
        "[storage]",
        "[keys]",
        "[[keys.kek]]",
        "[[keys.signing]]",
        "[server]",
        "[server.rate_limit]",
        "[log]",
    ]);
    let key = prop::sample::select(vec![
        "public_base_url",
        "provider",
        "max_devices",
        "max_xml_depth",
        "url",
        "url_file",
        "directory",
        "current_kek",
        "id",
        "path",
        "certificate",
        "private_key",
        "retired",
        "reader_address",
        "admin_token_sha256",
        "per_minute",
        "level",
    ]);
    prop_oneof![
        table.prop_map(str::to_owned),
        (key, value()).prop_map(|(key, value)| format!("{key} = {value}")),
        any::<String>(),
    ]
}

fn variable() -> impl Strategy<Value = (String, String)> {
    let name = prop_oneof![
        prop::sample::select(vec![
            "LCP_CONFIG",
            "LCP_SERVICE_PUBLIC_BASE_URL",
            "LCP_SERVICE_MAX_DEVICES",
            "LCP_DATABASE_URL",
            "LCP_DATABASE_URL_FILE",
            "LCP_SERVER_ADMIN_TOKEN_SHA256",
            "LCP_SERVER_RATE_LIMIT_BURST",
        ])
        .prop_map(str::to_owned),
        "LCP_[A-Z_]{0,30}",
        any::<String>(),
    ];
    (name, any::<String>())
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn config_parser_never_panics(
        text in prop_oneof![
            any::<String>(),
            prop::collection::vec(line(), 0..40).prop_map(|lines| lines.join("\n")),
            prop::collection::vec(line(), 0..6)
                .prop_map(|lines| format!("{MINIMAL}{SERVER}{}", lines.join("\n"))),
        ],
        variables in prop::collection::vec(variable(), 0..4),
    ) {
        let _ = load_from_str(&text, Path::new("/nonexistent-lcp"), &variables);
    }
}

#[test]
fn retired_certificate_with_inverted_validity_is_named() {
    let dir = Dir::new();
    let now = OffsetDateTime::now_utc();
    let inverted = chain_with(&ChainOptions {
        provider_not_before: now - time::Duration::days(1),
        provider_not_after: now - time::Duration::days(30),
    })
    .provider;
    dir.write("old.pem", inverted.certificate_pem.as_bytes(), 0o644);
    dir.write(
        "old-key.pem",
        inverted.private_key_pkcs8_pem.as_bytes(),
        0o600,
    );
    let text = format!(
        "{MINIMAL}\n[[keys.signing]]\ncertificate = \"old.pem\"\nprivate_key = \"old-key.pem\"\nretired = true\n"
    );
    let config = dir.load(&text).unwrap();
    let error = load_credentials(&config.keys, now).unwrap_err();
    assert!(matches!(
        &error,
        ConfigError::Entry { list: "keys.signing", index: 1, source }
            if matches!(
                **source,
                ConfigError::Invalid {
                    key: "keys.signing.certificate",
                    reason: "notBefore is after notAfter"
                }
            )
    ));
    assert_eq!(
        error.source().map(ToString::to_string).as_deref(),
        Some("keys.signing.certificate: notBefore is after notAfter")
    );
}

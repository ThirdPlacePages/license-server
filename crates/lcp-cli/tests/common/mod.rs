//! Helpers of the `lcp` process tests: the binary with none of the developer's
//! variables, and a temporary directory.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::ffi::OsStr;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use lcp_crypto::profile::{BasicProfile, Profiles};
use lcp_crypto::secret::UserKey;
use lcp_store::store::Engine;
use lcp_test_support::certs::TestChain;
use lcp_test_support::postgres::TestPostgres;
use time::OffsetDateTime;

static DIRS: AtomicU64 = AtomicU64::new(0);

/// `lcp` with no variable of this process but `PATH` and `HOME`.
pub fn lcp() -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_lcp"));
    command.env_clear();
    for name in ["PATH", "HOME"] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    command
}

/// Runs `lcp` with `args`.
pub fn run(args: &[&dyn AsRef<OsStr>]) -> Output {
    let mut command = lcp();
    for arg in args {
        command.arg(arg.as_ref());
    }
    command.output().unwrap()
}

/// Standard output, as text.
pub fn stdout(output: &Output) -> String {
    String::from_utf8(output.stdout.clone()).unwrap()
}

/// Standard error, as text.
pub fn stderr(output: &Output) -> String {
    String::from_utf8(output.stderr.clone()).unwrap()
}

/// A directory removed when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lcp-cli-test-{}-{}-{nanos}",
            std::process::id(),
            DIRS.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    /// The path of `name` in the directory.
    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }

    /// Writes `bytes` to `name` and returns its path.
    pub fn write(&self, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
        let path = self.join(name);
        fs::write(&path, bytes).unwrap();
        path
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// Writes `bytes` to `name` for its owner only, and returns its path.
pub fn write_secret(dir: &TempDir, name: &str, bytes: impl AsRef<[u8]>) -> PathBuf {
    let path = dir.join(name);
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    options
        .open(&path)
        .unwrap()
        .write_all(bytes.as_ref())
        .unwrap();
    path
}

/// Sets the mode of `path`.
#[cfg(unix)]
pub fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

pub const PASSPHRASE: &str = "lcp-cli admin throwaway passphrase";

/// Makes a `sqlite` and a `postgres` module with one test of each named
/// `async fn name(engine: Engine)` on that engine.
#[allow(unused_macros)]
macro_rules! on_both_engines {
    ($($name:ident),+ $(,)?) => {
        mod sqlite {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $name() {
                    super::$name(lcp_store::store::Engine::Sqlite).await
                }
            )+
        }
        mod postgres {
            $(
                #[tokio::test(flavor = "multi_thread", worker_threads = 4)]
                async fn $name() {
                    super::$name(lcp_store::store::Engine::Postgres).await
                }
            )+
        }
    };
}
#[allow(unused_imports)]
pub(crate) use on_both_engines;

/// A configuration in its own directory: an unmigrated database of either
/// engine, the storage directory, a throwaway chain, the key-encryption keys
/// `kek-1` (current) and `kek-2`, and the User Key file of [`PASSPHRASE`].
pub struct TestConfig {
    pub dir: TempDir,
    pub chain: TestChain,
    pub path: PathBuf,
    pub user_key: PathBuf,
    database: String,
    secrets: Vec<String>,
    _postgres: Option<TestPostgres>,
}

impl TestConfig {
    pub async fn new(engine: Engine) -> Self {
        let dir = TempDir::new();
        fs::create_dir(dir.join("publications")).unwrap();
        let (database, postgres) = match engine {
            Engine::Sqlite => {
                let url = format!("sqlite://{}", dir.join("lcp.sqlite").display());
                (format!("url = \"{url}\""), None)
            }
            Engine::Postgres => {
                let postgres = lcp_test_support::postgres::start().await;
                write_secret(&dir, "database-url", postgres.url());
                ("url_file = \"database-url\"".to_owned(), Some(postgres))
            }
            _ => unreachable!("no other engine"),
        };

        let key = UserKey::from_passphrase(PASSPHRASE);
        let digits = hex::encode(key.expose_secret());
        let user_key = write_secret(&dir, "user.key", &digits);
        let base64 = STANDARD.encode(key.expose_secret());
        let mut secrets = vec![
            PASSPHRASE.to_owned(),
            "postgres:postgres".to_owned(),
            base64[..22].to_owned(),
        ];
        secrets.push(half(&digits));
        for id in ["kek-1", "kek-2"] {
            let mut bytes = [0; 32];
            lcp_crypto::random::fill(&mut bytes).unwrap();
            let digits = hex::encode(bytes);
            write_secret(&dir, &format!("{id}.hex"), &digits);
            secrets.push(half(&digits));
        }

        let chain = lcp_test_support::certs::chain();
        dir.write("provider.pem", &chain.provider.certificate_pem);
        write_secret(
            &dir,
            "provider-key.pem",
            &chain.provider.private_key_pkcs8_pem,
        );

        let config = Self {
            path: dir.join("lcp.toml"),
            dir,
            chain,
            user_key,
            database,
            secrets,
            _postgres: postgres,
        };
        config.configure("kek-1", &["kek-1"]);
        config
    }

    /// Writes the configuration with `current` as the current key-encryption
    /// key and `configured` as the keys.
    pub fn configure(&self, current: &str, configured: &[&str]) {
        let keks: String = configured
            .iter()
            .map(|id| format!("\n[[keys.kek]]\nid = \"{id}\"\npath = \"{id}.hex\"\n"))
            .collect();
        self.dir.write(
            "lcp.toml",
            format!(
                r#"
[service]
public_base_url = "https://lcp.example.org"
provider = "https://provider.example"
allow_test_profile = true

[database]
{}

[storage]
directory = "publications"

[keys]
current_kek = "{current}"
{keks}
[[keys.signing]]
certificate = "provider.pem"
private_key = "provider-key.pem"
"#,
                self.database
            ),
        );
    }

    /// Replaces the signing credential with the provider's of `chain`.
    pub fn use_credential(&self, chain: &TestChain) {
        self.dir
            .write("provider.pem", &chain.provider.certificate_pem);
        self.dir
            .write("provider-key.pem", &chain.provider.private_key_pkcs8_pem);
    }

    /// Runs `lcp` with `args` and this configuration named by `LCP_CONFIG`,
    /// and checks that neither stream holds a secret.
    pub fn run(&self, args: &[&dyn AsRef<OsStr>]) -> Output {
        let output = lcp()
            .env("LCP_CONFIG", &self.path)
            .args(args.iter().map(|arg| arg.as_ref()))
            .output()
            .unwrap();
        for stream in [&output.stdout, &output.stderr] {
            let stream = String::from_utf8_lossy(stream).to_lowercase();
            for secret in &self.secrets {
                assert!(
                    !stream.contains(&secret.to_lowercase()),
                    "a secret reached the terminal"
                );
            }
        }
        output
    }

    /// Registers a device for the licence as a reading app does, `name` as
    /// its query string writes it.
    pub async fn register(&self, licence: &str, name: &str) {
        let config = lcp_service::config::load(&self.path, &[]).unwrap();
        let mut profiles = Profiles::new();
        profiles.register(Box::new(BasicProfile)).unwrap();
        let service =
            lcp_service::config::open_service(&config, profiles, OffsetDateTime::now_utc())
                .await
                .unwrap();
        service
            .register(licence, Some(&format!("id=device-1&name={name}")))
            .await
            .unwrap();
        service.close().await;
    }
}

/// The first half of `digits`: enough to find the whole, and a truncated echo.
fn half(digits: &str) -> String {
    digits[..digits.len() / 2].to_owned()
}

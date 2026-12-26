//! Helpers of the API tests: a configuration file in the operator's format,
//! the service it opens on a throwaway database of either engine, both
//! routers driven in process, and a buffer that captures the logs.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::io;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use axum::Router;
use axum::body::{Body, Bytes};
use axum::extract::connect_info::MockConnectInfo;
use axum::http::{HeaderMap, Request, StatusCode};
use http_body_util::BodyExt;
use lcp_crypto::pki::CertificateCheck;
use lcp_crypto::profile::{BasicProfile, Profiles};
use lcp_crypto::secret::UserKey;
use lcp_license::issue::{UserField, UserRequest};
use lcp_license::record::Rights;
use lcp_license::verify::{VerificationReport, VerifyOptions, verify_license};
use lcp_protocol::timestamp::Timestamp;
use lcp_service::config::{self, Config};
use lcp_service::licences::{IssueLicense, IssuedLicense, KindRequest};
use lcp_service::publications::{AddPublication, PublicationSource};
use lcp_service::service::Service;
use lcp_store::store::Engine;
use lcp_test_support::certs::TestChain;
use lcp_test_support::postgres::TestPostgres;
use time::OffsetDateTime;
use tower::ServiceExt;
use tracing::subscriber::DefaultGuard;
use tracing_subscriber::fmt::MakeWriter;
use tracing_subscriber::layer::SubscriberExt;

static DIRS: AtomicU64 = AtomicU64::new(0);

pub const PASSPHRASE: &str = "lcp-api throwaway passphrase";
pub const KEK: &str = "8f1e2d3c4b5a69788796a5b4c3d2e1f00f1e2d3c4b5a69788796a5b4c3d2e1f0";
pub const TOKEN_SHA256: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
pub const BASE: &str = "https://lcp.example.org";

/// A directory removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lcp-api-test-{}-{}-{nanos}",
            std::process::id(),
            DIRS.fetch_add(1, Ordering::Relaxed)
        ));
        std::fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Writes `contents` to `path` with `mode`, set after writing so the umask
/// has no say.
pub fn write(path: &Path, contents: &[u8], mode: u32) {
    let _ = std::fs::remove_file(path);
    std::fs::write(path, contents).unwrap();
    #[cfg(unix)]
    std::fs::set_permissions(path, std::os::unix::fs::PermissionsExt::from_mode(mode)).unwrap();
    #[cfg(not(unix))]
    let _ = mode;
}

/// What the configuration file says beside its fixed settings.
#[derive(Debug, Clone)]
pub struct Options {
    pub allow_test_profile: bool,
    pub kek: bool,
    pub kek_mode: u32,
    pub server: bool,
    /// Lines of `[service]`.
    pub service: String,
    /// Lines after `[server]`, which may open `[server.rate_limit]`.
    pub server_lines: String,
}

impl Default for Options {
    fn default() -> Self {
        Self {
            allow_test_profile: true,
            kek: true,
            kek_mode: 0o600,
            server: true,
            service: String::new(),
            server_lines: String::new(),
        }
    }
}

/// The files of a configuration: the database (behind `database.url_file`),
/// the KEK file, the test chain's certificate and key, the storage directory
/// and `lcp.toml`.
pub struct TestFiles {
    pub dir: TempDir,
    pub engine: Engine,
    pub database_url: String,
    pub chain: TestChain,
    _postgres: Option<TestPostgres>,
}

impl TestFiles {
    pub async fn new(engine: Engine) -> Self {
        let dir = TempDir::new();
        std::fs::create_dir(dir.path().join("files")).unwrap();
        let (database_url, postgres) = match engine {
            Engine::Sqlite => {
                let path = dir.path().join("api.sqlite");
                std::fs::File::create(&path).unwrap();
                (format!("sqlite://{}", path.display()), None)
            }
            Engine::Postgres => {
                let postgres = lcp_test_support::postgres::start().await;
                (postgres.url().to_owned(), Some(postgres))
            }
            _ => unreachable!("no other engine"),
        };
        let chain = lcp_test_support::certs::chain();
        write(
            &dir.path().join("database-url"),
            database_url.as_bytes(),
            0o600,
        );
        write(
            &dir.path().join("provider.pem"),
            chain.provider.certificate_pem.as_bytes(),
            0o644,
        );
        write(
            &dir.path().join("provider-key.pem"),
            chain.provider.private_key_pkcs8_pem.as_bytes(),
            0o600,
        );
        Self {
            dir,
            engine,
            database_url,
            chain,
            _postgres: postgres,
        }
    }

    pub async fn migrate(&self) {
        lcp_store::schema::migrate(&lcp_store::options::StoreOptions::new(
            self.database_url.clone(),
        ))
        .await
        .unwrap();
    }

    /// Writes `lcp.toml` (and the KEK file) for `options` and returns its
    /// path.
    pub fn write_config(&self, options: &Options) -> PathBuf {
        write(
            &self.dir.path().join("kek-1.hex"),
            KEK.as_bytes(),
            options.kek_mode,
        );
        let mut text = format!(
            "[service]\npublic_base_url = \"{BASE}\"\nprovider = \"https://provider.example\"\n\
             allow_test_profile = {}\n{}\n\
             [database]\nurl_file = \"database-url\"\n\n\
             [storage]\ndirectory = \"files\"\n\n\
             [keys]\ncurrent_kek = \"kek-1\"\n\n",
            options.allow_test_profile, options.service
        );
        if options.kek {
            text.push_str("[[keys.kek]]\nid = \"kek-1\"\npath = \"kek-1.hex\"\n\n");
        }
        text.push_str(
            "[[keys.signing]]\ncertificate = \"provider.pem\"\nprivate_key = \"provider-key.pem\"\n\n",
        );
        if options.server {
            text.push_str(&format!(
                "[server]\nreader_address = \"127.0.0.1:0\"\nadmin_address = \"127.0.0.1:1\"\n\
                 admin_token_sha256 = [\"{TOKEN_SHA256}\"]\n{}\n",
                options.server_lines
            ));
        }
        let path = self.dir.path().join("lcp.toml");
        write(&path, text.as_bytes(), 0o644);
        path
    }
}

/// A service opened from a configuration file, with both routers.
pub struct TestApi {
    pub files: TestFiles,
    pub config: Config,
    pub service: Service,
}

impl TestApi {
    pub async fn new(engine: Engine) -> Self {
        Self::with_options(engine, Options::default()).await
    }

    pub async fn with_options(engine: Engine, options: Options) -> Self {
        let files = TestFiles::new(engine).await;
        files.migrate().await;
        let path = files.write_config(&options);
        let config = config::load(&path, &[]).unwrap();
        let service = config::open_service(&config, basic_profiles(), OffsetDateTime::now_utc())
            .await
            .unwrap();
        Self {
            files,
            config,
            service,
        }
    }

    /// The reader router, its requests coming from `peer`.
    pub fn reader(&self, peer: SocketAddr) -> Router {
        lcp_api::serve::reader_router(self.service.clone(), self.config.api.as_ref().unwrap())
            .layer(MockConnectInfo(peer))
    }

    /// The admin router, its requests coming from loopback.
    pub fn admin(&self) -> Router {
        lcp_api::serve::admin_router(self.service.clone(), self.config.api.as_ref().unwrap())
            .layer(MockConnectInfo(peer("127.0.0.1")))
    }

    /// Adds an EPUB and issues [`loan_request`] for it to `user-1`.
    pub async fn issue_loan(&self) -> IssuedLicense {
        let path = self.files.dir.path().join("input.epub");
        std::fs::write(&path, lcp_test_support::epub::EpubBuilder::epub3().build()).unwrap();
        let publication = self
            .service
            .add_publication(AddPublication {
                source: PublicationSource::Path(path),
                reference: None,
                title: None,
                file_name: None,
                cover: None,
            })
            .await
            .unwrap();
        self.service
            .issue_license(loan_request(
                &publication.record.id,
                "user-1",
                OffsetDateTime::now_utc(),
            ))
            .await
            .unwrap()
    }

    /// Verifies a licence now against the test chain's root.
    pub fn verify(&self, bytes: &[u8]) -> VerificationReport {
        let check =
            CertificateCheck::new(&[&self.files.chain.root.certificate_der], &[], &[]).unwrap();
        let key = user_key();
        let profiles = basic_profiles();
        verify_license(
            bytes,
            &VerifyOptions {
                at: OffsetDateTime::now_utc(),
                certificates: Some(&check),
                user_key: Some(&key),
                profiles: &profiles,
                limits: lcp_protocol::json::Limits::default(),
            },
        )
    }
}

pub fn peer(ip: &str) -> SocketAddr {
    SocketAddr::new(ip.parse().unwrap(), 40000)
}

pub fn basic_profiles() -> Profiles {
    let mut profiles = Profiles::new();
    profiles.register(Box::new(BasicProfile)).unwrap();
    profiles
}

pub fn user_key() -> UserKey {
    UserKey::from_passphrase(PASSPHRASE)
}

fn at(time: OffsetDateTime) -> Timestamp {
    Timestamp::from_datetime(time).unwrap()
}

/// A loan that began a day before `now` and ends 14 days after it,
/// renewable up to 40 days after it by 7 days, name and email encrypted.
pub fn loan_request(publication_id: &str, user_id: &str, now: OffsetDateTime) -> IssueLicense {
    IssueLicense {
        publication_id: publication_id.to_owned(),
        kind: KindRequest::Loan {
            max_end: at(now + time::Duration::days(40)),
            renew_period: time::Duration::days(7),
        },
        user_key: user_key(),
        text_hint: "The throwaway passphrase".to_owned(),
        hint_url: "https://provider.example/hint/{license_id}".to_owned(),
        user: UserRequest {
            id: Some(user_id.to_owned()),
            email: Some(UserField::encrypted("reader@example.org")),
            name: Some(UserField::encrypted("Throwaway Reader")),
        },
        rights: Rights {
            print: Some(10),
            copy: Some(5000),
            start: Some(at(now - time::Duration::days(1))),
            end: Some(at(now + time::Duration::days(14))),
        },
        reference: None,
    }
}

/// A request without a body.
pub fn request(method: &str, uri: &str) -> Request<Body> {
    Request::builder()
        .method(method)
        .uri(uri)
        .body(Body::empty())
        .unwrap()
}

/// Sends `request` to `router` and reads the whole answer.
pub async fn call(router: &Router, request: Request<Body>) -> (StatusCode, HeaderMap, Bytes) {
    let response = router.clone().oneshot(request).await.unwrap();
    let status = response.status();
    let headers = response.headers().clone();
    let body = response.into_body().collect().await.unwrap().to_bytes();
    (status, headers, body)
}

pub fn header<'a>(headers: &'a HeaderMap, name: &str) -> &'a str {
    headers
        .get(name)
        .unwrap_or_else(|| panic!("no {name}"))
        .to_str()
        .unwrap()
}

pub fn json(body: &[u8]) -> serde_json::Value {
    serde_json::from_slice(body).unwrap()
}

/// Asserts a Problem Details answer of `status` and `problem_type`.
pub fn assert_problem(answer: &(StatusCode, HeaderMap, Bytes), status: u16, problem_type: &str) {
    let (code, headers, body) = answer;
    assert_eq!(code.as_u16(), status, "{body:?}");
    assert_eq!(header(headers, "content-type"), "application/problem+json");
    assert_eq!(header(headers, "cache-control"), "no-store");
    let body = json(body);
    assert_eq!(body["type"], problem_type, "{body}");
    assert_eq!(body["status"], status, "{body}");
}

const SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lcp-protocol/tests/fixtures/readium/schema/"
);

fn schema(name: &str) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(format!("{SCHEMAS}{name}")).unwrap()).unwrap()
}

/// The Readium schema `name` (`license.schema.json`, `status.schema.json`),
/// read by path.
pub fn validator(name: &str) -> jsonschema::Validator {
    let registry = jsonschema::Registry::new()
        .add(
            "https://readium.org/lcp-specs/schema/link.schema.json",
            schema("link.schema.json"),
        )
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::draft7::options()
        .offline()
        .should_validate_formats(true)
        .with_registry(&registry)
        .build(&schema(name))
        .unwrap()
}

/// The link of `rel` in a document.
pub fn link<'a>(document: &'a serde_json::Value, rel: &str) -> &'a serde_json::Value {
    document["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["rel"] == rel)
        .unwrap()
}

/// The logs written while a [`capture_logs`] guard lives, one JSON object a
/// line.
#[derive(Clone, Default)]
pub struct Buffer(Arc<Mutex<Vec<u8>>>);

impl Buffer {
    pub fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl io::Write for Buffer {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Buffer {
    type Writer = Buffer;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}

/// Captures the logs of this thread, with the server's filter at `debug`,
/// as JSON. Only for `current_thread` tests: the subscriber is the thread's.
pub fn capture_logs() -> (DefaultGuard, Buffer) {
    let buffer = Buffer::default();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .json()
        .with_writer(buffer.clone())
        .finish()
        .with(lcp_api::serve::log_targets(
            lcp_service::settings::LogLevel::Debug,
        ));
    (tracing::subscriber::set_default(subscriber), buffer)
}

/// Makes a `sqlite` and a `postgres` module with one test of each named
/// `async fn name(engine: Engine)` on that engine; `current_thread;` first
/// runs them on one thread, as [`capture_logs`] needs.
#[allow(unused_macros)]
macro_rules! on_both_engines {
    (current_thread; $($name:ident),+ $(,)?) => {
        mod sqlite_current_thread {
            $(
                #[tokio::test(flavor = "current_thread")]
                async fn $name() {
                    super::$name(lcp_store::store::Engine::Sqlite).await
                }
            )+
        }
        mod postgres_current_thread {
            $(
                #[tokio::test(flavor = "current_thread")]
                async fn $name() {
                    super::$name(lcp_store::store::Engine::Postgres).await
                }
            )+
        }
    };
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

/// The admin token whose SHA-256 is [`TOKEN_SHA256`].
pub const TOKEN: &str = "abc";

/// The problem type of the admin API of `kind`.
pub fn admin_type(kind: &str) -> String {
    format!("https://lcp-server.invalid/problems/{kind}")
}

impl TestApi {
    /// Sends `body` with `method` to `path` on the admin router, with
    /// `Authorization: Bearer <token>` when `token` is given, and reads the
    /// whole answer.
    pub async fn admin_call(
        &self,
        method: &str,
        path: &str,
        token: Option<&str>,
        body: Body,
    ) -> (StatusCode, HeaderMap, Bytes) {
        let mut builder = Request::builder().method(method).uri(path);
        if let Some(token) = token {
            builder = builder.header("authorization", format!("Bearer {token}"));
        }
        call(&self.admin(), builder.body(body).unwrap()).await
    }

    /// The names in the storage directory's `incoming/`.
    pub fn incoming_names(&self) -> Vec<String> {
        let dir = self.files.dir.path().join("files").join("incoming");
        match std::fs::read_dir(dir) {
            Ok(entries) => entries
                .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
                .collect(),
            Err(_) => Vec::new(),
        }
    }
}

//! Helpers of the service tests: a service on a throwaway database of either
//! engine, with its own storage directory and test chain.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use lcp_crypto::profile::{BASIC_PROFILE_URI, BasicProfile, Profiles};
use lcp_crypto::seal::{KeyEncryptionKey, KeyId};
use lcp_crypto::signing::SigningCredential;
use lcp_publication::limits::Limits;
use lcp_service::publications::{AddPublication, PublicationAdded, PublicationSource};
use lcp_service::service::{Service, ServiceParts};
use lcp_service::settings::{
    Credentials, DEFAULT_DEVICE_RETENTION_DAYS, DEFAULT_MAX_CONCURRENT_PUBLICATIONS,
    DEFAULT_MAX_DEVICES, DEFAULT_RENDERED_CACHE_ENTRIES, ServiceSettings,
};
use lcp_store::keys::SealingKeys;
use lcp_store::options::StoreOptions;
use lcp_store::store::{Engine, Store};
use lcp_test_support::certs::TestChain;
use lcp_test_support::epub::EpubBuilder;
use lcp_test_support::postgres::TestPostgres;
use time::OffsetDateTime;

static DIRS: AtomicU64 = AtomicU64::new(0);

/// A directory removed when dropped.
pub struct TempDir(pub PathBuf);

impl TempDir {
    pub fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lcp-service-test-{}-{}-{nanos}",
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

/// A throwaway database: a SQLite file in the test directory, or a
/// PostgreSQL container of its own.
pub struct TestDatabase {
    pub engine: Engine,
    pub url: String,
    _postgres: Option<TestPostgres>,
}

impl TestDatabase {
    pub fn options(&self) -> StoreOptions {
        StoreOptions::new(self.url.clone())
    }
}

/// Everything a service is opened from, before it is: the directory (with
/// the storage directory `files/` in it), the database, unmigrated, the test
/// chain and the key-encryption key.
pub struct TestSetup {
    pub dir: TempDir,
    pub db: TestDatabase,
    pub chain: TestChain,
    kek: [u8; 32],
}

impl TestSetup {
    pub async fn new(engine: Engine) -> Self {
        let dir = TempDir::new();
        std::fs::create_dir(dir.path().join("files")).unwrap();
        let db = match engine {
            Engine::Sqlite => {
                let path = dir.path().join("service.sqlite");
                std::fs::File::create(&path).unwrap();
                TestDatabase {
                    engine,
                    url: format!("sqlite://{}", path.display()),
                    _postgres: None,
                }
            }
            Engine::Postgres => {
                let postgres = lcp_test_support::postgres::start().await;
                TestDatabase {
                    engine,
                    url: postgres.url().to_owned(),
                    _postgres: Some(postgres),
                }
            }
            _ => unreachable!("no other engine"),
        };
        let mut kek = [0u8; 32];
        lcp_crypto::random::fill(&mut kek).unwrap();
        Self {
            dir,
            db,
            chain: lcp_test_support::certs::chain(),
            kek,
        }
    }

    pub async fn migrate(&self) {
        lcp_store::schema::migrate(&self.db.options())
            .await
            .unwrap();
    }

    pub fn storage(&self) -> PathBuf {
        self.dir.path().join("files")
    }

    /// The keys of this database: key ID `test-1`, the same bytes every call.
    pub fn keys(&self) -> SealingKeys {
        let kek = KeyEncryptionKey::from_slice(KeyId::new("test-1").unwrap(), &self.kek).unwrap();
        SealingKeys::new(kek, vec![]).unwrap()
    }

    /// The test chain's provider credential, checked now.
    pub fn credential(&self) -> SigningCredential {
        credential_of(&self.chain)
    }

    /// The parts of the service: the test chain's credential as the one
    /// active credential, the basic profile and [`settings`].
    pub fn parts(&self) -> ServiceParts {
        ServiceParts {
            settings: settings(),
            database: self.db.options(),
            storage_directory: self.storage(),
            sealing: self.keys(),
            credentials: Credentials {
                active: vec![self.credential()],
                retired: vec![],
            },
            profiles: basic_profiles(),
        }
    }

    pub async fn open(self, edit: impl FnOnce(&mut ServiceSettings)) -> TestService {
        let mut parts = self.parts();
        edit(&mut parts.settings);
        let service = Service::open(parts).await.unwrap();
        TestService {
            service,
            dir: self.dir,
            db: self.db,
            chain: self.chain,
            kek: self.kek,
        }
    }
}

/// A service on a migrated throwaway database.
pub struct TestService {
    pub service: Service,
    pub dir: TempDir,
    pub db: TestDatabase,
    pub chain: TestChain,
    kek: [u8; 32],
}

impl TestService {
    pub async fn new(engine: Engine) -> Self {
        Self::with_settings(engine, |_| {}).await
    }

    pub async fn with_settings(engine: Engine, edit: impl FnOnce(&mut ServiceSettings)) -> Self {
        let setup = TestSetup::new(engine).await;
        setup.migrate().await;
        setup.open(edit).await
    }

    pub fn storage(&self) -> PathBuf {
        self.dir.path().join("files")
    }

    /// A store of the same database, for tests that check rows.
    pub async fn store(&self) -> Store {
        let kek = KeyEncryptionKey::from_slice(KeyId::new("test-1").unwrap(), &self.kek).unwrap();
        let keys = SealingKeys::new(kek, vec![]).unwrap();
        Store::open(&self.db.options(), keys).await.unwrap()
    }

    /// Writes `bytes` to a new file of the test directory and returns its
    /// path.
    pub fn write_input(&self, name: &str, bytes: &[u8]) -> PathBuf {
        let path = self.dir.path().join(name);
        std::fs::write(&path, bytes).unwrap();
        path
    }

    /// Adds [`sample_epub`] by path.
    pub async fn add_epub(&self, reference: Option<&str>) -> PublicationAdded {
        let path = self.write_input("input.epub", &sample_epub());
        self.service
            .add_publication(AddPublication {
                source: PublicationSource::Path(path),
                reference: reference.map(str::to_owned),
                title: None,
                file_name: None,
                cover: None,
            })
            .await
            .unwrap()
    }

    /// The names in the storage directory, `incoming` included, sorted.
    pub fn stored_names(&self) -> Vec<String> {
        names(&self.storage())
    }

    /// The names in `incoming/`, sorted.
    pub fn incoming_names(&self) -> Vec<String> {
        names(&self.storage().join("incoming"))
    }
}

pub fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The settings of the test service: base `https://lcp.example.org`,
/// provider `https://provider.example`, the basic profile allowed and the
/// default, and the defaults of the rest.
pub fn settings() -> ServiceSettings {
    ServiceSettings {
        public_base_url: "https://lcp.example.org".to_owned(),
        provider: "https://provider.example".to_owned(),
        default_profile: BASIC_PROFILE_URI.to_owned(),
        allow_test_profile: true,
        max_devices: DEFAULT_MAX_DEVICES,
        device_retention: time::Duration::days(DEFAULT_DEVICE_RETENTION_DAYS.into()),
        publication_limits: Limits::default(),
        max_concurrent_publications: DEFAULT_MAX_CONCURRENT_PUBLICATIONS,
        rendered_cache_entries: NonZeroUsize::new(DEFAULT_RENDERED_CACHE_ENTRIES).unwrap(),
        publication_redirect_base: None,
    }
}

pub fn basic_profiles() -> Profiles {
    let mut profiles = Profiles::new();
    profiles.register(Box::new(BasicProfile)).unwrap();
    profiles
}

pub fn credential_of(chain: &TestChain) -> SigningCredential {
    SigningCredential::from_pem_or_der(
        chain.provider.certificate_pem.as_bytes(),
        chain.provider.private_key_pkcs8_pem.as_bytes(),
        OffsetDateTime::now_utc(),
    )
    .unwrap()
}

/// A valid EPUB 3.
pub fn sample_epub() -> Vec<u8> {
    EpubBuilder::epub3().build()
}

/// A valid PDF of two pages with no title of its own.
pub fn sample_pdf_bytes() -> Vec<u8> {
    lcp_test_support::pdf::sample_pdf(2, None)
}

/// Makes a `sqlite` and a `postgres` module with one test of each named
/// `async fn name(engine: Engine)` on that engine.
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
pub(crate) use on_both_engines;

use lcp_crypto::pki::CertificateCheck;
use lcp_crypto::secret::UserKey;
use lcp_license::issue::{UserField, UserRequest};
use lcp_license::record::Rights;
use lcp_license::verify::{VerificationReport, VerifyOptions, verify_license};
use lcp_protocol::timestamp::Timestamp;
use lcp_service::licences::{IssueLicense, IssuedLicense, KindRequest};

pub const PASSPHRASE: &str = "lcp-service throwaway passphrase";

const SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lcp-protocol/tests/fixtures/readium/schema/"
);

pub fn user_key() -> UserKey {
    UserKey::from_passphrase(PASSPHRASE)
}

pub fn at(time: OffsetDateTime) -> Timestamp {
    Timestamp::from_datetime(time).unwrap()
}

/// A loan that began a day before `now` and ends 14 days after it, renewable
/// up to 40 days after it by 7 days, with name and email encrypted.
pub fn loan_request(
    publication_id: &str,
    reference: Option<&str>,
    user_id: &str,
    now: OffsetDateTime,
) -> IssueLicense {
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
        reference: reference.map(str::to_owned),
    }
}

/// A purchase with no end, the email in clear and the name encrypted.
pub fn purchase_request(
    publication_id: &str,
    reference: Option<&str>,
    user_id: &str,
) -> IssueLicense {
    IssueLicense {
        publication_id: publication_id.to_owned(),
        kind: KindRequest::Purchase,
        user_key: user_key(),
        text_hint: "The throwaway passphrase".to_owned(),
        hint_url: "https://provider.example/hint/{license_id}".to_owned(),
        user: UserRequest {
            id: Some(user_id.to_owned()),
            email: Some(UserField::clear("buyer@example.org")),
            name: Some(UserField::encrypted("Throwaway Buyer")),
        },
        rights: Rights {
            print: Some(10),
            copy: Some(5000),
            start: None,
            end: None,
        },
        reference: reference.map(str::to_owned),
    }
}

impl TestSetup {
    /// Opens the service with these credentials instead of the test chain's.
    pub async fn open_with_credentials(self, credentials: Credentials) -> TestService {
        let mut parts = self.parts();
        parts.credentials = credentials;
        let service = Service::open(parts).await.unwrap();
        TestService {
            service,
            dir: self.dir,
            db: self.db,
            chain: self.chain,
            kek: self.kek,
        }
    }
}

impl TestService {
    /// Adds an EPUB and issues [`loan_request`] for it to `user-1`.
    pub async fn issue_loan(&self, reference: Option<&str>) -> IssuedLicense {
        let publication = self.add_epub(None).await;
        self.service
            .issue_license(loan_request(
                &publication.record.id,
                reference,
                "user-1",
                OffsetDateTime::now_utc(),
            ))
            .await
            .unwrap()
    }

    /// Verifies a licence now against the test chain's root, with the User
    /// Key of [`PASSPHRASE`].
    pub fn verify(&self, bytes: &[u8]) -> VerificationReport {
        verify_with_root(
            &self.chain.root.certificate_der,
            bytes,
            OffsetDateTime::now_utc(),
        )
    }
}

/// Verifies a licence at `at` against `root`, with the User Key of
/// [`PASSPHRASE`] and the basic profile.
pub fn verify_with_root(root: &[u8], bytes: &[u8], at: OffsetDateTime) -> VerificationReport {
    let check = CertificateCheck::new(&[root], &[], &[]).unwrap();
    let key = user_key();
    let profiles = basic_profiles();
    verify_license(
        bytes,
        &VerifyOptions {
            at,
            certificates: Some(&check),
            user_key: Some(&key),
            profiles: &profiles,
            limits: lcp_protocol::json::Limits::default(),
        },
    )
}

/// The Readium licence schema, read by path.
pub fn license_schema() -> jsonschema::Validator {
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
        .build(&schema("license.schema.json"))
        .unwrap()
}

pub fn schema_valid(bytes: &[u8]) -> bool {
    license_schema().is_valid(&serde_json::from_slice(bytes).unwrap())
}

fn schema(name: &str) -> serde_json::Value {
    serde_json::from_slice(&std::fs::read(format!("{SCHEMAS}{name}")).unwrap()).unwrap()
}

/// The link of `rel` in a licence.
pub fn link<'a>(document: &'a serde_json::Value, rel: &str) -> &'a serde_json::Value {
    document["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["rel"] == rel)
        .unwrap()
}

impl TestService {
    /// Closes the service and opens a new one on the same database, files
    /// and chain, with an empty cache of renderings.
    pub async fn reopen(self) -> TestService {
        self.service.close().await;
        let setup = TestSetup {
            dir: self.dir,
            db: self.db,
            chain: self.chain,
            kek: self.kek,
        };
        setup.open(|_| {}).await
    }
}

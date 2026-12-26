//! Licensing helpers of the store tests: throwaway keys, publications, requests, a signing
//! credential and the Readium schemas, after those of `lcp-license`'s tests.
#![allow(
    dead_code,
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::sync::LazyLock;

use lcp_crypto::profile::{
    BASIC_PROFILE_URI, BasicProfile, ProfileError, ProfileSpec, Profiles, UserKeyDerivation,
};
use lcp_crypto::secret::{ContentKey, LicenseKey, UserKey};
use lcp_crypto::signing::SigningCredential;
use lcp_license::issue::{IssueRequest, IssueSettings, UserField, UserRequest};
use lcp_license::record::{LicenseKind, LicenseRecord, LoanTerms, PublicationLink, Rights};
use lcp_protocol::timestamp::Timestamp;
use lcp_store::publication::{NewPublication, PublicationKind, PublicationRecord};
use lcp_store::store::Store;
use lcp_test_support::certs::ChainOptions;
use serde_json::Value;
use time::{Duration, OffsetDateTime};

pub const PASSPHRASE: &str = "lcp-store throwaway passphrase";

pub const CONTENT_KEY: [u8; 32] = [
    0x41, 0x42, 0x43, 0x44, 0x45, 0x46, 0x47, 0x48, 0x49, 0x4a, 0x4b, 0x4c, 0x4d, 0x4e, 0x4f, 0x50,
    0x51, 0x52, 0x53, 0x54, 0x55, 0x56, 0x57, 0x58, 0x59, 0x5a, 0x5b, 0x5c, 0x5d, 0x5e, 0x5f, 0x60,
];

pub const EMAIL: &str = "reader@example.org";
pub const NAME: &str = "Throwaway Reader";
pub const TEXT_HINT: &str = "The throwaway passphrase of the store tests";

const SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lcp-protocol/tests/fixtures/readium/schema/"
);

pub fn user_key() -> UserKey {
    UserKey::from_passphrase(PASSPHRASE)
}

/// The bytes of [`user_key`], for tests that search for them.
pub fn user_key_bytes() -> [u8; 32] {
    lcp_crypto::hash::sha256(PASSPHRASE.as_bytes())
}

pub fn content_key() -> ContentKey {
    ContentKey::from_bytes(CONTENT_KEY)
}

pub fn basic_profiles() -> Profiles {
    let mut profiles = Profiles::new();
    profiles.register(Box::new(BasicProfile)).unwrap();
    profiles
}

/// A second profile, experimental, whose licence key is the SHA-256 of the User Key.
pub const SECOND_PROFILE: ProfileSpec = ProfileSpec {
    uri: "https://provider.example/profiles/second",
    legacy: false,
    experimental: true,
    ..ProfileSpec::BASIC
};

struct SecondProfile;

impl UserKeyDerivation for SecondProfile {
    fn spec(&self) -> &ProfileSpec {
        &SECOND_PROFILE
    }

    fn derive(&self, user_key: &UserKey) -> Result<LicenseKey, ProfileError> {
        Ok(LicenseKey::from_bytes(lcp_crypto::hash::sha256(
            user_key.expose_secret(),
        )))
    }
}

/// The basic profile and [`SECOND_PROFILE`], registered in that order.
pub fn two_profiles() -> Profiles {
    let mut profiles = basic_profiles();
    profiles.register(Box::new(SecondProfile)).unwrap();
    profiles
}

/// Settings that issue the basic profile, which is allowed.
pub fn settings() -> IssueSettings {
    IssueSettings {
        provider: "https://provider.example".to_owned(),
        status_url: Some("https://lcp.example.org/lsd/{license_id}".to_owned()),
        default_profile: BASIC_PROFILE_URI.to_owned(),
        allow_test_profile: true,
    }
}

pub fn sample_publication(reference: Option<&str>) -> NewPublication {
    NewPublication {
        reference: reference.map(str::to_owned),
        kind: PublicationKind::Epub,
        title: Some("Sample".to_owned()),
        media_type: "application/epub+zip".to_owned(),
        file_key: "files/sample.epub".to_owned(),
        size: 4096,
        sha256: lcp_crypto::hash::sha256(b"sample"),
    }
}

pub async fn add_publication(store: &Store, now: OffsetDateTime) -> PublicationRecord {
    store
        .add_publication(
            sample_publication(None),
            &content_key(),
            Timestamp::from_datetime(now).unwrap(),
        )
        .await
        .unwrap()
}

fn link(publication: &PublicationRecord) -> PublicationLink {
    PublicationLink {
        href: format!(
            "https://provider.example/publications/{}.epub",
            publication.id
        ),
        media_type: publication.media_type.clone(),
        title: publication.title.clone(),
        length: publication.size,
        sha256: publication.sha256,
    }
}

/// A loan that began a day ago and ends in two weeks, with `email` and `name` encrypted.
pub fn loan_request(
    publication: &PublicationRecord,
    reference: Option<&str>,
    user_id: &str,
    now: OffsetDateTime,
) -> IssueRequest {
    let at = |offset: Duration| Timestamp::from_datetime(now + offset).unwrap();
    IssueRequest {
        publication_id: publication.id.clone(),
        publication: link(publication),
        kind: LicenseKind::Loan(LoanTerms {
            max_end: at(Duration::days(40)),
            renew_period: Duration::days(7),
        }),
        rights: Rights {
            print: Some(10),
            copy: Some(5000),
            start: Some(at(-Duration::days(1))),
            end: Some(at(Duration::days(14))),
        },
        user: UserRequest {
            id: Some(user_id.to_owned()),
            email: Some(UserField::encrypted(EMAIL)),
            name: Some(UserField::encrypted(NAME)),
        },
        text_hint: TEXT_HINT.to_owned(),
        hint_url: "https://provider.example/hint/{license_id}".to_owned(),
        reference: reference.map(str::to_owned),
    }
}

/// [`loan_request`] as a purchase: no end and no loan terms.
pub fn purchase_request(
    publication: &PublicationRecord,
    reference: Option<&str>,
    user_id: &str,
    now: OffsetDateTime,
) -> IssueRequest {
    let mut request = loan_request(publication, reference, user_id, now);
    request.kind = LicenseKind::Purchase;
    request.rights.end = None;
    request
}

async fn issue(store: &Store, request: IssueRequest, now: OffsetDateTime) -> LicenseRecord {
    store
        .issue_license(
            request,
            &user_key(),
            &basic_profiles(),
            &settings(),
            Timestamp::from_datetime(now).unwrap(),
        )
        .await
        .unwrap()
        .into_record()
}

/// A loan to `user-1` of a new publication.
pub async fn issue_loan(store: &Store, now: OffsetDateTime) -> LicenseRecord {
    let publication = add_publication(store, now).await;
    issue(store, loan_request(&publication, None, "user-1", now), now).await
}

/// A purchase by `user-1` of a new publication.
pub async fn issue_purchase(store: &Store, now: OffsetDateTime) -> LicenseRecord {
    let publication = add_publication(store, now).await;
    issue(
        store,
        purchase_request(&publication, None, "user-1", now),
        now,
    )
    .await
}

/// One signing credential per process, valid from ten years ago to ten years ahead, so a licence
/// issued in the past still renders.
pub fn credential() -> &'static SigningCredential {
    static CREDENTIAL: LazyLock<SigningCredential> = LazyLock::new(|| {
        let now = OffsetDateTime::now_utc();
        let chain = lcp_test_support::certs::chain_with(&ChainOptions {
            provider_not_before: now - Duration::days(3650),
            provider_not_after: now + Duration::days(3650),
        });
        SigningCredential::from_pem_or_der(
            chain.provider.certificate_pem.as_bytes(),
            chain.provider.private_key_pkcs8_pem.as_bytes(),
            now,
        )
        .unwrap()
    });
    &CREDENTIAL
}

pub fn status_schema() -> jsonschema::Validator {
    validator("status.schema.json")
}

pub fn license_schema() -> jsonschema::Validator {
    validator("license.schema.json")
}

pub fn schema_valid(validator: &jsonschema::Validator, bytes: &[u8]) -> bool {
    validator.is_valid(&serde_json::from_slice(bytes).unwrap())
}

fn schema(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(format!("{SCHEMAS}{name}")).unwrap()).unwrap()
}

fn validator(name: &str) -> jsonschema::Validator {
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

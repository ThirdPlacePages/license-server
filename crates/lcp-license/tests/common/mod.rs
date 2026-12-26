//! Helpers of the integration tests: throwaway keys and requests, the Readium licence schema, and
//! checks of what our code writes that do not use it.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::collections::BTreeMap;

use aws_lc_rs::signature::{RSA_PKCS1_2048_8192_SHA256, UnparsedPublicKey};
use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
use lcp_crypto::profile::{BASIC_PROFILE_URI, BasicProfile, Profiles, RSA_SHA256_URI};
use lcp_crypto::secret::{ContentKey, UserKey};
use lcp_crypto::signing::SigningCredential;
use lcp_license::issue::{IssueRequest, IssueSettings, UserField, UserRequest, issue};
use lcp_license::record::{LicenseKind, LicenseRecord, LoanTerms, PublicationLink, Rights};
use lcp_protocol::canonical::CanonicalForm;
use lcp_protocol::license::{NewSignature, UnsignedLicense};
use lcp_protocol::timestamp::Timestamp;
use lcp_test_support::certs::TestCertificate;
use serde_json::Value;
use time::{Duration, OffsetDateTime};
use x509_cert::der::Decode;

pub const PASSPHRASE: &str = "lcp-license throwaway passphrase";

pub const CONTENT_KEY: [u8; 32] = [
    0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1a, 0x1b, 0x1c, 0x1d, 0x1e, 0x1f, 0x20,
    0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, 0x29, 0x2a, 0x2b, 0x2c, 0x2d, 0x2e, 0x2f, 0x30,
];

const SCHEMAS: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../lcp-protocol/tests/fixtures/readium/schema/"
);

pub fn user_key() -> UserKey {
    UserKey::from_passphrase(PASSPHRASE)
}

pub fn content_key() -> ContentKey {
    ContentKey::from_bytes(CONTENT_KEY)
}

/// A loan of a sample EPUB that began a day ago and ends in two weeks, with every user field and
/// both of `email` and `name` encrypted.
pub fn sample_request(now: OffsetDateTime) -> IssueRequest {
    let at = |offset: Duration| Timestamp::from_datetime(now + offset).unwrap();
    IssueRequest {
        publication_id: "pub-1".to_owned(),
        publication: PublicationLink {
            href: "https://provider.example/publications/sample.epub".to_owned(),
            media_type: "application/epub+zip".to_owned(),
            title: Some("Sample".to_owned()),
            length: 4096,
            sha256: lcp_crypto::hash::sha256(b"sample"),
        },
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
            id: Some("user-1".to_owned()),
            email: Some(UserField::encrypted("reader@example.org")),
            name: Some(UserField::encrypted("Throwaway Reader")),
        },
        text_hint: "The throwaway passphrase".to_owned(),
        hint_url: "https://provider.example/hint/{license_id}".to_owned(),
        reference: Some("order-1".to_owned()),
    }
}

/// Settings that issue the basic profile, which is allowed.
pub fn settings() -> IssueSettings {
    IssueSettings {
        provider: "https://provider.example".to_owned(),
        status_url: Some("https://provider.example/lsd/{license_id}".to_owned()),
        default_profile: BASIC_PROFILE_URI.to_owned(),
        allow_test_profile: true,
    }
}

pub fn basic_profiles() -> Profiles {
    let mut profiles = Profiles::new();
    profiles.register(Box::new(BasicProfile)).unwrap();
    profiles
}

pub fn issue_sample(now: OffsetDateTime) -> LicenseRecord {
    issue(
        sample_request(now),
        &content_key(),
        &user_key(),
        &basic_profiles(),
        &settings(),
        now,
    )
    .unwrap()
}

/// The credential of a test certificate, loaded at `at`.
pub fn credential(certificate: &TestCertificate, at: OffsetDateTime) -> SigningCredential {
    SigningCredential::from_pem_or_der(
        certificate.certificate_pem.as_bytes(),
        certificate.private_key_pkcs8_pem.as_bytes(),
        at,
    )
    .unwrap()
}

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

pub fn schema_valid(validator: &jsonschema::Validator, bytes: &[u8]) -> bool {
    validator.is_valid(&serde_json::from_slice(bytes).unwrap())
}

fn schema(name: &str) -> Value {
    serde_json::from_slice(&std::fs::read(format!("{SCHEMAS}{name}")).unwrap()).unwrap()
}

/// The canonical form of a signed licence, written without our code: `signature` removed, members
/// sorted at every level, no white space. It is valid only for strings without U+0000 to U+001F,
/// U+2028 and U+2029, which our builder refuses.
pub fn independent_canonical(licence: &[u8]) -> Vec<u8> {
    let mut licence: Value = serde_json::from_slice(licence).unwrap();
    licence.as_object_mut().unwrap().remove("signature");
    let mut out = Vec::new();
    write_sorted(&licence, &mut out);
    out
}

fn write_sorted(value: &Value, out: &mut Vec<u8>) {
    match value {
        Value::Object(members) => {
            let sorted: BTreeMap<&String, &Value> = members.iter().collect();
            out.push(b'{');
            for (index, (name, value)) in sorted.into_iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                serde_json::to_writer(&mut *out, name).unwrap();
                out.push(b':');
                write_sorted(value, out);
            }
            out.push(b'}');
        }
        Value::Array(items) => {
            out.push(b'[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(b',');
                }
                write_sorted(item, out);
            }
            out.push(b']');
        }
        scalar => serde_json::to_writer(out, scalar).unwrap(),
    }
}

/// Whether `signature` is the RSA-SHA256 signature of `message` under the key of the certificate.
pub fn independent_verify(certificate_der: &[u8], message: &[u8], signature: &[u8]) -> bool {
    let certificate = x509_cert::Certificate::from_der(certificate_der).unwrap();
    let key = certificate
        .tbs_certificate()
        .subject_public_key_info()
        .subject_public_key
        .raw_bytes();
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, key)
        .verify(message, signature)
        .is_ok()
}

/// Decrypts a value, IV then ciphertext, with AES-256-CBC and checks its PKCS#7 padding.
pub fn independent_decrypt(key: &[u8; 32], value: &[u8]) -> Vec<u8> {
    let (iv, ciphertext) = value.split_at(16);
    cbc::Decryptor::<aes::Aes256>::new_from_slices(key, iv)
        .unwrap()
        .decrypt_padded_vec::<Pkcs7>(ciphertext)
        .unwrap()
}

/// Signs a licence that has no `signature` yet, as rendering does.
pub fn sign_unsigned(unsigned: UnsignedLicense, credential: &SigningCredential) -> Vec<u8> {
    let bytes = unsigned
        .canonical_bytes(CanonicalForm::Specification)
        .unwrap();
    let value = credential.sign(&bytes).unwrap();
    unsigned
        .with_signature(NewSignature {
            algorithm: RSA_SHA256_URI.to_owned(),
            certificate: credential.certificate_der().to_vec(),
            value,
        })
        .unwrap()
        .to_json_bytes()
}

/// Signs the licence of a record in its default profile.
pub fn sign_record(record: &LicenseRecord, credential: &SigningCredential) -> Vec<u8> {
    let profile = record.default_profile().unwrap();
    sign_unsigned(record.unsigned(profile).unwrap(), credential)
}

pub fn base64_decode(text: &str) -> Vec<u8> {
    STANDARD.decode(text).unwrap()
}

pub fn base64_encode(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// The members of a licence without its signature, to edit and sign again.
pub fn unsigned_json(unsigned: &UnsignedLicense) -> Value {
    let bytes = lcp_protocol::json::Value::Object(unsigned.as_json().clone()).to_json_bytes();
    serde_json::from_slice(&bytes).unwrap()
}

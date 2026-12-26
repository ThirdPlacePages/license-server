//! The encrypted values of a licence against OpenSSL vectors, their round
//! trip through the basic profile, and the profile registry.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::sync::atomic::{AtomicBool, Ordering};

use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
use lcp_crypto::error::CryptoError;
use lcp_crypto::license_values::{
    decrypt_content_key, decrypt_user_field, encrypt_content_key, encrypt_user_field, key_check,
    verify_key_check,
};
use lcp_crypto::profile::{
    AES256_CBC_URI, BASIC_PROFILE_URI, BasicProfile, ProfileError, ProfileSpec, Profiles,
    RSA_SHA256_URI, SHA256_URI, UserKeyDerivation,
};
use lcp_crypto::secret::{ContentKey, LicenseKey, UserKey};
use lcp_crypto::value::encrypt_value;

fn bytes(hex_text: &str) -> Vec<u8> {
    hex::decode(hex_text).unwrap()
}

/// The throwaway passphrase of the OpenSSL vectors (`tests/fixtures/README.md`)
/// and its User Key, `openssl dgst -sha256`.
const PASSPHRASE: &str = "throwaway test passphrase";
const USER_KEY: &str = "9e28c15e8221161c08b431a9405d60df8cecb19d953ff4b0130064df8f6e2245";
const OPENSSL_IV: &str = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";

const LICENSE_ID: &str = "a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3d";
/// (h): the `key_check` of `LICENSE_ID`.
const OPENSSL_H: &str = "a7f73ce23f3fc5ebf68001d8444c2349dc522e4fe1ef988ecd4de5157eb72a0ba0499552b0a553cb9f64a5c1209b55c0";

const CONTENT_KEY: &str = "c0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedf";
/// (i): `CONTENT_KEY` encrypted.
const OPENSSL_I: &str = "741ef2a731a337056ad3f72c8bd4e0f918cab7f2bac69ebb1c7df973dcda588445df6b2e43eeb94eb7f8105d80d7f03c";

const USER_FIELD: &str = "reader@example.org";
/// (j): `USER_FIELD` encrypted.
const OPENSSL_J: &str = "c38f6214cfbf75ab9114b2b7f684d5bf81585772bc9eb6cb945e30f85d1d6584";

fn value(ciphertext: &str) -> Vec<u8> {
    let mut value = bytes(OPENSSL_IV);
    value.extend(bytes(ciphertext));
    value
}

fn license_key() -> LicenseKey {
    let user_key = UserKey::from_passphrase(PASSPHRASE);
    assert_eq!(user_key.expose_secret().as_slice(), bytes(USER_KEY));
    BasicProfile.derive(&user_key).unwrap()
}

fn independent_decrypt(key: &LicenseKey, value: &[u8]) -> Vec<u8> {
    let (iv, ciphertext) = value.split_at(16);
    cbc::Decryptor::<aes::Aes256>::new_from_slices(key.expose_secret(), iv)
        .unwrap()
        .decrypt_padded_vec::<Pkcs7>(ciphertext)
        .unwrap()
}

#[test]
fn openssl_license_values() {
    let key = license_key();
    let check = value(OPENSSL_H);
    verify_key_check(&key, LICENSE_ID, &check).unwrap();
    assert!(matches!(
        verify_key_check(&key, "a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3e", &check),
        Err(CryptoError::KeyCheckMismatch)
    ));
    let other_key = LicenseKey::from_bytes([7; 32]);
    assert!(matches!(
        verify_key_check(&other_key, LICENSE_ID, &check),
        Err(CryptoError::KeyCheckMismatch)
    ));
    assert!(matches!(
        verify_key_check(&key, LICENSE_ID, &check[..40]),
        Err(CryptoError::KeyCheckMismatch)
    ));

    let content_key = decrypt_content_key(&key, &value(OPENSSL_I)).unwrap();
    assert_eq!(content_key.expose_secret().as_slice(), bytes(CONTENT_KEY));

    assert_eq!(
        decrypt_user_field(&key, &value(OPENSSL_J)).unwrap(),
        USER_FIELD
    );
}

#[test]
fn license_values_round_trip() {
    let key = license_key();
    let content_key = ContentKey::from_slice(&bytes(CONTENT_KEY)).unwrap();

    let encrypted = encrypt_content_key(&key, &content_key).unwrap();
    assert_eq!(encrypted.len(), 64);
    assert_eq!(independent_decrypt(&key, &encrypted), bytes(CONTENT_KEY));
    let decrypted = decrypt_content_key(&key, &encrypted).unwrap();
    assert_eq!(decrypted.expose_secret(), content_key.expose_secret());

    let check = key_check(&key, LICENSE_ID).unwrap();
    assert_eq!(independent_decrypt(&key, &check), LICENSE_ID.as_bytes());
    verify_key_check(&key, LICENSE_ID, &check).unwrap();

    let field = encrypt_user_field(&key, USER_FIELD).unwrap();
    assert_eq!(independent_decrypt(&key, &field), USER_FIELD.as_bytes());
    assert_eq!(decrypt_user_field(&key, &field).unwrap(), USER_FIELD);

    let long = encrypt_value(&key, &[0x42; 48]).unwrap();
    assert!(matches!(
        decrypt_content_key(&key, &long),
        Err(CryptoError::KeyLength {
            what: "content key",
            expected: 32,
            actual: 48
        })
    ));

    let not_utf8 = encrypt_value(&key, &[0xff, 0xfe]).unwrap();
    assert!(matches!(
        decrypt_user_field(&key, &not_utf8),
        Err(CryptoError::NotUtf8 { what: "user field" })
    ));
    assert!(matches!(
        decrypt_user_field(&key, &[0; 31]),
        Err(CryptoError::MalformedCiphertext)
    ));
}

struct Custom(ProfileSpec);

impl UserKeyDerivation for Custom {
    fn spec(&self) -> &ProfileSpec {
        &self.0
    }

    fn derive(&self, _user_key: &UserKey) -> Result<LicenseKey, ProfileError> {
        Err(ProfileError::Derivation {
            reason: "test profile",
        })
    }
}

fn custom(uri: &'static str) -> ProfileSpec {
    ProfileSpec {
        uri,
        legacy: false,
        ..ProfileSpec::BASIC
    }
}

struct Changing {
    specs: [ProfileSpec; 2],
    asked: AtomicBool,
}

impl UserKeyDerivation for Changing {
    fn spec(&self) -> &ProfileSpec {
        let [first, later] = &self.specs;
        if self.asked.swap(true, Ordering::Relaxed) {
            later
        } else {
            first
        }
    }

    fn derive(&self, _user_key: &UserKey) -> Result<LicenseKey, ProfileError> {
        Err(ProfileError::Derivation {
            reason: "test profile",
        })
    }
}

#[test]
fn profiles_keep_the_spec_validated_at_registration() {
    let mut profiles = Profiles::new();
    profiles
        .register(Box::new(Changing {
            specs: [custom("urn:test:validated"), custom("urn:test:later")],
            asked: AtomicBool::new(false),
        }))
        .unwrap();
    assert!(profiles.get("urn:test:validated").is_some());
    assert!(profiles.get("urn:test:later").is_none());
    assert_eq!(profiles.uris().collect::<Vec<_>>(), ["urn:test:validated"]);
}

#[test]
fn profiles() {
    let spec = BasicProfile.spec();
    assert_eq!(spec.uri, BASIC_PROFILE_URI);
    assert_eq!(spec.uri, "http://readium.org/lcp/basic-profile");
    assert_eq!(spec.resource_algorithm, AES256_CBC_URI);
    assert_eq!(spec.content_key_algorithm, AES256_CBC_URI);
    assert_eq!(spec.user_key_algorithm, SHA256_URI);
    assert_eq!(spec.signature_algorithm, RSA_SHA256_URI);
    assert!(spec.legacy);
    assert!(!spec.experimental);

    let mut profiles = Profiles::new();
    assert!(profiles.is_empty());
    profiles.register(Box::new(BasicProfile)).unwrap();
    assert!(matches!(
        profiles.register(Box::new(BasicProfile)),
        Err(ProfileError::Duplicate {
            uri: BASIC_PROFILE_URI
        })
    ));
    assert!(matches!(
        profiles.register(Box::new(Custom(ProfileSpec {
            legacy: true,
            experimental: true,
            ..custom("urn:test:both")
        }))),
        Err(ProfileError::LegacyAndExperimental {
            uri: "urn:test:both"
        })
    ));
    assert!(matches!(
        profiles.register(Box::new(Custom(ProfileSpec {
            resource_algorithm: "http://www.w3.org/2009/xmlenc11#aes256-gcm",
            ..custom("urn:test:gcm")
        }))),
        Err(ProfileError::UnsupportedAlgorithm {
            uri: "urn:test:gcm",
            target: "resource"
        })
    ));
    assert!(matches!(
        profiles.register(Box::new(Custom(ProfileSpec {
            signature_algorithm: "urn:test:signature",
            ..custom("urn:test:signature")
        }))),
        Err(ProfileError::UnsupportedAlgorithm {
            target: "signature",
            ..
        })
    ));
    profiles
        .register(Box::new(Custom(ProfileSpec {
            experimental: true,
            ..custom("urn:test:experimental")
        })))
        .unwrap();

    assert_eq!(profiles.len(), 2);
    let basic = profiles.get(BASIC_PROFILE_URI).unwrap();
    assert_eq!(basic.spec(), &ProfileSpec::BASIC);
    assert!(
        profiles
            .get("http://readium.org/lcp/basic-profile/")
            .is_none()
    );
    assert_eq!(
        profiles.uris().collect::<Vec<_>>(),
        [BASIC_PROFILE_URI, "urn:test:experimental"]
    );
    let debug = format!("{profiles:?}");
    assert!(debug.contains(BASIC_PROFILE_URI), "{debug}");
    assert!(debug.contains("urn:test:experimental"), "{debug}");

    let user_key = UserKey::from_passphrase(PASSPHRASE);
    let derived = basic.derive(&user_key).unwrap();
    assert_eq!(derived.expose_secret(), user_key.expose_secret());
    assert!(!format!("{derived:?}").contains("9e28"));
}

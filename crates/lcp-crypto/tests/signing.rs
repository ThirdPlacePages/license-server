//! RSA signing, verification and signing credentials: every key form, the load
//! refusals, and a signature made by OpenSSL.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use lcp_crypto::hash;
use lcp_crypto::signing::{
    CredentialError, SignatureError, SigningCredential, certificate_der, verify_signature,
};
use lcp_test_support::certs::{self, ChainOptions};
use proptest::prelude::*;
use time::OffsetDateTime;

const OPENSSL_CERT: &[u8] = include_bytes!("fixtures/openssl/rsa2048-cert.pem");
const OPENSSL_MESSAGE: &[u8] = include_bytes!("fixtures/openssl/message.bin");
const OPENSSL_SIGNATURE: &[u8] = include_bytes!("fixtures/openssl/message.sig");
const RSA1024_CERT: &[u8] = include_bytes!("fixtures/openssl/rsa1024-cert.pem");
const LCP_EXAMPLE_CERT_B64: &str = include_str!("fixtures/readium/lcp-3.8-example-certificate.b64");

const JAN_2030: i64 = 1_893_456_000;
const JAN_2031: i64 = 1_924_992_000;

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(seconds).unwrap()
}

#[test]
fn loads_every_key_form() {
    let provider = &certs::shared_chain().provider;
    let certificates: [&[u8]; 2] = [
        provider.certificate_pem.as_bytes(),
        &provider.certificate_der,
    ];
    let keys: [&[u8]; 4] = [
        provider.private_key_pkcs8_pem.as_bytes(),
        &provider.private_key_pkcs8_der,
        provider.private_key_pkcs1_pem.as_bytes(),
        &provider.private_key_pkcs1_der,
    ];
    let key_hex = hex::encode(&provider.private_key_pkcs8_der);
    let pkcs1_hex = hex::encode(&provider.private_key_pkcs1_der);
    for certificate in certificates {
        for key in keys {
            let credential = SigningCredential::from_pem_or_der(certificate, key, now()).unwrap();
            assert_eq!(credential.key_bits(), 2048);
            assert_eq!(credential.certificate_der(), provider.certificate_der);
            assert_eq!(
                credential.certificate_sha256(),
                hash::sha256(&provider.certificate_der)
            );
            assert!(credential.is_valid_at(now()));
            let debug = format!("{credential:?}");
            assert!(debug.contains(&hex::encode(hash::sha256(&provider.certificate_der))));
            assert!(!debug.contains(&key_hex));
            assert!(!debug.contains(&pkcs1_hex));
        }
    }
}

#[test]
fn certificate_pem_tolerates_surrounding_whitespace_only() {
    let provider = &certs::shared_chain().provider;
    let padded = format!("\n  {}\n\n", provider.certificate_pem);
    assert_eq!(
        certificate_der(padded.as_bytes()).unwrap(),
        provider.certificate_der
    );
    let trailing = format!("{}garbage\n", provider.certificate_pem);
    assert!(matches!(
        certificate_der(trailing.as_bytes()),
        Err(CredentialError::CertificateUnreadable)
    ));
    let twice = format!("{0}{0}", provider.certificate_pem);
    assert!(matches!(
        certificate_der(twice.as_bytes()),
        Err(CredentialError::CertificateUnreadable)
    ));
    let relabelled = provider
        .certificate_pem
        .replace("CERTIFICATE", "PUBLIC KEY");
    assert!(matches!(
        certificate_der(relabelled.as_bytes()),
        Err(CredentialError::CertificateUnreadable)
    ));
}

#[test]
fn sign_then_verify() {
    let chain = certs::shared_chain();
    let credential = SigningCredential::from_pem_or_der(
        &chain.provider.certificate_der,
        &chain.provider.private_key_pkcs8_der,
        now(),
    )
    .unwrap();
    let message = b"canonical licence bytes";
    let signature = credential.sign(message).unwrap();
    assert_eq!(signature.len(), 256);
    verify_signature(&chain.provider.certificate_der, message, &signature).unwrap();

    let mut altered_message = message.to_vec();
    altered_message[0] ^= 0x01;
    assert!(matches!(
        verify_signature(
            &chain.provider.certificate_der,
            &altered_message,
            &signature
        ),
        Err(SignatureError::Invalid)
    ));

    let mut altered_signature = signature.clone();
    altered_signature[100] ^= 0x01;
    assert!(matches!(
        verify_signature(&chain.provider.certificate_der, message, &altered_signature),
        Err(SignatureError::Invalid)
    ));

    assert!(matches!(
        verify_signature(&chain.root.certificate_der, message, &signature),
        Err(SignatureError::Invalid)
    ));

    assert_eq!(credential.sign(message).unwrap(), signature);
}

#[test]
fn verifies_openssl_vector() {
    let der = certificate_der(OPENSSL_CERT).unwrap();
    verify_signature(&der, OPENSSL_MESSAGE, OPENSSL_SIGNATURE).unwrap();

    let mut altered = OPENSSL_MESSAGE.to_vec();
    altered[0] ^= 0x20;
    assert!(matches!(
        verify_signature(&der, &altered, OPENSSL_SIGNATURE),
        Err(SignatureError::Invalid)
    ));
}

#[test]
fn refuses_bad_credentials() {
    let chain = certs::shared_chain();
    let provider = &chain.provider;
    let key = provider.private_key_pkcs8_der.as_slice();

    assert!(matches!(
        SigningCredential::from_pem_or_der(
            &provider.certificate_der,
            &chain.root.private_key_pkcs8_der,
            now()
        ),
        Err(CredentialError::KeyMismatch)
    ));

    let example = STANDARD.decode(LCP_EXAMPLE_CERT_B64.trim()).unwrap();
    assert!(matches!(
        SigningCredential::from_pem_or_der(&example, key, now()),
        Err(CredentialError::NotVersion3)
    ));

    assert!(matches!(
        SigningCredential::from_pem_or_der(&certs::ec_certificate_der(), key, now()),
        Err(CredentialError::NotRsa)
    ));

    assert!(matches!(
        SigningCredential::from_pem_or_der(RSA1024_CERT, key, now()),
        Err(CredentialError::UnsupportedKeySize { bits: 1024 })
    ));

    let dated = certs::chain_with(&ChainOptions {
        provider_not_before: at(JAN_2030),
        provider_not_after: at(JAN_2031),
    })
    .provider;
    let load = |time| {
        SigningCredential::from_pem_or_der(
            &dated.certificate_der,
            &dated.private_key_pkcs8_der,
            time,
        )
    };
    assert!(matches!(
        load(at(JAN_2030 - 1)),
        Err(CredentialError::NotYetValid)
    ));
    assert!(matches!(
        load(at(JAN_2031 + 1)),
        Err(CredentialError::Expired)
    ));
    let at_start = load(at(JAN_2030)).unwrap();
    assert_eq!(at_start.not_before(), at(JAN_2030));
    assert_eq!(at_start.not_after(), at(JAN_2031));
    assert!(at_start.is_valid_at(at(JAN_2031)));
    assert!(!at_start.is_valid_at(at(JAN_2031 + 1)));
    load(at(JAN_2031)).unwrap();

    let encrypted = provider
        .private_key_pkcs8_pem
        .replace("PRIVATE KEY", "ENCRYPTED PRIVATE KEY");
    assert!(matches!(
        SigningCredential::from_pem_or_der(&provider.certificate_der, encrypted.as_bytes(), now()),
        Err(CredentialError::EncryptedPrivateKey)
    ));

    let other_label = provider
        .private_key_pkcs8_pem
        .replace("PRIVATE KEY", "EC PRIVATE KEY");
    assert!(matches!(
        SigningCredential::from_pem_or_der(
            &provider.certificate_der,
            other_label.as_bytes(),
            now()
        ),
        Err(CredentialError::PrivateKeyUnreadable)
    ));

    let certificate = &provider.certificate_der;
    assert!(matches!(
        SigningCredential::from_pem_or_der(&certificate[..certificate.len() - 1], key, now()),
        Err(CredentialError::CertificateUnreadable)
    ));
    assert!(matches!(
        SigningCredential::from_pem_or_der(certificate, &key[..key.len() - 1], now()),
        Err(CredentialError::PrivateKeyUnreadable)
    ));
    let pkcs1 = &provider.private_key_pkcs1_der;
    assert!(matches!(
        SigningCredential::from_pem_or_der(certificate, &pkcs1[..pkcs1.len() - 1], now()),
        Err(CredentialError::PrivateKeyUnreadable)
    ));
}

#[test]
fn verify_refuses_unusable_certificates() {
    let signature = [0u8; 256];
    let rsa1024 = certificate_der(RSA1024_CERT).unwrap();
    assert!(matches!(
        verify_signature(&rsa1024, b"message", &signature),
        Err(SignatureError::UnsupportedKeySize { bits: 1024 })
    ));
    assert!(matches!(
        verify_signature(b"not a certificate", b"message", &signature),
        Err(SignatureError::CertificateUnreadable)
    ));
    assert!(matches!(
        verify_signature(&certs::ec_certificate_der(), b"message", &signature),
        Err(SignatureError::NotRsa)
    ));
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn parsers_never_panic(
        bytes in proptest::collection::vec(any::<u8>(), 0..2048),
        overwrites in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..16),
    ) {
        let provider = &certs::shared_chain().provider;
        let _ = SigningCredential::from_pem_or_der(&bytes, &bytes, now());
        let _ = SigningCredential::from_pem_or_der(&provider.certificate_der, &bytes, now());
        let _ = certificate_der(&bytes);
        let _ = verify_signature(&bytes, b"message", &bytes);

        let mut certificate = provider.certificate_der.clone();
        for (position, value) in overwrites {
            let index = position % certificate.len();
            certificate[index] = value;
        }
        let _ = SigningCredential::from_pem_or_der(
            &certificate,
            &provider.private_key_pkcs8_der,
            now(),
        );
        let _ = verify_signature(&certificate, b"message", &bytes);
    }
}

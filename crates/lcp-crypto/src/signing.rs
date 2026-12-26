//! RSA signing and verification of licences, and the signing credential: the
//! Provider Certificate with its private key.
//!
//! A licence is signed with RSASSA-PKCS1-v1_5 and SHA-256 over its canonical
//! form (LCP §5.4, LCP-5.4-3, LCP-5.4-4), by the private key of the Provider
//! Certificate, an X.509 v3 certificate (LCP §5.2.1, LCP-5.2.1-1,
//! LCP-5.2.1-4). This module signs and verifies bytes; the canonical form and
//! Base64 belong to the licence code. The backend is `aws-lc-rs`, which blinds
//! every private-key operation, and certificates are parsed with `x509-cert`
//! (record 0012, Backend). What is checked when a credential is loaded is
//! record 0010, Private key loading.

use std::fmt;

use aws_lc_rs::rand::SystemRandom;
use aws_lc_rs::rsa::KeyPair;
use aws_lc_rs::signature::{
    KeyPair as _, RSA_PKCS1_2048_8192_SHA256, RSA_PKCS1_SHA256, RsaParameters, UnparsedPublicKey,
};
use time::OffsetDateTime;
use x509_cert::Certificate;
use x509_cert::certificate::Version;
use x509_cert::der::asn1::ObjectIdentifier;
use x509_cert::der::{Decode, pem};
use x509_cert::spki::SubjectPublicKeyInfoOwned;
use zeroize::Zeroizing;

use crate::hash;

const MIN_KEY_BITS: usize = 2048;

const MAX_KEY_BITS: usize = 8192;

const RSA_ENCRYPTION: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.2.840.113549.1.1.1");
const PEM_BEGIN: &[u8] = b"-----BEGIN";
const CERTIFICATE_LABEL: &str = "CERTIFICATE";
const PKCS8_LABEL: &str = "PRIVATE KEY";
const PKCS1_LABEL: &str = "RSA PRIVATE KEY";
const ENCRYPTED_PKCS8_LABEL: &str = "ENCRYPTED PRIVATE KEY";

/// Why a signing credential was refused (record 0010, Private key loading).
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CredentialError {
    /// The certificate is neither a PEM `CERTIFICATE` block nor a DER X.509
    /// certificate.
    #[error("the certificate is not a readable X.509 certificate in PEM or DER")]
    CertificateUnreadable,
    /// The certificate is not X.509 version 3 (LCP-5.2.1-1).
    #[error("the certificate is not X.509 version 3")]
    NotVersion3,
    /// The certificate's public key is not an RSA key.
    #[error("the certificate's public key is not RSA")]
    NotRsa,
    /// The RSA key is outside 2048 to 8192 bits.
    #[error("the RSA key has {bits} bits, outside 2048 to 8192")]
    UnsupportedKeySize {
        /// The size of the modulus, in bits.
        bits: usize,
    },
    /// The private key is not an unencrypted RSA key in PKCS#8 or PKCS#1, PEM
    /// or DER.
    #[error("the private key is not an unencrypted RSA key in PKCS#8 or PKCS#1, PEM or DER")]
    PrivateKeyUnreadable,
    /// The private key is an encrypted PKCS#8 key, which is not supported.
    #[error("the private key is encrypted PKCS#8, which is not supported")]
    EncryptedPrivateKey,
    /// The private key is not the key of the certificate (LCP-5.2.1-4).
    #[error("the private key does not match the certificate")]
    KeyMismatch,
    /// The time is before the certificate's `notBefore`.
    #[error("the certificate is not yet valid")]
    NotYetValid,
    /// The time is after the certificate's `notAfter`.
    #[error("the certificate has expired")]
    Expired,
}

/// Why signing or verifying failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum SignatureError {
    /// The certificate is not a readable DER X.509 certificate.
    #[error("the certificate is not a readable DER X.509 certificate")]
    CertificateUnreadable,
    /// The certificate's public key is not an RSA key.
    #[error("the certificate's public key is not RSA")]
    NotRsa,
    /// The RSA key is outside 2048 to 8192 bits.
    #[error("the RSA key has {bits} bits, outside 2048 to 8192")]
    UnsupportedKeySize {
        /// The size of the modulus, in bits.
        bits: usize,
    },
    /// The signature does not verify for the message and the certificate.
    #[error("the signature is invalid")]
    Invalid,
    /// The backend failed to sign.
    #[error("signing failed")]
    SigningFailed,
}

/// The DER of a certificate given in PEM or DER.
///
/// Bytes that, after leading ASCII whitespace, start with `-----BEGIN` are read
/// as one PEM block labelled `CERTIFICATE`, followed by nothing but whitespace;
/// other bytes are taken as DER. Either way the result must parse as an X.509
/// certificate. The Provider Certificate goes into a licence as Base64 of its
/// DER (LCP-5.4-6).
///
/// # Errors
///
/// [`CredentialError::CertificateUnreadable`] when the bytes are not a
/// certificate.
pub fn certificate_der(certificate: &[u8]) -> Result<Vec<u8>, CredentialError> {
    read_certificate(certificate).map(|(der, _)| der)
}

fn read_certificate(certificate: &[u8]) -> Result<(Vec<u8>, Certificate), CredentialError> {
    let der = match pem_block(certificate) {
        Some(block) => {
            let (label, der) =
                pem::decode_vec(block).map_err(|_| CredentialError::CertificateUnreadable)?;
            if label != CERTIFICATE_LABEL {
                return Err(CredentialError::CertificateUnreadable);
            }
            der
        }
        None => certificate.to_vec(),
    };
    let parsed = Certificate::from_der(&der).map_err(|_| CredentialError::CertificateUnreadable)?;
    Ok((der, parsed))
}

/// A Provider Certificate and its RSA private key, checked when loaded, which
/// signs licences (LCP §5.2.1, LCP-5.2.1-4; LCP §5.4).
///
/// `Debug` shows the certificate's SHA-256 fingerprint, its validity and the
/// key size, never the key. There is no `Clone`.
pub struct SigningCredential {
    certificate_der: Vec<u8>,
    key: KeyPair,
    not_before: OffsetDateTime,
    not_after: OffsetDateTime,
    fingerprint: [u8; 32],
    bits: usize,
}

impl SigningCredential {
    /// Loads a credential from a certificate and its private key, each in PEM
    /// or DER, and checks it at `at` (record 0010, Private key loading).
    ///
    /// The certificate is as [`certificate_der`] reads it. The private key is
    /// unencrypted PKCS#8 (PEM label `PRIVATE KEY`) or PKCS#1 (PEM label `RSA
    /// PRIVATE KEY`); in DER, PKCS#8 is tried first. Decoded key bytes are
    /// zeroised.
    ///
    /// The checks run in this order, and the first that fails is the error:
    /// the certificate is readable; it is X.509 v3 (LCP-5.2.1-1); its key is
    /// RSA of 2048 to 8192 bits; the private key is readable; it is the
    /// certificate's key (LCP-5.2.1-4); `at` is within `notBefore` and
    /// `notAfter`, both inclusive (RFC 5280 §4.1.2.5).
    ///
    /// # Errors
    ///
    /// The [`CredentialError`] of the first check that fails.
    pub fn from_pem_or_der(
        certificate: &[u8],
        private_key: &[u8],
        at: OffsetDateTime,
    ) -> Result<Self, CredentialError> {
        let (certificate_der, parsed) = read_certificate(certificate)?;
        let tbs = parsed.tbs_certificate();
        if tbs.version() != Version::V3 {
            return Err(CredentialError::NotVersion3);
        }
        let public_key = rsa_public_key(tbs.subject_public_key_info())?;
        let key = private_key_pair(private_key)?;
        if key.public_key().as_ref() != public_key.der {
            return Err(CredentialError::KeyMismatch);
        }
        let validity = tbs.validity();
        let not_before = to_offset_date_time(validity.not_before)?;
        let not_after = to_offset_date_time(validity.not_after)?;
        if at < not_before {
            return Err(CredentialError::NotYetValid);
        }
        if at > not_after {
            return Err(CredentialError::Expired);
        }
        let fingerprint = hash::sha256(&certificate_der);
        Ok(Self {
            certificate_der,
            key,
            not_before,
            not_after,
            fingerprint,
            bits: public_key.bits,
        })
    }

    /// The Provider Certificate in DER, which a licence carries in Base64
    /// (LCP-5.4-6).
    pub fn certificate_der(&self) -> &[u8] {
        &self.certificate_der
    }

    /// The SHA-256 of the certificate's DER, kept with each licence it signs
    /// (record 0010).
    pub fn certificate_sha256(&self) -> [u8; 32] {
        self.fingerprint
    }

    /// The certificate's `notBefore`.
    pub fn not_before(&self) -> OffsetDateTime {
        self.not_before
    }

    /// The certificate's `notAfter`.
    pub fn not_after(&self) -> OffsetDateTime {
        self.not_after
    }

    /// Whether `at` is within the certificate's validity, both bounds
    /// inclusive (RFC 5280 §4.1.2.5).
    pub fn is_valid_at(&self, at: OffsetDateTime) -> bool {
        self.not_before <= at && at <= self.not_after
    }

    /// The size of the RSA modulus, in bits.
    pub fn key_bits(&self) -> usize {
        self.bits
    }

    /// The RSASSA-PKCS1-v1_5 SHA-256 signature of `message` (LCP-5.4-3,
    /// LCP-5.4-4), as many bytes as the modulus. The scheme is deterministic:
    /// the same key and message give the same signature.
    ///
    /// # Errors
    ///
    /// [`SignatureError::SigningFailed`] when the backend fails.
    pub fn sign(&self, message: &[u8]) -> Result<Vec<u8>, SignatureError> {
        let mut signature = vec![0; self.key.public_modulus_len()];
        self.key
            .sign(
                &RSA_PKCS1_SHA256,
                &SystemRandom::new(),
                message,
                &mut signature,
            )
            .map_err(|_| SignatureError::SigningFailed)?;
        Ok(signature)
    }
}

impl fmt::Debug for SigningCredential {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SigningCredential")
            .field("certificate_sha256", &hex::encode(self.fingerprint))
            .field("not_before", &self.not_before)
            .field("not_after", &self.not_after)
            .field("key_bits", &self.bits)
            .field("key", &"<redacted>")
            .finish()
    }
}

/// Verifies an RSASSA-PKCS1-v1_5 SHA-256 `signature` of `message` with the
/// RSA key of a DER certificate (LCP §5.4, LCP-5.4-3, LCP-5.4-4).
///
/// It checks the signature only: neither the certificate's validity nor its
/// path to a root, which licence verification checks (record 0010, What our
/// tools verify).
///
/// # Errors
///
/// [`SignatureError::CertificateUnreadable`], [`SignatureError::NotRsa`] or
/// [`SignatureError::UnsupportedKeySize`] for a certificate that cannot verify,
/// and [`SignatureError::Invalid`] for a signature that does not verify.
pub fn verify_signature(
    certificate_der: &[u8],
    message: &[u8],
    signature: &[u8],
) -> Result<(), SignatureError> {
    let certificate = Certificate::from_der(certificate_der)
        .map_err(|_| SignatureError::CertificateUnreadable)?;
    let public_key = rsa_public_key(certificate.tbs_certificate().subject_public_key_info())?;
    UnparsedPublicKey::new(&RSA_PKCS1_2048_8192_SHA256, public_key.der)
        .verify(message, signature)
        .map_err(|_| SignatureError::Invalid)
}

struct RsaPublicKey<'a> {
    der: &'a [u8],
    bits: usize,
}

enum PublicKeyRefusal {
    Unreadable,
    NotRsa,
    UnsupportedKeySize { bits: usize },
}

impl From<PublicKeyRefusal> for CredentialError {
    fn from(refusal: PublicKeyRefusal) -> Self {
        match refusal {
            PublicKeyRefusal::Unreadable => Self::CertificateUnreadable,
            PublicKeyRefusal::NotRsa => Self::NotRsa,
            PublicKeyRefusal::UnsupportedKeySize { bits } => Self::UnsupportedKeySize { bits },
        }
    }
}

impl From<PublicKeyRefusal> for SignatureError {
    fn from(refusal: PublicKeyRefusal) -> Self {
        match refusal {
            PublicKeyRefusal::Unreadable => Self::CertificateUnreadable,
            PublicKeyRefusal::NotRsa => Self::NotRsa,
            PublicKeyRefusal::UnsupportedKeySize { bits } => Self::UnsupportedKeySize { bits },
        }
    }
}

fn rsa_public_key(spki: &SubjectPublicKeyInfoOwned) -> Result<RsaPublicKey<'_>, PublicKeyRefusal> {
    if spki.algorithm.oid != RSA_ENCRYPTION {
        return Err(PublicKeyRefusal::NotRsa);
    }
    let der = spki
        .subject_public_key
        .as_bytes()
        .ok_or(PublicKeyRefusal::Unreadable)?;
    let bits = RsaParameters::public_modulus_len(der)
        .map_err(|_| PublicKeyRefusal::Unreadable)
        .and_then(|bits| usize::try_from(bits).map_err(|_| PublicKeyRefusal::Unreadable))?;
    if !(MIN_KEY_BITS..=MAX_KEY_BITS).contains(&bits) {
        return Err(PublicKeyRefusal::UnsupportedKeySize { bits });
    }
    Ok(RsaPublicKey { der, bits })
}

fn private_key_pair(private_key: &[u8]) -> Result<KeyPair, CredentialError> {
    match pem_block(private_key) {
        Some(block) => {
            let mut buffer = Zeroizing::new(vec![0; block.len()]);
            let (label, der) = pem::decode(block, &mut buffer)
                .map_err(|_| CredentialError::PrivateKeyUnreadable)?;
            match label {
                PKCS8_LABEL => KeyPair::from_pkcs8(der),
                PKCS1_LABEL => KeyPair::from_der(der),
                ENCRYPTED_PKCS8_LABEL => return Err(CredentialError::EncryptedPrivateKey),
                _ => return Err(CredentialError::PrivateKeyUnreadable),
            }
            .map_err(|_| CredentialError::PrivateKeyUnreadable)
        }
        None => KeyPair::from_pkcs8(private_key)
            .or_else(|_| KeyPair::from_der(private_key))
            .map_err(|_| CredentialError::PrivateKeyUnreadable),
    }
}

fn pem_block(bytes: &[u8]) -> Option<&[u8]> {
    let trimmed = bytes.trim_ascii();
    trimmed.starts_with(PEM_BEGIN).then_some(trimmed)
}

fn to_offset_date_time(time: x509_cert::time::Time) -> Result<OffsetDateTime, CredentialError> {
    i64::try_from(time.to_unix_duration().as_secs())
        .ok()
        .and_then(|seconds| OffsetDateTime::from_unix_timestamp(seconds).ok())
        .ok_or(CredentialError::CertificateUnreadable)
}

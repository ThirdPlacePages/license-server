//! Throwaway RSA certificate chains of the shape LCP §5.2.1 asks for: an X.509
//! v3 provider certificate issued by a root.

use std::fmt;
use std::sync::OnceLock;

use pkcs8::der::{Decode, pem};
use pkcs8::{LineEnding, PrivateKeyInfoRef};
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, DistinguishedName, DnType, IsCa, Issuer,
    KeyPair, KeyUsagePurpose, PKCS_ECDSA_P256_SHA256, PKCS_RSA_SHA256, RsaKeySize,
};
use time::{Duration, OffsetDateTime};

const ROOT_NAME: &str = "lcp-test-support throwaway root";
const PROVIDER_NAME: &str = "lcp-test-support throwaway provider";
const EC_NAME: &str = "lcp-test-support throwaway EC";

/// A generated certificate and its RSA private key, in every encoding a test
/// may need. `Debug` prints no key bytes.
pub struct TestCertificate {
    /// The certificate in DER.
    pub certificate_der: Vec<u8>,
    /// The certificate in PEM, label `CERTIFICATE`.
    pub certificate_pem: String,
    /// The private key as PKCS#8 DER.
    pub private_key_pkcs8_der: Vec<u8>,
    /// The private key as PKCS#8 PEM, label `PRIVATE KEY`.
    pub private_key_pkcs8_pem: String,
    /// The private key as PKCS#1 `RSAPrivateKey` DER.
    pub private_key_pkcs1_der: Vec<u8>,
    /// The private key as PKCS#1 PEM, label `RSA PRIVATE KEY`.
    pub private_key_pkcs1_pem: String,
}

impl fmt::Debug for TestCertificate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("TestCertificate")
            .field("certificate_der_len", &self.certificate_der.len())
            .field("private_key", &"<redacted>")
            .finish_non_exhaustive()
    }
}

/// A self-signed root and the provider certificate it issued.
#[derive(Debug)]
pub struct TestChain {
    /// The root: `CA:TRUE`, path length 0.
    pub root: TestCertificate,
    /// The provider certificate, which signs licences: `CA:FALSE`.
    pub provider: TestCertificate,
}

/// What a test may choose about a chain.
#[derive(Debug, Clone, Copy)]
pub struct ChainOptions {
    /// Start of the provider certificate's validity.
    pub provider_not_before: OffsetDateTime,
    /// End of the provider certificate's validity.
    pub provider_not_after: OffsetDateTime,
}

impl Default for ChainOptions {
    /// Valid from yesterday for a year.
    fn default() -> Self {
        let now = OffsetDateTime::now_utc();
        Self {
            provider_not_before: now - Duration::days(1),
            provider_not_after: now + Duration::days(365),
        }
    }
}

/// A new chain with a provider certificate valid from yesterday for a year.
pub fn chain() -> TestChain {
    chain_with(&ChainOptions::default())
}

/// A new chain with RSA 2048 keys, the provider certificate valid as `options`
/// say. The root is valid from yesterday for ten years.
pub fn chain_with(options: &ChainOptions) -> TestChain {
    let now = OffsetDateTime::now_utc();

    let root_key = rsa_key();
    let mut root_params = params(ROOT_NAME);
    root_params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
    root_params.key_usages = vec![
        KeyUsagePurpose::KeyCertSign,
        KeyUsagePurpose::CrlSign,
        KeyUsagePurpose::DigitalSignature,
    ];
    root_params.not_before = now - Duration::days(1);
    root_params.not_after = now + Duration::days(10 * 365);
    let root = root_params
        .self_signed(&root_key)
        .expect("the root certificate is signed");

    let provider_key = rsa_key();
    let mut provider_params = params(PROVIDER_NAME);
    provider_params.is_ca = IsCa::ExplicitNoCa;
    provider_params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    provider_params.not_before = options.provider_not_before;
    provider_params.not_after = options.provider_not_after;
    let provider = provider_params
        .signed_by(&provider_key, &Issuer::from_params(&root_params, &root_key))
        .expect("the provider certificate is signed");

    TestChain {
        root: test_certificate(&root, &root_key),
        provider: test_certificate(&provider, &provider_key),
    }
}

/// One chain per process, for tests that only need some valid chain, so RSA key
/// generation is paid once.
pub fn shared_chain() -> &'static TestChain {
    static CHAIN: OnceLock<TestChain> = OnceLock::new();
    CHAIN.get_or_init(chain)
}

/// A self-signed ECDSA P-256 certificate in DER, for tests of a key that is not
/// RSA.
pub fn ec_certificate_der() -> Vec<u8> {
    let key =
        KeyPair::generate_for(&PKCS_ECDSA_P256_SHA256).expect("an ECDSA P-256 key is generated");
    params(EC_NAME)
        .self_signed(&key)
        .expect("the EC certificate is signed")
        .der()
        .to_vec()
}

fn rsa_key() -> KeyPair {
    KeyPair::generate_rsa_for(&PKCS_RSA_SHA256, RsaKeySize::_2048)
        .expect("an RSA 2048 key is generated")
}

fn params(common_name: &str) -> CertificateParams {
    let mut params =
        CertificateParams::new(Vec::<String>::new()).expect("parameters without names are valid");
    params.distinguished_name = DistinguishedName::new();
    params
        .distinguished_name
        .push(DnType::CommonName, common_name);
    params
}

fn test_certificate(certificate: &Certificate, key: &KeyPair) -> TestCertificate {
    let pkcs8 = key.serialize_der();
    let pkcs1 = PrivateKeyInfoRef::from_der(&pkcs8)
        .expect("rcgen writes PKCS#8")
        .private_key
        .as_bytes()
        .to_vec();
    let pkcs1_pem = pem::encode_string("RSA PRIVATE KEY", LineEnding::LF, &pkcs1)
        .expect("the key encodes as PEM");
    TestCertificate {
        certificate_der: certificate.der().to_vec(),
        certificate_pem: certificate.pem(),
        private_key_pkcs8_der: pkcs8,
        private_key_pkcs8_pem: key.serialize_pem(),
        private_key_pkcs1_der: pkcs1,
        private_key_pkcs1_pem: pkcs1_pem,
    }
}

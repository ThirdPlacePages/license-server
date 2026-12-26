//! Throwaway RSA certificate chains of the shape LCP §5.2.1 asks for: an X.509
//! v3 provider certificate issued by a root, optionally through an
//! intermediate, and CRLs signed at test time.

use std::fmt;
use std::sync::OnceLock;

use pkcs8::der::{Decode, pem};
use pkcs8::{LineEnding, PrivateKeyInfoRef};
use rcgen::{
    BasicConstraints, Certificate, CertificateParams, CertificateRevocationListParams,
    DistinguishedName, DnType, ExtendedKeyUsagePurpose, IsCa, Issuer, KeyIdMethod, KeyPair,
    KeyUsagePurpose, PKCS_ECDSA_P256_SHA256, PKCS_RSA_SHA256, RevocationReason, RevokedCertParams,
    RsaKeySize, SerialNumber,
};
use time::{Duration, OffsetDateTime};

const ROOT_NAME: &str = "lcp-test-support throwaway root";
const PROVIDER_NAME: &str = "lcp-test-support throwaway provider";
const EC_NAME: &str = "lcp-test-support throwaway EC";
const INTERMEDIATE_NAME: &str = "lcp-test-support throwaway intermediate";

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

/// What a test may choose about an [`ExtendedChain`].
#[derive(Debug, Clone)]
pub struct ExtendedChainOptions {
    /// The provider certificate's validity.
    pub validity: ChainOptions,
    /// Whether an intermediate stands between the root and the provider.
    pub intermediate: bool,
    /// Whether the provider carries the extended key usage TLS Web Server
    /// Authentication, as EDRLab's test provider certificate does.
    pub server_auth: bool,
    /// Whether the intermediate's key usage leaves out CRL signing.
    pub intermediate_without_crl_sign: bool,
}

impl Default for ExtendedChainOptions {
    /// The default validity, no intermediate, no extended key usage, and an
    /// intermediate, when asked for, that may sign CRLs.
    fn default() -> Self {
        Self {
            validity: ChainOptions::default(),
            intermediate: false,
            server_auth: false,
            intermediate_without_crl_sign: false,
        }
    }
}

/// A root, an optional intermediate and the provider certificate at the end of
/// the chain.
#[derive(Debug)]
pub struct ExtendedChain {
    /// The root: `CA:TRUE`, path length 1 with an intermediate, else 0.
    pub root: TestCertificate,
    /// The intermediate, issued by the root: `CA:TRUE`, path length 0.
    pub intermediate: Option<TestCertificate>,
    /// The provider certificate, issued by the intermediate when there is one,
    /// else by the root: `CA:FALSE`.
    pub provider: TestCertificate,
}

/// A new chain with RSA 2048 keys, of the shape `options` say. The root is
/// valid from yesterday for ten years, an intermediate from yesterday for five.
pub fn extended_chain(options: &ExtendedChainOptions) -> ExtendedChain {
    let now = OffsetDateTime::now_utc();

    let root_key = rsa_key();
    let mut root_params = params(ROOT_NAME);
    root_params.is_ca = IsCa::Ca(BasicConstraints::Constrained(u8::from(
        options.intermediate,
    )));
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
    let root_issuer = Issuer::from_params(&root_params, &root_key);

    let intermediate = options.intermediate.then(|| {
        let key = rsa_key();
        let mut intermediate_params = params(INTERMEDIATE_NAME);
        intermediate_params.is_ca = IsCa::Ca(BasicConstraints::Constrained(0));
        intermediate_params.key_usages = vec![KeyUsagePurpose::KeyCertSign];
        if !options.intermediate_without_crl_sign {
            intermediate_params
                .key_usages
                .push(KeyUsagePurpose::CrlSign);
        }
        intermediate_params.not_before = now - Duration::days(1);
        intermediate_params.not_after = now + Duration::days(5 * 365);
        let certificate = intermediate_params
            .signed_by(&key, &root_issuer)
            .expect("the intermediate certificate is signed");
        (intermediate_params, key, certificate)
    });

    let provider_key = rsa_key();
    let mut provider_params = params(PROVIDER_NAME);
    provider_params.is_ca = IsCa::ExplicitNoCa;
    provider_params.key_usages = vec![KeyUsagePurpose::DigitalSignature];
    if options.server_auth {
        provider_params.extended_key_usages = vec![ExtendedKeyUsagePurpose::ServerAuth];
    }
    provider_params.not_before = options.validity.provider_not_before;
    provider_params.not_after = options.validity.provider_not_after;
    let provider = match &intermediate {
        Some((intermediate_params, key, _)) => provider_params.signed_by(
            &provider_key,
            &Issuer::from_params(intermediate_params, key),
        ),
        None => provider_params.signed_by(&provider_key, &root_issuer),
    }
    .expect("the provider certificate is signed");

    ExtendedChain {
        root: test_certificate(&root, &root_key),
        intermediate: intermediate
            .map(|(_, key, certificate)| test_certificate(&certificate, &key)),
        provider: test_certificate(&provider, &provider_key),
    }
}

/// The dates of a CRL built by [`crl`].
#[derive(Debug, Clone, Copy)]
pub struct CrlOptions {
    /// The CRL's `thisUpdate`, also the revocation time of its entries.
    pub this_update: OffsetDateTime,
    /// The CRL's `nextUpdate`.
    pub next_update: OffsetDateTime,
}

impl Default for CrlOptions {
    /// Issued an hour ago, next update in seven days.
    fn default() -> Self {
        let now = OffsetDateTime::now_utc();
        Self {
            this_update: now - Duration::hours(1),
            next_update: now + Duration::days(7),
        }
    }
}

/// The DER of a version 2 CRL signed by `issuer`, number 1, listing the serials
/// of `revoked` with the reason key compromise. It is signed even when the
/// issuer's key usage leaves out CRL signing.
pub fn crl(
    issuer: &TestCertificate,
    revoked: &[&TestCertificate],
    options: &CrlOptions,
) -> Vec<u8> {
    let key = || {
        KeyPair::try_from(issuer.private_key_pkcs8_der.as_slice())
            .expect("the issuer's key is read")
    };
    let mut signer = Issuer::from_ca_cert_der(&issuer.certificate_der.as_slice().into(), key())
        .expect("the issuer's certificate is read");
    if !signer.key_usages().contains(&KeyUsagePurpose::CrlSign) {
        signer = Issuer::new(params(&common_name(&issuer.certificate_der)), key());
    }
    let revoked_certs = revoked
        .iter()
        .map(|certificate| RevokedCertParams {
            serial_number: serial_number(&certificate.certificate_der),
            revocation_time: options.this_update,
            reason_code: Some(RevocationReason::KeyCompromise),
            invalidity_date: None,
        })
        .collect();
    CertificateRevocationListParams {
        this_update: options.this_update,
        next_update: options.next_update,
        crl_number: SerialNumber::from(1u64),
        issuing_distribution_point: None,
        revoked_certs,
        key_identifier_method: KeyIdMethod::Sha256,
    }
    .signed_by(&signer)
    .expect("the CRL is signed")
    .der()
    .to_vec()
}

fn parsed(certificate_der: &[u8]) -> x509_cert::Certificate {
    x509_cert::Certificate::from_der(certificate_der).expect("a generated certificate is read")
}

fn serial_number(certificate_der: &[u8]) -> SerialNumber {
    SerialNumber::from_slice(
        parsed(certificate_der)
            .tbs_certificate()
            .serial_number()
            .as_bytes(),
    )
}

fn common_name(certificate_der: &[u8]) -> String {
    parsed(certificate_der)
        .tbs_certificate()
        .subject()
        .common_name()
        .expect("the common name is a string")
        .expect("a generated certificate has a common name")
        .value()
        .into_owned()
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

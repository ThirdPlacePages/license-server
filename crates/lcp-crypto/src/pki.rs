//! Certificate checks of the Provider Certificate: its validity, its path to
//! the roots the caller gives, and its revocation against the CRLs the caller
//! gives.
//!
//! The Provider Certificate is an X.509 v3 certificate issued by the License
//! Authority, valid at `issued` and not revoked (LCP §5.2.1, LCP-5.2.1-1,
//! LCP-5.2.1-5, LCP-5.2.1-6). A reading system checks its signature with the
//! root, that it was not revoked "as defined in X509" and that it was not
//! expired when the licence was last updated (LCP §5.5.1, LCP-5.5.1-1,
//! LCP-5.5.1-3, LCP-5.5.1-4). What our tools verify, and at which times, is
//! record 0010, What our tools verify, and record 0019; the backend is
//! `rustls-webpki` with `aws-lc-rs` for paths and CRLs and `x509-cert` for
//! parsing (record 0012, Backend).
//!
//! Each check has its own typed result. Nothing here fetches anything from the
//! network, and no error or `Debug` output holds certificate or CRL bytes.

use std::fmt;
use std::time::Duration;

use rustls_pki_types::{CertificateDer, SignatureVerificationAlgorithm, TrustAnchor, UnixTime};
use time::OffsetDateTime;
use webpki::{
    CertRevocationList, EndEntityCert, ExpirationPolicy, ExtendedKeyUsageValidator,
    KeyPurposeIdIter, OwnedCertRevocationList, RevocationCheckDepth, RevocationOptions,
    RevocationOptionsBuilder, UnknownStatusPolicy,
};
use x509_cert::Certificate;
use x509_cert::crl::CertificateList;
use x509_cert::der::{Decode, pem};
use x509_cert::name::Name;

use crate::signing;

const PEM_BEGIN: &[u8] = b"-----BEGIN";
const CRL_LABEL: &str = "X509 CRL";

const SIGNATURE_ALGORITHMS: &[&dyn SignatureVerificationAlgorithm] = &[
    webpki::aws_lc_rs::RSA_PKCS1_2048_8192_SHA256,
    webpki::aws_lc_rs::RSA_PKCS1_2048_8192_SHA384,
    webpki::aws_lc_rs::RSA_PKCS1_2048_8192_SHA512,
    webpki::aws_lc_rs::RSA_PKCS1_2048_8192_SHA256_ABSENT_PARAMS,
    webpki::aws_lc_rs::RSA_PKCS1_2048_8192_SHA384_ABSENT_PARAMS,
    webpki::aws_lc_rs::RSA_PKCS1_2048_8192_SHA512_ABSENT_PARAMS,
    webpki::aws_lc_rs::RSA_PKCS1_3072_8192_SHA384,
    webpki::aws_lc_rs::RSA_PSS_2048_8192_SHA256_LEGACY_KEY,
    webpki::aws_lc_rs::RSA_PSS_2048_8192_SHA384_LEGACY_KEY,
    webpki::aws_lc_rs::RSA_PSS_2048_8192_SHA512_LEGACY_KEY,
    webpki::aws_lc_rs::ECDSA_P256_SHA256,
    webpki::aws_lc_rs::ECDSA_P256_SHA384,
    webpki::aws_lc_rs::ECDSA_P256_SHA512,
    webpki::aws_lc_rs::ECDSA_P384_SHA256,
    webpki::aws_lc_rs::ECDSA_P384_SHA384,
    webpki::aws_lc_rs::ECDSA_P384_SHA512,
    webpki::aws_lc_rs::ECDSA_P521_SHA256,
    webpki::aws_lc_rs::ECDSA_P521_SHA384,
    webpki::aws_lc_rs::ECDSA_P521_SHA512,
    webpki::aws_lc_rs::ED25519,
];

/// The validity period of a certificate, `notBefore` to `notAfter`, both
/// inclusive (RFC 5280 §4.1.2.5).
///
/// [`certificate_validity`] never returns an inverted period. The fields are
/// public, so a value built elsewhere may have `not_before` after `not_after`:
/// [`Self::contains`] is then false for every time and [`Self::clamp`] returns
/// `not_after` for every time.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Validity {
    /// The certificate's `notBefore`.
    pub not_before: OffsetDateTime,
    /// The certificate's `notAfter`.
    pub not_after: OffsetDateTime,
}

impl Validity {
    /// Whether `at` is within the period, both bounds inclusive.
    pub fn contains(&self, at: OffsetDateTime) -> bool {
        self.not_before <= at && at <= self.not_after
    }

    /// `at` moved into the period: `not_before` if it is earlier, `not_after`
    /// if it is later, else `at` itself.
    pub fn clamp(&self, at: OffsetDateTime) -> OffsetDateTime {
        at.max(self.not_before).min(self.not_after)
    }
}

/// Why certificate or CRL input was refused. No variant holds input bytes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PkiError {
    /// The certificate is not a readable X.509 certificate, or a date of its
    /// validity cannot be represented.
    #[error("the certificate is not a readable X.509 certificate")]
    CertificateUnreadable,
    /// The certificate's `notBefore` is after its `notAfter`.
    #[error("the certificate's notBefore is after its notAfter")]
    InvertedValidity,
    /// No root was given.
    #[error("no root certificate was given")]
    NoRoot,
    /// A root is not a usable certificate in PEM or DER.
    #[error("root certificate {index} is not a usable certificate in PEM or DER")]
    RootUnreadable {
        /// The position of the root among those given, from 0.
        index: usize,
    },
    /// An intermediate is not a readable certificate in PEM or DER.
    #[error("intermediate certificate {index} is not a readable certificate in PEM or DER")]
    IntermediateUnreadable {
        /// The position of the intermediate among those given, from 0.
        index: usize,
    },
    /// A CRL is not a supported CRL in PEM or DER.
    #[error("CRL {index} is not a supported certificate revocation list in PEM or DER")]
    CrlUnreadable {
        /// The position of the CRL among those given, from 0.
        index: usize,
    },
    /// A CRL has the same issuer as an earlier one.
    #[error("CRL {index} has the same issuer as an earlier CRL")]
    DuplicateCrlIssuer {
        /// The position of the later CRL among those given, from 0.
        index: usize,
    },
}

/// Why the path from a certificate to the roots did not verify.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum PathError {
    /// The certificate, or one of the path, is not readable.
    #[error("a certificate of the path is not readable")]
    Unreadable,
    /// The certificate is not X.509 version 3 (LCP-5.2.1-1).
    #[error("the certificate is not X.509 version 3")]
    NotVersion3,
    /// No path leads from the certificate to a root given.
    #[error("the certificate's issuer is not a root or intermediate given")]
    UnknownIssuer,
    /// A signature of the path does not verify.
    #[error("a signature of the certificate path is invalid")]
    BadSignature,
    /// A signature of the path uses an algorithm that is not supported.
    #[error("a signature of the certificate path uses an unsupported algorithm")]
    UnsupportedAlgorithm,
    /// A certificate of the path is not yet valid at the time checked.
    #[error("a certificate of the path is not yet valid")]
    NotYetValid,
    /// A certificate of the path has expired at the time checked.
    #[error("a certificate of the path has expired")]
    Expired,
    /// The certificate is a CA certificate.
    #[error("the certificate is a CA certificate")]
    CaAsEndEntity,
    /// The path breaks a constraint: basic constraints, path length, depth or
    /// extensions.
    #[error("the certificate path breaks a constraint")]
    InvalidChain,
    /// The time cannot be checked: it is before 1970.
    #[error("the time is out of range")]
    TimeOutOfRange,
    /// The path was refused for another reason.
    #[error("the certificate path was refused")]
    Rejected,
}

/// The revocation status of a certificate against the CRLs given (record
/// 0019).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum RevocationStatus {
    /// Covered by a list given, not on it, and no certificate of the path is
    /// on a list given; the provider's list is fresh.
    NotRevoked,
    /// The certificate is on its issuer's list.
    Revoked,
    /// An intermediate of the path is on a list given.
    IssuerRevoked,
    /// No list given covers the certificate.
    NotCovered,
    /// The provider's list has a `nextUpdate` at or before the time of the
    /// check.
    ListExpired,
    /// A list given does not verify: its signature, its algorithm, or its
    /// issuer's right to sign CRLs.
    ListUnusable,
}

/// The validity of a DER certificate.
///
/// # Errors
///
/// [`PkiError::CertificateUnreadable`] when the certificate does not parse or a
/// date cannot be represented (before 1970), and [`PkiError::InvertedValidity`]
/// when `notBefore` is after `notAfter`.
pub fn certificate_validity(certificate_der: &[u8]) -> Result<Validity, PkiError> {
    let certificate =
        Certificate::from_der(certificate_der).map_err(|_| PkiError::CertificateUnreadable)?;
    let validity = certificate.tbs_certificate().validity();
    let not_before =
        offset_date_time(validity.not_before).ok_or(PkiError::CertificateUnreadable)?;
    let not_after = offset_date_time(validity.not_after).ok_or(PkiError::CertificateUnreadable)?;
    if not_before > not_after {
        return Err(PkiError::InvertedValidity);
    }
    Ok(Validity {
        not_before,
        not_after,
    })
}

struct Crl {
    list: CertRevocationList<'static>,
    issuer: Name,
    next_update: Option<OffsetDateTime>,
}

/// The roots, intermediates and CRLs a caller trusts, against which Provider
/// Certificates are checked (record 0019).
///
/// The roots' own dates are not checked: a trust anchor carries no validity
/// period (RFC 5280 §6.1), which is also `webpki`'s behaviour. Any extended key
/// usage is accepted and none is required. `Debug` prints the number of roots,
/// intermediates and CRLs only.
pub struct CertificateCheck {
    anchors: Vec<TrustAnchor<'static>>,
    intermediates: Vec<CertificateDer<'static>>,
    crls: Vec<Crl>,
}

impl CertificateCheck {
    /// Loads the roots, intermediates and CRLs.
    ///
    /// Each certificate is PEM (label `CERTIFICATE`) or DER, as
    /// [`signing::certificate_der`] reads it; each CRL is PEM (label
    /// `X509 CRL`) or DER. A CRL `webpki` does not support (not version 2, no
    /// `nextUpdate`, delta, indirect, an unsupported issuing distribution point
    /// or reason) is refused here. At most one CRL per issuer is accepted, so
    /// that no list can hide another.
    ///
    /// # Errors
    ///
    /// [`PkiError::NoRoot`] when `roots` is empty; the indexed variant of the
    /// first input that is refused; [`PkiError::DuplicateCrlIssuer`] for the
    /// later of two CRLs with the same issuer.
    pub fn new(roots: &[&[u8]], intermediates: &[&[u8]], crls: &[&[u8]]) -> Result<Self, PkiError> {
        if roots.is_empty() {
            return Err(PkiError::NoRoot);
        }
        let anchors = roots
            .iter()
            .enumerate()
            .map(|(index, root)| trust_anchor(root).ok_or(PkiError::RootUnreadable { index }))
            .collect::<Result<Vec<_>, _>>()?;
        let intermediates = intermediates
            .iter()
            .enumerate()
            .map(|(index, intermediate)| {
                signing::certificate_der(intermediate)
                    .map(CertificateDer::from)
                    .map_err(|_| PkiError::IntermediateUnreadable { index })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let mut loaded: Vec<Crl> = Vec::with_capacity(crls.len());
        for (index, crl) in crls.iter().enumerate() {
            let crl = read_crl(crl).ok_or(PkiError::CrlUnreadable { index })?;
            if loaded.iter().any(|earlier| earlier.issuer == crl.issuer) {
                return Err(PkiError::DuplicateCrlIssuer { index });
            }
            loaded.push(crl);
        }
        Ok(Self {
            anchors,
            intermediates,
            crls: loaded,
        })
    }

    /// Whether any CRL was given.
    pub fn has_crls(&self) -> bool {
        !self.crls.is_empty()
    }

    /// Checks the path from a DER certificate to a root given, through the
    /// intermediates given, with every certificate of the path valid at `at`.
    ///
    /// # Errors
    ///
    /// The [`PathError`] that says why the path does not verify.
    pub fn verify_path(&self, end_entity_der: &[u8], at: OffsetDateTime) -> Result<(), PathError> {
        let time = unix_time(at)?;
        self.verify(end_entity_der, time, None).map_err(path_error)
    }

    /// The revocation status of a DER certificate against the CRLs given.
    ///
    /// The path is built at `path_time`, as [`Self::verify_path`] does, and
    /// every list's freshness is judged at `now`: the path runs at a past time
    /// (the licence's signing time), while a list is current or not when the
    /// check is made (record 0019). Lists are therefore used whatever their
    /// dates (`webpki`'s `ExpirationPolicy::Ignore`), and the provider's list
    /// is then compared with `now` on its own.
    ///
    /// The provider certificate must be covered by a list given
    /// ([`RevocationStatus::NotCovered`] otherwise). Every certificate of the
    /// path is then checked against any list given; a missing list for an
    /// intermediate is not a failure (RFC 5280 §6.1.3 (a)(3); record 0019). A
    /// revoked entry wins over an expired list: [`RevocationStatus::Revoked`]
    /// and [`RevocationStatus::IssuerRevoked`] are reported whatever the
    /// lists' dates. With no CRL given, the result for a path that verifies is
    /// [`RevocationStatus::NotCovered`].
    ///
    /// # Errors
    ///
    /// The [`PathError`] of the path when it does not verify: revocation is
    /// not checked then.
    pub fn check_revocation(
        &self,
        end_entity_der: &[u8],
        path_time: OffsetDateTime,
        now: OffsetDateTime,
    ) -> Result<RevocationStatus, PathError> {
        let crl_refs: Vec<&CertRevocationList<'static>> =
            self.crls.iter().map(|crl| &crl.list).collect();
        let Ok(builder) = RevocationOptionsBuilder::new(&crl_refs) else {
            self.verify_path(end_entity_der, path_time)?;
            return Ok(RevocationStatus::NotCovered);
        };
        let builder = builder.with_expiration_policy(ExpirationPolicy::Ignore);
        let time = unix_time(path_time)?;

        let provider = builder
            .with_depth(RevocationCheckDepth::EndEntity)
            .with_status_policy(UnknownStatusPolicy::Deny)
            .build();
        match self.verify(end_entity_der, time, Some(provider)) {
            Ok(()) => {}
            Err(webpki::Error::CertRevoked) => return Ok(RevocationStatus::Revoked),
            Err(webpki::Error::UnknownRevocationStatus) => {
                return Ok(RevocationStatus::NotCovered);
            }
            Err(error) if is_list_error(&error) => return Ok(RevocationStatus::ListUnusable),
            Err(error) => return Err(path_error(error)),
        }

        let chain = builder
            .with_depth(RevocationCheckDepth::Chain)
            .with_status_policy(UnknownStatusPolicy::Allow)
            .build();
        match self.verify(end_entity_der, time, Some(chain)) {
            Ok(()) => {}
            Err(webpki::Error::CertRevoked) => return Ok(RevocationStatus::IssuerRevoked),
            Err(error) if is_list_error(&error) => return Ok(RevocationStatus::ListUnusable),
            Err(error) => return Err(path_error(error)),
        }

        let certificate =
            Certificate::from_der(end_entity_der).map_err(|_| PathError::Unreadable)?;
        let issuer = certificate.tbs_certificate().issuer();
        let Some(crl) = self.crls.iter().find(|crl| &crl.issuer == issuer) else {
            return Ok(RevocationStatus::NotCovered);
        };
        match crl.next_update {
            Some(next_update) if now >= next_update => Ok(RevocationStatus::ListExpired),
            _ => Ok(RevocationStatus::NotRevoked),
        }
    }

    fn verify(
        &self,
        end_entity_der: &[u8],
        time: UnixTime,
        revocation: Option<RevocationOptions<'_>>,
    ) -> Result<(), webpki::Error> {
        let der = CertificateDer::from(end_entity_der);
        let end_entity = EndEntityCert::try_from(&der)?;
        end_entity.verify_for_usage(
            SIGNATURE_ALGORITHMS,
            &self.anchors,
            &self.intermediates,
            time,
            AnyExtendedKeyUsage,
            revocation,
            None,
        )?;
        Ok(())
    }
}

impl fmt::Debug for CertificateCheck {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CertificateCheck")
            .field("roots", &self.anchors.len())
            .field("intermediates", &self.intermediates.len())
            .field("crls", &self.crls.len())
            .finish()
    }
}

struct AnyExtendedKeyUsage;

impl ExtendedKeyUsageValidator for AnyExtendedKeyUsage {
    fn validate(&self, iter: KeyPurposeIdIter<'_, '_>) -> Result<(), webpki::Error> {
        for purpose in iter {
            purpose?;
        }
        Ok(())
    }
}

fn trust_anchor(root: &[u8]) -> Option<TrustAnchor<'static>> {
    let der = CertificateDer::from(signing::certificate_der(root).ok()?);
    webpki::anchor_from_trusted_cert(&der)
        .ok()
        .map(|anchor| anchor.to_owned())
}

fn read_crl(crl: &[u8]) -> Option<Crl> {
    let trimmed = crl.trim_ascii();
    let der = if trimmed.starts_with(PEM_BEGIN) {
        let (label, der) = pem::decode_vec(trimmed).ok()?;
        if label != CRL_LABEL {
            return None;
        }
        der
    } else {
        crl.to_vec()
    };
    let parsed = <CertificateList>::from_der(&der).ok()?;
    let next_update = match parsed.tbs_cert_list.next_update {
        Some(next_update) => Some(offset_date_time(next_update)?),
        None => None,
    };
    let list = OwnedCertRevocationList::from_der(&der).ok()?;
    Some(Crl {
        list: CertRevocationList::from(list),
        issuer: parsed.tbs_cert_list.issuer,
        next_update,
    })
}

fn is_list_error(error: &webpki::Error) -> bool {
    matches!(
        error,
        webpki::Error::InvalidCrlSignatureForPublicKey
            | webpki::Error::IssuerNotCrlSigner
            | webpki::Error::UnsupportedCrlSignatureAlgorithmContext(_)
            | webpki::Error::UnsupportedCrlSignatureAlgorithmForPublicKeyContext(_)
    )
}

fn path_error(error: webpki::Error) -> PathError {
    match error {
        webpki::Error::BadDer
        | webpki::Error::BadDerTime
        | webpki::Error::TrailingData(_)
        | webpki::Error::InvalidSerialNumber
        | webpki::Error::EmptyEkuExtension => PathError::Unreadable,
        webpki::Error::UnsupportedCertVersion => PathError::NotVersion3,
        webpki::Error::UnknownIssuer => PathError::UnknownIssuer,
        webpki::Error::InvalidSignatureForPublicKey => PathError::BadSignature,
        webpki::Error::UnsupportedSignatureAlgorithmContext(_)
        | webpki::Error::UnsupportedSignatureAlgorithmForPublicKeyContext(_)
        | webpki::Error::SignatureAlgorithmMismatch => PathError::UnsupportedAlgorithm,
        webpki::Error::CertNotValidYet { .. } => PathError::NotYetValid,
        webpki::Error::CertExpired { .. } => PathError::Expired,
        webpki::Error::CaUsedAsEndEntity => PathError::CaAsEndEntity,
        webpki::Error::EndEntityUsedAsCa
        | webpki::Error::PathLenConstraintViolated
        | webpki::Error::MaximumPathDepthExceeded
        | webpki::Error::UnsupportedCriticalExtension
        | webpki::Error::ExtensionValueInvalid
        | webpki::Error::MalformedExtensions => PathError::InvalidChain,
        _ => PathError::Rejected,
    }
}

fn unix_time(at: OffsetDateTime) -> Result<UnixTime, PathError> {
    u64::try_from(at.unix_timestamp())
        .map(|seconds| UnixTime::since_unix_epoch(Duration::from_secs(seconds)))
        .map_err(|_| PathError::TimeOutOfRange)
}

fn offset_date_time(time: x509_cert::time::Time) -> Option<OffsetDateTime> {
    i64::try_from(time.to_unix_duration().as_secs())
        .ok()
        .and_then(|seconds| OffsetDateTime::from_unix_timestamp(seconds).ok())
}

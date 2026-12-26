//! Verifying a License Document from any server.
//!
//! [`verify_license`] checks what record 0010, What our tools verify, lists,
//! at the times and with the outcomes of record 0019, and reports each result
//! separately in a [`VerificationReport`]: the document as record 0017 reads
//! it, the signature over either canonical form (LCP §5.5.2), the certificate
//! path to the caller's roots (LCP-5.5.1-1), the certificate dates at the
//! signing time (LCP-5.5.1-4) and at `issued` (LCP-5.2.1-5), revocation when
//! CRLs are given (LCP-5.5.1-2, LCP-5.5.1-3), the rights dates (LCP-7.5-1) and
//! the key check when a User Key is given (LCP-3.4-11).
//!
//! The checks run whatever the others found, so that a report names every
//! failure at once, with two exceptions: a refused document stops all the
//! others, and revocation is not run when the path does not verify (record
//! 0019). A licence is valid only when [`VerificationReport::is_valid`] says so.

use std::fmt;

use lcp_crypto::license_values::verify_key_check;
use lcp_crypto::pki::{
    CertificateCheck, PathError, PkiError, RevocationStatus, Validity, certificate_validity,
};
use lcp_crypto::profile::{Profiles, RSA_SHA256_URI};
use lcp_crypto::secret::UserKey;
use lcp_crypto::signing::{SignatureError, verify_signature};
use lcp_protocol::canonical::CanonicalForm;
use lcp_protocol::json::Limits;
use lcp_protocol::license::{LicenseDocument, parse_license};
use lcp_protocol::violation::{ProtocolError, Violations};
use time::OffsetDateTime;

/// What [`verify_license`] checks against.
///
/// `Debug` shows `at`, whether `certificates` and `user_key` are given, the
/// URIs of the profiles and the limits; never a key.
pub struct VerifyOptions<'a> {
    /// The verification time: the rights and the CRLs' freshness are judged
    /// at it.
    pub at: OffsetDateTime,
    /// The roots, intermediates and CRLs the caller trusts. Without them the
    /// path is not checked and the licence is never valid.
    pub certificates: Option<&'a CertificateCheck>,
    /// The User Key, for the key check. Without it the key check is not run.
    pub user_key: Option<&'a UserKey>,
    /// The profiles whose User Key derivation the key check may use.
    pub profiles: &'a Profiles,
    /// The bounds on the JSON read.
    pub limits: Limits,
}

impl fmt::Debug for VerifyOptions<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("VerifyOptions")
            .field("at", &self.at)
            .field("certificates", &self.certificates.is_some())
            .field("user_key", &self.user_key.is_some())
            .field("profiles", &self.profiles.uris().collect::<Vec<_>>())
            .field("limits", &self.limits)
            .finish()
    }
}

/// The document as `lcp_protocol::license::parse_license` reads it (record
/// 0017): the schema check of record 0010.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DocumentCheck {
    /// Read; the warnings are the breaches record 0017 keeps.
    Read {
        /// The breaches that did not refuse the document.
        warnings: Violations,
    },
    /// Refused: no other check ran.
    Refused(ProtocolError),
}

/// Why the certificate in the licence cannot verify a signature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CertificateProblem {
    /// Not a readable DER X.509 certificate.
    Unreadable,
    /// Its public key is not RSA.
    NotRsa,
    /// Its RSA key is outside 2048 to 8192 bits.
    UnsupportedKeySize {
        /// The size of the modulus, in bits.
        bits: usize,
    },
    /// Another failure of the backend.
    Other,
}

/// The licence's signature (LCP §5.5.2; record 0010, Canonical form).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum SignatureCheck {
    /// Valid over the canonical form named; the specification's is tried
    /// first.
    Valid(CanonicalForm),
    /// Valid over neither canonical form.
    Invalid,
    /// `signature/algorithm` is not RSA-SHA256 (LCP-6.3-5).
    UnsupportedAlgorithm,
    /// The certificate cannot verify a signature.
    CertificateUnusable(CertificateProblem),
    /// The document holds a number that is not an integer (record 0010).
    NoCanonicalForm,
    /// Not run: the document was refused.
    NotRun,
}

/// The certificate path from the licence's certificate to a root given, at
/// the signing time moved into the certificate's validity (record 0019).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum PathCheck {
    /// The path verifies.
    Valid,
    /// The path does not verify, or the certificate's dates cannot be read.
    Invalid(PathError),
    /// No root was given.
    NotChecked,
    /// Not run: the document was refused.
    NotRun,
}

/// The licence's certificate's dates at one time, both bounds inclusive.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum DateCheck {
    /// Within the certificate's validity.
    Valid,
    /// Before its `notBefore`.
    NotYetValid,
    /// After its `notAfter`.
    Expired,
    /// The certificate or its dates cannot be read.
    CertificateUnreadable,
    /// Its `notBefore` is after its `notAfter`.
    InvertedValidity,
    /// Not run: the document was refused.
    NotRun,
}

/// The revocation of the licence's certificate against the CRLs given.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RevocationCheck {
    /// Checked, with the status record 0019 defines.
    Checked(RevocationStatus),
    /// No root or no CRL was given.
    NotChecked,
    /// Not run: the document was refused or the path did not verify.
    NotRun,
}

/// The rights dates at the verification time, both bounds inclusive
/// (LCP-7.5-1).
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum RightsCheck {
    /// The licence has neither `start` nor `end`.
    Unconstrained,
    /// Within `start` and `end`.
    Within,
    /// Before `start`.
    NotStarted,
    /// After `end`.
    Ended,
    /// Not run: the document was refused.
    NotRun,
}

/// The key check with the User Key given (LCP-3.4-11). A failure says
/// nothing more than that it failed.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum KeyCheck {
    /// The User Key opens `key_check` to the licence id.
    Valid,
    /// It does not.
    Invalid,
    /// The licence's profile is not among those given.
    UnknownProfile,
    /// No User Key was given.
    NotChecked,
    /// Not run: the document was refused.
    NotRun,
}

/// The result of each check of [`verify_license`].
///
/// It holds no value of the licence: no id, key, user value, certificate or
/// signature. Violation paths name members of the input, never their values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationReport {
    /// The document and its schema.
    pub document: DocumentCheck,
    /// The signature.
    pub signature: SignatureCheck,
    /// The certificate path to a root given.
    pub certificate_path: PathCheck,
    /// The certificate's dates at `updated`, else `issued` (LCP-5.5.1-4).
    pub certificate_at_signing: DateCheck,
    /// The certificate's dates at `issued` (LCP-5.2.1-5).
    pub certificate_at_issue: DateCheck,
    /// Revocation against the CRLs given.
    pub revocation: RevocationCheck,
    /// The rights dates at the verification time.
    pub rights: RightsCheck,
    /// The key check.
    pub key_check: KeyCheck,
}

impl VerificationReport {
    /// Whether every check passes, by the table of record 0019.
    ///
    /// A path not checked fails, so a verifier given no root never reports a
    /// licence valid. Revocation not checked passes, as it is only reported
    /// when no CRL was given, and so does a key check not run for want of a
    /// User Key. A licence whose certificate is valid at `updated` but not at
    /// `issued`, as step 2 of record 0010 signs it, fails the check at
    /// `issued` (LCP-5.2.1-5) and so is not valid.
    pub fn is_valid(&self) -> bool {
        let document = match self.document {
            DocumentCheck::Read { .. } => true,
            DocumentCheck::Refused(_) => false,
        };
        let signature = match self.signature {
            SignatureCheck::Valid(_) => true,
            SignatureCheck::Invalid
            | SignatureCheck::UnsupportedAlgorithm
            | SignatureCheck::CertificateUnusable(_)
            | SignatureCheck::NoCanonicalForm
            | SignatureCheck::NotRun => false,
        };
        let path = match self.certificate_path {
            PathCheck::Valid => true,
            PathCheck::Invalid(_) | PathCheck::NotChecked | PathCheck::NotRun => false,
        };
        let revocation = match self.revocation {
            RevocationCheck::Checked(RevocationStatus::NotRevoked)
            | RevocationCheck::NotChecked => true,
            RevocationCheck::Checked(_) | RevocationCheck::NotRun => false,
        };
        let rights = match self.rights {
            RightsCheck::Unconstrained | RightsCheck::Within => true,
            RightsCheck::NotStarted | RightsCheck::Ended | RightsCheck::NotRun => false,
        };
        let key_check = match self.key_check {
            KeyCheck::Valid | KeyCheck::NotChecked => true,
            KeyCheck::Invalid | KeyCheck::UnknownProfile | KeyCheck::NotRun => false,
        };
        document
            && signature
            && path
            && date_passes(&self.certificate_at_signing)
            && date_passes(&self.certificate_at_issue)
            && revocation
            && rights
            && key_check
    }
}

fn date_passes(check: &DateCheck) -> bool {
    match check {
        DateCheck::Valid => true,
        DateCheck::NotYetValid
        | DateCheck::Expired
        | DateCheck::CertificateUnreadable
        | DateCheck::InvertedValidity
        | DateCheck::NotRun => false,
    }
}

/// Verifies a License Document from any server.
///
/// The document is read first; if it is refused, every other check is not
/// run. Otherwise the signature, the certificate's dates and path,
/// revocation, the rights and the key check run, whatever the others found,
/// except that revocation is not run when the path does not verify. The
/// certificate's dates are compared at `updated`, else `issued`, and at
/// `issued`; the path and revocation are checked at the first of those moved
/// into the certificate's validity, and the rights and the CRLs' freshness at
/// `options.at` (record 0019). Hostile input gives a report, never a panic.
pub fn verify_license(input: &[u8], options: &VerifyOptions<'_>) -> VerificationReport {
    let document = match parse_license(input, options.limits) {
        Ok(document) => document,
        Err(error) => return refused(error),
    };
    let certificate = document.signature().certificate();
    let issued = document.issued();
    let signing = document.updated().unwrap_or(issued);

    let validity = certificate_validity(certificate);
    let (certificate_at_signing, certificate_at_issue) = match &validity {
        Ok(validity) => (date_check(validity, signing), date_check(validity, issued)),
        Err(PkiError::InvertedValidity) => {
            (DateCheck::InvertedValidity, DateCheck::InvertedValidity)
        }
        Err(_) => (
            DateCheck::CertificateUnreadable,
            DateCheck::CertificateUnreadable,
        ),
    };

    let certificate_path = match (options.certificates, &validity) {
        (None, _) => PathCheck::NotChecked,
        (Some(_), Err(_)) => PathCheck::Invalid(PathError::Unreadable),
        (Some(check), Ok(validity)) => {
            match check.verify_path(certificate, validity.clamp(signing)) {
                Ok(()) => PathCheck::Valid,
                Err(error) => PathCheck::Invalid(error),
            }
        }
    };

    let revocation = match (options.certificates, &validity) {
        (None, _) => RevocationCheck::NotChecked,
        (Some(check), _) if !check.has_crls() => RevocationCheck::NotChecked,
        (Some(check), Ok(validity)) if certificate_path == PathCheck::Valid => {
            match check.check_revocation(certificate, validity.clamp(signing), options.at) {
                Ok(status) => RevocationCheck::Checked(status),
                Err(_) => RevocationCheck::NotRun,
            }
        }
        (Some(_), _) => RevocationCheck::NotRun,
    };

    VerificationReport {
        signature: signature_check(&document),
        certificate_path,
        certificate_at_signing,
        certificate_at_issue,
        revocation,
        rights: rights_check(&document, options.at),
        key_check: key_check(&document, options),
        document: DocumentCheck::Read {
            warnings: document.warnings().clone(),
        },
    }
}

fn refused(error: ProtocolError) -> VerificationReport {
    VerificationReport {
        document: DocumentCheck::Refused(error),
        signature: SignatureCheck::NotRun,
        certificate_path: PathCheck::NotRun,
        certificate_at_signing: DateCheck::NotRun,
        certificate_at_issue: DateCheck::NotRun,
        revocation: RevocationCheck::NotRun,
        rights: RightsCheck::NotRun,
        key_check: KeyCheck::NotRun,
    }
}

fn signature_check(document: &LicenseDocument) -> SignatureCheck {
    let signature = document.signature();
    if signature.algorithm() != RSA_SHA256_URI {
        return SignatureCheck::UnsupportedAlgorithm;
    }
    let mut refused_bytes = None;
    for form in CanonicalForm::ALL {
        let Ok(bytes) = document.canonical_bytes(form) else {
            return SignatureCheck::NoCanonicalForm;
        };
        if refused_bytes.as_ref() == Some(&bytes) {
            continue;
        }
        match verify_signature(signature.certificate(), &bytes, signature.value()) {
            Ok(()) => return SignatureCheck::Valid(form),
            Err(SignatureError::Invalid) => refused_bytes = Some(bytes),
            Err(error) => return SignatureCheck::CertificateUnusable(certificate_problem(&error)),
        }
    }
    SignatureCheck::Invalid
}

fn certificate_problem(error: &SignatureError) -> CertificateProblem {
    match error {
        SignatureError::CertificateUnreadable => CertificateProblem::Unreadable,
        SignatureError::NotRsa => CertificateProblem::NotRsa,
        SignatureError::UnsupportedKeySize { bits } => {
            CertificateProblem::UnsupportedKeySize { bits: *bits }
        }
        _ => CertificateProblem::Other,
    }
}

fn date_check(validity: &Validity, at: OffsetDateTime) -> DateCheck {
    if at < validity.not_before {
        DateCheck::NotYetValid
    } else if at > validity.not_after {
        DateCheck::Expired
    } else {
        DateCheck::Valid
    }
}

fn rights_check(document: &LicenseDocument, at: OffsetDateTime) -> RightsCheck {
    let (start, end) = match document.rights() {
        Some(rights) => (rights.start(), rights.end()),
        None => (None, None),
    };
    if start.is_none() && end.is_none() {
        RightsCheck::Unconstrained
    } else if start.is_some_and(|start| at < start) {
        RightsCheck::NotStarted
    } else if end.is_some_and(|end| at > end) {
        RightsCheck::Ended
    } else {
        RightsCheck::Within
    }
}

fn key_check(document: &LicenseDocument, options: &VerifyOptions<'_>) -> KeyCheck {
    let Some(user_key) = options.user_key else {
        return KeyCheck::NotChecked;
    };
    let encryption = document.encryption();
    let Some(profile) = options.profiles.get(encryption.profile()) else {
        return KeyCheck::UnknownProfile;
    };
    let Ok(key) = profile.derive(user_key) else {
        return KeyCheck::Invalid;
    };
    match verify_key_check(&key, document.id(), encryption.user_key().key_check()) {
        Ok(()) => KeyCheck::Valid,
        Err(_) => KeyCheck::Invalid,
    }
}

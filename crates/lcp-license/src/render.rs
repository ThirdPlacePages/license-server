//! Rendering a [`LicenseRecord`] into a signed License Document: choosing the
//! signing credential and signing the canonical form (LCP §5.4; records 0010
//! and 0020).
//!
//! The record holds every value the licence carries (record 0012) and RSA
//! PKCS#1 v1.5 is deterministic (LCP-5.4-3), so a record renders the same bytes
//! every time with the same profile and credential. Rendering takes no current
//! time (record 0020).

use std::fmt;

use lcp_crypto::profile::RSA_SHA256_URI;
use lcp_crypto::signing::{SignatureError, SigningCredential};
use lcp_protocol::build_error::BuildError;
use lcp_protocol::canonical::{CanonicalError, CanonicalForm};
use lcp_protocol::license::{LicenseDocument, NewSignature};
use lcp_protocol::timestamp::Timestamp;

use crate::record::{LicenseRecord, RecordError};

/// Which step of the credential choice of record 0010 gave the signing
/// credential.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CredentialChoice {
    /// Step 1: the certificate is valid at both `issued` and `updated`. A
    /// licence never updated has `issued` as its only signing time.
    IssuedAndUpdated,
    /// Step 2 of record 0010: "if none is, a credential whose certificate is
    /// valid at `updated`, the time reading systems check (LCP-5.5.1-4), and
    /// logs a warning naming the licence's record version and the certificate
    /// fingerprint, never the licence id".
    ///
    /// This crate emits no logs, so the caller logs that warning, with the
    /// record's `version` and [`RenderedLicense::certificate_sha256`], never
    /// the licence id.
    UpdatedOnly,
}

/// A signed License Document and what was used to sign it.
///
/// [`Debug`](fmt::Debug) shows the length of the bytes, never the bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct RenderedLicense {
    /// The License Document as it is served, with the media type
    /// [`LICENSE_MEDIA_TYPE`](lcp_protocol::license::LICENSE_MEDIA_TYPE).
    pub bytes: Vec<u8>,
    /// The same document, read.
    pub document: LicenseDocument,
    /// The SHA-256 of the signing certificate's DER, which storage keeps
    /// (record 0020).
    pub certificate_sha256: [u8; 32],
    /// The step of record 0010 that gave the certificate.
    pub credential: CredentialChoice,
}

impl fmt::Debug for RenderedLicense {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RenderedLicense")
            .field("certificate_sha256", &hex::encode(self.certificate_sha256))
            .field("credential", &self.credential)
            .field("bytes_len", &self.bytes.len())
            .field("document", &self.document)
            .finish()
    }
}

/// Why a licence was not rendered.
///
/// No message holds a value of the record or of a credential.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum RenderError {
    /// No certificate is valid at the licence's `updated`, else its `issued`
    /// (record 0010, step 3).
    #[error("no signing certificate is valid at the licence's signing time")]
    NoValidCredential,
    /// The record does not give a License Document in the profile.
    #[error(transparent)]
    Record(#[from] RecordError),
    /// The licence has no canonical form.
    #[error(transparent)]
    Canonical(#[from] CanonicalError),
    /// Signing failed.
    #[error(transparent)]
    Signing(#[from] SignatureError),
    /// The signed document cannot be written.
    #[error(transparent)]
    Build(#[from] BuildError),
}

/// Chooses the credential that signs a licence issued at `issued` and last
/// updated at `updated`, as record 0010 says.
///
/// The signing time is `updated`, else `issued`. A certificate is valid at a
/// time from its `notBefore` to its `notAfter`, both included (RFC 5280
/// §4.1.2.5). Among several credentials that meet a step, the first of
/// `credentials` is taken (record 0020).
///
/// # Errors
///
/// [`RenderError::NoValidCredential`] if no certificate is valid at the signing
/// time, or `credentials` is empty.
pub fn choose_credential(
    credentials: &[SigningCredential],
    issued: Timestamp,
    updated: Option<Timestamp>,
) -> Result<(&SigningCredential, CredentialChoice), RenderError> {
    let issued = issued.as_datetime();
    let signing = updated.map_or(issued, Timestamp::as_datetime);
    let valid_at_signing = || {
        credentials
            .iter()
            .filter(move |credential| credential.is_valid_at(signing))
    };
    valid_at_signing()
        .find(|credential| credential.is_valid_at(issued))
        .map(|credential| (credential, CredentialChoice::IssuedAndUpdated))
        .or_else(|| {
            valid_at_signing()
                .next()
                .map(|credential| (credential, CredentialChoice::UpdatedOnly))
        })
        .ok_or(RenderError::NoValidCredential)
}

/// Renders `record` in the profile of URI `profile`, usually
/// [`LicenseRecord::default_profile`], signed with the credential that
/// [`choose_credential`] takes from `credentials`.
///
/// The signature is RSASSA-PKCS1-v1_5 with SHA-256 over the canonical form of
/// LCP §5.3 as worded, and the licence carries the signing certificate (LCP
/// §5.4). The bytes are deterministic for a record, a profile and a
/// credential. No current time is taken (record 0020).
///
/// # Errors
///
/// [`RenderError::NoValidCredential`] when no credential is valid at the
/// licence's signing time; [`RenderError::Record`] when the record does not
/// give a document in `profile`; [`RenderError::Canonical`],
/// [`RenderError::Signing`] or [`RenderError::Build`] when the document cannot
/// be signed or written.
pub fn render_license(
    record: &LicenseRecord,
    profile: &str,
    credentials: &[SigningCredential],
) -> Result<RenderedLicense, RenderError> {
    let (credential, choice) = choose_credential(credentials, record.issued, record.updated)?;
    let unsigned = record.unsigned(profile)?;
    let canonical = unsigned.canonical_bytes(CanonicalForm::Specification)?;
    let value = credential.sign(&canonical)?;
    let document = unsigned.with_signature(NewSignature {
        algorithm: RSA_SHA256_URI.to_owned(),
        certificate: credential.certificate_der().to_vec(),
        value,
    })?;
    Ok(RenderedLicense {
        bytes: document.to_json_bytes(),
        document,
        certificate_sha256: credential.certificate_sha256(),
        credential: choice,
    })
}

//! Licences: issuing, reading, listing and rendering them.
//!
//! A licence is stored as a record and rendered into a freshly signed License
//! Document each time it is served; nothing signed is stored (record 0010).
//! Renderings are cached by licence id, profile and record `version`, so a
//! transition, which raises `version`, is never answered from a stale entry.
//!
//! The signing credential is chosen as record 0010 says, among the active
//! credentials first; only when none of them is valid at the licence's
//! signing time are the retired ones tried, by the same choice (record 0025).
//! The record is never changed to make it signable.

use std::fmt;
use std::sync::{Arc, PoisonError};

use lcp_crypto::secret::UserKey;
use lcp_crypto::signing::SigningCredential;
use lcp_license::issue::{IssueRequest, UserRequest};
use lcp_license::lifecycle::{status_at, status_updated_at};
use lcp_license::record::{
    LicenseId, LicenseKind, LicenseRecord, LoanTerms, PublicationLink, Rights,
};
use lcp_license::render::{CredentialChoice, RenderError, choose_credential, render_license};
use lcp_protocol::status::Status;
use lcp_protocol::timestamp::Timestamp;
use lcp_store::admin::{LicenseFilter, Page};
use lcp_store::error::StoreError;
use lcp_store::license::Issued;
use lcp_store::transition::LicenseState;

use crate::error::{AdminError, ReaderError, Resource, admin_from_store, reader_from_store};
use crate::service::{Service, now};
use crate::settings::Credentials;

/// The key of a cached rendering: licence id, profile URI and record
/// `version` (record 0010).
pub(crate) type CacheKey = (String, String, u64);

/// Whether the licence to issue is a sale or a loan (record 0002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KindRequest {
    /// A permanent purchase: no `rights.end`.
    Purchase,
    /// A loan, with the limits of its renewals.
    Loan {
        /// The latest end a renewal may reach.
        max_end: Timestamp,
        /// What a renewal adds when it names no end.
        renew_period: time::Duration,
    },
}

/// A licence to issue.
///
/// `Debug` leaves out the User Key and the user's values.
#[derive(Debug)]
pub struct IssueLicense {
    /// The id of the publication.
    pub publication_id: String,
    /// A sale or a loan.
    pub kind: KindRequest,
    /// The User Key, from the user's passphrase.
    pub user_key: UserKey,
    /// The hint shown to the user for the passphrase.
    pub text_hint: String,
    /// The URL of the hint page; `{license_id}` is expanded.
    pub hint_url: String,
    /// The user's id, email and name.
    pub user: UserRequest,
    /// The rights.
    pub rights: Rights,
    /// The operator's reference: a repeated Issue with it returns the same
    /// licence (record 0015).
    pub reference: Option<String>,
}

/// A signed License Document, served with the media type
/// [`LICENSE_MEDIA_TYPE`](lcp_protocol::license::LICENSE_MEDIA_TYPE).
///
/// `Debug` shows the record version, the credential choice, the certificate
/// fingerprint and the flags, never the bytes.
#[derive(Clone)]
pub struct RenderedDocument {
    /// The License Document.
    pub bytes: Arc<[u8]>,
    /// The record `version` it was rendered from.
    pub version: u64,
    /// The step of record 0010 that gave the credential. The caller logs a
    /// warning for [`CredentialChoice::UpdatedOnly`], naming the version and
    /// the fingerprint, never the licence id.
    pub credential: CredentialChoice,
    /// The SHA-256 of the signing certificate's DER.
    pub certificate_sha256: [u8; 32],
    /// Whether a retired credential signed it (record 0025).
    pub retired: bool,
    /// Whether it came from the cache of renderings.
    pub cached: bool,
}

impl fmt::Debug for RenderedDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RenderedDocument")
            .field("version", &self.version)
            .field("credential", &self.credential)
            .field("certificate_sha256", &hex::encode(self.certificate_sha256))
            .field("retired", &self.retired)
            .field("cached", &self.cached)
            .finish_non_exhaustive()
    }
}

/// What Issue gave.
#[derive(Debug, Clone)]
pub struct IssuedLicense {
    /// Whether the licence is new (`201`), or the one an earlier Issue with
    /// the same reference, publication and user gave (`200`, record 0015).
    pub created: bool,
    /// The licence.
    pub record: LicenseRecord,
    /// Its License Document.
    pub document: RenderedDocument,
}

/// A licence as it is now.
#[derive(Debug, Clone)]
pub struct LicenseView {
    /// The licence, its events and its devices.
    pub state: LicenseState,
    /// Its status now, `expired` derived (record 0014).
    pub status: Status,
    /// When its status last changed, `updated.status` (LSD §2.4).
    pub status_updated: Timestamp,
}

/// One licence of a list.
#[derive(Debug, Clone)]
pub struct LicenseSummary {
    /// The licence.
    pub record: LicenseRecord,
    /// Its status at the time of the list.
    pub status: Status,
}

enum RenderFailure {
    Store(StoreError),
    NoProfile,
    NoValidCredential,
    Render,
}

impl RenderFailure {
    fn into_admin(self) -> AdminError {
        match self {
            Self::Store(error) => admin_from_store(error),
            Self::NoValidCredential => AdminError::unavailable("signing"),
            Self::NoProfile | Self::Render => AdminError::internal("licence rendering"),
        }
    }

    fn into_reader(self) -> ReaderError {
        match self {
            Self::Store(error) => reader_from_store(error, None),
            Self::NoValidCredential => ReaderError::unavailable(),
            Self::NoProfile | Self::Render => ReaderError::server(),
        }
    }
}

impl From<RenderError> for RenderFailure {
    fn from(error: RenderError) -> Self {
        match error {
            RenderError::NoValidCredential => Self::NoValidCredential,
            _ => Self::Render,
        }
    }
}

impl Service {
    /// Issues a licence for a stored publication and renders it.
    ///
    /// The `publication` link is `{public_base_url}/publications/{id}` with
    /// the stored file's media type, size and SHA-256 (record 0011). A
    /// repeated `reference` with the same publication and `user.id` gives
    /// the existing licence, `created: false` (record 0015).
    ///
    /// # Errors
    ///
    /// - [`AdminError::NotFound`] for an unknown publication.
    /// - [`AdminError::Conflict`] for a withdrawn publication
    ///   ([`PublicationWithdrawn`](crate::error::ConflictReason::PublicationWithdrawn))
    ///   or a reference of another licence
    ///   ([`ReferenceConflict`](crate::error::ConflictReason::ReferenceConflict)).
    /// - [`AdminError::Invalid`] naming the field the request gets wrong.
    /// - [`AdminError::Unavailable`] when the database fails, or with
    ///   `signing` when no active credential is valid now, refused before
    ///   anything is written; [`AdminError::Internal`] otherwise.
    pub async fn issue_license(&self, request: IssueLicense) -> Result<IssuedLicense, AdminError> {
        let at = now()?;
        let signable = self
            .inner
            .credentials
            .active
            .iter()
            .any(|credential| credential.is_valid_at(at.as_datetime()));
        if !signable {
            return Err(AdminError::unavailable("signing"));
        }
        let IssueLicense {
            publication_id,
            kind,
            user_key,
            text_hint,
            hint_url,
            user,
            rights,
            reference,
        } = request;
        let publication = self.publication(&publication_id).await?;
        let link = PublicationLink {
            href: format!(
                "{}/publications/{}",
                self.inner.settings.public_base_url, publication.id
            ),
            media_type: publication.media_type,
            title: publication.title,
            length: publication.size,
            sha256: publication.sha256,
        };
        let kind = match kind {
            KindRequest::Purchase => LicenseKind::Purchase,
            KindRequest::Loan {
                max_end,
                renew_period,
            } => LicenseKind::Loan(LoanTerms {
                max_end,
                renew_period,
            }),
        };
        let issue = IssueRequest {
            publication_id,
            publication: link,
            kind,
            rights,
            user,
            text_hint,
            hint_url,
            reference,
        };
        let issued = self
            .inner
            .store
            .issue_license(
                issue,
                &user_key,
                &self.inner.profiles,
                &self.inner.issue,
                at,
            )
            .await
            .map_err(admin_from_store)?;
        let (created, record, recorded) = match issued {
            Issued::New(record) => (true, record, None),
            Issued::Existing(record) => {
                let state = self
                    .inner
                    .store
                    .license_state(&record.id)
                    .await
                    .map_err(admin_from_store)?
                    .ok_or(LICENSE_NOT_FOUND)?;
                (false, state.record, state.certificate_sha256)
            }
        };
        let document = self
            .render(&record, Some(recorded))
            .await
            .map_err(RenderFailure::into_admin)?;
        Ok(IssuedLicense {
            created,
            record,
            document,
        })
    }

    /// The licence with this id, with its status now.
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] for an unknown id, and for one that is not a
    /// licence id without a lookup; database failures.
    pub async fn license(&self, id: &str) -> Result<LicenseView, AdminError> {
        let state = self.state(id).await?;
        view(state)
    }

    /// The licence with this operator reference, with its status now.
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] when no licence has it;
    /// [`AdminError::Invalid`] for a reference the store refuses; database
    /// failures.
    pub async fn license_by_reference(&self, reference: &str) -> Result<LicenseView, AdminError> {
        let record = self
            .inner
            .store
            .license_by_reference(reference)
            .await
            .map_err(admin_from_store)?
            .ok_or(LICENSE_NOT_FOUND)?;
        let state = self
            .inner
            .store
            .license_state(&record.id)
            .await
            .map_err(admin_from_store)?
            .ok_or(LICENSE_NOT_FOUND)?;
        view(state)
    }

    /// The licences that match `filter` and whose id comes after `after`, in
    /// ascending id order, at most `limit` of them, each with its status now.
    ///
    /// # Errors
    ///
    /// [`AdminError::Invalid`] for a `limit` outside 1 to
    /// [`MAX_PAGE`](lcp_store::admin::MAX_PAGE) or a value the store
    /// refuses; database failures.
    pub async fn list_licenses(
        &self,
        filter: LicenseFilter,
        after: Option<String>,
        limit: u32,
    ) -> Result<Vec<LicenseSummary>, AdminError> {
        let at = now()?;
        let records = self
            .inner
            .store
            .list_licenses(&filter, &Page { after, limit }, at)
            .await
            .map_err(admin_from_store)?;
        Ok(records
            .into_iter()
            .map(|record| LicenseSummary {
                status: status_at(&record, at),
                record,
            })
            .collect())
    }

    /// The License Document of the licence with this id, for the operator.
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] for an unknown or malformed id;
    /// [`AdminError::Unavailable`] when the database fails or no credential
    /// covers the licence (`signing`, record 0010 step 3);
    /// [`AdminError::Internal`] otherwise.
    pub async fn license_document(&self, id: &str) -> Result<RenderedDocument, AdminError> {
        let state = self.state(id).await?;
        self.render(&state.record, Some(state.certificate_sha256))
            .await
            .map_err(RenderFailure::into_admin)
    }

    /// The fresh License Document a reading app asks for
    /// (`GET /licenses/{id}`, LSD §3.2).
    ///
    /// # Errors
    ///
    /// [`ReaderError::not_found`] for a malformed id, without a lookup, and
    /// for an unknown one; a 503 when the database is unavailable or no
    /// credential covers the licence (record 0010 step 3); a 500 otherwise.
    pub async fn fresh_license(&self, id: &str) -> Result<RenderedDocument, ReaderError> {
        let id = LicenseId::parse(id).map_err(|_| ReaderError::not_found())?;
        let state = self
            .inner
            .store
            .license_state(&id)
            .await
            .map_err(|error| reader_from_store(error, None))?
            .ok_or_else(ReaderError::not_found)?;
        self.render(&state.record, Some(state.certificate_sha256))
            .await
            .map_err(RenderFailure::into_reader)
    }

    async fn state(&self, id: &str) -> Result<LicenseState, AdminError> {
        let id = LicenseId::parse(id).map_err(|_| LICENSE_NOT_FOUND)?;
        self.inner
            .store
            .license_state(&id)
            .await
            .map_err(admin_from_store)?
            .ok_or(LICENSE_NOT_FOUND)
    }

    /// Renders `record` in its default profile, from the cache when it holds
    /// this version. `recorded` is the stored fingerprint, when it was read:
    /// any other is written before the rendering is cached.
    async fn render(
        &self,
        record: &LicenseRecord,
        recorded: Option<Option<[u8; 32]>>,
    ) -> Result<RenderedDocument, RenderFailure> {
        let profile = record.default_profile().ok_or(RenderFailure::NoProfile)?;
        let key: CacheKey = (
            record.id.as_str().to_owned(),
            profile.to_owned(),
            record.version,
        );
        let hit = self
            .inner
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&key)
            .cloned();
        if let Some(mut document) = hit {
            document.cached = true;
            return Ok(document);
        }
        let (credential, retired) = signer(&self.inner.credentials, record)?;
        let rendered = render_license(record, profile, std::slice::from_ref(credential))?;
        if recorded != Some(Some(rendered.certificate_sha256)) {
            self.inner
                .store
                .record_certificate(&record.id, rendered.certificate_sha256)
                .await
                .map_err(RenderFailure::Store)?;
        }
        let document = RenderedDocument {
            bytes: Arc::from(rendered.bytes),
            version: record.version,
            credential: rendered.credential,
            certificate_sha256: rendered.certificate_sha256,
            retired,
            cached: false,
        };
        self.inner
            .cache
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .put(key, document.clone());
        Ok(document)
    }
}

const LICENSE_NOT_FOUND: AdminError = AdminError::NotFound {
    resource: Resource::License,
};

/// The credential that signs `record`, and whether it is retired: the first
/// of an active credential valid at `issued` and `updated`, a retired one
/// valid at both, an active one valid at `updated` and a retired one valid at
/// `updated` (records 0010 and 0025).
fn signer<'a>(
    credentials: &'a Credentials,
    record: &LicenseRecord,
) -> Result<(&'a SigningCredential, bool), RenderError> {
    let choose = |among: &'a [SigningCredential]| {
        choose_credential(among, record.issued, record.updated).ok()
    };
    let active = choose(&credentials.active);
    let retired = choose(&credentials.retired);
    let both = |chosen: Option<(&'a SigningCredential, CredentialChoice)>| {
        chosen.filter(|(_, choice)| *choice == CredentialChoice::IssuedAndUpdated)
    };
    both(active)
        .map(|(credential, _)| (credential, false))
        .or_else(|| both(retired).map(|(credential, _)| (credential, true)))
        .or_else(|| active.map(|(credential, _)| (credential, false)))
        .or_else(|| retired.map(|(credential, _)| (credential, true)))
        .ok_or(RenderError::NoValidCredential)
}

fn view(state: LicenseState) -> Result<LicenseView, AdminError> {
    let at = now()?;
    Ok(LicenseView {
        status: status_at(&state.record, at),
        status_updated: status_updated_at(&state.record, at),
        state,
    })
}

#[cfg(test)]
mod tests {
    use lcp_store::error::DatabaseFailure;

    use super::*;

    #[test]
    fn render_failures_map_to_admin_and_reader_errors() {
        assert!(matches!(
            RenderFailure::NoValidCredential.into_admin(),
            AdminError::Unavailable {
                what: "signing",
                ..
            }
        ));
        assert_eq!(RenderFailure::NoValidCredential.into_reader().status(), 503);
        assert!(matches!(
            RenderFailure::Render.into_admin(),
            AdminError::Internal { .. }
        ));
        assert_eq!(RenderFailure::NoProfile.into_reader().status(), 500);
        let timeout = || {
            RenderFailure::Store(StoreError::Database {
                kind: DatabaseFailure::Timeout,
                code: None,
            })
        };
        assert_eq!(timeout().into_reader().status(), 503);
        assert!(matches!(
            timeout().into_admin(),
            AdminError::Unavailable {
                what: "database",
                ..
            }
        ));
        assert_eq!(
            RenderFailure::Store(StoreError::LicenseNotFound)
                .into_reader()
                .status(),
            404
        );
        assert!(matches!(
            RenderFailure::from(RenderError::NoValidCredential),
            RenderFailure::NoValidCredential
        ));
    }
}

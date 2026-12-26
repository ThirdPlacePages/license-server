//! Issuing a licence: from the publication's facts and Content Key, the User
//! Key, the user fields, the rights and the provider's settings to the
//! [`LicenseRecord`] that storage keeps.
//!
//! The values are encrypted once for each profile and kept, never the User Key
//! (record 0012). Names, e-mail addresses and templates follow record 0011,
//! refused characters record 0010, profiles record 0014 and the checks record
//! 0020.

use std::fmt;

use lcp_crypto::error::CryptoError;
use lcp_crypto::license_values::{encrypt_content_key, encrypt_user_field, key_check};
use lcp_crypto::profile::{BASIC_PROFILE_URI, ProfileError, Profiles, UserKeyDerivation};
use lcp_crypto::secret::{ContentKey, LicenseKey, UserKey};
use lcp_protocol::build_error::BuildError;
use lcp_protocol::canonical::is_signable;
use lcp_protocol::timestamp::Timestamp;
use time::{Duration, OffsetDateTime};

use crate::record::{
    FieldState, LicenseId, LicenseKind, LicenseRecord, ProfileMaterial, PublicationLink,
    RecordError, Rights, StoredStatus, UserRecord,
};

/// The template expression that the licence id replaces in the hint and status
/// URLs.
pub const LICENSE_ID_PLACEHOLDER: &str = "{license_id}";

/// A user field to put in a licence.
///
/// [`Debug`](fmt::Debug) shows only whether it stays in clear.
#[derive(Clone)]
pub struct UserField {
    /// The value.
    pub value: String,
    /// Whether the licence carries it in clear instead of encrypted.
    pub clear: bool,
}

impl UserField {
    /// A field that the licence carries encrypted, the default (record 0011).
    pub fn encrypted(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            clear: false,
        }
    }

    /// A field that the licence carries in clear.
    pub fn clear(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            clear: true,
        }
    }
}

impl fmt::Debug for UserField {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserField")
            .field("clear", &self.clear)
            .finish_non_exhaustive()
    }
}

/// The user of a licence to issue (LCP §3.7).
///
/// [`Debug`](fmt::Debug) shows only which fields are present.
#[derive(Clone, Default)]
pub struct UserRequest {
    /// The operator's opaque identifier of the user, always in clear.
    pub id: Option<String>,
    /// The e-mail address.
    pub email: Option<UserField>,
    /// The name.
    pub name: Option<UserField>,
}

impl fmt::Debug for UserRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserRequest")
            .field("id", &self.id.is_some())
            .field("email", &self.email.is_some())
            .field("name", &self.name.is_some())
            .finish()
    }
}

/// What the operator asks for when a licence is issued.
///
/// [`Debug`](fmt::Debug) shows the publication, the kind, the rights and which
/// user fields there are.
#[derive(Clone)]
pub struct IssueRequest {
    /// The operator's publication the licence is for.
    pub publication_id: String,
    /// The protected publication, as the licence links it.
    pub publication: PublicationLink,
    /// A purchase or a loan.
    pub kind: LicenseKind,
    /// The rights to grant.
    pub rights: Rights,
    /// The user.
    pub user: UserRequest,
    /// The hint that helps the user remember the passphrase.
    pub text_hint: String,
    /// The page that helps the user with the passphrase; it may hold
    /// [`LICENSE_ID_PLACEHOLDER`].
    pub hint_url: String,
    /// The operator's order id.
    pub reference: Option<String>,
}

impl fmt::Debug for IssueRequest {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("IssueRequest")
            .field("publication", &self.publication)
            .field("kind", &self.kind)
            .field("rights", &self.rights)
            .field("user", &self.user)
            .finish_non_exhaustive()
    }
}

/// The provider's settings that issuing needs.
///
/// In the `hint_url` of a request and in [`status_url`](Self::status_url),
/// [`LICENSE_ID_PLACEHOLDER`] is replaced by the new licence's id. The hint URL
/// may do without it; the status URL may not.
#[derive(Debug, Clone)]
pub struct IssueSettings {
    /// The URI that identifies the provider: the licence's `provider`.
    pub provider: String,
    /// The URL of the Status Document, which holds
    /// [`LICENSE_ID_PLACEHOLDER`] so that each licence has its own (LSD §4.2);
    /// the licence has no `status` link without it.
    pub status_url: Option<String>,
    /// The URI of the default legacy profile (record 0014).
    pub default_profile: String,
    /// Whether the basic profile, for test only (LCP §6.1), may be issued.
    pub allow_test_profile: bool,
}

/// Why a licence was not issued.
///
/// No message holds a value of the request.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum IssueError {
    /// No profile is registered.
    #[error("no encryption profile is registered")]
    NoProfile,
    /// The default profile is not registered.
    #[error("the default profile is not registered")]
    UnknownDefaultProfile,
    /// The default profile is one existing readers do not support.
    #[error("the default profile is not a legacy profile")]
    DefaultProfileNotLegacy,
    /// The basic profile is registered and test profiles are not allowed.
    #[error("the basic profile is for test only; set allow_test_profile to issue it")]
    TestProfileNotAllowed,
    /// The rights end before they start.
    #[error("the rights end before they start")]
    EndBeforeStart,
    /// A loan has no end.
    #[error("a loan needs an end")]
    LoanWithoutEnd,
    /// The loan's maximum end is before its end.
    #[error("the maximum end of a loan is before its end")]
    MaxEndBeforeEnd,
    /// The renewal period of a loan is zero or negative.
    #[error("the renewal period of a loan must be positive")]
    RenewPeriodNotPositive,
    /// The renewal period of a loan has a fraction of a second.
    #[error("the renewal period of a loan must be a whole number of seconds")]
    RenewPeriodNotWholeSeconds,
    /// A purchase has an end.
    #[error("a purchase has no end")]
    PurchaseWithEnd,
    /// A number is greater than [`i64::MAX`], the most that storage keeps.
    #[error("{field} is greater than 9223372036854775807")]
    ValueOutOfRange {
        /// The number.
        field: &'static str,
    },
    /// A user value holds U+0000 to U+001F, U+2028 or U+2029 (record 0010).
    #[error("{field} holds a control character, U+2028 or U+2029")]
    ForbiddenCharacter {
        /// The user field.
        field: &'static str,
    },
    /// A URL holds a template expression other than
    /// [`LICENSE_ID_PLACEHOLDER`], or a lone brace.
    #[error("{field} holds a template expression other than {{license_id}}")]
    TemplateNotExpanded {
        /// The URL.
        field: &'static str,
    },
    /// A configured URL lacks [`LICENSE_ID_PLACEHOLDER`], so every licence
    /// would have the same one.
    #[error("{field} does not hold {{license_id}}")]
    LicenseIdNotInTemplate {
        /// The URL.
        field: &'static str,
    },
    /// The current time cannot be written as the licence's `issued`.
    #[error("the current time cannot be written: {0}")]
    Date(BuildError),
    /// A profile's routine from the User Key failed.
    #[error(transparent)]
    Profile(#[from] ProfileError),
    /// Encryption or the generation of the licence id failed.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    /// The licence cannot be written from the values given.
    #[error(transparent)]
    Record(#[from] RecordError),
}

/// Issues a licence: checks the request, encrypts the licence's values for every
/// profile of `profiles` and returns the record, `ready`, with a new id.
///
/// `now` becomes the licence's `issued`, to the second. The record never holds
/// the User Key (record 0012). The default profile's material comes first.
///
/// The checks run in this order, and the first that fails is the error: the
/// profiles (some are registered; the default is registered and legacy; the
/// basic profile is registered only if test profiles are allowed, record 0014);
/// the kind and the rights; the size of the numbers; the characters of the user
/// values; the date; the templates of the URLs; and the License Document of
/// every material, so that a value the licence cannot carry is refused here and
/// not when it is rendered. The rights are not compared with `now`.
///
/// # Errors
///
/// The [`IssueError`] of the first check that fails.
pub fn issue(
    request: IssueRequest,
    content_key: &ContentKey,
    user_key: &UserKey,
    profiles: &Profiles,
    settings: &IssueSettings,
    now: OffsetDateTime,
) -> Result<LicenseRecord, IssueError> {
    let profiles = profiles_to_issue(profiles, settings)?;
    check_kind_and_rights(request.kind, &request.rights)?;
    check_numbers(&request.rights, request.publication.length)?;
    check_user_values(&request.user)?;

    let issued = Timestamp::from_datetime(now).map_err(IssueError::Date)?;
    let id = LicenseId::generate()?;
    let hint_url = expand(&request.hint_url, &id, "hint_url")?;
    let status_url = settings
        .status_url
        .as_deref()
        .map(|template| expand_per_license(template, &id, "status_url"))
        .transpose()?;
    let materials = profiles
        .into_iter()
        .map(|profile| material(profile, content_key, user_key, &id, &request.user))
        .collect::<Result<Vec<_>, _>>()?;

    let record = LicenseRecord {
        id,
        publication_id: request.publication_id,
        reference: request.reference,
        provider: settings.provider.clone(),
        kind: request.kind,
        issued,
        updated: None,
        rights: request.rights,
        publication: request.publication,
        hint_url,
        status_url,
        text_hint: request.text_hint,
        user: UserRecord {
            id: request.user.id,
            email: request.user.email.map(state),
            name: request.user.name.map(state),
        },
        materials,
        status: StoredStatus::Ready,
        status_updated: issued,
        version: 1,
        ended_at: None,
    };
    for material in &record.materials {
        record.unsigned(&material.profile)?;
    }
    Ok(record)
}

fn profiles_to_issue<'a>(
    profiles: &'a Profiles,
    settings: &IssueSettings,
) -> Result<Vec<&'a dyn UserKeyDerivation>, IssueError> {
    if profiles.is_empty() {
        return Err(IssueError::NoProfile);
    }
    let default = profiles
        .get(&settings.default_profile)
        .ok_or(IssueError::UnknownDefaultProfile)?;
    if !default.spec().legacy {
        return Err(IssueError::DefaultProfileNotLegacy);
    }
    if !settings.allow_test_profile && profiles.uris().any(|uri| uri == BASIC_PROFILE_URI) {
        return Err(IssueError::TestProfileNotAllowed);
    }
    let others = profiles
        .uris()
        .filter(|uri| *uri != settings.default_profile)
        .filter_map(|uri| profiles.get(uri));
    Ok(std::iter::once(default).chain(others).collect())
}

fn check_kind_and_rights(kind: LicenseKind, rights: &Rights) -> Result<(), IssueError> {
    if let (Some(start), Some(end)) = (rights.start, rights.end)
        && end < start
    {
        return Err(IssueError::EndBeforeStart);
    }
    match kind {
        LicenseKind::Loan(terms) => {
            let end = rights.end.ok_or(IssueError::LoanWithoutEnd)?;
            if terms.max_end < end {
                return Err(IssueError::MaxEndBeforeEnd);
            }
            if terms.renew_period <= Duration::ZERO {
                return Err(IssueError::RenewPeriodNotPositive);
            }
            if terms.renew_period.subsec_nanoseconds() != 0 {
                return Err(IssueError::RenewPeriodNotWholeSeconds);
            }
        }
        LicenseKind::Purchase => {
            if rights.end.is_some() {
                return Err(IssueError::PurchaseWithEnd);
            }
        }
    }
    Ok(())
}

fn check_numbers(rights: &Rights, length: u64) -> Result<(), IssueError> {
    let numbers = [
        ("rights.print", rights.print),
        ("rights.copy", rights.copy),
        ("publication.length", Some(length)),
    ];
    for (field, number) in numbers {
        if number.is_some_and(|number| i64::try_from(number).is_err()) {
            return Err(IssueError::ValueOutOfRange { field });
        }
    }
    Ok(())
}

fn check_user_values(user: &UserRequest) -> Result<(), IssueError> {
    let values = [
        ("user.id", user.id.as_deref()),
        (
            "user.email",
            user.email.as_ref().map(|field| field.value.as_str()),
        ),
        (
            "user.name",
            user.name.as_ref().map(|field| field.value.as_str()),
        ),
    ];
    for (field, value) in values {
        if value.is_some_and(|value| !is_signable(value)) {
            return Err(IssueError::ForbiddenCharacter { field });
        }
    }
    Ok(())
}

fn expand(template: &str, id: &LicenseId, field: &'static str) -> Result<String, IssueError> {
    let url = template.replace(LICENSE_ID_PLACEHOLDER, id.as_str());
    if url.contains(['{', '}']) {
        return Err(IssueError::TemplateNotExpanded { field });
    }
    Ok(url)
}

fn expand_per_license(
    template: &str,
    id: &LicenseId,
    field: &'static str,
) -> Result<String, IssueError> {
    let url = expand(template, id, field)?;
    if !template.contains(LICENSE_ID_PLACEHOLDER) {
        return Err(IssueError::LicenseIdNotInTemplate { field });
    }
    Ok(url)
}

fn material(
    profile: &dyn UserKeyDerivation,
    content_key: &ContentKey,
    user_key: &UserKey,
    id: &LicenseId,
    user: &UserRequest,
) -> Result<ProfileMaterial, IssueError> {
    let key = profile.derive(user_key)?;
    let spec = profile.spec();
    Ok(ProfileMaterial {
        profile: spec.uri.to_owned(),
        content_key_algorithm: spec.content_key_algorithm.to_owned(),
        user_key_algorithm: spec.user_key_algorithm.to_owned(),
        content_key: encrypt_content_key(&key, content_key)?,
        key_check: key_check(&key, id.as_str())?,
        email: encrypted_value(&key, user.email.as_ref())?,
        name: encrypted_value(&key, user.name.as_ref())?,
    })
}

fn encrypted_value(
    key: &LicenseKey,
    field: Option<&UserField>,
) -> Result<Option<Vec<u8>>, CryptoError> {
    field
        .filter(|field| !field.clear)
        .map(|field| encrypt_user_field(key, &field.value))
        .transpose()
}

fn state(field: UserField) -> FieldState {
    if field.clear {
        FieldState::Clear(field.value)
    } else {
        FieldState::Encrypted
    }
}

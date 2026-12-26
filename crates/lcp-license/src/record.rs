//! The licence record: what storage keeps for each licence, and the unsigned
//! License Document it gives.
//!
//! The fields follow the `licenses` and `license_material` tables of the
//! architecture proposal (Storage, Tables), with the values written as records
//! 0011 and 0012 say. What the record holds, and the links it writes, are
//! record 0020. It holds no transition logic.

use std::fmt;

use lcp_crypto::error::CryptoError;
use lcp_crypto::random;
use lcp_protocol::build_error::BuildError;
use lcp_protocol::license::{
    NewEncryption, NewLicense, NewRights, NewUser, UnsignedLicense, UserValue,
};
use lcp_protocol::link::{LinkRelation, NewLink};
use lcp_protocol::status::STATUS_MEDIA_TYPE;
use lcp_protocol::timestamp::Timestamp;

/// The media type of the `hint` link.
const HINT_MEDIA_TYPE: &str = "text/html";

/// The identifier of a licence: a random UUID version 4 (RFC 9562 §5.4), in
/// lower case.
///
/// [`Display`](fmt::Display) writes it; [`Debug`](fmt::Debug) does not, since
/// the id is the credential of the reader-facing routes.
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct LicenseId(String);

impl LicenseId {
    /// A new random identifier.
    ///
    /// # Errors
    ///
    /// [`CryptoError::Random`] if the operating system's generator fails.
    pub fn generate() -> Result<Self, CryptoError> {
        let mut bytes = [0u8; 16];
        random::fill(&mut bytes)?;
        bytes[6] = (bytes[6] & 0x0f) | 0x40;
        bytes[8] = (bytes[8] & 0x3f) | 0x80;
        let (time_low, rest) = bytes.split_at(4);
        let (time_mid, rest) = rest.split_at(2);
        let (time_high, rest) = rest.split_at(2);
        let (clock, node) = rest.split_at(2);
        Ok(Self(
            [time_low, time_mid, time_high, clock, node]
                .map(hex::encode)
                .join("-"),
        ))
    }

    /// Reads an identifier written as [`generate`](Self::generate) writes it.
    /// The version and variant digits are not checked.
    ///
    /// # Errors
    ///
    /// [`RecordError::InvalidLicenseId`] unless `text` is 36 characters:
    /// lower-case hexadecimal digits with hyphens at positions 8, 13, 18 and
    /// 23.
    pub fn parse(text: &str) -> Result<Self, RecordError> {
        let valid = text.len() == 36
            && text.bytes().enumerate().all(|(index, byte)| {
                if matches!(index, 8 | 13 | 18 | 23) {
                    byte == b'-'
                } else {
                    matches!(byte, b'0'..=b'9' | b'a'..=b'f')
                }
            });
        if !valid {
            return Err(RecordError::InvalidLicenseId);
        }
        Ok(Self(text.to_owned()))
    }

    /// The identifier, as the licence's `id` writes it.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for LicenseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl fmt::Debug for LicenseId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("LicenseId(<redacted>)")
    }
}

/// The renewal limits of a loan.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LoanTerms {
    /// The latest end a renewal can give: the `max_end` column.
    pub max_end: Timestamp,
    /// What a renewal adds when it names no end: the `renew_period` column.
    pub renew_period: time::Duration,
}

/// Whether a licence is a sale or a loan: the `kind` column (record 0002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum LicenseKind {
    /// A permanent purchase: no `rights.end` until it is revoked or cancelled.
    Purchase,
    /// A loan: it has a `rights.end`, which these limits bound.
    Loan(LoanTerms),
}

/// The `rights` of a licence (LCP §3.6). A right that is `None` is
/// unconstrained.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Rights {
    /// The most pages that can be printed: `rights.print`.
    pub print: Option<u64>,
    /// The most characters that can be copied: `rights.copy`.
    pub copy: Option<u64>,
    /// When the licence begins: `rights.start`, the `rights_start` column.
    pub start: Option<Timestamp>,
    /// When the licence ends: `rights.end`, the `rights_end` column.
    pub end: Option<Timestamp>,
}

/// The protected publication as the `publication` link describes it (LCP
/// §3.5).
///
/// An `href` can name a licence, so [`Debug`](fmt::Debug) shows only the media
/// type and the length.
#[derive(Clone, PartialEq, Eq)]
pub struct PublicationLink {
    /// Where the protected publication is downloaded: `href`.
    pub href: String,
    /// The media type of the protected publication: `type`.
    pub media_type: String,
    /// The title of the publication: `title`.
    pub title: Option<String>,
    /// The size of the protected file in bytes: `length`.
    pub length: u64,
    /// The SHA-256 of the protected file: `hash`.
    pub sha256: [u8; 32],
}

impl fmt::Debug for PublicationLink {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PublicationLink")
            .field("media_type", &self.media_type)
            .field("length", &self.length)
            .finish_non_exhaustive()
    }
}

/// How the licence carries a user field (LCP §3.7).
#[derive(Clone, PartialEq, Eq)]
pub enum FieldState {
    /// In clear, with this value.
    Clear(String),
    /// Encrypted: the ciphertext is in each [`ProfileMaterial`].
    Encrypted,
}

impl fmt::Debug for FieldState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Clear(_) => "Clear(..)",
            Self::Encrypted => "Encrypted",
        })
    }
}

/// The `user` of a licence (LCP §3.7).
///
/// [`Debug`](fmt::Debug) shows only which fields are present.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct UserRecord {
    /// The operator's opaque identifier of the user, always in clear:
    /// `user.id`, the `user_id` column.
    pub id: Option<String>,
    /// The e-mail address: `user.email`.
    pub email: Option<FieldState>,
    /// The name: `user.name`.
    pub name: Option<FieldState>,
}

impl fmt::Debug for UserRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UserRecord")
            .field("id", &self.id.is_some())
            .field("email", &self.email.is_some())
            .field("name", &self.name.is_some())
            .finish()
    }
}

/// The values of a licence made with one encryption profile, as the licence
/// writes them before Base64 (IV ‖ ciphertext): a row of the
/// `license_material` table (record 0012).
///
/// The values are an oracle for guessing the passphrase (architecture
/// proposal, Secrets), so [`Debug`](fmt::Debug) shows the profile and which
/// user fields there are, never bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct ProfileMaterial {
    /// The URI of the profile: `encryption.profile`.
    pub profile: String,
    /// `encryption.content_key.algorithm`.
    pub content_key_algorithm: String,
    /// `encryption.user_key.algorithm`.
    pub user_key_algorithm: String,
    /// `encryption.content_key.encrypted_value`.
    pub content_key: Vec<u8>,
    /// `encryption.user_key.key_check`.
    pub key_check: Vec<u8>,
    /// The encrypted `user.email`, when the user record marks it encrypted.
    pub email: Option<Vec<u8>>,
    /// The encrypted `user.name`, when the user record marks it encrypted.
    pub name: Option<Vec<u8>>,
}

impl fmt::Debug for ProfileMaterial {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ProfileMaterial")
            .field("profile", &self.profile)
            .field("email", &self.email.is_some())
            .field("name", &self.name.is_some())
            .finish_non_exhaustive()
    }
}

/// The stored status of a licence: the `status` column (record 0014).
///
/// `expired` is derived from the status and the end date, never stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum StoredStatus {
    /// Issued, and no device has registered.
    Ready,
    /// A device has registered.
    Active,
    /// The user has returned the loan.
    Returned,
    /// Cancelled before any device registered.
    Cancelled,
    /// Revoked by the provider.
    Revoked,
}

/// Everything storage keeps about a licence, from which the License Document is
/// written.
///
/// It holds every value the licence carries, already expanded and encrypted,
/// and the columns of the architecture proposal's `licenses` table. It never
/// holds the User Key (record 0012). Storage may build one from its rows:
/// [`unsigned`](Self::unsigned) checks that it is consistent.
///
/// [`Debug`](fmt::Debug) leaves out the identifiers, the URLs, the hint, the
/// user and the values.
#[derive(Clone, PartialEq, Eq)]
pub struct LicenseRecord {
    /// The licence's `id`, the `id` column.
    pub id: LicenseId,
    /// The publication the licence is for: the `publication_id` column.
    pub publication_id: String,
    /// The operator's order id: the `reference` column.
    pub reference: Option<String>,
    /// The licence's `provider`, the `provider` column.
    pub provider: String,
    /// The `kind` column, with the `max_end` and `renew_period` columns of a
    /// loan.
    pub kind: LicenseKind,
    /// The licence's `issued`, the `issued` column.
    pub issued: Timestamp,
    /// The licence's `updated`, absent until it first changes: the `updated`
    /// column.
    pub updated: Option<Timestamp>,
    /// The licence's `rights`: the `rights_start`, `rights_end`, `print` and
    /// `copy` columns.
    pub rights: Rights,
    /// The `publication` link.
    pub publication: PublicationLink,
    /// The `href` of the `hint` link, expanded: the `hint_url` column.
    pub hint_url: String,
    /// The `href` of the `status` link, expanded; the licence has no such link
    /// without it.
    pub status_url: Option<String>,
    /// `encryption.user_key.text_hint`, the `text_hint` column.
    pub text_hint: String,
    /// The licence's `user`: the `user_id` and `user_clear` columns.
    pub user: UserRecord,
    /// The values for each profile the licence exists in, the default profile
    /// first: the `license_material` rows.
    pub materials: Vec<ProfileMaterial>,
    /// The `status` column.
    pub status: StoredStatus,
    /// When `status` last changed: the `status_updated` column.
    pub status_updated: Timestamp,
    /// The number of the record's version, which a change raises: the
    /// `version` column.
    pub version: u64,
    /// When the licence left `ready` and `active`: the `ended_at` column.
    pub ended_at: Option<Timestamp>,
}

impl fmt::Debug for LicenseRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let profiles: Vec<&str> = self
            .materials
            .iter()
            .map(|material| material.profile.as_str())
            .collect();
        f.debug_struct("LicenseRecord")
            .field("provider", &self.provider)
            .field("kind", &self.kind)
            .field("issued", &self.issued)
            .field("updated", &self.updated)
            .field("rights", &self.rights)
            .field("publication", &self.publication)
            .field("status", &self.status)
            .field("status_updated", &self.status_updated)
            .field("version", &self.version)
            .field("ended_at", &self.ended_at)
            .field("profiles", &profiles)
            .finish_non_exhaustive()
    }
}

impl LicenseRecord {
    /// The URI of the default profile: that of the first material.
    pub fn default_profile(&self) -> Option<&str> {
        self.materials
            .first()
            .map(|material| material.profile.as_str())
    }

    /// The values made with the profile of this URI.
    pub fn material(&self, profile: &str) -> Option<&ProfileMaterial> {
        self.materials
            .iter()
            .find(|material| material.profile == profile)
    }

    /// The License Document of this record in `profile`, ready to sign.
    ///
    /// The links are `publication`, then `status` when the record has a status
    /// URL, then `hint` (record 0020).
    ///
    /// # Errors
    ///
    /// [`RecordError::UnknownProfile`] if the record holds no material for
    /// `profile`; [`RecordError::MissingEncryptedValue`] or
    /// [`RecordError::UnexpectedEncryptedValue`] if the material and the user
    /// record disagree on which fields are encrypted; and
    /// [`RecordError::Build`] for a value the licence cannot carry.
    pub fn unsigned(&self, profile: &str) -> Result<UnsignedLicense, RecordError> {
        let material = self.material(profile).ok_or(RecordError::UnknownProfile)?;
        let license = NewLicense {
            id: self.id.to_string(),
            issued: self.issued,
            updated: self.updated,
            provider: self.provider.clone(),
            encryption: NewEncryption {
                profile: material.profile.clone(),
                content_key: material.content_key.clone(),
                content_key_algorithm: material.content_key_algorithm.clone(),
                text_hint: self.text_hint.clone(),
                user_key_algorithm: material.user_key_algorithm.clone(),
                key_check: material.key_check.clone(),
            },
            links: self.links(),
            rights: NewRights {
                print: self.rights.print,
                copy: self.rights.copy,
                start: self.rights.start,
                end: self.rights.end,
            },
            user: NewUser {
                id: self.user.id.clone(),
                email: user_value(
                    "user.email",
                    self.user.email.as_ref(),
                    material.email.as_deref(),
                )?,
                name: user_value(
                    "user.name",
                    self.user.name.as_ref(),
                    material.name.as_deref(),
                )?,
            },
        };
        Ok(license.build()?)
    }

    fn links(&self) -> Vec<NewLink> {
        let publication = NewLink {
            media_type: Some(self.publication.media_type.clone()),
            title: self.publication.title.clone(),
            length: Some(self.publication.length),
            hash: Some(self.publication.sha256),
            ..NewLink::new(LinkRelation::Publication, &self.publication.href)
        };
        let status = self.status_url.as_ref().map(|href| NewLink {
            media_type: Some(STATUS_MEDIA_TYPE.to_owned()),
            ..NewLink::new(LinkRelation::Status, href)
        });
        let hint = NewLink {
            media_type: Some(HINT_MEDIA_TYPE.to_owned()),
            ..NewLink::new(LinkRelation::Hint, &self.hint_url)
        };
        [Some(publication), status, Some(hint)]
            .into_iter()
            .flatten()
            .collect()
    }
}

fn user_value(
    field: &'static str,
    state: Option<&FieldState>,
    ciphertext: Option<&[u8]>,
) -> Result<Option<UserValue>, RecordError> {
    match (state, ciphertext) {
        (None, None) => Ok(None),
        (Some(FieldState::Clear(value)), None) => Ok(Some(UserValue::Clear(value.clone()))),
        (Some(FieldState::Encrypted), Some(ciphertext)) => {
            Ok(Some(UserValue::Encrypted(ciphertext.to_vec())))
        }
        (Some(FieldState::Encrypted), None) => Err(RecordError::MissingEncryptedValue { field }),
        (None | Some(FieldState::Clear(_)), Some(_)) => {
            Err(RecordError::UnexpectedEncryptedValue { field })
        }
    }
}

/// Why a record, or a part of one, was refused.
///
/// No message holds a value of the record.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum RecordError {
    /// A licence id is not written as [`LicenseId`] writes it.
    #[error("the licence id is not a lower-case UUID")]
    InvalidLicenseId,
    /// The record holds no material for the profile asked for.
    #[error("the record holds no material for the profile")]
    UnknownProfile,
    /// A user field is marked encrypted and the material holds no value for it.
    #[error("{field} is marked encrypted and the material holds no value for it")]
    MissingEncryptedValue {
        /// The user field.
        field: &'static str,
    },
    /// The material holds a value for a user field that is in clear or absent.
    #[error("the material holds a value for {field}, which is not marked encrypted")]
    UnexpectedEncryptedValue {
        /// The user field.
        field: &'static str,
    },
    /// The License Document cannot be built from the record's values.
    #[error(transparent)]
    Build(#[from] BuildError),
}

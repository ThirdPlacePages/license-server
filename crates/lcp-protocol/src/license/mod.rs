//! The License Document of LCP §3: who a publication is licensed to, under which rights, and the
//! keys that open it.
//!
//! [`parse_license`] reads one into a [`LicenseDocument`], which keeps the whole tree as read,
//! unknown members included, so that [`LicenseDocument::canonical_bytes`] covers what its signer
//! signed. What refuses a document and what only warns is recorded in decision record 0017
//! (`docs/decisions/0017-reading-and-canonicalising-documents.md`).
//!
//! Reading checks no signature, and compares no algorithm with the profile.
//!
//! [`NewLicense`] builds one of our own: an [`UnsignedLicense`], whose canonical form is signed
//! elsewhere, then the [`LicenseDocument`] that holds the signature.

use std::fmt;

use time::OffsetDateTime;

use crate::canonical::{self, CanonicalError, CanonicalForm};
use crate::json::{Object, Value};
use crate::link::Link;
use crate::violation::Violations;

mod build;
mod parse;

pub use build::{
    NewEncryption, NewLicense, NewRights, NewSignature, NewUser, UnsignedLicense, UserValue,
};
pub use parse::parse_license;

/// The media type of a License Document (LCP §3.2).
pub const LICENSE_MEDIA_TYPE: &str = "application/vnd.readium.lcp.license.v1.0+json";

/// A License Document that breaks no rule that refuses it.
///
/// Its signature has not been verified. [`Debug`](fmt::Debug) leaves out the licence id, the user,
/// the keys, the signature and the tree.
#[derive(Clone, PartialEq, Eq)]
pub struct LicenseDocument {
    json: Object,
    id: String,
    issued: OffsetDateTime,
    updated: Option<OffsetDateTime>,
    provider: String,
    encryption: Encryption,
    links: Vec<Link>,
    rights: Option<Rights>,
    user: Option<User>,
    signature: Signature,
    warnings: Violations,
}

impl LicenseDocument {
    /// The identifier of the licence.
    pub fn id(&self) -> &str {
        &self.id
    }

    /// When the licence was first issued.
    pub fn issued(&self) -> OffsetDateTime {
        self.issued
    }

    /// When the licence was last updated.
    pub fn updated(&self) -> Option<OffsetDateTime> {
        self.updated
    }

    /// The identifier of the provider.
    pub fn provider(&self) -> &str {
        &self.provider
    }

    /// The profile and the keys.
    pub fn encryption(&self) -> &Encryption {
        &self.encryption
    }

    /// The links, at least one with the relation `hint` and one with `publication`.
    pub fn links(&self) -> &[Link] {
        &self.links
    }

    /// The rights; `None` when the member is absent.
    pub fn rights(&self) -> Option<&Rights> {
        self.rights.as_ref()
    }

    /// The user; `None` when the member is absent.
    pub fn user(&self) -> Option<&User> {
        self.user.as_ref()
    }

    /// The signature, as read and not verified.
    pub fn signature(&self) -> &Signature {
        &self.signature
    }

    /// The breaches that did not refuse the document.
    pub fn warnings(&self) -> &Violations {
        &self.warnings
    }

    /// The whole tree as read, unknown members and `signature` included.
    pub fn as_json(&self) -> &Object {
        &self.json
    }

    /// LCP §5.3 over the tree without its top-level `signature` member (LCP-5.3-2): the bytes a
    /// signature covers, in the given form.
    ///
    /// Fails for a licence that holds a number that is not an integer, which cannot be verified
    /// (decision record 0010).
    pub fn canonical_bytes(&self, form: CanonicalForm) -> Result<Vec<u8>, CanonicalError> {
        let mut unsigned = self.json.clone();
        unsigned.members.retain(|(name, _)| name != "signature");
        canonical::canonical_bytes(&Value::Object(unsigned), form)
    }

    /// The tree, compact, members in their order ([`Value::to_json_bytes`]).
    pub fn to_json_bytes(&self) -> Vec<u8> {
        Value::Object(self.json.clone()).to_json_bytes()
    }
}

impl fmt::Debug for LicenseDocument {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("LicenseDocument")
            .field("issued", &self.issued)
            .field("updated", &self.updated)
            .field("provider", &self.provider)
            .field("profile", &self.encryption.profile)
            .field("links", &self.links)
            .field("rights", &self.rights)
            .field("warnings", &self.warnings)
            .finish_non_exhaustive()
    }
}

/// The `encryption` member of a License Document (LCP §3.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Encryption {
    profile: String,
    content_key: ContentKey,
    user_key: UserKey,
}

impl Encryption {
    /// The URI of the Encryption Profile.
    pub fn profile(&self) -> &str {
        &self.profile
    }

    /// The encrypted Content Key.
    pub fn content_key(&self) -> &ContentKey {
        &self.content_key
    }

    /// What is said about the User Key.
    pub fn user_key(&self) -> &UserKey {
        &self.user_key
    }
}

/// The `encryption.content_key` member (LCP §3.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentKey {
    encrypted_value: Vec<u8>,
    algorithm: String,
}

impl ContentKey {
    /// The Content Key, encrypted with the User Key.
    pub fn encrypted_value(&self) -> &[u8] {
        &self.encrypted_value
    }

    /// The URI of the algorithm that encrypted it.
    pub fn algorithm(&self) -> &str {
        &self.algorithm
    }
}

/// The `encryption.user_key` member (LCP §3.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UserKey {
    text_hint: String,
    algorithm: String,
    key_check: Vec<u8>,
}

impl UserKey {
    /// The hint shown to help the user remember the passphrase.
    pub fn text_hint(&self) -> &str {
        &self.text_hint
    }

    /// The URI of the algorithm that derives the User Key from the passphrase.
    pub fn algorithm(&self) -> &str {
        &self.algorithm
    }

    /// The licence's `id`, encrypted with the User Key.
    pub fn key_check(&self) -> &[u8] {
        &self.key_check
    }
}

/// The `rights` member (LCP §3.6). A right that is `None` is unconstrained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Rights {
    print: Option<u64>,
    copy: Option<u64>,
    start: Option<OffsetDateTime>,
    end: Option<OffsetDateTime>,
}

impl Rights {
    /// The most pages that can be printed; `None` also for a negative value.
    pub fn print(&self) -> Option<u64> {
        self.print
    }

    /// The most characters that can be copied; `None` also for a negative value.
    pub fn copy(&self) -> Option<u64> {
        self.copy
    }

    /// When the licence begins.
    pub fn start(&self) -> Option<OffsetDateTime> {
        self.start
    }

    /// When the licence ends.
    pub fn end(&self) -> Option<OffsetDateTime> {
        self.end
    }
}

/// The `user` member (LCP §3.7).
///
/// Each field is the string as stored: the ciphertext in Base64 when the field is encrypted.
/// [`Debug`](fmt::Debug) shows none of them.
#[derive(Clone, PartialEq, Eq)]
pub struct User {
    id: Option<String>,
    email: Option<String>,
    name: Option<String>,
    encrypted: Vec<String>,
}

impl User {
    /// The identifier of the user at the provider.
    pub fn id(&self) -> Option<&str> {
        self.id.as_deref()
    }

    /// The e-mail address.
    pub fn email(&self) -> Option<&str> {
        self.email.as_deref()
    }

    /// The name.
    pub fn name(&self) -> Option<&str> {
        self.name.as_deref()
    }

    /// The names of the encrypted fields; empty when the member is absent.
    pub fn encrypted(&self) -> &[String] {
        &self.encrypted
    }

    /// Whether `encrypted` lists `field`.
    pub fn is_encrypted(&self, field: &str) -> bool {
        self.encrypted.iter().any(|encrypted| encrypted == field)
    }
}

impl fmt::Debug for User {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("User").finish_non_exhaustive()
    }
}

/// The `signature` member (LCP §3.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Signature {
    algorithm: String,
    certificate: Vec<u8>,
    value: Vec<u8>,
}

impl Signature {
    /// The URI of the signature algorithm.
    pub fn algorithm(&self) -> &str {
        &self.algorithm
    }

    /// The Provider Certificate, in DER.
    pub fn certificate(&self) -> &[u8] {
        &self.certificate
    }

    /// The signature.
    pub fn value(&self) -> &[u8] {
        &self.value
    }
}

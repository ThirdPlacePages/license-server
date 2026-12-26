use std::fmt;

use super::LicenseDocument;
use super::parse::read_license;
use crate::build_error::{BuildError, Field, refuse_warnings};
use crate::canonical::{self, CanonicalError, CanonicalForm};
use crate::encoding::encode_base64;
use crate::json::{Array, Object, Value};
use crate::link::{LinkRelation, NewLink, check_distinct, integer, object, write_link};
use crate::text::{check_text, is_uri};
use crate::timestamp::Timestamp;

/// A License Document to build (LCP §3).
///
/// The keys, the key check and encrypted user values are given as bytes made elsewhere: nothing
/// here encrypts. [`Debug`](fmt::Debug) leaves out the licence id, the user and the keys.
#[derive(Clone, PartialEq, Eq)]
pub struct NewLicense {
    /// The identifier of the licence, not empty.
    pub id: String,
    /// When the licence was first issued.
    pub issued: Timestamp,
    /// When the licence was last updated.
    pub updated: Option<Timestamp>,
    /// The URI that identifies the provider.
    pub provider: String,
    /// The profile and the keys.
    pub encryption: NewEncryption,
    /// The links, in order: at least one `hint` and one `publication`, none templated.
    pub links: Vec<NewLink>,
    /// The rights; the member is omitted when none is set.
    pub rights: NewRights,
    /// The user; the member is omitted when no field is set.
    pub user: NewUser,
}

/// The `encryption` member to write (LCP §3.4).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewEncryption {
    /// The URI of the Encryption Profile.
    pub profile: String,
    /// The Content Key, encrypted with the User Key.
    pub content_key: Vec<u8>,
    /// The URI of the algorithm that encrypted it.
    pub content_key_algorithm: String,
    /// The hint shown to help the user remember the passphrase.
    pub text_hint: String,
    /// The URI of the algorithm that derives the User Key from the passphrase.
    pub user_key_algorithm: String,
    /// The licence's `id`, encrypted with the User Key.
    pub key_check: Vec<u8>,
}

/// The `rights` member to write (LCP §3.6). A right that is `None` is unconstrained.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct NewRights {
    /// The most pages that can be printed.
    pub print: Option<u64>,
    /// The most characters that can be copied.
    pub copy: Option<u64>,
    /// When the licence begins.
    pub start: Option<Timestamp>,
    /// When the licence ends.
    pub end: Option<Timestamp>,
}

/// The `user` member to write (LCP §3.7). [`Debug`](fmt::Debug) shows none of its fields.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct NewUser {
    /// The identifier of the user at the provider, always in clear.
    pub id: Option<String>,
    /// The e-mail address.
    pub email: Option<UserValue>,
    /// The name.
    pub name: Option<UserValue>,
}

/// A user field, in clear or encrypted. Encrypted fields are listed in `encrypted`.
/// [`Debug`](fmt::Debug) shows which it is, not the value.
#[derive(Clone, PartialEq, Eq)]
pub enum UserValue {
    /// The value itself.
    Clear(String),
    /// The IV followed by the ciphertext, under the User Key (record 0011).
    Encrypted(Vec<u8>),
}

/// The `signature` member to write (LCP §3.8).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewSignature {
    /// The URI of the signature algorithm.
    pub algorithm: String,
    /// The Provider Certificate, in DER.
    pub certificate: Vec<u8>,
    /// The signature.
    pub value: Vec<u8>,
}

/// A licence with every member but `signature`. [`Debug`](fmt::Debug) shows nothing of it.
#[derive(Clone, PartialEq, Eq)]
pub struct UnsignedLicense {
    json: Object,
}

impl fmt::Debug for NewLicense {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewLicense")
            .field("issued", &self.issued)
            .field("updated", &self.updated)
            .field("provider", &self.provider)
            .field("profile", &self.encryption.profile)
            .field("links", &self.links)
            .field("rights", &self.rights)
            .finish_non_exhaustive()
    }
}

impl fmt::Debug for NewUser {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewUser").finish_non_exhaustive()
    }
}

impl fmt::Debug for UserValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            UserValue::Clear(_) => "Clear(..)",
            UserValue::Encrypted(_) => "Encrypted(..)",
        })
    }
}

impl fmt::Debug for UnsignedLicense {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("UnsignedLicense").finish_non_exhaustive()
    }
}

impl NewLicense {
    /// Checks every value and writes the licence that is to be signed.
    pub fn build(self) -> Result<UnsignedLicense, BuildError> {
        check_text(&self.id, field("id"))?;
        check_filled(self.id.is_empty(), "id")?;
        check_uri(&self.provider, "provider")?;
        let encryption = self.encryption.write()?;
        let links = write_links(&self.links)?;
        let rights = self.rights.write();
        let user = self.user.write()?;

        Ok(UnsignedLicense {
            json: object([
                Some(("id", Value::String(self.id))),
                Some(("issued", date(self.issued))),
                self.updated.map(|updated| ("updated", date(updated))),
                Some(("provider", Value::String(self.provider))),
                Some(("encryption", encryption)),
                Some(("links", links)),
                rights.map(|rights| ("rights", rights)),
                user.map(|user| ("user", user)),
            ]),
        })
    }
}

impl NewEncryption {
    fn write(self) -> Result<Value, BuildError> {
        check_filled(
            self.content_key.is_empty(),
            "encryption.content_key.encrypted_value",
        )?;
        check_filled(self.key_check.is_empty(), "encryption.user_key.key_check")?;
        check_uri(&self.profile, "encryption.profile")?;
        check_uri(
            &self.content_key_algorithm,
            "encryption.content_key.algorithm",
        )?;
        check_uri(&self.user_key_algorithm, "encryption.user_key.algorithm")?;
        check_text(&self.text_hint, field("encryption.user_key.text_hint"))?;

        let content_key = object([
            Some(("encrypted_value", base64(&self.content_key))),
            Some(("algorithm", Value::String(self.content_key_algorithm))),
        ]);
        let user_key = object([
            Some(("text_hint", Value::String(self.text_hint))),
            Some(("algorithm", Value::String(self.user_key_algorithm))),
            Some(("key_check", base64(&self.key_check))),
        ]);
        Ok(Value::Object(object([
            Some(("profile", Value::String(self.profile))),
            Some(("content_key", Value::Object(content_key))),
            Some(("user_key", Value::Object(user_key))),
        ])))
    }
}

impl NewRights {
    fn write(self) -> Option<Value> {
        let rights = object([
            self.print.map(|print| ("print", integer(print))),
            self.copy.map(|copy| ("copy", integer(copy))),
            self.start.map(|start| ("start", date(start))),
            self.end.map(|end| ("end", date(end))),
        ]);
        (!rights.is_empty()).then_some(Value::Object(rights))
    }
}

impl NewUser {
    fn write(self) -> Result<Option<Value>, BuildError> {
        if let Some(id) = &self.id {
            check_text(id, field("user.id"))?;
        }
        let email = self
            .email
            .map(|email| email.write("user.email"))
            .transpose()?;
        let name = self.name.map(|name| name.write("user.name")).transpose()?;
        if self.id.is_none() && email.is_none() && name.is_none() {
            return Ok(None);
        }

        let encrypted: Vec<Value> = [("email", &email), ("name", &name)]
            .into_iter()
            .filter(|(_, written)| matches!(written, Some((_, true))))
            .map(|(member, _)| Value::String(member.to_owned()))
            .collect();
        Ok(Some(Value::Object(object([
            self.id.map(|id| ("id", Value::String(id))),
            email.map(|(email, _)| ("email", Value::String(email))),
            name.map(|(name, _)| ("name", Value::String(name))),
            (!encrypted.is_empty())
                .then_some(("encrypted", Value::Array(Array { items: encrypted }))),
        ]))))
    }
}

impl UserValue {
    fn write(self, name: &'static str) -> Result<(String, bool), BuildError> {
        match self {
            UserValue::Clear(text) => {
                check_text(&text, field(name))?;
                Ok((text, false))
            }
            UserValue::Encrypted(bytes) => {
                check_filled(bytes.is_empty(), name)?;
                Ok((encode_base64(&bytes), true))
            }
        }
    }
}

impl UnsignedLicense {
    /// The bytes to sign (LCP §5.4 step 1). Both forms give the same bytes for a built licence.
    pub fn canonical_bytes(&self, form: CanonicalForm) -> Result<Vec<u8>, CanonicalError> {
        canonical::canonical_bytes(&Value::Object(self.json.clone()), form)
    }

    /// The tree, without `signature`.
    pub fn as_json(&self) -> &Object {
        &self.json
    }

    /// The signed licence. The signature is not verified.
    pub fn with_signature(self, signature: NewSignature) -> Result<LicenseDocument, BuildError> {
        check_uri(&signature.algorithm, "signature.algorithm")?;
        check_filled(signature.certificate.is_empty(), "signature.certificate")?;
        check_filled(signature.value.is_empty(), "signature.value")?;

        let signature = object([
            Some(("algorithm", Value::String(signature.algorithm))),
            Some(("certificate", base64(&signature.certificate))),
            Some(("value", base64(&signature.value))),
        ]);
        let mut json = self.json;
        json.members
            .push(("signature".to_owned(), Value::Object(signature)));
        let document = read_license(json).map_err(BuildError::NotReadable)?;
        refuse_warnings(document.warnings())?;
        Ok(document)
    }
}

fn write_links(links: &[NewLink]) -> Result<Value, BuildError> {
    let items = links
        .iter()
        .enumerate()
        .map(|(index, link)| write_link(link, index, false))
        .collect::<Result<Vec<_>, _>>()?;
    for rel in [LinkRelation::Hint, LinkRelation::Publication] {
        if !links.iter().any(|link| link.rel == rel) {
            return Err(BuildError::MissingLink { rel });
        }
    }
    check_distinct(&items)?;
    Ok(Value::Array(Array { items }))
}

fn field(name: &'static str) -> Field {
    Field { name, index: None }
}

fn check_filled(is_empty: bool, name: &'static str) -> Result<(), BuildError> {
    if is_empty {
        return Err(BuildError::Empty { field: field(name) });
    }
    Ok(())
}

fn check_uri(value: &str, name: &'static str) -> Result<(), BuildError> {
    check_text(value, field(name))?;
    if !is_uri(value) {
        return Err(BuildError::NotUri { field: field(name) });
    }
    Ok(())
}

fn date(value: Timestamp) -> Value {
    Value::String(value.to_string())
}

fn base64(bytes: &[u8]) -> Value {
    Value::String(encode_base64(bytes))
}

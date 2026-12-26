//! Sealing of data at rest with AES-256-GCM under a key-encryption key
//! (record 0012, Keys at rest).
//!
//! Every seal takes a fresh 96-bit nonce from the operating system, and the
//! sealed value carries the ID of the key that sealed it. The associated data
//! binds a value to the row it belongs to, so a value copied to another row
//! does not open:
//!
//! - for a publication's Content Key, the publication id;
//! - for a licence's material (encrypted `content_key`, `key_check` and user
//!   fields), the licence id and the profile URI.

use aws_lc_rs::aead::{self, Aad, LessSafeKey, Nonce, UnboundKey};
use zeroize::Zeroizing;

use crate::error::CryptoError;
use crate::random;

const TAG_LEN: usize = 16;
const KEY_ID_MAX: usize = 64;

/// The ID of a key-encryption key: 1 to 64 characters of
/// `A-Z a-z 0-9 . _ -`. It is not secret.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyId(String);

impl KeyId {
    /// The key ID `id`.
    ///
    /// # Errors
    ///
    /// [`CryptoError::InvalidKeyId`] if `id` is empty, longer than 64
    /// characters or holds another character.
    pub fn new(id: &str) -> Result<Self, CryptoError> {
        let valid = !id.is_empty()
            && id.len() <= KEY_ID_MAX
            && id
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'-'));
        if valid {
            Ok(Self(id.to_owned()))
        } else {
            Err(CryptoError::InvalidKeyId)
        }
    }

    /// The key ID as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl std::fmt::Display for KeyId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

/// A value sealed with AES-256-GCM.
///
/// How the three fields are stored is the caller's choice.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SealedValue {
    /// The ID of the key that sealed the value.
    pub key_id: KeyId,
    /// The 96-bit nonce of the seal.
    pub nonce: [u8; 12],
    /// The ciphertext followed by the 16-byte authentication tag.
    pub ciphertext: Vec<u8>,
}

/// A 32-byte AES-256-GCM key-encryption key with its ID.
pub struct KeyEncryptionKey {
    id: KeyId,
    key: LessSafeKey,
}

impl KeyEncryptionKey {
    /// The key-encryption key with these bytes.
    ///
    /// `key` is moved in by copy: the caller's array is a copy this type
    /// cannot zeroise. Prefer [`KeyEncryptionKey::from_slice`] over a
    /// [`Zeroizing`] buffer.
    ///
    /// # Errors
    ///
    /// [`CryptoError::KeyLength`] if the key is refused.
    pub fn new(id: KeyId, key: [u8; 32]) -> Result<Self, CryptoError> {
        let key = Zeroizing::new(key);
        Self::from_slice(id, key.as_slice())
    }

    /// The key-encryption key with these bytes.
    ///
    /// # Errors
    ///
    /// [`CryptoError::KeyLength`] unless `key` is 32 bytes long.
    pub fn from_slice(id: KeyId, key: &[u8]) -> Result<Self, CryptoError> {
        let length_error = CryptoError::KeyLength {
            what: "key-encryption key",
            expected: 32,
            actual: key.len(),
        };
        if key.len() != 32 {
            return Err(length_error);
        }
        let copy = Zeroizing::new(key.to_vec());
        let unbound = UnboundKey::new(&aead::AES_256_GCM, &copy).map_err(|_| length_error)?;
        Ok(Self {
            id,
            key: LessSafeKey::new(unbound),
        })
    }

    /// The ID of the key.
    pub fn id(&self) -> &KeyId {
        &self.id
    }

    /// Seals `plaintext` with a fresh random nonce, binding it to
    /// `associated_data`.
    ///
    /// # Errors
    ///
    /// [`CryptoError::Random`] if the operating system's generator fails, and
    /// [`CryptoError::Seal`] if sealing fails.
    pub fn seal(
        &self,
        plaintext: &[u8],
        associated_data: &[u8],
    ) -> Result<SealedValue, CryptoError> {
        let mut nonce = [0u8; 12];
        random::fill(&mut nonce)?;
        self.seal_with_nonce(nonce, plaintext, associated_data)
    }

    pub(crate) fn seal_with_nonce(
        &self,
        nonce: [u8; 12],
        plaintext: &[u8],
        associated_data: &[u8],
    ) -> Result<SealedValue, CryptoError> {
        let mut buf = Vec::with_capacity(plaintext.len() + TAG_LEN);
        buf.extend_from_slice(plaintext);
        let sealed = self.key.seal_in_place_append_tag(
            Nonce::assume_unique_for_key(nonce),
            Aad::from(associated_data),
            &mut buf,
        );
        if sealed.is_err() {
            zeroize::Zeroize::zeroize(&mut buf);
            return Err(CryptoError::Seal);
        }
        Ok(SealedValue {
            key_id: self.id.clone(),
            nonce,
            ciphertext: buf,
        })
    }

    /// Opens a value sealed under this key with `associated_data`.
    ///
    /// # Errors
    ///
    /// [`CryptoError::KeyIdMismatch`] if the value names another key ID, and
    /// [`CryptoError::Open`] if the key, the associated data or the value is
    /// wrong.
    pub fn open(
        &self,
        sealed: &SealedValue,
        associated_data: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
        if sealed.key_id != self.id {
            return Err(CryptoError::KeyIdMismatch);
        }
        let mut buf = Zeroizing::new(sealed.ciphertext.clone());
        let len = self
            .key
            .open_in_place(
                Nonce::assume_unique_for_key(sealed.nonce),
                Aad::from(associated_data),
                buf.as_mut_slice(),
            )
            .map_err(|_| CryptoError::Open)?
            .len();
        buf.truncate(len);
        Ok(buf)
    }
}

impl std::fmt::Debug for KeyEncryptionKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("KeyEncryptionKey")
            .field("id", &self.id)
            .field("key", &format_args!("<redacted>"))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(hex_text: &str) -> Vec<u8> {
        hex::decode(hex_text).unwrap()
    }

    /// NIST CAVP `gcmEncryptExtIV256.rsp`, `[Keylen = 256] [IVlen = 96]
    /// [PTlen = 128] [AADlen = 128] [Taglen = 128]`, `Count = 0`.
    #[test]
    fn gcm_kat() {
        let kek = KeyEncryptionKey::from_slice(
            KeyId::new("nist").unwrap(),
            &bytes("92e11dcdaa866f5ce790fd24501f92509aacf4cb8b1339d50c9c1240935dd08b"),
        )
        .unwrap();
        let nonce: [u8; 12] = bytes("ac93a1a6145299bde902f21a").try_into().unwrap();
        let plaintext = bytes("2d71bcfa914e4ac045b2aa60955fad24");
        let aad = bytes("1e0889016f67601c8ebea4943bc23ad6");
        let sealed = kek.seal_with_nonce(nonce, &plaintext, &aad).unwrap();
        assert_eq!(
            sealed.ciphertext,
            bytes("8995ae2e6df3dbf96fac7b7137bae67feca5aa77d51d4a0a14d9c51e1da474ab")
        );
        assert_eq!(
            kek.open(&sealed, &aad).unwrap().as_slice(),
            plaintext.as_slice()
        );
    }
}

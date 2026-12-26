//! Secret key types.
//!
//! Each type holds 32 bytes in a [`Zeroizing`] buffer, so the bytes are
//! overwritten when it is dropped. `Debug` writes the type name and
//! `<redacted>`; there is no `Display`, `Clone`, comparison or serialisation.
//!
//! ```compile_fail
//! let key = lcp_crypto::secret::ContentKey::from_bytes([0; 32]);
//! let _ = format!("{}", key);
//! ```

use base64::Engine as _;
use zeroize::{ZeroizeOnDrop, Zeroizing};

use crate::error::CryptoError;
use crate::{hash, random};

macro_rules! secret_key {
    ($(#[$doc:meta])* $name:ident, $what:literal) => {
        $(#[$doc])*
        pub struct $name(Zeroizing<[u8; 32]>);

        impl $name {
            /// The length of the key, in bytes.
            pub const LEN: usize = 32;

            /// The key with these bytes.
            ///
            /// `bytes` is moved in by copy: the caller's array is a copy this
            /// type cannot zeroise.
            pub fn from_bytes(bytes: [u8; 32]) -> Self {
                Self(Zeroizing::new(bytes))
            }

            /// The key with these bytes.
            ///
            /// # Errors
            ///
            /// [`CryptoError::KeyLength`] unless `bytes` is 32 bytes long.
            pub fn from_slice(bytes: &[u8]) -> Result<Self, CryptoError> {
                let mut key = Zeroizing::new([0u8; 32]);
                if bytes.len() != Self::LEN {
                    return Err(CryptoError::KeyLength {
                        what: $what,
                        expected: Self::LEN,
                        actual: bytes.len(),
                    });
                }
                key.copy_from_slice(bytes);
                Ok(Self(key))
            }

            /// The bytes of the key.
            pub fn expose_secret(&self) -> &[u8; 32] {
                &self.0
            }
        }

        impl std::fmt::Debug for $name {
            fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
                f.write_str(concat!(stringify!($name), "(<redacted>)"))
            }
        }

        impl ZeroizeOnDrop for $name {}
    };
}

secret_key!(
    /// The AES-256 key that encrypts a publication's resources (LCP §6.3,
    /// LCP-6.3-2).
    ContentKey,
    "content key"
);

secret_key!(
    /// The User Key: the SHA-256 hash of the user's passphrase (LCP §4.2,
    /// LCP-4.2-3).
    UserKey,
    "user key"
);

secret_key!(
    /// The key that encrypts the values of a licence: `content_key`,
    /// `key_check` and the encrypted user fields. It is derived from the
    /// User Key by the encryption profile.
    LicenseKey,
    "licence key"
);

impl ContentKey {
    /// A fresh Content Key of 32 random bytes.
    ///
    /// # Errors
    ///
    /// [`CryptoError::Random`] if the operating system's generator fails.
    pub fn generate() -> Result<Self, CryptoError> {
        let mut key = Zeroizing::new([0u8; 32]);
        random::fill(key.as_mut_slice())?;
        Ok(Self(key))
    }
}

impl UserKey {
    /// The User Key of a passphrase: SHA-256 of its UTF-8 bytes, with no
    /// trimming or normalisation before hashing (LCP-4.2-3, LCP-4.2-5).
    pub fn from_passphrase(passphrase: &str) -> Self {
        Self(Zeroizing::new(hash::sha256(passphrase.as_bytes())))
    }

    /// The User Key written as exactly 64 hexadecimal digits, in either case
    /// (record 0012).
    ///
    /// # Errors
    ///
    /// [`CryptoError::Encoding`] if `text` is not 64 hexadecimal digits.
    pub fn from_hex(text: &str) -> Result<Self, CryptoError> {
        let mut key = Zeroizing::new([0u8; 32]);
        hex::decode_to_slice(text, key.as_mut_slice()).map_err(|_| CryptoError::Encoding {
            what: "user key",
            encoding: "hexadecimal of 32 bytes",
        })?;
        Ok(Self(key))
    }

    /// The User Key written in padded Base64 of the standard alphabet
    /// (record 0012).
    ///
    /// # Errors
    ///
    /// [`CryptoError::Encoding`] if `text` is not padded standard Base64, and
    /// [`CryptoError::KeyLength`] if it does not decode to 32 bytes.
    pub fn from_base64(text: &str) -> Result<Self, CryptoError> {
        let decoded = Zeroizing::new(
            base64::engine::general_purpose::STANDARD
                .decode(text)
                .map_err(|_| CryptoError::Encoding {
                    what: "user key",
                    encoding: "padded standard Base64",
                })?,
        );
        Self::from_slice(&decoded)
    }
}

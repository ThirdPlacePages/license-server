//! The encrypted values of a licence: `content_key/encrypted_value`,
//! `user_key/key_check` and the encrypted user fields, each in the value
//! format of [`crate::value`] under the key of the licence's values.
//!
//! The functions take and give raw bytes, IV ‖ ciphertext; the licence
//! carries them in Base64, which the caller applies.

use aws_lc_rs::constant_time;

use crate::error::CryptoError;
use crate::secret::{ContentKey, LicenseKey};
use crate::value::{decrypt_value, encrypt_value};

/// The `content_key/encrypted_value` of a licence: the Content Key encrypted
/// under `key`, 64 bytes (LCP §3.4, LCP-3.4-5).
///
/// # Errors
///
/// [`CryptoError::Random`] if the operating system's generator fails.
pub fn encrypt_content_key(
    key: &LicenseKey,
    content_key: &ContentKey,
) -> Result<Vec<u8>, CryptoError> {
    encrypt_value(key, content_key.expose_secret())
}

/// The Content Key in a licence's `content_key/encrypted_value` (LCP-3.4-5).
///
/// # Errors
///
/// The errors of [`decrypt_value`], and [`CryptoError::KeyLength`] unless it
/// decrypts to 32 bytes.
pub fn decrypt_content_key(key: &LicenseKey, value: &[u8]) -> Result<ContentKey, CryptoError> {
    let plaintext = decrypt_value(key, value)?;
    ContentKey::from_slice(&plaintext)
}

/// The `user_key/key_check` of a licence: the UTF-8 bytes of its `id`, as
/// written, encrypted under `key` (LCP §3.4, LCP-3.4-11, LCP-3.4-12).
///
/// # Errors
///
/// [`CryptoError::Random`] if the operating system's generator fails.
pub fn key_check(key: &LicenseKey, license_id: &str) -> Result<Vec<u8>, CryptoError> {
    encrypt_value(key, license_id.as_bytes())
}

/// Checks that a `key_check` is the licence `id` encrypted under `key`
/// (LCP-3.4-11), comparing in constant time.
///
/// # Errors
///
/// [`CryptoError::KeyCheckMismatch`] for any failure: a malformed value, an
/// invalid pad length or another plaintext give the same error, so a caller
/// cannot tell which.
pub fn verify_key_check(
    key: &LicenseKey,
    license_id: &str,
    value: &[u8],
) -> Result<(), CryptoError> {
    let plaintext = decrypt_value(key, value).map_err(|_| CryptoError::KeyCheckMismatch)?;
    constant_time::verify_slices_are_equal(&plaintext, license_id.as_bytes())
        .map_err(|_| CryptoError::KeyCheckMismatch)
}

/// An encrypted user field: the UTF-8 bytes of `value` encrypted under `key`
/// with the `content_key` algorithm (LCP §3.7, LCP-3.7-10).
///
/// # Errors
///
/// [`CryptoError::Random`] if the operating system's generator fails.
pub fn encrypt_user_field(key: &LicenseKey, value: &str) -> Result<Vec<u8>, CryptoError> {
    encrypt_value(key, value.as_bytes())
}

/// The text of an encrypted user field (LCP-3.7-10).
///
/// # Errors
///
/// The errors of [`decrypt_value`], and [`CryptoError::NotUtf8`] unless it
/// decrypts to UTF-8.
pub fn decrypt_user_field(key: &LicenseKey, value: &[u8]) -> Result<String, CryptoError> {
    let plaintext = decrypt_value(key, value)?;
    let text =
        std::str::from_utf8(&plaintext).map_err(|_| CryptoError::NotUtf8 { what: "user field" })?;
    Ok(text.to_owned())
}

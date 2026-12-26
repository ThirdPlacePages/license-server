//! The error type of the crate.

/// A cryptographic operation that failed.
///
/// Messages say what failed and never contain a key, a plaintext, a
/// ciphertext or any other input value.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum CryptoError {
    /// The operating system's random number generator failed.
    #[error("the operating system's random number generator failed")]
    Random,
    /// A key had the wrong number of bytes.
    #[error("the {what} must be {expected} bytes, not {actual}")]
    KeyLength {
        /// The kind of key.
        what: &'static str,
        /// The length required, in bytes.
        expected: usize,
        /// The length given, in bytes.
        actual: usize,
    },
    /// A text was not valid in its encoding.
    #[error("the {what} is not valid {encoding}")]
    Encoding {
        /// What the text holds.
        what: &'static str,
        /// The encoding expected.
        encoding: &'static str,
    },
    /// A ciphertext was shorter than an IV and one block, or not a whole
    /// number of blocks.
    #[error("the ciphertext is not an IV followed by whole blocks")]
    MalformedCiphertext,
    /// The pad length in the last decrypted byte was out of range.
    #[error("the decrypted value has an invalid pad length")]
    InvalidPadding,
    /// A `key_check` did not decrypt to the expected value.
    #[error("the key check does not match")]
    KeyCheckMismatch,
    /// A decrypted value was not UTF-8.
    #[error("the decrypted {what} is not UTF-8")]
    NotUtf8 {
        /// What the value holds.
        what: &'static str,
    },
    /// A key ID was empty, too long or held a character outside
    /// `A-Z a-z 0-9 . _ -`.
    #[error("the key ID must be 1 to 64 characters of A-Z, a-z, 0-9, '.', '_' or '-'")]
    InvalidKeyId,
    /// A sealed value names another key-encryption key.
    #[error("the sealed value was sealed under another key ID")]
    KeyIdMismatch,
    /// Sealing failed.
    #[error("the value could not be sealed")]
    Seal,
    /// Opening a sealed value failed.
    #[error("the sealed value could not be opened: wrong key, associated data or value")]
    Open,
}

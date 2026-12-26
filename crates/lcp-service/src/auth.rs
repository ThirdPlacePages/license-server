//! The admin API's bearer tokens (record 0015, Admin access).
//!
//! The settings hold the SHA-256 of each token, never the token. A presented
//! token is hashed and compared with every configured hash in constant time.

use std::fmt;

use lcp_crypto::error::CryptoError;
use lcp_crypto::hash::sha256;
use subtle::{Choice, ConstantTimeEq};
use zeroize::Zeroizing;

const TOKEN_BYTES: usize = 32;

/// Why the configured token hashes were refused. No variant holds a hash.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum AuthError {
    /// No token hash was given.
    #[error("no admin token hash is configured")]
    NoToken,
    /// A hash is not 64 hex digits.
    #[error("admin token hash {index} is not 64 hex digits")]
    InvalidHash {
        /// The position of the hash among those given, from 0.
        index: usize,
    },
}

/// The hashes of the admin tokens: at least one.
///
/// `Debug` shows their number only.
#[derive(Clone)]
pub struct AdminTokens {
    hashes: Vec<[u8; 32]>,
}

impl AdminTokens {
    /// The tokens whose SHA-256 are `hashes`, each written as 64 hex digits of
    /// either case.
    ///
    /// # Errors
    ///
    /// [`AuthError::NoToken`] for an empty list and [`AuthError::InvalidHash`]
    /// for a hash that is not 64 hex digits.
    pub fn from_hex_hashes(hashes: &[String]) -> Result<Self, AuthError> {
        if hashes.is_empty() {
            return Err(AuthError::NoToken);
        }
        let hashes = hashes
            .iter()
            .enumerate()
            .map(|(index, text)| {
                let mut hash = [0; 32];
                hex::decode_to_slice(text, &mut hash)
                    .map_err(|_| AuthError::InvalidHash { index })?;
                Ok(hash)
            })
            .collect::<Result<_, _>>()?;
        Ok(Self { hashes })
    }

    /// The number of tokens.
    pub fn len(&self) -> usize {
        self.hashes.len()
    }

    /// Whether there is no token, which [`Self::from_hex_hashes`] never builds.
    pub fn is_empty(&self) -> bool {
        self.hashes.is_empty()
    }

    /// Whether `presented` is one of the tokens.
    ///
    /// Its SHA-256 is compared with every configured hash in constant time,
    /// without stopping at a match. An empty token is never one.
    pub fn verify(&self, presented: &str) -> bool {
        if presented.is_empty() {
            return false;
        }
        let hash = sha256(presented.as_bytes());
        self.hashes
            .iter()
            .fold(Choice::from(0), |matched, expected| {
                matched | expected.as_slice().ct_eq(hash.as_slice())
            })
            .into()
    }
}

impl fmt::Debug for AdminTokens {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("AdminTokens")
            .field("tokens", &self.hashes.len())
            .finish()
    }
}

/// A new admin token and the hash to put in the settings.
///
/// `Debug` shows neither.
pub struct NewToken {
    /// The token, which the client sends and the server never keeps.
    pub token: Zeroizing<String>,
    /// The SHA-256 of the token in lower-case hex, for the settings.
    pub sha256_hex: String,
}

impl fmt::Debug for NewToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("NewToken").finish_non_exhaustive()
    }
}

/// A new token: 32 random bytes written as 64 lower-case hex digits (record
/// 0015), with the SHA-256 of those digits.
///
/// # Errors
///
/// [`CryptoError::Random`] if the operating system's generator fails.
pub fn new_token() -> Result<NewToken, CryptoError> {
    let mut bytes = Zeroizing::new([0; TOKEN_BYTES]);
    lcp_crypto::random::fill(bytes.as_mut_slice())?;
    let token = Zeroizing::new(hex::encode(bytes.as_slice()));
    let sha256_hex = hex::encode(sha256(token.as_bytes()));
    Ok(NewToken { token, sha256_hex })
}

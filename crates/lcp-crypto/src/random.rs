//! Random bytes from the operating system.

use crate::error::CryptoError;

/// Fills `dest` with random bytes from the operating system, through
/// `getrandom`.
///
/// Content Keys, IVs and AES-GCM nonces all come from here. There is no
/// fallback generator: a failure of the operating system is an error.
///
/// # Errors
///
/// [`CryptoError::Random`] if the operating system's generator fails.
pub fn fill(dest: &mut [u8]) -> Result<(), CryptoError> {
    getrandom::fill(dest).map_err(|_| CryptoError::Random)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fills_with_distinct_bytes() {
        let mut a = [0u8; 32];
        let mut b = [0u8; 32];
        fill(&mut a).unwrap();
        fill(&mut b).unwrap();
        assert_ne!(a, b);
    }
}

//! The AES-256-CBC value format of the basic encryption profile: the format of
//! a licence's `content_key`, `key_check` and encrypted user fields (LCP §6.3,
//! LCP-6.3-3; XML Encryption 1.1 §5.2).
//!
//! A value is a 16-byte IV followed by the ciphertext of the padded
//! plaintext. Encryption takes a fresh random IV and pads with N bytes each of
//! value N, 1 ≤ N ≤ 16 (PKCS#7, one of the paddings XML Encryption 1.1 §5.2.1
//! allows). Decryption reads the last byte N, checks 1 ≤ N ≤ 16 and N ≤ the
//! decrypted length, and removes N bytes without checking the other pad bytes,
//! so values padded with arbitrary bytes decrypt too (record 0012).
//!
//! AES-CBC has no integrity check: a value decrypted under the wrong key
//! usually fails on its pad length, but may decrypt to garbage. A failed
//! decryption says nothing about the key; the licence's `key_check` is how a
//! key is checked.

use aes::Aes256;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use zeroize::Zeroizing;

use crate::error::CryptoError;
use crate::padding::{self, BLOCK};
use crate::random;
use crate::secret::LicenseKey;

/// The length of the value that encrypts `plaintext_len` bytes: the IV and
/// the padded plaintext, `16 + 16 * (n / 16 + 1)`. `None` if it overflows.
pub const fn encrypted_value_len(plaintext_len: usize) -> Option<usize> {
    let Some(blocks) = (plaintext_len / BLOCK).checked_add(1) else {
        return None;
    };
    let Some(padded) = blocks.checked_mul(BLOCK) else {
        return None;
    };
    padded.checked_add(BLOCK)
}

/// Encrypts `plaintext` under `key` with a fresh random IV, giving IV ‖
/// ciphertext with PKCS#7 pad bytes.
///
/// # Errors
///
/// [`CryptoError::Random`] if the operating system's generator fails.
pub fn encrypt_value(key: &LicenseKey, plaintext: &[u8]) -> Result<Vec<u8>, CryptoError> {
    let mut iv = [0u8; BLOCK];
    random::fill(&mut iv)?;
    Ok(encrypt_with_iv(key.expose_secret(), &iv, plaintext))
}

pub(crate) fn encrypt_with_iv(key: &[u8; 32], iv: &[u8; BLOCK], plaintext: &[u8]) -> Vec<u8> {
    let mut encryptor = cbc::Encryptor::<Aes256>::new(&(*key).into(), &(*iv).into());
    let mut out = Vec::with_capacity(encrypted_value_len(plaintext.len()).unwrap_or_default());
    out.extend_from_slice(iv);
    let mut block = Zeroizing::new([0u8; BLOCK]);
    let (blocks, tail) = plaintext.as_chunks::<BLOCK>();
    for chunk in blocks {
        *block = *chunk;
        encryptor.encrypt_block((&mut *block).into());
        out.extend_from_slice(block.as_slice());
    }
    if let Some(last) = padding::padded_final_block(tail) {
        *block = last;
        encryptor.encrypt_block((&mut *block).into());
        out.extend_from_slice(block.as_slice());
    }
    out
}

/// Decrypts a value, IV ‖ ciphertext, under `key`, and removes its pad bytes.
///
/// # Errors
///
/// [`CryptoError::MalformedCiphertext`] unless `value` is at least 32 bytes
/// and a whole number of blocks; [`CryptoError::InvalidPadding`] if the pad
/// length is out of range, which is also what a wrong key usually gives.
pub fn decrypt_value(key: &LicenseKey, value: &[u8]) -> Result<Zeroizing<Vec<u8>>, CryptoError> {
    if value.len() < 2 * BLOCK || !value.len().is_multiple_of(BLOCK) {
        return Err(CryptoError::MalformedCiphertext);
    }
    let (iv, ciphertext) = value
        .split_first_chunk::<BLOCK>()
        .ok_or(CryptoError::MalformedCiphertext)?;
    let mut decryptor =
        cbc::Decryptor::<Aes256>::new(&(*key.expose_secret()).into(), &(*iv).into());
    let mut plaintext = Zeroizing::new(ciphertext.to_vec());
    for block in plaintext.as_chunks_mut::<BLOCK>().0 {
        decryptor.decrypt_block(block.into());
    }
    let last = plaintext
        .last_chunk::<BLOCK>()
        .ok_or(CryptoError::MalformedCiphertext)?;
    let pad = padding::pad_len(last, plaintext.len())?;
    let len = plaintext.len() - pad;
    plaintext.truncate(len);
    Ok(plaintext)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(hex_text: &str) -> Vec<u8> {
        hex::decode(hex_text).unwrap()
    }

    fn array<const N: usize>(hex_text: &str) -> [u8; N] {
        bytes(hex_text).try_into().unwrap()
    }

    /// NIST CAVP `CBCMMT256.rsp`, `[ENCRYPT]`, COUNT 0 to 2: key, IV,
    /// plaintext, ciphertext.
    const CBCMMT256: [(&str, &str, &str, &str); 3] = [
        (
            "6ed76d2d97c69fd1339589523931f2a6cff554b15f738f21ec72dd97a7330907",
            "851e8764776e6796aab722dbb644ace8",
            "6282b8c05c5c1530b97d4816ca434762",
            "6acc04142e100a65f51b97adf5172c41",
        ),
        (
            "dce26c6b4cfb286510da4eecd2cffe6cdf430f33db9b5f77b460679bd49d13ae",
            "fdeaa134c8d7379d457175fd1a57d3fc",
            "50e9eee1ac528009e8cbcd356975881f957254b13f91d7c6662d10312052eb00",
            "2fa0df722a9fd3b64cb18fb2b3db55ff2267422757289413f8f657507412a64c",
        ),
        (
            "fe8901fecd3ccd2ec5fdc7c7a0b50519c245b42d611a5ef9e90268d59f3edf33",
            "bd416cb3b9892228d8f1df575692e4d0",
            "8d3aa196ec3d7c9b5bb122e7fe77fb1295a6da75abe5d3a510194d3a8a4157d5c89d40619716619859da3ec9b247ced9",
            "608e82c7ab04007adb22e389a44797fed7de090c8c03ca8a2c5acd9e84df37fbc58ce8edb293e98f02b640d6d1d72464",
        ),
    ];

    #[test]
    fn cbcmmt256_encrypt() {
        for (key, iv, plaintext, ciphertext) in CBCMMT256 {
            let iv_bytes = bytes(iv);
            let ciphertext = bytes(ciphertext);
            let out = encrypt_with_iv(&array(key), &array(iv), &bytes(plaintext));
            assert_eq!(&out[..BLOCK], iv_bytes.as_slice());
            assert_eq!(&out[BLOCK..BLOCK + ciphertext.len()], ciphertext.as_slice());
            assert_eq!(out.len(), BLOCK + ciphertext.len() + BLOCK);
        }
    }

    /// The throwaway key and IV of the OpenSSL vectors (`tests/fixtures/README.md`).
    const OPENSSL_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
    const OPENSSL_IV: &str = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";

    const IDENTIFIER_NEEDING_12_PAD_BYTES: &[u8] = b"3f2a8c1e-5b7d-4e9a-8c6f-1d2e3b4a5c6d";
    const KEY_LIKE_32_BYTES_NEEDING_A_PAD_BLOCK: &[u8] = b"k3y-l1ke-plaintext-of-32-bytes!!";

    #[test]
    fn encrypted_value_len_overflows_to_none() {
        assert_eq!(encrypted_value_len(0), Some(32));
        assert_eq!(encrypted_value_len(15), Some(32));
        assert_eq!(encrypted_value_len(16), Some(48));
        assert_eq!(encrypted_value_len(usize::MAX), None);
    }

    #[test]
    fn openssl_encrypt_vectors() {
        let key = array(OPENSSL_KEY);
        let iv = array(OPENSSL_IV);
        assert_eq!(
            encrypt_with_iv(&key, &iv, IDENTIFIER_NEEDING_12_PAD_BYTES),
            bytes(concat!(
                "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf",
                "e5a6ea5c6be7e63452ac57a3fb41100f04eef9e33cf36c146031cc187374f86d",
                "38a6fb33215f346b9e7adfbf5b34dd7b"
            ))
        );
        assert_eq!(
            encrypt_with_iv(&key, &iv, KEY_LIKE_32_BYTES_NEEDING_A_PAD_BLOCK),
            bytes(concat!(
                "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf",
                "23b911b4cec1f70aa19d5471cc1ad9f1c70496b0888edae649ca4682df97b899",
                "c7a29be7794a74512252dededdad7710"
            ))
        );
    }
}

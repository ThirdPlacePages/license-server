//! Known-answer tests of `lcp-crypto` against NIST CAVP and OpenSSL vectors, and its handling of malformed values, keys and key IDs.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use cbc::cipher::{BlockModeDecrypt, KeyIvInit, block_padding::Pkcs7};
use lcp_crypto::error::CryptoError;
use lcp_crypto::hash::{self, Sha256};
use lcp_crypto::seal::{KeyEncryptionKey, KeyId};
use lcp_crypto::secret::{ContentKey, LicenseKey, UserKey};
use lcp_crypto::value::{decrypt_value, encrypt_value, encrypted_value_len};
use proptest::prelude::*;

fn bytes(hex_text: &str) -> Vec<u8> {
    hex::decode(hex_text).unwrap()
}

/// NIST CAVP `SHA256ShortMsg.rsp`, `Len = 0`, `8`, `16` and `512`: message, digest.
const SHA256_SHORT_MSG: [(&str, &str); 4] = [
    (
        "",
        "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855",
    ),
    (
        "d3",
        "28969cdfa74a12c82f3bad960b0b000aca2ac329deea5c2328ebc6f2ba9802c1",
    ),
    (
        "11af",
        "5ca7133fa735326081558ac312c620eeca9970d1e70a4b95533d956f072d1f98",
    ),
    (
        "5a86b737eaea8ee976a0a24da63e7ed7eefad18a101c1211e2b3650c5187c2a8a650547208251f6d4237e661c7bf4c77f335390394c37fa1a9f9be836ac28509",
        "42e61e174fbb3897d6dd6cef3dd2802fe67b331953b06114a65c772859dfc1aa",
    ),
];

#[test]
fn sha256_short_msg() {
    for (msg, md) in SHA256_SHORT_MSG {
        let msg = bytes(msg);
        let md = bytes(md);
        assert_eq!(hash::sha256(&msg).as_slice(), md.as_slice());
        let (first, second) = msg.split_at(msg.len() / 2);
        let mut hasher = Sha256::new();
        hasher.update(first);
        hasher.update(second);
        assert_eq!(hasher.finalize().as_slice(), md.as_slice());
        let mut hasher = Sha256::default();
        std::io::copy(&mut msg.as_slice(), &mut hasher).unwrap();
        assert_eq!(hasher.finalize().as_slice(), md.as_slice());
    }
}

/// (e): `printf '%s' 'pässphrase ' | openssl dgst -sha256`.
const OPENSSL_PASSPHRASE_SHA256: &str =
    "7d830aa23b09e84b34563d62395306a8335383731bfed03aaeee900bf7ba82f4";

#[test]
fn user_key_from_passphrase_matches_openssl() {
    let key = UserKey::from_passphrase("pässphrase ");
    assert_eq!(
        key.expose_secret().as_slice(),
        bytes(OPENSSL_PASSPHRASE_SHA256).as_slice()
    );
}

/// The throwaway key and IV of the OpenSSL vectors (`tests/fixtures/README.md`).
const OPENSSL_KEY: &str = "000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f";
const OPENSSL_IV: &str = "a0a1a2a3a4a5a6a7a8a9aaabacadaeaf";

/// (a): a 36-character identifier, 12 PKCS#7 pad bytes.
const OPENSSL_A_PLAINTEXT: &[u8] = b"3f2a8c1e-5b7d-4e9a-8c6f-1d2e3b4a5c6d";
const OPENSSL_A: &str = "e5a6ea5c6be7e63452ac57a3fb41100f04eef9e33cf36c146031cc187374f86d38a6fb33215f346b9e7adfbf5b34dd7b";
/// (b): 32 bytes of key-like plaintext, a full PKCS#7 pad block.
const OPENSSL_B_PLAINTEXT: &[u8] = b"k3y-l1ke-plaintext-of-32-bytes!!";
const OPENSSL_B: &str = "23b911b4cec1f70aa19d5471cc1ad9f1c70496b0888edae649ca4682df97b899c7a29be7794a74512252dededdad7710";
/// (c): 20 bytes of plaintext, 11 random pad bytes (`6282426e23ac71f486c2a9`) and `0c`, `-nopad`.
const OPENSSL_C_PLAINTEXT: &[u8] = b"random-pad-plaintext";
const OPENSSL_C: &str = "0bc2f460db4acdcff3127c2c6753b31d8840278ae2f07f3c1d36c282e8b9590a";
/// (d): one block whose last decrypted byte is `00`, `-nopad`.
const OPENSSL_D_00: &str = "1066399cdfe036b87e3d5e08426f39f4";
/// (d): one block whose last decrypted byte is `11`, `-nopad`.
const OPENSSL_D_11: &str = "ddeb6c5afe350c58b94e98aa1d8bf7dc";

fn openssl_key() -> LicenseKey {
    LicenseKey::from_slice(&bytes(OPENSSL_KEY)).unwrap()
}

fn openssl_value(ciphertext: &str) -> Vec<u8> {
    bytes(&format!("{OPENSSL_IV}{ciphertext}"))
}

#[test]
fn decrypts_openssl_values() {
    let key = openssl_key();
    for (ciphertext, plaintext) in [
        (OPENSSL_A, OPENSSL_A_PLAINTEXT),
        (OPENSSL_B, OPENSSL_B_PLAINTEXT),
        (OPENSSL_C, OPENSSL_C_PLAINTEXT),
    ] {
        let decrypted = decrypt_value(&key, &openssl_value(ciphertext)).unwrap();
        assert_eq!(decrypted.as_slice(), plaintext);
    }
}

#[test]
fn rejects_invalid_padding() {
    let key = openssl_key();
    for ciphertext in [OPENSSL_D_00, OPENSSL_D_11] {
        assert!(matches!(
            decrypt_value(&key, &openssl_value(ciphertext)),
            Err(CryptoError::InvalidPadding)
        ));
    }
}

#[test]
fn rejects_malformed_values() {
    let key = openssl_key();
    for len in [0, 16, 31, 33, 47] {
        assert!(matches!(
            decrypt_value(&key, &vec![0u8; len]),
            Err(CryptoError::MalformedCiphertext)
        ));
    }
}

#[test]
fn encrypt_value_writes_pkcs7() {
    let key = openssl_key();
    for plaintext in [&b""[..], b"x", OPENSSL_A_PLAINTEXT, OPENSSL_B_PLAINTEXT] {
        let value = encrypt_value(&key, plaintext).unwrap();
        assert_eq!(Some(value.len()), encrypted_value_len(plaintext.len()));
        let (iv, ciphertext) = value.split_at(16);
        let decryptor =
            cbc::Decryptor::<aes::Aes256>::new_from_slices(key.expose_secret(), iv).unwrap();
        let decrypted = decryptor.decrypt_padded_vec::<Pkcs7>(ciphertext).unwrap();
        assert_eq!(decrypted, plaintext);
        assert_ne!(value, encrypt_value(&key, plaintext).unwrap());
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn value_properties(
        arbitrary in proptest::collection::vec(any::<u8>(), 0..=256),
        plaintext in proptest::collection::vec(any::<u8>(), 0..=1024),
    ) {
        let key = openssl_key();
        let _ = decrypt_value(&key, &arbitrary);
        let value = encrypt_value(&key, &plaintext).unwrap();
        let decrypted = decrypt_value(&key, &value).unwrap();
        prop_assert_eq!(decrypted.as_slice(), plaintext.as_slice());
    }
}

#[test]
fn user_key_parsing() {
    let lower = "00112233445566778899aabbccddeeff00112233445566778899aabbccddeeff";
    let upper = lower.to_uppercase();
    let expected = bytes(lower);
    assert_eq!(
        UserKey::from_hex(lower).unwrap().expose_secret().as_slice(),
        expected.as_slice()
    );
    assert_eq!(
        UserKey::from_hex(&upper)
            .unwrap()
            .expose_secret()
            .as_slice(),
        expected.as_slice()
    );

    let short = &lower[..63];
    let long = format!("{lower}0");
    let non_hex = format!("{}g", &lower[..63]);
    for text in [short, long.as_str(), non_hex.as_str()] {
        assert!(matches!(
            UserKey::from_hex(text),
            Err(CryptoError::Encoding { .. })
        ));
    }

    let standard = "+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/8=";
    assert_eq!(
        UserKey::from_base64(standard)
            .unwrap()
            .expose_secret()
            .as_slice(),
        [0xfb, 0xff, 0xbf].repeat(11)[..32].to_vec().as_slice()
    );
    let url_safe = "-_-_-_-_-_-_-_-_-_-_-_-_-_-_-_-_-_-_-_-_-_8=";
    let unpadded = "+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/+/8";
    for text in [url_safe, unpadded] {
        assert!(matches!(
            UserKey::from_base64(text),
            Err(CryptoError::Encoding { .. })
        ));
    }
    let thirty_one = "AAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAA==";
    assert!(matches!(
        UserKey::from_base64(thirty_one),
        Err(CryptoError::KeyLength {
            expected: 32,
            actual: 31,
            ..
        })
    ));
}

#[test]
fn secrets_redact_debug() {
    let raw = [0xc3u8; 32];
    let secret_hex = hex::encode(raw);
    let debugs = [
        format!("{:?}", ContentKey::from_bytes(raw)),
        format!("{:?}", UserKey::from_bytes(raw)),
        format!("{:?}", LicenseKey::from_bytes(raw)),
        format!(
            "{:?}",
            KeyEncryptionKey::new(KeyId::new("k1").unwrap(), raw).unwrap()
        ),
    ];
    for debug in debugs {
        assert!(debug.contains("redacted"), "{debug}");
        assert!(!debug.to_lowercase().contains(&secret_hex[..8]), "{debug}");
        assert!(!debug.contains("195"), "{debug}");
    }
}

#[test]
fn generated_content_keys_differ() {
    let a = ContentKey::generate().unwrap();
    let b = ContentKey::generate().unwrap();
    assert_ne!(a.expose_secret(), b.expose_secret());
}

#[test]
fn sealing() {
    let id = KeyId::new("kek-2026.01_a").unwrap();
    let kek = KeyEncryptionKey::new(id.clone(), [0x42; 32]).unwrap();
    let plaintext = b"content key bytes";
    let ad = b"publication-id";

    let sealed = kek.seal(plaintext, ad).unwrap();
    assert_eq!(sealed.key_id, id);
    assert_eq!(sealed.ciphertext.len(), plaintext.len() + 16);
    assert_eq!(kek.open(&sealed, ad).unwrap().as_slice(), plaintext);

    assert!(matches!(
        kek.open(&sealed, b"other-publication"),
        Err(CryptoError::Open)
    ));

    let mut flipped = sealed.clone();
    flipped.ciphertext[0] ^= 1;
    assert!(matches!(kek.open(&flipped, ad), Err(CryptoError::Open)));

    let same_id_other_key = KeyEncryptionKey::new(id.clone(), [0x43; 32]).unwrap();
    assert!(matches!(
        same_id_other_key.open(&sealed, ad),
        Err(CryptoError::Open)
    ));

    let other_id = KeyEncryptionKey::new(KeyId::new("kek-2").unwrap(), [0x42; 32]).unwrap();
    assert!(matches!(
        other_id.open(&sealed, ad),
        Err(CryptoError::KeyIdMismatch)
    ));

    assert_ne!(kek.seal(plaintext, ad).unwrap().nonce, sealed.nonce);

    let too_long = "a".repeat(65);
    for bad in ["", too_long.as_str(), "a b", "é"] {
        assert!(matches!(KeyId::new(bad), Err(CryptoError::InvalidKeyId)));
    }
    assert!(KeyId::new(&"a".repeat(64)).is_ok());

    assert!(matches!(
        KeyEncryptionKey::from_slice(id, &[0; 31]),
        Err(CryptoError::KeyLength { actual: 31, .. })
    ));
}

//! The binary-to-text encodings of License and Status Documents.

use base64::Engine as _;
use base64::engine::general_purpose::STANDARD;

/// Encodes standard Base64, padded.
pub(crate) fn encode_base64(bytes: &[u8]) -> String {
    STANDARD.encode(bytes)
}

/// Decodes standard Base64: padding required, unused trailing bits zero.
pub(crate) fn decode_base64(s: &str) -> Option<Vec<u8>> {
    STANDARD.decode(s).ok()
}

/// Decodes a SHA-256 digest written in Base64 or as 64 hexadecimal digits (decision record 0011).
pub(crate) fn decode_sha256(s: &str) -> Option<[u8; 32]> {
    if let Some(digest) = decode_base64(s).and_then(|bytes| <[u8; 32]>::try_from(bytes).ok()) {
        return Some(digest);
    }
    let mut digest = [0; 32];
    hex::decode_to_slice(s, &mut digest).ok()?;
    Some(digest)
}

#[cfg(test)]
mod tests {
    use super::*;

    // The SHA-256 of the empty string.
    const BASE64: &str = "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=";
    const HEX: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";
    const DIGEST: [u8; 32] = [
        0xe3, 0xb0, 0xc4, 0x42, 0x98, 0xfc, 0x1c, 0x14, 0x9a, 0xfb, 0xf4, 0xc8, 0x99, 0x6f, 0xb9,
        0x24, 0x27, 0xae, 0x41, 0xe4, 0x64, 0x9b, 0x93, 0x4c, 0xa4, 0x95, 0x99, 0x1b, 0x78, 0x52,
        0xb8, 0x55,
    ];

    #[test]
    fn decodes_a_digest_in_base64_or_hex() {
        assert_eq!(decode_base64(BASE64).as_deref(), Some(DIGEST.as_slice()));
        for text in [BASE64, HEX, &HEX.to_uppercase()] {
            assert_eq!(decode_sha256(text), Some(DIGEST), "{text}");
        }
    }

    #[test]
    fn refuses_loose_base64() {
        for text in [
            "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU",
            "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFV=",
            "47DEQpj8HBSa-_TImW-5JCeuQeRkm5NMpJWZG3hSuFU=",
            "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuFU=\n",
        ] {
            assert_eq!(decode_base64(text), None, "{text}");
            assert_eq!(decode_sha256(text), None, "{text}");
        }
    }

    #[test]
    fn refuses_other_lengths_and_characters() {
        let of_31_bytes = "47DEQpj8HBSa+/TImW+5JCeuQeRkm5NMpJWZG3hSuA==";
        assert_eq!(
            decode_base64(of_31_bytes).map(|bytes| bytes.len()),
            Some(31)
        );
        for text in [
            of_31_bytes,
            "",
            &HEX[..63],
            &HEX[..62],
            &format!("{HEX}00"),
            &format!("{}g", &HEX[..63]),
            &format!("{}é", &HEX[..62]),
        ] {
            assert_eq!(decode_sha256(text), None, "{text}");
        }
    }
}

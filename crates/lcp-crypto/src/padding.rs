use crate::error::CryptoError;

pub(crate) const BLOCK: usize = 16;

/// The final block for `tail`, a final partial block of fewer than 16 bytes:
/// `tail` followed by N = 16 − `tail.len()` bytes each of value N (PKCS#7,
/// record 0012). `None` if `tail` is a whole block or more.
pub(crate) fn padded_final_block(tail: &[u8]) -> Option<[u8; BLOCK]> {
    let pad = BLOCK.checked_sub(tail.len()).filter(|pad| *pad > 0)?;
    let pad_byte = u8::try_from(pad).ok()?;
    let mut block = [pad_byte; BLOCK];
    block.get_mut(..tail.len())?.copy_from_slice(tail);
    Some(block)
}

/// The number of pad bytes to remove, read from the last byte N of the last
/// decrypted block: XML Encryption 1.1 §5.2.1 allows any other pad bytes, so
/// only 1 ≤ N ≤ 16 and N ≤ `decrypted_len` are checked (record 0012).
pub(crate) fn pad_len(
    last_block: &[u8; BLOCK],
    decrypted_len: usize,
) -> Result<usize, CryptoError> {
    let n = usize::from(last_block[BLOCK - 1]);
    if (1..=BLOCK).contains(&n) && n <= decrypted_len {
        Ok(n)
    } else {
        Err(CryptoError::InvalidPadding)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pads_an_empty_tail_with_a_full_block() {
        assert_eq!(padded_final_block(&[]), Some([16u8; 16]));
    }

    #[test]
    fn pads_a_tail_of_fifteen_with_one_byte() {
        let tail = [0xaa; 15];
        let mut expected = [0xaa; 16];
        expected[15] = 1;
        assert_eq!(padded_final_block(&tail), Some(expected));
    }

    #[test]
    fn refuses_a_whole_block() {
        assert_eq!(padded_final_block(&[0; 16]), None);
        assert_eq!(padded_final_block(&[0; 17]), None);
    }

    fn block_ending(n: u8) -> [u8; 16] {
        let mut block = [0x5a; 16];
        block[15] = n;
        block
    }

    #[test]
    fn accepts_pad_lengths_one_and_sixteen() {
        assert_eq!(pad_len(&block_ending(1), 16).unwrap(), 1);
        assert_eq!(pad_len(&block_ending(16), 16).unwrap(), 16);
    }

    #[test]
    fn rejects_pad_lengths_out_of_range() {
        assert!(matches!(
            pad_len(&block_ending(0), 16),
            Err(CryptoError::InvalidPadding)
        ));
        assert!(matches!(
            pad_len(&block_ending(17), 32),
            Err(CryptoError::InvalidPadding)
        ));
        assert!(matches!(
            pad_len(&block_ending(16), 15),
            Err(CryptoError::InvalidPadding)
        ));
    }
}

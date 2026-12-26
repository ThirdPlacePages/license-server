//! Streamed encryption and decryption of publication resources (LCP §2.2,
//! LCP-2.2-3; LCP §6.3, LCP-6.3-2).
//!
//! An encrypted resource is a 16-byte IV followed by AES-256-CBC, under the
//! publication's Content Key, of the resource (after optional Deflate, which
//! is the caller's) and its pad bytes: the format of [`crate::value`] applied
//! to a stream. [`ResourceEncryptor`] wraps a [`Write`] and
//! [`ResourceDecryptor`] a [`Read`]; each holds buffers of a fixed size, so
//! memory does not grow with the resource.
//!
//! Encryption pads with N bytes each of value N, 1 ≤ N ≤ 16 (PKCS#7).
//! Decryption reads the last byte N, checks 1 ≤ N ≤ 16 and N ≤ the decrypted
//! length, and removes N bytes without checking the others, as XML Encryption
//! 1.1 §5.2.1 allows (record 0012).

use std::io::{self, ErrorKind, Read, Write};

use aes::Aes256;
use cbc::cipher::{BlockModeDecrypt, BlockModeEncrypt, KeyIvInit};
use zeroize::{Zeroize, Zeroizing};

use crate::error::CryptoError;
use crate::padding::{self, BLOCK};
use crate::random;
use crate::secret::ContentKey;

const BUFFER_BLOCKS: usize = 4096 / BLOCK;

/// The length of the encrypted resource of `plaintext_len` bytes: the IV and
/// the padded plaintext, `16 + 16 * (n / 16 + 1)`. `None` if it overflows.
pub fn encrypted_resource_len(plaintext_len: u64) -> Option<u64> {
    let block = BLOCK as u64;
    (plaintext_len / block)
        .checked_add(1)?
        .checked_mul(block)?
        .checked_add(block)
}

fn invalid_data(error: CryptoError) -> io::Error {
    io::Error::new(ErrorKind::InvalidData, error)
}

/// Encrypts a resource as it is written, and writes IV ‖ ciphertext to the
/// inner writer.
///
/// It holds a partial plaintext block of up to 15 bytes, zeroised on drop, and
/// 4 KiB of ciphertext waiting to be written, whatever the size of the
/// resource. Call [`ResourceEncryptor::finish`] to write the last, padded
/// block: dropping it without `finish` leaves the output truncated, with no
/// error.
///
/// After an error from `write`, `flush` or `finish` the output is unusable:
/// drop the encryptor.
pub struct ResourceEncryptor<W: Write> {
    inner: W,
    encryptor: cbc::Encryptor<Aes256>,
    partial: Zeroizing<[u8; BLOCK]>,
    partial_len: usize,
    out: Box<[[u8; BLOCK]; BUFFER_BLOCKS]>,
    out_blocks: usize,
}

impl<W: Write> ResourceEncryptor<W> {
    /// An encryptor under `key` with a fresh random IV, writing to `inner`.
    ///
    /// # Errors
    ///
    /// [`CryptoError::Random`] if the operating system's generator fails.
    pub fn new(key: &ContentKey, inner: W) -> Result<Self, CryptoError> {
        let mut iv = [0u8; BLOCK];
        random::fill(&mut iv)?;
        Ok(Self::with_iv(key, iv, inner))
    }

    pub(crate) fn with_iv(key: &ContentKey, iv: [u8; BLOCK], inner: W) -> Self {
        let mut out = Box::new([[0u8; BLOCK]; BUFFER_BLOCKS]);
        if let Some(first) = out.first_mut() {
            *first = iv;
        }
        Self {
            inner,
            encryptor: cbc::Encryptor::<Aes256>::new(&(*key.expose_secret()).into(), &iv.into()),
            partial: Zeroizing::new([0u8; BLOCK]),
            partial_len: 0,
            out,
            out_blocks: 1,
        }
    }

    /// Writes the IV if nothing was written yet, then the last block with its
    /// pad bytes, flushes the inner writer and returns it.
    ///
    /// # Errors
    ///
    /// The inner writer's error.
    pub fn finish(mut self) -> io::Result<W> {
        let tail = self
            .partial
            .get(..self.partial_len)
            .ok_or_else(|| io::Error::other("the partial block is longer than a block"))?;
        let last = Zeroizing::new(
            padding::padded_final_block(tail)
                .ok_or_else(|| io::Error::other("the partial block is a whole block"))?,
        );
        self.push_block(&last)?;
        self.write_out()?;
        self.inner.flush()?;
        Ok(self.inner)
    }

    fn push_block(&mut self, block: &[u8; BLOCK]) -> io::Result<()> {
        if self.out_blocks == BUFFER_BLOCKS {
            self.write_out()?;
        }
        let slot = self
            .out
            .get_mut(self.out_blocks)
            .ok_or_else(|| io::Error::other("the output buffer is full"))?;
        *slot = *block;
        self.encryptor.encrypt_block(slot.into());
        self.out_blocks += 1;
        Ok(())
    }

    fn write_out(&mut self) -> io::Result<()> {
        let pending = self
            .out
            .get(..self.out_blocks)
            .ok_or_else(|| io::Error::other("the output buffer overflowed"))?;
        self.inner.write_all(pending.as_flattened())?;
        self.out_blocks = 0;
        Ok(())
    }
}

impl<W: Write> Write for ResourceEncryptor<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let mut rest = buf;
        if self.partial_len > 0 {
            let take = (BLOCK - self.partial_len).min(rest.len());
            let (head, tail) = rest.split_at(take);
            self.partial
                .get_mut(self.partial_len..self.partial_len + take)
                .ok_or_else(|| io::Error::other("the partial block overflowed"))?
                .copy_from_slice(head);
            self.partial_len += take;
            rest = tail;
            if self.partial_len == BLOCK {
                let block = Zeroizing::new(*self.partial);
                self.push_block(&block)?;
                self.partial_len = 0;
            }
        }
        let (blocks, tail) = rest.as_chunks::<BLOCK>();
        for block in blocks {
            self.push_block(block)?;
        }
        if !tail.is_empty() {
            self.partial
                .get_mut(..tail.len())
                .ok_or_else(|| io::Error::other("the partial block overflowed"))?
                .copy_from_slice(tail);
            self.partial_len = tail.len();
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.write_out()?;
        self.inner.flush()
    }
}

impl<W: Write> std::fmt::Debug for ResourceEncryptor<W> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ResourceEncryptor(<redacted>)")
    }
}

/// Decrypts a resource, IV ‖ ciphertext, as it is read from the inner reader,
/// and removes its pad bytes.
///
/// It reads at most 4 KiB of ciphertext at a time and holds back the last
/// decrypted block until the inner reader reaches end of file, so memory does
/// not grow with the resource.
///
/// A resource shorter than 32 bytes or not a whole number of blocks fails
/// with [`CryptoError::MalformedCiphertext`], and a pad length out of range
/// with [`CryptoError::InvalidPadding`], each inside an [`io::Error`] of kind
/// [`ErrorKind::InvalidData`]. Callers recover the `CryptoError` with
/// `err.get_ref().and_then(|e| e.downcast_ref::<CryptoError>())`. CBC has no
/// integrity check: a wrong key usually fails on the pad length but may give
/// garbage.
pub struct ResourceDecryptor<R: Read> {
    inner: R,
    key: Zeroizing<[u8; 32]>,
    iv: [u8; BLOCK],
    iv_len: usize,
    decryptor: Option<cbc::Decryptor<Aes256>>,
    input: Box<[u8; BLOCK * BUFFER_BLOCKS]>,
    input_len: usize,
    plain: Box<Zeroizing<[[u8; BLOCK]; BUFFER_BLOCKS + 1]>>,
    plain_pos: usize,
    plain_end: usize,
    held: Option<Zeroizing<[u8; BLOCK]>>,
    decrypted: u64,
    done: bool,
}

impl<R: Read> ResourceDecryptor<R> {
    /// A decryptor under `key`, reading from `inner`.
    pub fn new(key: &ContentKey, inner: R) -> Self {
        Self {
            inner,
            key: Zeroizing::new(*key.expose_secret()),
            iv: [0u8; BLOCK],
            iv_len: 0,
            decryptor: None,
            input: Box::new([0u8; BLOCK * BUFFER_BLOCKS]),
            input_len: 0,
            plain: Box::new(Zeroizing::new([[0u8; BLOCK]; BUFFER_BLOCKS + 1])),
            plain_pos: 0,
            plain_end: 0,
            held: None,
            decrypted: 0,
            done: false,
        }
    }

    /// The inner reader.
    pub fn into_inner(self) -> R {
        self.inner
    }

    fn read_iv(&mut self) -> io::Result<()> {
        while self.iv_len < BLOCK {
            let dest = self
                .iv
                .get_mut(self.iv_len..)
                .ok_or_else(|| io::Error::other("the IV overflowed"))?;
            let n = self.inner.read(dest)?;
            if n == 0 {
                return Err(invalid_data(CryptoError::MalformedCiphertext));
            }
            if n > dest.len() {
                return Err(io::Error::other("the inner reader returned too many bytes"));
            }
            self.iv_len += n;
        }
        self.decryptor = Some(cbc::Decryptor::<Aes256>::new(
            &(*self.key).into(),
            &self.iv.into(),
        ));
        self.key.zeroize();
        Ok(())
    }

    fn fill(&mut self) -> io::Result<()> {
        if self.decryptor.is_none() {
            self.read_iv()?;
        }
        let dest = self
            .input
            .get_mut(self.input_len..)
            .ok_or_else(|| io::Error::other("the input buffer overflowed"))?;
        let n = self.inner.read(dest)?;
        if n == 0 {
            return self.finish_stream();
        }
        if n > dest.len() {
            return Err(io::Error::other("the inner reader returned too many bytes"));
        }
        self.input_len += n;
        let whole = self.input_len - self.input_len % BLOCK;
        if whole == 0 {
            return Ok(());
        }
        let decryptor = self
            .decryptor
            .as_mut()
            .ok_or_else(|| io::Error::other("the IV was not read"))?;
        let ciphertext = self
            .input
            .get(..whole)
            .ok_or_else(|| io::Error::other("the input buffer overflowed"))?;
        let held = self.held.take();
        let held_blocks = usize::from(held.is_some());
        let (blocks, _) = ciphertext.as_chunks::<BLOCK>();
        let mut slots = self.plain.iter_mut();
        if let Some(held) = held
            && let Some(slot) = slots.next()
        {
            *slot = *held;
        }
        let mut count = held_blocks;
        for (slot, block) in slots.zip(blocks) {
            *slot = *block;
            decryptor.decrypt_block(slot.into());
            count += 1;
        }
        if count != held_blocks + blocks.len() {
            return Err(io::Error::other("the plaintext buffer is too small"));
        }
        let last_index = count
            .checked_sub(1)
            .ok_or_else(|| io::Error::other("no block was decrypted"))?;
        let last = self
            .plain
            .get(last_index)
            .ok_or_else(|| io::Error::other("the plaintext buffer overflowed"))?;
        self.held = Some(Zeroizing::new(*last));
        self.decrypted = self.decrypted.saturating_add(whole as u64);
        self.plain_pos = 0;
        self.plain_end = last_index * BLOCK;
        self.input.copy_within(whole..self.input_len, 0);
        self.input_len -= whole;
        Ok(())
    }

    fn finish_stream(&mut self) -> io::Result<()> {
        if self.input_len != 0 {
            return Err(invalid_data(CryptoError::MalformedCiphertext));
        }
        let held = self
            .held
            .as_ref()
            .ok_or_else(|| invalid_data(CryptoError::MalformedCiphertext))?;
        let decrypted_len = usize::try_from(self.decrypted).unwrap_or(usize::MAX);
        let pad = padding::pad_len(held, decrypted_len).map_err(invalid_data)?;
        let slot = self
            .plain
            .first_mut()
            .ok_or_else(|| io::Error::other("the plaintext buffer is empty"))?;
        *slot = **held;
        self.held = None;
        self.plain_pos = 0;
        self.plain_end = BLOCK - pad;
        self.done = true;
        Ok(())
    }
}

impl<R: Read> Read for ResourceDecryptor<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        loop {
            if self.plain_pos < self.plain_end {
                let available = self
                    .plain
                    .as_flattened()
                    .get(self.plain_pos..self.plain_end)
                    .ok_or_else(|| io::Error::other("the plaintext buffer overflowed"))?;
                let n = available.len().min(buf.len());
                let (dest, _) = buf.split_at_mut(n);
                let (source, _) = available.split_at(n);
                dest.copy_from_slice(source);
                self.plain_pos += n;
                return Ok(n);
            }
            if self.done {
                return Ok(0);
            }
            self.fill()?;
        }
    }
}

impl<R: Read> std::fmt::Debug for ResourceDecryptor<R> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("ResourceDecryptor(<redacted>)")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bytes(hex_text: &str) -> Vec<u8> {
        hex::decode(hex_text).unwrap()
    }

    const CBCMMT256_COUNT2_KEY: &str =
        "fe8901fecd3ccd2ec5fdc7c7a0b50519c245b42d611a5ef9e90268d59f3edf33";
    const CBCMMT256_COUNT2_IV: &str = "bd416cb3b9892228d8f1df575692e4d0";
    const CBCMMT256_COUNT2_PLAINTEXT: &str = "8d3aa196ec3d7c9b5bb122e7fe77fb1295a6da75abe5d3a510194d3a8a4157d5c89d40619716619859da3ec9b247ced9";
    const CBCMMT256_COUNT2_CIPHERTEXT: &str = "608e82c7ab04007adb22e389a44797fed7de090c8c03ca8a2c5acd9e84df37fbc58ce8edb293e98f02b640d6d1d72464";

    #[test]
    fn cbcmmt256_streamed() {
        let iv: [u8; 16] = bytes(CBCMMT256_COUNT2_IV).try_into().unwrap();
        let plaintext = bytes(CBCMMT256_COUNT2_PLAINTEXT);
        let ciphertext = bytes(CBCMMT256_COUNT2_CIPHERTEXT);
        for chunk in [1, 7, 16, 33] {
            let key = ContentKey::from_slice(&bytes(CBCMMT256_COUNT2_KEY)).unwrap();
            let mut encryptor = ResourceEncryptor::with_iv(&key, iv, Vec::new());
            for piece in plaintext.chunks(chunk) {
                encryptor.write_all(piece).unwrap();
            }
            let out = encryptor.finish().unwrap();
            assert_eq!(&out[..16], iv.as_slice(), "chunk {chunk}");
            assert_eq!(&out[16..16 + ciphertext.len()], ciphertext.as_slice());
            assert_eq!(out.len(), 16 + ciphertext.len() + 16);

            let mut decrypted = Vec::new();
            ResourceDecryptor::new(&key, out.as_slice())
                .read_to_end(&mut decrypted)
                .unwrap();
            assert_eq!(decrypted, plaintext);
        }
    }

    fn zeroizes_on_drop<T: zeroize::ZeroizeOnDrop>() {}

    #[test]
    fn cipher_key_schedules_are_zeroized_on_drop() {
        zeroizes_on_drop::<cbc::Encryptor<Aes256>>();
        zeroizes_on_drop::<cbc::Decryptor<Aes256>>();
    }

    #[test]
    fn encrypted_resource_len_overflows_to_none() {
        assert_eq!(encrypted_resource_len(0), Some(32));
        assert_eq!(encrypted_resource_len(15), Some(32));
        assert_eq!(encrypted_resource_len(16), Some(48));
        assert_eq!(encrypted_resource_len(u64::MAX), None);
    }
}

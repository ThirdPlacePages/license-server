//! SHA-256.

use sha2::Digest;

/// The SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    sha2::Sha256::digest(data).into()
}

/// An incremental SHA-256 hasher.
///
/// It implements [`std::io::Write`], so a stream can be hashed with
/// [`std::io::copy`] without being loaded into memory. Its caller is the
/// `hash` of the licence's `publication` link (LCP §3.5, LCP-3.5-9), computed
/// over the protected file.
#[derive(Default)]
pub struct Sha256(sha2::Sha256);

impl Sha256 {
    /// A hasher that has seen no data.
    pub fn new() -> Self {
        Self::default()
    }

    /// Feeds `data` to the hasher.
    pub fn update(&mut self, data: &[u8]) {
        self.0.update(data);
    }

    /// The digest of all the data fed so far.
    pub fn finalize(self) -> [u8; 32] {
        self.0.finalize().into()
    }
}

impl std::io::Write for Sha256 {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.update(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

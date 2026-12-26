//! Writing and decrypting the entries of a package (publication analysis,
//! Compression before encryption; LCP-2.2-2, LCP-2.2-3).
//!
//! An encrypted resource is streamed: its bytes, then raw Deflate (RFC 1951)
//! when it is compressed, then AES-256-CBC with the IV in front, into a stored
//! ZIP entry. Decryption reverses it within [`Limits`]. Memory stays within
//! fixed buffers whatever the size of the resource.

use std::cell::Cell;
use std::io::{self, BufReader, ErrorKind, Read, Seek, Write};

use flate2::Compression;
use flate2::bufread::DeflateDecoder;
use flate2::write::DeflateEncoder;
use lcp_crypto::error::CryptoError;
use lcp_crypto::resource::{ResourceDecryptor, ResourceEncryptor, encrypted_resource_len};
use lcp_crypto::secret::ContentKey;
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

use crate::error::{DecryptionFailure, LimitKind, PublicationError};
use crate::limits::{Limits, RATIO_FLOOR_BYTES};
use crate::zip_read::{EntryInfo, EntryMethod, SafeArchive};

#[cfg(test)]
mod tests;

/// The size from which an entry needs ZIP64 fields (APPNOTE §4.3.9.2), as
/// the `zip` writer counts it.
const ZIP64_THRESHOLD: u64 = 0xFFFF_FFFF;

/// Whether an entry of `len` source bytes, deflated when `deflate` and
/// encrypted when `encrypt`, must be started with ZIP64 fields: the writer
/// cannot add them once the entry is started. Deflate may expand its input
/// slightly, so it is allowed a margin of 1/64 and 1 KiB; encryption adds the
/// IV and the padding. A size that overflows needs them.
fn needs_zip64(len: u64, deflate: bool, encrypt: bool) -> bool {
    let data = if deflate {
        len.checked_add(len / 64).and_then(|n| n.checked_add(1024))
    } else {
        Some(len)
    };
    let data = if encrypt {
        data.and_then(encrypted_resource_len)
    } else {
        data
    };
    len >= ZIP64_THRESHOLD || data.is_none_or(|n| n >= ZIP64_THRESHOLD)
}

/// Whether `inflated` bytes from `compressed` ones are over
/// [`Limits::max_ratio`], which is checked past [`RATIO_FLOOR_BYTES`].
pub(crate) fn over_ratio(inflated: u64, compressed: u64, limits: &Limits) -> bool {
    inflated > RATIO_FLOOR_BYTES && inflated > limits.max_ratio.saturating_mul(compressed.max(1))
}

/// The sizes of a resource that [`PackageWriter::encrypt_entry_measured`]
/// wrote.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EncryptedLengths {
    /// The bytes read from the source, the resource's `OriginalLength`.
    pub original: u64,
    /// The bytes of the entry: IV and ciphertext.
    pub encrypted: u64,
}

/// The size of the buffer decryption copies through.
const COPY_BUFFER: usize = 8 * 1024;

/// A ZIP archive being written to a seekable output, so sizes go into the
/// local headers and no data descriptor is written.
pub(crate) struct PackageWriter<W: Write + Seek> {
    zip: ZipWriter<W>,
}

impl<W: Write + Seek> PackageWriter<W> {
    /// A writer of a new archive into `output`.
    pub fn new(output: W) -> Self {
        Self {
            zip: ZipWriter::new(output).set_auto_large_file(),
        }
    }

    fn options(
        method: CompressionMethod,
        modified: Option<zip::DateTime>,
        large: bool,
    ) -> SimpleFileOptions {
        let options = SimpleFileOptions::default()
            .compression_method(method)
            .large_file(large);
        match modified {
            Some(time) => options.last_modified_time(time),
            None => options,
        }
    }

    fn start(
        &mut self,
        name: &str,
        deflated: bool,
        modified: Option<zip::DateTime>,
        large: bool,
    ) -> Result<(), PublicationError> {
        let method = if deflated {
            CompressionMethod::Deflated
        } else {
            CompressionMethod::Stored
        };
        self.zip
            .start_file(name, Self::options(method, modified, large))
            .map_err(zip_error)
    }

    /// Writes `bytes` as the stored entry `name`.
    pub fn write_stored(
        &mut self,
        name: &str,
        bytes: &[u8],
        modified: Option<zip::DateTime>,
    ) -> Result<(), PublicationError> {
        self.start(name, false, modified, false)?;
        self.zip.write_all(bytes).map_err(PublicationError::Io)
    }

    /// Writes `bytes` as the deflated entry `name`.
    pub fn write_deflated(
        &mut self,
        name: &str,
        bytes: &[u8],
        modified: Option<zip::DateTime>,
    ) -> Result<(), PublicationError> {
        self.start(name, true, modified, false)?;
        self.zip.write_all(bytes).map_err(PublicationError::Io)
    }

    /// Writes the directory entry `name`.
    pub fn add_directory(
        &mut self,
        name: &str,
        modified: Option<zip::DateTime>,
    ) -> Result<(), PublicationError> {
        self.zip
            .add_directory(
                name,
                Self::options(CompressionMethod::Stored, modified, false),
            )
            .map_err(zip_error)
    }

    /// Copies `entry` of `archive` under the same name, method and
    /// modification time. Its content is streamed through the checks of
    /// [`SafeArchive::reader`], which inflates a deflated entry, and is then
    /// deflated again: the content is kept, not the compressed bytes.
    pub fn copy_entry<R: Read + Seek>(
        &mut self,
        archive: &mut SafeArchive<R>,
        entry: &EntryInfo,
    ) -> Result<(), PublicationError> {
        if entry.is_dir {
            return self.add_directory(&entry.name, entry.last_modified);
        }
        let deflated = entry.method == EntryMethod::Deflated;
        let large =
            needs_zip64(entry.size, deflated, false) || entry.compressed_size >= ZIP64_THRESHOLD;
        self.start(&entry.name, deflated, entry.last_modified, large)?;
        let mut reader = archive.reader(entry.index)?;
        io::copy(&mut reader, &mut self.zip)
            .map_err(|e| PublicationError::from_io(e, Some(entry.index)))?;
        Ok(())
    }

    /// Starts the entry `name` and returns the writer of its content, which
    /// ends when the next entry starts or at [`PackageWriter::finish`].
    ///
    /// `max_len` is the most bytes that will be written to it, such as the
    /// `OriginalLength` of a resource or [`Limits::max_entry_bytes`]; it
    /// decides whether the entry gets ZIP64 fields.
    pub fn start_entry(
        &mut self,
        name: &str,
        deflated: bool,
        max_len: u64,
        modified: Option<zip::DateTime>,
    ) -> Result<&mut dyn Write, PublicationError> {
        self.start(
            name,
            deflated,
            modified,
            needs_zip64(max_len, deflated, false),
        )?;
        Ok(&mut self.zip)
    }

    /// Writes the stored entry `name`: the bytes of `source`, raw-deflated
    /// when `deflate`, encrypted under `key` with a fresh IV in front.
    /// `source_len` is the most bytes `source` gives, such as the declared
    /// size of an input entry; it decides whether the entry gets ZIP64
    /// fields. Returns the number of bytes read from `source`, the
    /// resource's `OriginalLength`.
    pub fn encrypt_entry(
        &mut self,
        name: &str,
        source: &mut dyn Read,
        source_len: u64,
        key: &ContentKey,
        deflate: bool,
        modified: Option<zip::DateTime>,
    ) -> Result<u64, PublicationError> {
        self.encrypt_entry_measured(name, source, source_len, key, deflate, modified)
            .map(|lengths| lengths.original)
    }

    /// [`PackageWriter::encrypt_entry`], also returning the size of the entry
    /// written.
    pub fn encrypt_entry_measured(
        &mut self,
        name: &str,
        source: &mut dyn Read,
        source_len: u64,
        key: &ContentKey,
        deflate: bool,
        modified: Option<zip::DateTime>,
    ) -> Result<EncryptedLengths, PublicationError> {
        self.start(
            name,
            false,
            modified,
            needs_zip64(source_len, deflate, true),
        )?;
        let mut counted = Counted {
            inner: source,
            read: 0,
        };
        let mut sink = CountedWriter {
            inner: &mut self.zip,
            written: 0,
        };
        let failed = |e| PublicationError::from_io(e, None);
        let encryptor = ResourceEncryptor::new(key, &mut sink)?;
        if deflate {
            let mut encoder = DeflateEncoder::new(encryptor, Compression::default());
            io::copy(&mut counted, &mut encoder).map_err(failed)?;
            encoder.finish().map_err(failed)?.finish().map_err(failed)?;
        } else {
            let mut encryptor = encryptor;
            io::copy(&mut counted, &mut encryptor).map_err(failed)?;
            encryptor.finish().map_err(failed)?;
        }
        Ok(EncryptedLengths {
            original: counted.read,
            encrypted: sink.written,
        })
    }

    /// Writes the central directory and returns the output.
    pub fn finish(self) -> Result<W, PublicationError> {
        self.zip.finish().map_err(zip_error)
    }
}

/// A `zip` error as ours: an I/O error is kept, anything else becomes a fixed
/// message, since `zip`'s messages may embed entry names (record 0018,
/// decision 10).
fn zip_error(error: ZipError) -> PublicationError {
    match error {
        ZipError::Io(e) => PublicationError::Io(e),
        _ => PublicationError::Io(io::Error::other("the ZIP writer refused the entry")),
    }
}

/// A reader that counts the bytes it gives.
struct Counted<'a> {
    inner: &'a mut dyn Read,
    read: u64,
}

impl Read for Counted<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let n = self.inner.read(buf)?;
        self.read = self
            .read
            .saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
        Ok(n)
    }
}

struct CountedWriter<W: Write> {
    inner: W,
    written: u64,
}

impl<W: Write> Write for CountedWriter<W> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        let n = self.inner.write(buf)?;
        self.written = self
            .written
            .saturating_add(u64::try_from(n).unwrap_or(u64::MAX));
        Ok(n)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.inner.flush()
    }
}

/// The encrypted source of [`decrypt_entry`]: it counts the bytes it gives,
/// and keeps an error of the caller's reader in `error`, so that it is told
/// apart from a failure of the layers above it.
struct Source<'a> {
    inner: &'a mut dyn Read,
    read: &'a Cell<u64>,
    error: &'a Cell<Option<io::Error>>,
}

impl Read for Source<'_> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.inner.read(buf) {
            Ok(n) => {
                self.read.set(
                    self.read
                        .get()
                        .saturating_add(u64::try_from(n).unwrap_or(u64::MAX)),
                );
                Ok(n)
            }
            Err(error) if error.kind() == ErrorKind::Interrupted => Err(error),
            Err(error) => {
                let kind = error.kind();
                self.error.set(Some(error));
                Err(io::Error::from(kind))
            }
        }
    }
}

/// Decrypts the encrypted resource `source` of entry `entry` under `key`,
/// inflating it when `inflate`, into `sink`, and returns the number of bytes
/// written.
///
/// `total` is the caller's count of bytes written over the whole publication.
/// Writing more than [`Limits::max_entry_bytes`] for the entry, more than
/// [`Limits::max_total_bytes`] in all, or, past [`RATIO_FLOOR_BYTES`], more
/// than [`Limits::max_ratio`] times the encrypted bytes read is
/// [`PublicationError::LimitExceeded`]. A bad ciphertext length or pad is
/// [`DecryptionFailure::Padding`]; a corrupt Deflate stream, or plaintext left
/// after it, is [`DecryptionFailure::Inflate`].
pub(crate) fn decrypt_entry(
    source: &mut dyn Read,
    key: &ContentKey,
    inflate: bool,
    sink: &mut dyn Write,
    limits: &Limits,
    total: &mut u64,
    entry: Option<usize>,
) -> Result<u64, PublicationError> {
    decrypt_stored_entry(
        source,
        key,
        inflate.then_some(0),
        sink,
        limits,
        total,
        entry,
    )
}

/// [`decrypt_entry`] for a resource whose ZIP entry is known: with
/// `inflate_from`, the compressed size of that entry, it is inflated, and
/// [`Limits::max_ratio`] is taken against that whole size, so that what
/// protection accepted is accepted here whatever the order of its content.
pub(crate) fn decrypt_stored_entry(
    source: &mut dyn Read,
    key: &ContentKey,
    inflate_from: Option<u64>,
    sink: &mut dyn Write,
    limits: &Limits,
    total: &mut u64,
    entry: Option<usize>,
) -> Result<u64, PublicationError> {
    let encrypted = Cell::new(0u64);
    let source_error = Cell::new(None);
    let decryptor = ResourceDecryptor::new(
        key,
        Source {
            inner: source,
            read: &encrypted,
            error: &source_error,
        },
    );
    let mut pump = Pump {
        sink,
        limits,
        total,
        encrypted: &encrypted,
        stored: inflate_from.unwrap_or_default(),
        source_error: &source_error,
        entry,
        written: 0,
    };
    if inflate_from.is_some() {
        let mut decoder = DeflateDecoder::new(BufReader::new(decryptor));
        pump.copy(&mut decoder, true)?;
        let mut rest = decoder.into_inner();
        let mut probe = [0u8; 1];
        loop {
            match rest.read(&mut probe) {
                Ok(0) => break,
                Ok(_) => return Err(pump.inflate_error()),
                Err(e) if e.kind() == ErrorKind::Interrupted => {}
                Err(e) => return Err(pump.error(e, false)),
            }
        }
    } else {
        let mut decryptor = decryptor;
        pump.copy(&mut decryptor, false)?;
    }
    Ok(pump.written)
}

/// Copies decrypted bytes to the sink within the limits.
struct Pump<'a> {
    sink: &'a mut dyn Write,
    limits: &'a Limits,
    total: &'a mut u64,
    encrypted: &'a Cell<u64>,
    stored: u64,
    source_error: &'a Cell<Option<io::Error>>,
    entry: Option<usize>,
    written: u64,
}

impl Pump<'_> {
    fn inflate_error(&self) -> PublicationError {
        PublicationError::Decryption {
            kind: DecryptionFailure::Inflate,
            entry: self.entry,
        }
    }

    fn error(&self, error: io::Error, inflating: bool) -> PublicationError {
        if let Some(original) = self.source_error.take() {
            return PublicationError::from_io(original, self.entry);
        }
        let ours = error
            .get_ref()
            .is_some_and(|inner| inner.is::<CryptoError>() || inner.is::<PublicationError>());
        if inflating && !ours {
            return self.inflate_error();
        }
        PublicationError::from_io(error, self.entry)
    }

    fn check(&self) -> Result<(), PublicationError> {
        let exceeded = |kind| Err(PublicationError::LimitExceeded { kind });
        if self.written > self.limits.max_entry_bytes {
            return exceeded(LimitKind::EntryBytes);
        }
        if *self.total > self.limits.max_total_bytes {
            return exceeded(LimitKind::TotalBytes);
        }
        if over_ratio(
            self.written,
            self.stored.max(self.encrypted.get()),
            self.limits,
        ) {
            return exceeded(LimitKind::Ratio);
        }
        Ok(())
    }

    fn copy(&mut self, reader: &mut dyn Read, inflating: bool) -> Result<(), PublicationError> {
        let mut buf = vec![0u8; COPY_BUFFER];
        loop {
            let n = match reader.read(&mut buf) {
                Ok(0) => return Ok(()),
                Ok(n) => n,
                Err(e) if e.kind() == ErrorKind::Interrupted => continue,
                Err(e) => return Err(self.error(e, inflating)),
            };
            let counted = u64::try_from(n).unwrap_or(u64::MAX);
            self.written = self.written.saturating_add(counted);
            *self.total = self.total.saturating_add(counted);
            self.check()?;
            let chunk = buf.get(..n).ok_or_else(|| {
                PublicationError::Io(io::Error::other("a read overran its buffer"))
            })?;
            self.sink.write_all(chunk).map_err(PublicationError::Io)?;
        }
    }
}

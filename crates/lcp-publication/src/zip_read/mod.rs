//! Reading a ZIP archive after it passed the hostile-input checks of the
//! publication analysis (Hostile input; Container (ZIP) rules) and of
//! record 0018 (decisions 1, 10 and 12).
//!
//! The `zip` crate lists the entries; we check every header against the raw
//! bytes, and inflate entries ourselves within [`Limits`], counting real bytes
//! and checking sizes and CRC-32 against the central directory.

use std::collections::HashMap;
use std::hash::{BuildHasher, Hasher as _, RandomState};
use std::io::{self, Read, Seek, SeekFrom};
use std::iter;
use std::sync::{Arc, Mutex};

use crc32fast::Hasher;
use flate2::read::DeflateDecoder;
use unicase::UniCase;
use unicode_normalization::UnicodeNormalization;
use zip::ZipArchive;
use zip::read::{ArchiveOffset, Config, ZipFile};

use crate::error::{Hostile, LimitKind, PublicationError, Unreadable};
use crate::limits::{Limits, RATIO_FLOOR_BYTES};

#[cfg(test)]
mod tests;

const LOCAL_SIGNATURE: u32 = 0x0403_4b50;
const CENTRAL_SIGNATURE: u32 = 0x0201_4b50;
const END_SIGNATURE: u32 = 0x0605_4b50;
const ZIP64_END_SIGNATURE: u32 = 0x0606_4b50;
const ZIP64_LOCATOR_SIGNATURE: u32 = 0x0706_4b50;
const DESCRIPTOR_SIGNATURE: u32 = 0x0807_4b50;

/// APPNOTE §4.3.16: the end record without its comment.
const END_LENGTH: usize = 22;
const MAX_COMMENT: usize = 65_535;
/// APPNOTE §4.3.15.
const LOCATOR_LENGTH: usize = 20;
/// APPNOTE §4.3.14: the ZIP64 end record without its extensible data.
const ZIP64_END_LENGTH: usize = 56;
/// APPNOTE §4.3.14: the signature and size fields the record size leaves out.
const ZIP64_END_OVERHEAD: u64 = 12;
const ZIP64_END_MIN_RECORD_SIZE: u64 = 44;
/// APPNOTE §4.3.12: a central directory header without its variable fields.
const CENTRAL_LENGTH: usize = 46;
/// The longest central directory header: three variable fields of 65 535.
const MAX_CENTRAL_LENGTH: u64 = 46 + 3 * 65_535;
/// APPNOTE §4.3.7: a local file header without its variable fields.
const LOCAL_LENGTH: usize = 30;

/// APPNOTE §4.4.4.
const FLAG_ENCRYPTED: u16 = 1;
const FLAG_DESCRIPTOR: u16 = 1 << 3;
const FLAG_STRONG_ENCRYPTION: u16 = 1 << 6;
const FLAG_DIRECTORY_ENCRYPTED: u16 = 1 << 13;

const METHOD_STORED: u16 = 0;
const METHOD_DEFLATED: u16 = 8;
/// OCF §4.2: the versions needed to extract that a container may declare.
const VERSIONS_NEEDED: [u16; 3] = [10, 20, 45];

/// APPNOTE §4.5.2, §4.6.8 and §4.6.9.
const EXTRA_ZIP64: u16 = 0x0001;
const EXTRA_UNIX: u16 = 0x000d;
const EXTRA_UNICODE_PATH: u16 = 0x7075;
const EXTRA_UNICODE_COMMENT: u16 = 0x6375;

const UNIX_FIXED_LENGTH: usize = 12;
const MAX_SEGMENT_BYTES: usize = 255;
const EMPTY_DEFLATE_LENGTH: u64 = 2;
const FILE_TYPE_MASK: u32 = 0o170_000;
const FILE_TYPE_REGULAR: u32 = 0o100_000;
const FILE_TYPE_DIRECTORY: u32 = 0o040_000;

/// How an entry's data is stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum EntryMethod {
    /// Method 0.
    Stored,
    /// Method 8.
    Deflated,
}

/// An entry of an archive that passed every check of [`SafeArchive::open`].
#[derive(Debug, Clone)]
pub(crate) struct EntryInfo {
    /// The index of the entry in the central directory.
    pub index: usize,
    /// The UTF-8 of the name bytes stored in the central directory.
    pub name: String,
    /// How the data is stored.
    pub method: EntryMethod,
    /// The size of the stored data, in bytes.
    pub compressed_size: u64,
    /// The declared inflated size, in bytes.
    pub size: u64,
    /// The declared CRC-32 of the inflated data.
    pub crc32: u32,
    /// Whether the name ends with `/`.
    pub is_dir: bool,
    /// The MS-DOS modification time, where it is valid.
    pub last_modified: Option<zip::DateTime>,
}

/// The name as compared for uniqueness: canonical decomposition around full
/// case folding, `NFD(fold(NFD(name)))` (EPUB 3.3 §4.2.3).
pub(crate) fn caseless_key(name: &str) -> String {
    let decomposed: String = name.nfd().collect();
    UniCase::unicode(decomposed)
        .to_folded_case()
        .nfd()
        .collect()
}

struct NameIndex {
    sorted: Vec<usize>,
    hashed: HashMap<u64, Vec<usize>>,
    state: RandomState,
}

impl NameIndex {
    fn new(scanned: &[Scanned]) -> Result<Self, PublicationError> {
        let name = |index: usize| scanned.get(index).map(|entry| entry.name.as_str());
        let mut names = Self {
            sorted: (0..scanned.len()).collect(),
            hashed: HashMap::new(),
            state: RandomState::new(),
        };
        names.sorted.sort_unstable_by_key(|&index| name(index));
        for (index, entry) in scanned.iter().enumerate() {
            let key = caseless_key(&entry.name);
            let hash = names.hash(&key);
            if names.lookup(hash, &key, name).is_some() {
                return Err(hostile(Hostile::DuplicateEntryName, Some(index)));
            }
            names.hashed.entry(hash).or_default().push(index);
        }
        for (index, entry) in scanned.iter().enumerate() {
            let key = caseless_key(&entry.name);
            let under_a_file = names.prefix_hashes(&key).any(|(prefix, hash)| {
                prefix.len() < key.len() && names.lookup(hash, prefix, name).is_some()
            });
            if under_a_file {
                return Err(hostile(Hostile::DuplicateEntryName, Some(index)));
            }
        }
        Ok(names)
    }

    fn find<'a>(&self, wanted: &str, name: impl Fn(usize) -> Option<&'a str>) -> Option<usize> {
        let at = self
            .sorted
            .binary_search_by(|&index| name(index).cmp(&Some(wanted)))
            .ok()?;
        self.sorted.get(at).copied()
    }

    fn find_caseless<'a>(
        &self,
        wanted: &str,
        name: impl Fn(usize) -> Option<&'a str>,
    ) -> Option<usize> {
        let key = caseless_key(wanted);
        self.lookup(self.hash(&key), &key, name)
    }

    fn lookup<'a>(
        &self,
        hash: u64,
        key: &str,
        name: impl Fn(usize) -> Option<&'a str>,
    ) -> Option<usize> {
        self.hashed
            .get(&hash)?
            .iter()
            .copied()
            .find(|&index| name(index).is_some_and(|name| caseless_key(name) == key))
    }

    fn hash(&self, key: &str) -> u64 {
        self.prefix_hashes(key).last().map_or(0, |(_, hash)| hash)
    }

    fn prefix_hashes<'a>(&self, key: &'a str) -> impl Iterator<Item = (&'a str, u64)> {
        let mut hasher = self.state.build_hasher();
        let mut start = 0;
        key.match_indices('/')
            .map(|(at, _)| at)
            .chain(iter::once(key.len()))
            .map(move |end| {
                hasher.write(key.as_bytes().get(start..end).unwrap_or_default());
                start = end;
                (key.get(..end).unwrap_or(key), hasher.finish())
            })
    }
}

/// A ZIP archive that passed every hostile-input check, whose entries are read
/// within [`Limits`].
pub(crate) struct SafeArchive<R: Read + Seek> {
    archive: ZipArchive<Tracked<R>>,
    entries: Vec<EntryInfo>,
    names: NameIndex,
    limits: Limits,
    total_inflated: u64,
    slot: ErrorSlot,
}

impl<R: Read + Seek> SafeArchive<R> {
    /// Opens `input` once it passed the checks listed in
    /// `docs/crates/lcp-publication.md`, ZIP checks, in their order.
    pub fn open(input: R, limits: &Limits) -> Result<Self, PublicationError> {
        let slot = ErrorSlot::default();
        let mut input = Tracked {
            inner: input,
            slot: slot.clone(),
        };

        let length = input.seek(SeekFrom::End(0)).map_err(|e| slot.io(e))?;
        if length > limits.max_input_bytes {
            return Err(PublicationError::InputTooLarge {
                limit: limits.max_input_bytes,
            });
        }
        input.seek(SeekFrom::Start(0)).map_err(|e| slot.io(e))?;

        let directory = read_end_records(&mut input, length, limits, &slot)?;

        let count = usize::try_from(directory.entries).unwrap_or(usize::MAX);
        let mut scanned = Vec::with_capacity(count.min(limits.max_entries));
        let mut central_next = directory.offset;
        for index in 0..count {
            let (entry, central_end) = check_entry(&mut input, central_next, index, limits, &slot)?;
            central_next = central_end;
            scanned.push(entry);
        }
        if Some(central_next) != directory.offset.checked_add(directory.size) {
            return Err(hostile(Hostile::DataOutsideEntries, None));
        }

        check_coverage(&mut input, &scanned, directory.offset, &slot)?;

        let names = NameIndex::new(&scanned)?;
        let archive = open_with_zip(input, &mut scanned, &slot)?;
        let entries = scanned
            .into_iter()
            .enumerate()
            .map(|(index, entry)| EntryInfo {
                index,
                is_dir: entry.name.ends_with('/'),
                name: entry.name,
                method: entry.method,
                compressed_size: entry.compressed_size,
                size: entry.size,
                crc32: entry.crc32,
                last_modified: entry.last_modified,
            })
            .collect();

        Ok(Self {
            archive,
            entries,
            names,
            limits: *limits,
            total_inflated: 0,
            slot,
        })
    }

    /// The entries, in central directory order.
    pub fn entries(&self) -> &[EntryInfo] {
        &self.entries
    }

    /// The entry named exactly `name`.
    pub fn find(&self, name: &str) -> Option<&EntryInfo> {
        let index = self.names.find(name, |i| self.name_of(i))?;
        self.entries.get(index)
    }

    /// The entry whose name equals `name` after canonical normalisation and
    /// full case folding ([`caseless_key`]).
    pub fn find_caseless(&self, name: &str) -> Option<&EntryInfo> {
        let index = self.names.find_caseless(name, |i| self.name_of(i))?;
        self.entries.get(index)
    }

    fn name_of(&self, index: usize) -> Option<&str> {
        self.entries.get(index).map(|entry| entry.name.as_str())
    }

    /// A reader of the inflated bytes of entry `index`, within the limits.
    pub fn reader(&mut self, index: usize) -> Result<EntryReader<'_, R>, PublicationError> {
        let Self {
            archive,
            entries,
            limits,
            total_inflated,
            slot,
            ..
        } = self;
        slot.clear();
        let entry = entries.get(index).ok_or_else(no_such_entry)?;
        let raw = archive
            .by_index_raw(index)
            .map_err(|_| slot.taken().unwrap_or_else(|| not_zip(Some(index))))?;
        let source = match entry.method {
            EntryMethod::Stored => Source::Stored(raw),
            EntryMethod::Deflated => Source::Deflated(DeflateDecoder::new(raw)),
        };
        Ok(EntryReader {
            source,
            index,
            declared_size: entry.size,
            compressed_size: entry.compressed_size,
            crc32: entry.crc32,
            limits: *limits,
            total: total_inflated,
            read: 0,
            hasher: Hasher::new(),
            state: State::Reading,
            slot: slot.clone(),
        })
    }

    /// The whole inflated entry `index`, refused past
    /// [`Limits::max_document_bytes`] by declared size and by bytes read.
    pub fn read_document(&mut self, index: usize) -> Result<Vec<u8>, PublicationError> {
        let max = self.limits.max_document_bytes;
        let entry = self.entries.get(index).ok_or_else(no_such_entry)?;
        if entry.size > max {
            return Err(limit(LimitKind::DocumentBytes));
        }
        let mut reader = self.reader(index)?;
        let mut bytes = Vec::new();
        (&mut reader)
            .take(max.saturating_add(1))
            .read_to_end(&mut bytes)
            .map_err(|e| PublicationError::from_io(e, Some(index)))?;
        if u64::try_from(bytes.len()).map_or(true, |read| read > max) {
            return Err(limit(LimitKind::DocumentBytes));
        }
        Ok(bytes)
    }
}

/// The inflated bytes of one entry. Its errors are
/// `io::Error::other(PublicationError)`, except those of the caller's reader,
/// which pass through as they are.
pub(crate) struct EntryReader<'a, R: Read + Seek> {
    source: Source<'a, R>,
    index: usize,
    declared_size: u64,
    compressed_size: u64,
    crc32: u32,
    limits: Limits,
    total: &'a mut u64,
    read: u64,
    hasher: Hasher,
    state: State,
    slot: ErrorSlot,
}

enum Source<'a, R: Read + Seek> {
    Stored(ZipFile<'a, Tracked<R>>),
    Deflated(DeflateDecoder<ZipFile<'a, Tracked<R>>>),
}

#[derive(Clone, Copy)]
enum State {
    Reading,
    Finished,
    Failed(Failure),
}

#[derive(Clone, Copy)]
enum Failure {
    Hostile(Hostile),
    Limit(LimitKind),
    Unreadable(Unreadable),
}

impl<R: Read + Seek> EntryReader<'_, R> {
    fn fail(&mut self, failure: Failure) -> io::Error {
        self.state = State::Failed(failure);
        self.error(failure)
    }

    fn error(&self, failure: Failure) -> io::Error {
        let entry = Some(self.index);
        io::Error::other(match failure {
            Failure::Hostile(kind) => PublicationError::Hostile { kind, entry },
            Failure::Limit(kind) => PublicationError::LimitExceeded { kind },
            Failure::Unreadable(kind) => PublicationError::Unreadable { kind, entry },
        })
    }

    fn read_source(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let (result, inflating) = match &mut self.source {
            Source::Stored(raw) => (raw.read(buf), false),
            Source::Deflated(decoder) => (decoder.read(buf), true),
        };
        let error = match result {
            Ok(n) => return Ok(n),
            Err(error) => error,
        };
        if let Some(caller) = self.slot.take_io() {
            return Err(caller);
        }
        if inflating && error.kind() != io::ErrorKind::Interrupted {
            return Err(self.fail(Failure::Unreadable(Unreadable::NotZip)));
        }
        Err(error)
    }

    fn check(&self) -> Result<(), Failure> {
        if self.read > self.limits.max_entry_bytes {
            return Err(Failure::Limit(LimitKind::EntryBytes));
        }
        if *self.total > self.limits.max_total_bytes {
            return Err(Failure::Limit(LimitKind::TotalBytes));
        }
        let ratio_cap = self
            .limits
            .max_ratio
            .saturating_mul(self.compressed_size.max(1));
        if self.read > RATIO_FLOOR_BYTES && self.read > ratio_cap {
            return Err(Failure::Limit(LimitKind::Ratio));
        }
        if self.read > self.declared_size {
            return Err(Failure::Hostile(Hostile::SizeMismatch));
        }
        Ok(())
    }

    fn finish(&self) -> Result<(), Failure> {
        let bytes_left = match &self.source {
            Source::Stored(_) => false,
            Source::Deflated(decoder) => decoder.total_in() != self.compressed_size,
        };
        if bytes_left || self.read != self.declared_size {
            return Err(Failure::Hostile(Hostile::SizeMismatch));
        }
        if self.hasher.clone().finalize() != self.crc32 {
            return Err(Failure::Hostile(Hostile::CrcMismatch));
        }
        Ok(())
    }
}

impl<R: Read + Seek> Read for EntryReader<'_, R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        match self.state {
            State::Failed(failure) => return Err(self.error(failure)),
            State::Finished => return Ok(0),
            State::Reading => {}
        }
        if buf.is_empty() {
            return Ok(0);
        }
        let n = self.read_source(buf)?;
        if n == 0 {
            return match self.finish() {
                Ok(()) => {
                    self.state = State::Finished;
                    Ok(0)
                }
                Err(failure) => Err(self.fail(failure)),
            };
        }
        let counted = u64::try_from(n).unwrap_or(u64::MAX);
        self.read = self.read.saturating_add(counted);
        *self.total = self.total.saturating_add(counted);
        if let Some(bytes) = buf.get(..n) {
            self.hasher.update(bytes);
        }
        match self.check() {
            Ok(()) => Ok(n),
            Err(failure) => Err(self.fail(failure)),
        }
    }
}

/// Where [`Tracked`] keeps the last error of the caller's reader, so that it
/// passes through `zip` and `flate2` unchanged and no error of theirs is kept.
#[derive(Clone, Default)]
struct ErrorSlot(Arc<Mutex<Option<io::Error>>>);

impl ErrorSlot {
    fn put(&self, error: io::Error) {
        if let Ok(mut slot) = self.0.lock() {
            *slot = Some(error);
        }
    }

    fn take_io(&self) -> Option<io::Error> {
        self.0.lock().ok().and_then(|mut slot| slot.take())
    }

    fn clear(&self) {
        drop(self.take_io());
    }

    fn taken(&self) -> Option<PublicationError> {
        self.take_io().map(PublicationError::Io)
    }

    fn io(&self, error: io::Error) -> PublicationError {
        PublicationError::Io(self.take_io().unwrap_or(error))
    }
}

/// The caller's reader. An error it raises is kept in the slot and replaced
/// by a bare error of the same kind for whoever called it.
struct Tracked<R> {
    inner: R,
    slot: ErrorSlot,
}

impl<R> Tracked<R> {
    fn keep<T>(&self, result: io::Result<T>) -> io::Result<T> {
        result.map_err(|error| {
            let kind = error.kind();
            if kind == io::ErrorKind::Interrupted {
                return error;
            }
            self.slot.put(error);
            io::Error::from(kind)
        })
    }
}

impl<R: Read> Read for Tracked<R> {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        let result = self.inner.read(buf);
        self.keep(result)
    }
}

impl<R: Seek> Seek for Tracked<R> {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        let result = self.inner.seek(position);
        self.keep(result)
    }
}

/// The central directory, as the end records give it.
struct Directory {
    entries: u64,
    offset: u64,
    size: u64,
}

/// One entry as its raw central and local headers give it, once checked.
struct Scanned {
    name: String,
    method: EntryMethod,
    flags: u16,
    crc32: u32,
    compressed_size: u64,
    size: u64,
    header_start: u64,
    central_header_start: u64,
    data_start: u64,
    local_zip64: bool,
    last_modified: Option<zip::DateTime>,
}

fn known_offset() -> Config {
    Config {
        archive_offset: ArchiveOffset::Known(0),
    }
}

/// APPNOTE §4.3.14 to §4.3.16: the one end record, whose comment ends the
/// file, and the ZIP64 records before it, contiguous with the directory.
fn read_end_records<R: Read + Seek>(
    input: &mut R,
    length: u64,
    limits: &Limits,
    slot: &ErrorSlot,
) -> Result<Directory, PublicationError> {
    let tail_length = length.min(u64::try_from(END_LENGTH + MAX_COMMENT).unwrap_or(u64::MAX));
    let tail_start = length.saturating_sub(tail_length);
    let tail = read_at(
        input,
        tail_start,
        usize::try_from(tail_length).unwrap_or(0),
        slot,
    )?
    .ok_or_else(|| not_zip(None))?;

    let end_bytes = END_SIGNATURE.to_le_bytes();
    let mut signature_seen = false;
    let mut found = None;
    for at in 0..tail.len().saturating_sub(END_LENGTH - 1) {
        if tail.get(at..at + 4) != Some(end_bytes.as_slice()) {
            continue;
        }
        signature_seen = true;
        let comment = u16_at(&tail, at + 20).map_or(usize::MAX, usize::from);
        if at
            .checked_add(END_LENGTH)
            .and_then(|end| end.checked_add(comment))
            == Some(tail.len())
        {
            found = Some(at);
            break;
        }
    }
    let Some(at) = found else {
        return Err(if signature_seen {
            hostile(Hostile::DataOutsideEntries, None)
        } else {
            not_zip(None)
        });
    };
    let comment = tail.get(at + END_LENGTH..).unwrap_or_default();
    if contains(comment, END_SIGNATURE) || contains(comment, ZIP64_END_SIGNATURE) {
        return Err(hostile(Hostile::DataOutsideEntries, None));
    }
    let record = tail.get(at..at + END_LENGTH).ok_or_else(|| not_zip(None))?;
    let field16 = |offset| u16_at(record, offset).ok_or_else(|| not_zip(None));
    let field32 = |offset| u32_at(record, offset).ok_or_else(|| not_zip(None));
    let disk = field16(4)?;
    let directory_disk = field16(6)?;
    let entries_on_disk = field16(8)?;
    let entries = field16(10)?;
    let size = field32(12)?;
    let offset = field32(16)?;
    let end_offset = tail_start
        .checked_add(u64::try_from(at).unwrap_or(u64::MAX))
        .ok_or_else(|| not_zip(None))?;

    let locator_start = end_offset.checked_sub(u64::try_from(LOCATOR_LENGTH).unwrap_or(u64::MAX));
    let locator = match locator_start {
        Some(start) => read_at(input, start, LOCATOR_LENGTH, slot)?
            .filter(|bytes| u32_at(bytes, 0) == Some(ZIP64_LOCATOR_SIGNATURE))
            .map(|bytes| (start, bytes)),
        None => None,
    };

    let (directory, directory_end) = match locator {
        None => {
            if disk != 0 || directory_disk != 0 || entries_on_disk != entries {
                return Err(hostile(Hostile::SplitArchive, None));
            }
            let directory = Directory {
                entries: u64::from(entries),
                offset: u64::from(offset),
                size: u64::from(size),
            };
            (directory, end_offset)
        }
        Some((locator_start, locator)) => {
            let zip64_disk = u32_at(&locator, 4).ok_or_else(|| not_zip(None))?;
            let zip64_offset = u64_at(&locator, 8).ok_or_else(|| not_zip(None))?;
            let disks = u32_at(&locator, 16).ok_or_else(|| not_zip(None))?;
            if zip64_disk != 0 || disks > 1 {
                return Err(hostile(Hostile::SplitArchive, None));
            }
            let zip64 = read_at(input, zip64_offset, ZIP64_END_LENGTH, slot)?
                .filter(|bytes| u32_at(bytes, 0) == Some(ZIP64_END_SIGNATURE))
                .ok_or_else(|| not_zip(None))?;
            let field32 = |offset| u32_at(&zip64, offset).ok_or_else(|| not_zip(None));
            let field64 = |offset| u64_at(&zip64, offset).ok_or_else(|| not_zip(None));
            let record_size = field64(4)?;
            if record_size < ZIP64_END_MIN_RECORD_SIZE {
                return Err(not_zip(None));
            }
            if zip64_offset
                .checked_add(ZIP64_END_OVERHEAD)
                .and_then(|end| end.checked_add(record_size))
                != Some(locator_start)
            {
                return Err(hostile(Hostile::DataOutsideEntries, None));
            }
            let disk64 = field32(16)?;
            let directory_disk64 = field32(20)?;
            let entries_on_disk64 = field64(24)?;
            let entries64 = field64(32)?;
            let size64 = field64(40)?;
            let offset64 = field64(48)?;
            if disk64 != 0 || directory_disk64 != 0 || entries_on_disk64 != entries64 {
                return Err(hostile(Hostile::SplitArchive, None));
            }
            let agrees16 = |short: u16, long: u64| short == u16::MAX || u64::from(short) == long;
            let agrees32 = |short: u32, long: u64| short == u32::MAX || u64::from(short) == long;
            if !(agrees16(disk, u64::from(disk64))
                && agrees16(directory_disk, u64::from(directory_disk64))
                && agrees16(entries_on_disk, entries_on_disk64)
                && agrees16(entries, entries64)
                && agrees32(size, size64)
                && agrees32(offset, offset64))
            {
                return Err(hostile(Hostile::InconsistentHeaders, None));
            }
            let directory = Directory {
                entries: entries64,
                offset: offset64,
                size: size64,
            };
            (directory, zip64_offset)
        }
    };

    let max_entries = u64::try_from(limits.max_entries).unwrap_or(u64::MAX);
    if directory.entries > max_entries {
        return Err(limit(LimitKind::Entries));
    }
    if directory.size > length || directory.size > max_entries.saturating_mul(MAX_CENTRAL_LENGTH) {
        return Err(hostile(Hostile::DataOutsideEntries, None));
    }
    if directory.offset.checked_add(directory.size) != Some(directory_end) {
        return Err(hostile(Hostile::DataOutsideEntries, None));
    }
    let smallest = directory
        .entries
        .saturating_mul(u64::try_from(CENTRAL_LENGTH).unwrap_or(u64::MAX));
    if smallest > directory.size {
        return Err(hostile(Hostile::InconsistentHeaders, None));
    }
    Ok(directory)
}

/// The values of a central directory header, with the ZIP64 extended
/// information (APPNOTE §4.5.3) in place of saturated fields.
struct Central {
    version_needed: u16,
    flags: u16,
    method: u16,
    crc32: u32,
    compressed_size: u64,
    size: u64,
    external_attributes: u32,
    header_start: u64,
    disk_start: u32,
    name: Vec<u8>,
    extra: Vec<u8>,
    end: u64,
}

/// APPNOTE §4.3.12: the central directory header at `at`.
fn read_central<R: Read + Seek>(
    input: &mut R,
    at: u64,
    index: usize,
    slot: &ErrorSlot,
) -> Result<Central, PublicationError> {
    let malformed = || not_zip(Some(index));
    let fixed = read_at(input, at, CENTRAL_LENGTH, slot)?
        .filter(|bytes| u32_at(bytes, 0) == Some(CENTRAL_SIGNATURE))
        .ok_or_else(malformed)?;
    let f16 = |offset| u16_at(&fixed, offset).ok_or_else(malformed);
    let f32 = |offset| u32_at(&fixed, offset).ok_or_else(malformed);
    let name_length = f16(28)?;
    let extra_length = f16(30)?;
    let comment_length = f16(32)?;
    let variable = at.saturating_add(u64::try_from(CENTRAL_LENGTH).unwrap_or(u64::MAX));
    let name = read_at(input, variable, usize::from(name_length), slot)?.ok_or_else(malformed)?;
    let extra = read_at(
        input,
        variable.saturating_add(u64::from(name_length)),
        usize::from(extra_length),
        slot,
    )?
    .ok_or_else(malformed)?;
    let end = variable
        .saturating_add(u64::from(name_length))
        .saturating_add(u64::from(extra_length))
        .saturating_add(u64::from(comment_length));

    let mut central = Central {
        version_needed: f16(6)?,
        flags: f16(8)?,
        method: f16(10)?,
        crc32: f32(16)?,
        compressed_size: u64::from(f32(20)?),
        size: u64::from(f32(24)?),
        disk_start: u32::from(f16(34)?),
        external_attributes: f32(38)?,
        header_start: u64::from(f32(42)?),
        name,
        extra,
        end,
    };
    let saturated = [
        central.size == u64::from(u32::MAX),
        central.compressed_size == u64::from(u32::MAX),
        central.header_start == u64::from(u32::MAX),
        central.disk_start == u32::from(u16::MAX),
    ];
    if saturated.contains(&true) {
        let fields = extra_fields(&central.extra).ok_or_else(malformed)?;
        let zip64 = fields
            .iter()
            .find(|(id, _)| *id == EXTRA_ZIP64)
            .map(|(_, data)| *data)
            .ok_or_else(malformed)?;
        let mut at = 0usize;
        let mut next64 = || {
            let value = u64_at(zip64, at);
            at = at.saturating_add(8);
            value.ok_or_else(malformed)
        };
        if central.size == u64::from(u32::MAX) {
            central.size = next64()?;
        }
        if central.compressed_size == u64::from(u32::MAX) {
            central.compressed_size = next64()?;
        }
        if central.header_start == u64::from(u32::MAX) {
            central.header_start = next64()?;
        }
        if central.disk_start == u32::from(u16::MAX) {
            central.disk_start = u32_at(zip64, at).ok_or_else(malformed)?;
        }
    }
    Ok(central)
}

/// The checks of one entry against its raw central and local headers, in the
/// order of `docs/crates/lcp-publication.md`, ZIP checks.
fn check_entry<R: Read + Seek>(
    input: &mut R,
    central_header_start: u64,
    index: usize,
    limits: &Limits,
    slot: &ErrorSlot,
) -> Result<(Scanned, u64), PublicationError> {
    let malformed = || not_zip(Some(index));
    let central = read_central(input, central_header_start, index, slot)?;

    let local = read_at(input, central.header_start, LOCAL_LENGTH, slot)?
        .filter(|bytes| u32_at(bytes, 0) == Some(LOCAL_SIGNATURE))
        .ok_or_else(malformed)?;
    let l16 = |offset| u16_at(&local, offset).ok_or_else(malformed);
    let local_version = l16(4)?;
    let local_flags = l16(6)?;
    let local_method = l16(8)?;
    let local_name_length = l16(26)?;
    let local_extra_length = l16(28)?;
    let local_variable = central
        .header_start
        .saturating_add(u64::try_from(LOCAL_LENGTH).unwrap_or(u64::MAX));
    let local_name = read_at(input, local_variable, usize::from(local_name_length), slot)?
        .ok_or_else(malformed)?;
    let local_extra = read_at(
        input,
        local_variable.saturating_add(u64::from(local_name_length)),
        usize::from(local_extra_length),
        slot,
    )?
    .ok_or_else(malformed)?;
    let data_start = local_variable
        .saturating_add(u64::from(local_name_length))
        .saturating_add(u64::from(local_extra_length));

    let central_ids = extra_fields(&central.extra).ok_or_else(malformed)?;
    let local_ids = extra_fields(&local_extra).ok_or_else(malformed)?;
    let has = |wanted: u16| {
        central_ids
            .iter()
            .chain(&local_ids)
            .any(|(id, _)| *id == wanted)
    };

    if has(EXTRA_UNICODE_PATH) || has(EXTRA_UNICODE_COMMENT) {
        return Err(hostile(Hostile::AlternateEntryName, Some(index)));
    }
    let name = String::from_utf8(central.name)
        .map_err(|_| hostile(Hostile::EntryNameNotUtf8, Some(index)))?;
    if !safe_name(&name) {
        return Err(hostile(Hostile::EntryName, Some(index)));
    }
    let encryption = FLAG_ENCRYPTED | FLAG_STRONG_ENCRYPTION | FLAG_DIRECTORY_ENCRYPTED;
    if (central.flags | local_flags) & encryption != 0 {
        return Err(hostile(Hostile::ZipEncryption, Some(index)));
    }
    let method = match central.method {
        METHOD_STORED => EntryMethod::Stored,
        METHOD_DEFLATED => EntryMethod::Deflated,
        _ => return Err(hostile(Hostile::CompressionMethod, Some(index))),
    };
    if ![METHOD_STORED, METHOD_DEFLATED].contains(&local_method) {
        return Err(hostile(Hostile::CompressionMethod, Some(index)));
    }
    if !VERSIONS_NEEDED.contains(&central.version_needed)
        || !VERSIONS_NEEDED.contains(&local_version)
    {
        return Err(hostile(Hostile::VersionNeeded, Some(index)));
    }
    let file_type = (central.external_attributes >> 16) & FILE_TYPE_MASK;
    let special_file = ![0, FILE_TYPE_REGULAR, FILE_TYPE_DIRECTORY].contains(&file_type);
    let link_data = central_ids
        .iter()
        .chain(&local_ids)
        .any(|&(id, data)| id == EXTRA_UNIX && data.len() > UNIX_FIXED_LENGTH);
    if special_file || link_data {
        return Err(hostile(Hostile::LinkEntry, Some(index)));
    }
    if central.size > limits.max_entry_bytes {
        return Err(limit(LimitKind::EntryBytes));
    }
    if central.disk_start != 0 {
        return Err(hostile(Hostile::SplitArchive, Some(index)));
    }
    if local_name != name.as_bytes() || local_method != central.method {
        return Err(hostile(Hostile::InconsistentHeaders, Some(index)));
    }
    if method == EntryMethod::Stored && central.compressed_size != central.size {
        return Err(hostile(Hostile::SizeMismatch, Some(index)));
    }
    if name.ends_with('/') && (central.size != 0 || central.compressed_size > EMPTY_DEFLATE_LENGTH)
    {
        return Err(hostile(Hostile::DataOutsideEntries, Some(index)));
    }

    let scanned = Scanned {
        name,
        method,
        flags: central.flags,
        crc32: central.crc32,
        compressed_size: central.compressed_size,
        size: central.size,
        header_start: central.header_start,
        central_header_start,
        data_start,
        local_zip64: local_ids.iter().any(|(id, _)| *id == EXTRA_ZIP64),
        last_modified: None,
    };
    Ok((scanned, central.end))
}

/// The entries, with their data descriptors, fill the archive from offset 0 to
/// the central directory without a gap or an overlap.
fn check_coverage<R: Read + Seek>(
    input: &mut R,
    scanned: &[Scanned],
    directory_offset: u64,
    slot: &ErrorSlot,
) -> Result<(), PublicationError> {
    let mut order: Vec<usize> = (0..scanned.len()).collect();
    order.sort_by_key(|&i| scanned.get(i).map_or(u64::MAX, |entry| entry.header_start));
    let mut next = 0u64;
    for index in order {
        let Some(entry) = scanned.get(index) else {
            return Err(not_zip(Some(index)));
        };
        if entry.header_start > next {
            return Err(hostile(Hostile::DataOutsideEntries, None));
        }
        if entry.header_start < next {
            return Err(hostile(Hostile::InconsistentHeaders, Some(index)));
        }
        let data_end = entry
            .data_start
            .checked_add(entry.compressed_size)
            .ok_or_else(|| hostile(Hostile::InconsistentHeaders, Some(index)))?;
        next = if entry.flags & FLAG_DESCRIPTOR != 0 {
            let length = descriptor_length(input, data_end, entry, slot)?
                .ok_or_else(|| hostile(Hostile::InconsistentHeaders, Some(index)))?;
            data_end.saturating_add(length)
        } else {
            data_end
        };
    }
    if next < directory_offset {
        return Err(hostile(Hostile::DataOutsideEntries, None));
    }
    if next > directory_offset {
        return Err(hostile(Hostile::InconsistentHeaders, None));
    }
    Ok(())
}

/// APPNOTE §4.3.9: the length of the data descriptor at `at`, with or without
/// its signature, when it agrees with the central directory. Its sizes take
/// 8 bytes each when the local header holds a ZIP64 extra field.
fn descriptor_length<R: Read + Seek>(
    input: &mut R,
    at: u64,
    entry: &Scanned,
    slot: &ErrorSlot,
) -> Result<Option<u64>, PublicationError> {
    let width: usize = if entry.local_zip64 { 8 } else { 4 };
    let unsigned = 4 + 2 * width;
    let mut bytes = Vec::new();
    input.seek(SeekFrom::Start(at)).map_err(|e| slot.io(e))?;
    input
        .by_ref()
        .take(u64::try_from(4 + unsigned).unwrap_or(0))
        .read_to_end(&mut bytes)
        .map_err(|e| slot.io(e))?;
    let size_at = |offset: usize| {
        if entry.local_zip64 {
            u64_at(&bytes, offset)
        } else {
            u32_at(&bytes, offset).map(u64::from)
        }
    };
    let agrees = |start: usize| {
        u32_at(&bytes, start) == Some(entry.crc32)
            && size_at(start + 4) == Some(entry.compressed_size)
            && size_at(start + 4 + width) == Some(entry.size)
    };
    if u32_at(&bytes, 0) == Some(DESCRIPTOR_SIGNATURE) && agrees(4) {
        return Ok(u64::try_from(4 + unsigned).ok());
    }
    if agrees(0) {
        return Ok(u64::try_from(unsigned).ok());
    }
    Ok(None)
}

/// `zip` opens the archive at offset 0, finds no duplicate name, and every
/// local header agrees with the central directory, with no overlap and no
/// unlisted local header; and it sees the entries our checks saw.
fn open_with_zip<R: Read + Seek>(
    mut input: Tracked<R>,
    scanned: &mut [Scanned],
    slot: &ErrorSlot,
) -> Result<ZipArchive<Tracked<R>>, PublicationError> {
    input.seek(SeekFrom::Start(0)).map_err(|e| slot.io(e))?;
    let start = read_at(&mut input, 0, 4, slot)?;
    let local = start.as_deref().and_then(|b| u32_at(b, 0)) == Some(LOCAL_SIGNATURE);
    let mut archive = ZipArchive::with_config(known_offset(), input).map_err(|_| {
        slot.taken().unwrap_or_else(|| {
            if local || scanned.is_empty() {
                not_zip(None)
            } else {
                hostile(Hostile::DataOutsideEntries, None)
            }
        })
    })?;
    if archive.has_duplicate_names() {
        return Err(hostile(Hostile::DuplicateEntryName, None));
    }
    slot.clear();
    if archive.validate_header_consistency().is_err() {
        return Err(slot
            .taken()
            .unwrap_or_else(|| hostile(Hostile::InconsistentHeaders, None)));
    }
    if archive.len() != scanned.len() {
        return Err(hostile(Hostile::InconsistentHeaders, None));
    }
    slot.clear();
    for (index, ours) in scanned.iter_mut().enumerate() {
        let entry = archive
            .by_index_raw(index)
            .map_err(|_| slot.taken().unwrap_or_else(|| not_zip(Some(index))))?;
        if entry.encrypted() {
            return Err(hostile(Hostile::ZipEncryption, Some(index)));
        }
        let agrees = entry.header_start() == ours.header_start
            && entry.central_header_start() == ours.central_header_start
            && entry.data_start() == Some(ours.data_start)
            && entry.compressed_size() == ours.compressed_size
            && entry.size() == ours.size
            && entry.crc32() == ours.crc32;
        if !agrees {
            return Err(hostile(Hostile::InconsistentHeaders, Some(index)));
        }
        ours.last_modified = entry.last_modified();
    }
    Ok(archive)
}

/// APPNOTE §4.4.17 and OCF §3.4: a relative path with forward slashes, no
/// drive letter, backslash or NUL, no `.`, `..` or empty segment except the
/// trailing `/` of a directory, and no segment longer than
/// [`MAX_SEGMENT_BYTES`].
fn safe_name(name: &str) -> bool {
    if name.is_empty() || name.starts_with('/') || name.contains(['\\', '\0']) {
        return false;
    }
    let mut bytes = name.bytes();
    if let (Some(first), Some(b':')) = (bytes.next(), bytes.next())
        && first.is_ascii_alphabetic()
    {
        return false;
    }
    let segments: Vec<&str> = name.split('/').collect();
    let last = segments.len().saturating_sub(1);
    segments
        .iter()
        .enumerate()
        .all(|(i, segment)| match *segment {
            "." | ".." => false,
            "" => i == last,
            _ => segment.len() <= MAX_SEGMENT_BYTES,
        })
}

/// The fields of an extra field area as `(id, data)` (APPNOTE §4.5.1), or
/// `None` when a field runs past its end.
fn extra_fields(extra: &[u8]) -> Option<Vec<(u16, &[u8])>> {
    let mut fields = Vec::new();
    let mut at = 0usize;
    while at < extra.len() {
        let id = u16_at(extra, at)?;
        let length = usize::from(u16_at(extra, at.checked_add(2)?)?);
        let start = at.checked_add(4)?;
        at = start.checked_add(length)?;
        fields.push((id, extra.get(start..at)?));
    }
    Some(fields)
}

fn contains(bytes: &[u8], signature: u32) -> bool {
    let signature = signature.to_le_bytes();
    bytes.windows(4).any(|window| window == signature)
}

/// `length` bytes at `offset`, or `None` when the input ends before.
fn read_at<R: Read + Seek>(
    input: &mut R,
    offset: u64,
    length: usize,
    slot: &ErrorSlot,
) -> Result<Option<Vec<u8>>, PublicationError> {
    input
        .seek(SeekFrom::Start(offset))
        .map_err(|e| slot.io(e))?;
    let mut bytes = Vec::new();
    input
        .by_ref()
        .take(u64::try_from(length).unwrap_or(u64::MAX))
        .read_to_end(&mut bytes)
        .map_err(|e| slot.io(e))?;
    Ok((bytes.len() == length).then_some(bytes))
}

fn le<const N: usize>(bytes: &[u8], at: usize) -> Option<[u8; N]> {
    bytes.get(at..at.checked_add(N)?)?.try_into().ok()
}

fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    le(bytes, at).map(u16::from_le_bytes)
}

fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    le(bytes, at).map(u32::from_le_bytes)
}

fn u64_at(bytes: &[u8], at: usize) -> Option<u64> {
    le(bytes, at).map(u64::from_le_bytes)
}

fn hostile(kind: Hostile, entry: Option<usize>) -> PublicationError {
    PublicationError::Hostile { kind, entry }
}

fn not_zip(entry: Option<usize>) -> PublicationError {
    PublicationError::Unreadable {
        kind: Unreadable::NotZip,
        entry,
    }
}

fn limit(kind: LimitKind) -> PublicationError {
    PublicationError::LimitExceeded { kind }
}

fn no_such_entry() -> PublicationError {
    PublicationError::Io(io::Error::new(
        io::ErrorKind::InvalidInput,
        "no entry at this index",
    ))
}

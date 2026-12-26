//! ZIP archives written byte by byte from APPNOTE 6.3.11, so that tests can
//! build archives a ZIP library refuses to write. There is no ZIP64.

use std::io::Write;
use std::ops::Range;

use flate2::Compression;
use flate2::write::DeflateEncoder;

const LOCAL_HEADER_SIGNATURE: u32 = 0x0403_4b50;
const CENTRAL_HEADER_SIGNATURE: u32 = 0x0201_4b50;
const END_SIGNATURE: u32 = 0x0605_4b50;
const DESCRIPTOR_SIGNATURE: u32 = 0x0807_4b50;
const DATA_DESCRIPTOR_FLAG: u16 = 1 << 3;
const STORED: u16 = 0;
const DEFLATED: u16 = 8;
const DOS_TIME: u16 = 0;
/// 1980-01-01 in MS-DOS form.
const DOS_DATE: u16 = 0x0021;
/// The comment length, disk number start and internal attributes of a central
/// directory header, two bytes each.
const NO_COMMENT_DISK_OR_INTERNAL_ATTRIBUTES: [u8; 6] = [0; 6];

/// One entry of a [`RawZip`]. Every field is written as it stands, so a test
/// can make any of them false.
#[derive(Debug, Clone)]
pub struct RawEntry {
    /// The name, in the central directory and, unless `local_name` is set, in
    /// the local header.
    pub name: Vec<u8>,
    /// The file data as stored: already compressed for method 8.
    pub data: Vec<u8>,
    /// The compression method (APPNOTE §4.4.5).
    pub method: u16,
    /// The general purpose bit flag (APPNOTE §4.4.4). With bit 3 the local
    /// header holds zeros for the CRC and both sizes.
    pub flags: u16,
    /// The version needed to extract (APPNOTE §4.4.3).
    pub version_needed: u16,
    /// The version made by (APPNOTE §4.4.2), in the central directory only.
    pub version_made_by: u16,
    /// The external file attributes, in the central directory only. See
    /// [`unix_mode`].
    pub external_attributes: u32,
    /// The extra field of the local header, verbatim.
    pub local_extra: Vec<u8>,
    /// The extra field of the central directory record, verbatim.
    pub central_extra: Vec<u8>,
    /// The CRC-32 to write. `None` computes it from `data`.
    pub crc32: Option<u32>,
    /// The compressed size to write. `None` is the length of `data`.
    pub compressed_size: Option<u32>,
    /// The uncompressed size to write. `None` is the length of `data`.
    pub uncompressed_size: Option<u32>,
    /// A different name for the local header only.
    pub local_name: Option<Vec<u8>>,
    /// Bytes written after `data`, verbatim. Set flag bit 3 as well for a data
    /// descriptor; see [`descriptor`].
    pub data_descriptor: Vec<u8>,
}

impl RawEntry {
    /// A stored entry (method 0) with no flags, extra fields or overrides.
    pub fn stored(name: impl AsRef<[u8]>, data: impl AsRef<[u8]>) -> Self {
        Self {
            name: name.as_ref().to_vec(),
            data: data.as_ref().to_vec(),
            method: STORED,
            flags: 0,
            version_needed: 10,
            version_made_by: 20,
            external_attributes: 0,
            local_extra: Vec::new(),
            central_extra: Vec::new(),
            crc32: None,
            compressed_size: None,
            uncompressed_size: None,
            local_name: None,
            data_descriptor: Vec::new(),
        }
    }

    /// A Deflate entry (method 8) holding `plain` compressed, with the CRC-32
    /// and uncompressed size of `plain`.
    pub fn deflated(name: impl AsRef<[u8]>, plain: impl AsRef<[u8]>) -> Self {
        let plain = plain.as_ref();
        let mut entry = Self::stored(name, deflate(plain));
        entry.method = DEFLATED;
        entry.version_needed = 20;
        entry.crc32 = Some(crc32fast::hash(plain));
        entry.uncompressed_size = Some(length32(plain.len()));
        entry
    }

    fn crc32_value(&self) -> u32 {
        self.crc32.unwrap_or_else(|| crc32fast::hash(&self.data))
    }

    fn compressed_size_value(&self) -> u32 {
        self.compressed_size
            .unwrap_or_else(|| length32(self.data.len()))
    }

    fn uncompressed_size_value(&self) -> u32 {
        self.uncompressed_size
            .unwrap_or_else(|| length32(self.data.len()))
    }

    /// APPNOTE §4.3.7.
    fn write_local_header(&self, zip: &mut Vec<u8>) {
        let name = self.local_name.as_ref().unwrap_or(&self.name);
        let deferred = self.flags & DATA_DESCRIPTOR_FLAG != 0;
        let value = |value: u32| if deferred { 0 } else { value };

        put_u32(zip, LOCAL_HEADER_SIGNATURE);
        put_u16(zip, self.version_needed);
        put_u16(zip, self.flags);
        put_u16(zip, self.method);
        put_u16(zip, DOS_TIME);
        put_u16(zip, DOS_DATE);
        put_u32(zip, value(self.crc32_value()));
        put_u32(zip, value(self.compressed_size_value()));
        put_u32(zip, value(self.uncompressed_size_value()));
        put_u16(zip, length16(name.len()));
        put_u16(zip, length16(self.local_extra.len()));
        zip.extend_from_slice(name);
        zip.extend_from_slice(&self.local_extra);
    }

    /// APPNOTE §4.3.12, with no file comment.
    fn write_central_header(&self, zip: &mut Vec<u8>, name: &[u8], local_offset: u32) {
        put_u32(zip, CENTRAL_HEADER_SIGNATURE);
        put_u16(zip, self.version_made_by);
        put_u16(zip, self.version_needed);
        put_u16(zip, self.flags);
        put_u16(zip, self.method);
        put_u16(zip, DOS_TIME);
        put_u16(zip, DOS_DATE);
        put_u32(zip, self.crc32_value());
        put_u32(zip, self.compressed_size_value());
        put_u32(zip, self.uncompressed_size_value());
        put_u16(zip, length16(name.len()));
        put_u16(zip, length16(self.central_extra.len()));
        zip.extend_from_slice(&NO_COMMENT_DISK_OR_INTERNAL_ATTRIBUTES);
        put_u32(zip, self.external_attributes);
        put_u32(zip, local_offset);
        zip.extend_from_slice(name);
        zip.extend_from_slice(&self.central_extra);
    }
}

/// A ZIP archive laid out as APPNOTE §4.3.6 describes, with places to put
/// bytes where none belong and fields to make false. The default is an empty
/// archive.
#[derive(Debug, Clone, Default)]
pub struct RawZip {
    /// The entries, in the order of both their data and the central directory.
    pub entries: Vec<RawEntry>,
    /// Bytes before the first local header. Every offset the archive records
    /// counts them.
    pub prefix: Vec<u8>,
    /// The `.ZIP` file comment of the end record.
    pub comment: Vec<u8>,
    /// Bytes after the end record.
    pub suffix: Vec<u8>,
    /// Bytes between the last entry and the central directory.
    pub between_entries_and_directory: Vec<u8>,
    /// Bytes between the central directory and the end record.
    pub between_directory_and_end: Vec<u8>,
    /// The "number of this disk" of the end record.
    pub disk_number: u16,
    /// Written as both entry counts of the end record instead of the true one.
    pub total_entries_override: Option<u16>,
    /// Written as the central directory size instead of the true one.
    pub directory_size_override: Option<u32>,
    /// Further central directory records: `(i, name)` adds one that points at
    /// the local header of entry `i` under another name, an overlap.
    pub extra_central_records: Vec<(usize, Vec<u8>)>,
}

/// Where [`RawZip::build_with_layout`] put the headers, so a test can
/// overwrite header bytes only.
#[derive(Debug, Clone)]
pub struct RawLayout {
    /// Each local file header with its name and extra field, in entry order.
    pub local_headers: Vec<Range<usize>>,
    /// The central directory records.
    pub central_directory: Range<usize>,
    /// The end of central directory record with its comment.
    pub end_record: Range<usize>,
}

impl RawZip {
    /// The bytes of the archive.
    pub fn build(&self) -> Vec<u8> {
        self.build_with_layout().0
    }

    /// The bytes of the archive and where its headers are. The end record is
    /// that of APPNOTE §4.3.16.
    pub fn build_with_layout(&self) -> (Vec<u8>, RawLayout) {
        let mut zip = self.prefix.clone();
        let mut local_headers = Vec::new();
        let mut offsets = Vec::new();
        for entry in &self.entries {
            let start = zip.len();
            offsets.push(length32(start));
            entry.write_local_header(&mut zip);
            local_headers.push(start..zip.len());
            zip.extend_from_slice(&entry.data);
            zip.extend_from_slice(&entry.data_descriptor);
        }
        zip.extend_from_slice(&self.between_entries_and_directory);

        let directory_start = zip.len();
        for (entry, &offset) in self.entries.iter().zip(&offsets) {
            entry.write_central_header(&mut zip, &entry.name, offset);
        }
        for (index, name) in &self.extra_central_records {
            let (entry, &offset) = self
                .entries
                .get(*index)
                .zip(offsets.get(*index))
                .expect("an extra central record names an existing entry");
            entry.write_central_header(&mut zip, name, offset);
        }
        let central_directory = directory_start..zip.len();
        zip.extend_from_slice(&self.between_directory_and_end);

        let end_start = zip.len();
        let count = self
            .total_entries_override
            .unwrap_or_else(|| length16(self.entries.len() + self.extra_central_records.len()));
        put_u32(&mut zip, END_SIGNATURE);
        put_u16(&mut zip, self.disk_number);
        put_u16(&mut zip, 0);
        put_u16(&mut zip, count);
        put_u16(&mut zip, count);
        put_u32(
            &mut zip,
            self.directory_size_override
                .unwrap_or_else(|| length32(central_directory.len())),
        );
        put_u32(&mut zip, length32(directory_start));
        put_u16(&mut zip, length16(self.comment.len()));
        zip.extend_from_slice(&self.comment);
        let end_record = end_start..zip.len();
        zip.extend_from_slice(&self.suffix);

        let layout = RawLayout {
            local_headers,
            central_directory,
            end_record,
        };
        (zip, layout)
    }
}

/// `bytes` as a raw Deflate stream (RFC 1951), the data of a method 8 entry.
pub fn deflate(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = DeflateEncoder::new(Vec::new(), Compression::default());
    encoder
        .write_all(bytes)
        .expect("writing to memory succeeds");
    encoder.finish().expect("writing to memory succeeds")
}

/// A data descriptor (APPNOTE §4.3.9), with or without its optional signature.
pub fn descriptor(crc32: u32, compressed: u32, uncompressed: u32, with_signature: bool) -> Vec<u8> {
    let mut bytes = Vec::new();
    if with_signature {
        put_u32(&mut bytes, DESCRIPTOR_SIGNATURE);
    }
    put_u32(&mut bytes, crc32);
    put_u32(&mut bytes, compressed);
    put_u32(&mut bytes, uncompressed);
    bytes
}

/// The external attributes holding a Unix file mode in their high two bytes,
/// as Unix tools write them. Use it with `version_made_by` `0x031E`.
pub fn unix_mode(mode: u32) -> u32 {
    mode << 16
}

fn put_u16(bytes: &mut Vec<u8>, value: u16) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn put_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn length16(length: usize) -> u16 {
    u16::try_from(length).expect("the length fits a ZIP field without ZIP64")
}

fn length32(length: usize) -> u32 {
    u32::try_from(length).expect("the length fits a ZIP field without ZIP64")
}

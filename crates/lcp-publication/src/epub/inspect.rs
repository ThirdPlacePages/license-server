//! Reporting what an EPUB encrypts and how, without a key (publication
//! analysis, How reading apps read protected publications).

use std::collections::HashMap;
use std::io::{Read, Seek};

use crate::epub::decrypt::{self, Scheme};
use crate::epub::structure::EncryptedDataEntry;
use crate::error::PublicationError;
use crate::limits::Limits;
use crate::path::Reference;
use crate::zip_read::EntryMethod;

/// What an EPUB holds, as its container, package documents and
/// `META-INF/encryption.xml` say. Nothing in it was checked against the content,
/// which needs the Content Key.
///
/// The paths come from the input: whoever prints them must escape them.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct EpubInspection {
    /// The title of the first rendition, its first non-empty `dc:title`.
    pub title: Option<String>,
    /// The path of the package document of each rendition, in the order of
    /// `META-INF/container.xml`.
    pub renditions: Vec<String>,
    /// Every entry of the archive, in central directory order.
    pub entries: Vec<EntryInspection>,
    /// Whether there is a License Document, `META-INF/license.lcpl`.
    pub has_license: bool,
    /// Whether `META-INF/encryption.xml` declares any LCP resource.
    pub lcp_protected: bool,
    /// The number of manifest items, over all renditions, whose `href` is a
    /// remote URL.
    pub remote_resources: usize,
    /// The number of `EncryptedData` whose `OriginalLength` is not an unsigned
    /// integer, which the entries report as absent.
    pub invalid_original_lengths: usize,
    /// The number of `EncryptedData` that name no entry of the archive, which
    /// no entry reports.
    pub unmatched_encrypted_data: usize,
}

/// One entry of the archive.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct EntryInspection {
    /// Its index in the central directory.
    pub index: usize,
    /// Its name.
    pub path: String,
    /// How the ZIP stores it.
    pub zip_method: ZipMethod,
    /// Its declared size once inflated, in bytes; for an encrypted resource,
    /// the encrypted size.
    pub size: u64,
    /// Its size as stored in the ZIP, in bytes.
    pub compressed_size: u64,
    /// What `encryption.xml` says of it.
    pub state: EntryState,
}

/// The compression method of a ZIP entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum ZipMethod {
    /// Method 0.
    Stored,
    /// Method 8.
    Deflated,
}

/// How `META-INF/encryption.xml` protects an entry.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum EntryState {
    /// No `EncryptedData` names it.
    Clear,
    /// A directory entry.
    Directory,
    /// Obfuscated by a font obfuscation algorithm.
    Obfuscated {
        /// `EncryptionMethod/@Algorithm`.
        algorithm: String,
    },
    /// Declared encrypted, by LCP or otherwise.
    Encrypted(EncryptedResource),
}

/// An `EncryptedData` that is not a font obfuscation, as written.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct EncryptedResource {
    /// `EncryptionMethod/@Algorithm`.
    pub algorithm: Option<String>,
    /// Whether it is an LCP resource: its `RetrievalMethod` `URI` is that of
    /// the licence's content key (LCP-2.2-8).
    pub lcp: bool,
    /// `Compression/@Method`.
    pub compression_method: Option<String>,
    /// `Compression/@OriginalLength`, when it is an unsigned integer.
    pub original_length: Option<u64>,
}

/// Reports what the EPUB `input` holds and what is encrypted, without a key.
///
/// It decrypts nothing and refuses nothing for being protected, whatever the
/// producer or the DRM.
///
/// # Errors
///
/// - [`PublicationError::InputTooLarge`], [`PublicationError::LimitExceeded`],
///   [`PublicationError::Hostile`] and [`PublicationError::Unreadable`] as when
///   protecting; two `EncryptedData` naming the same resource are
///   [`Hostile::DuplicateEncryptedData`](crate::error::Hostile::DuplicateEncryptedData).
/// - [`PublicationError::Io`] when reading fails.
pub fn inspect<R: Read + Seek>(
    input: R,
    limits: &Limits,
) -> Result<EpubInspection, PublicationError> {
    let (archive, structure) = decrypt::read(input, limits)?;
    let data = structure
        .encryption
        .iter()
        .flat_map(|encryption| &encryption.data);
    let lcp_protected = data.clone().any(|data| Scheme::of(data) == Scheme::Lcp);
    let invalid_original_lengths = data
        .clone()
        .filter(|data| data.invalid_original_length)
        .count();
    let unmatched_encrypted_data = data.clone().filter(|data| data.entry.is_none()).count();
    let declared: HashMap<usize, &EncryptedDataEntry> = data
        .filter_map(|data| data.entry.map(|index| (index, data)))
        .collect();

    let entries = archive
        .entries()
        .iter()
        .map(|entry| EntryInspection {
            index: entry.index,
            path: entry.name.clone(),
            zip_method: match entry.method {
                EntryMethod::Stored => ZipMethod::Stored,
                EntryMethod::Deflated => ZipMethod::Deflated,
            },
            size: entry.size,
            compressed_size: entry.compressed_size,
            state: if entry.is_dir {
                EntryState::Directory
            } else {
                declared
                    .get(&entry.index)
                    .map_or(EntryState::Clear, |data| state_of(data))
            },
        })
        .collect();

    let remote_resources = structure
        .renditions
        .iter()
        .flat_map(|rendition| &rendition.items)
        .filter(|item| item.reference == Reference::Remote)
        .count();

    Ok(EpubInspection {
        title: structure.renditions.first().and_then(|r| r.title.clone()),
        renditions: structure
            .renditions
            .into_iter()
            .map(|rendition| rendition.package_path)
            .collect(),
        entries,
        has_license: structure.license_entry.is_some(),
        lcp_protected,
        remote_resources,
        invalid_original_lengths,
        unmatched_encrypted_data,
    })
}

/// The state of the entry that `data` names.
fn state_of(data: &EncryptedDataEntry) -> EntryState {
    let scheme = Scheme::of(data);
    match &data.algorithm {
        Some(algorithm) if scheme == Scheme::Obfuscation => EntryState::Obfuscated {
            algorithm: algorithm.clone(),
        },
        _ => EntryState::Encrypted(EncryptedResource {
            algorithm: data.algorithm.clone(),
            lcp: scheme == Scheme::Lcp,
            compression_method: data.compression_method.clone(),
            original_length: data.original_length,
        }),
    }
}

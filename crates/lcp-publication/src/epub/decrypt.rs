//! Decrypting a protected EPUB for verification (cryptography analysis,
//! Decryption by a consumer, step 6; record 0018, decisions 3, 8 and 10), and
//! the reading of the publication that [`inspect`](super::inspect::inspect)
//! shares.

use std::collections::{HashMap, HashSet};
use std::io::{Read, Seek, Write};

use lcp_crypto::profile::AES256_CBC_URI;
use lcp_crypto::secret::ContentKey;

use crate::epub::encryption_xml;
use crate::epub::media::{self, EPUB_MIMETYPE, LCP_RETRIEVAL_URI};
use crate::epub::structure::{self, EncryptedDataEntry, EncryptionXml, EpubStructure};
use crate::error::{DecryptionFailure, Hostile, PublicationError, Unreadable};
use crate::limits::Limits;
use crate::pipeline::{self, PackageWriter};
use crate::zip_read::SafeArchive;

const MIMETYPE_PATH: &str = "mimetype";
const ENCRYPTION_PATH: &str = "META-INF/encryption.xml";
const LICENSE_PATH: &str = "META-INF/license.lcpl";

const NOT_DECRYPTED: [&str; 3] = [MIMETYPE_PATH, ENCRYPTION_PATH, LICENSE_PATH];

/// How an `EncryptedData` of `encryption.xml` protects its resource.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Scheme {
    /// Font obfuscation, IDPF's or Adobe's.
    Obfuscation,
    /// LCP, recognised by its `RetrievalMethod` `URI` (LCP-2.2-8).
    Lcp,
    /// Anything else.
    Other,
}

impl Scheme {
    /// The scheme of `data`.
    pub(super) fn of(data: &EncryptedDataEntry) -> Self {
        if data.algorithm.as_deref().is_some_and(media::is_obfuscation) {
            Self::Obfuscation
        } else if data.retrieval_uri.as_deref() == Some(LCP_RETRIEVAL_URI) {
            Self::Lcp
        } else {
            Self::Other
        }
    }
}

/// The checked archive of `input` and its structure, refused when two
/// `EncryptedData` name the same resource (record 0018, decision 3).
pub(super) fn read<R: Read + Seek>(
    input: R,
    limits: &Limits,
) -> Result<(SafeArchive<R>, EpubStructure), PublicationError> {
    let mut archive = SafeArchive::open(input, limits)?;
    let structure = structure::read_structure(&mut archive, limits)?;
    if let Some(encryption) = &structure.encryption {
        let mut named = HashSet::new();
        let unique = encryption
            .data
            .iter()
            .all(|data| named.insert(data.cipher_reference.as_str()));
        if !unique {
            return Err(PublicationError::Hostile {
                kind: Hostile::DuplicateEncryptedData,
                entry: Some(encryption.entry),
            });
        }
    }
    Ok((archive, structure))
}

/// What decrypting an EPUB produced.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct DecryptedEpub {
    /// The number of resources that were decrypted.
    pub decrypted_resources: usize,
}

/// A resource to decrypt, as `encryption.xml` declares it.
struct Resource {
    /// Whether it was deflated before it was encrypted.
    inflate: bool,
    /// Its `OriginalLength`.
    original_length: Option<u64>,
}

/// What decryption does with the entries of `encryption.xml`.
#[derive(Default)]
struct Plan {
    /// The font obfuscations to keep.
    obfuscations: Vec<EncryptedDataEntry>,
    /// The resources to decrypt, by entry index.
    resources: HashMap<usize, Resource>,
}

/// Refuses an `EncryptedKey` or any other child than `EncryptedData`, then, in
/// document order, an `EncryptedData` that is neither a font obfuscation nor an
/// LCP resource this crate decrypts, that names a file the output writes or
/// leaves out, or that names no entry.
fn plan(encryption: Option<&EncryptionXml>) -> Result<Plan, PublicationError> {
    let mut plan = Plan::default();
    let Some(encryption) = encryption else {
        return Ok(plan);
    };
    if encryption.has_encrypted_key || encryption.has_other_children {
        return Err(PublicationError::Unreadable {
            kind: Unreadable::UnsupportedEncryption,
            entry: Some(encryption.entry),
        });
    }
    for data in &encryption.data {
        let unsupported = || PublicationError::Unreadable {
            kind: Unreadable::UnsupportedEncryption,
            entry: data.entry.or(Some(encryption.entry)),
        };
        match Scheme::of(data) {
            Scheme::Obfuscation => plan.obfuscations.push(data.clone()),
            Scheme::Lcp if data.algorithm.as_deref() == Some(AES256_CBC_URI) => {
                if data.invalid_original_length
                    || NOT_DECRYPTED.contains(&data.cipher_reference.as_str())
                {
                    return Err(unsupported());
                }
                let inflate = match data.compression_method.as_deref() {
                    None | Some("0") => false,
                    Some("8") => true,
                    Some(_) => return Err(unsupported()),
                };
                let entry = data.entry.ok_or(PublicationError::Decryption {
                    kind: DecryptionFailure::MissingEntry,
                    entry: None,
                })?;
                plan.resources.insert(
                    entry,
                    Resource {
                        inflate,
                        original_length: data.original_length,
                    },
                );
            }
            Scheme::Lcp | Scheme::Other => return Err(unsupported()),
        }
    }
    Ok(plan)
}

/// Refuses an input with no `mimetype` but an entry equal to that name after
/// canonical normalisation and full case folding (record 0018, decision 11):
/// the output, which writes `mimetype`, would hold both names.
fn refuse_near_mimetype<R: Read + Seek>(archive: &SafeArchive<R>) -> Result<(), PublicationError> {
    if archive.find(MIMETYPE_PATH).is_none()
        && let Some(near) = archive.find_caseless(MIMETYPE_PATH)
    {
        return Err(PublicationError::Hostile {
            kind: Hostile::AmbiguousReference,
            entry: Some(near.index),
        });
    }
    Ok(())
}

/// Decrypts the LCP-protected EPUB `input` with its Content Key `key` into an
/// EPUB without LCP written to `output`, whose resources are the original
/// bytes (LCP §2.2).
///
/// This is a tool to verify a protected publication. It checks no licence and
/// no signature: the caller vouches for the key. The output holds the
/// publication in clear and must be handled as such.
///
/// # What is written
///
/// `mimetype` first and stored, then the other entries in central directory
/// order: each LCP resource of `META-INF/encryption.xml` decrypted, inflated
/// when its `Compression` `Method` is `8` and checked against its
/// `OriginalLength` when given, the other entries copied. `META-INF/license.lcpl`
/// is left out. `META-INF/encryption.xml` is written last with only the font
/// obfuscations, which stay obfuscated, and left out when there are none
/// (record 0018, decision 8). `input` and `output` must not be the same file.
///
/// # Errors
///
/// - [`PublicationError::InputTooLarge`], [`PublicationError::LimitExceeded`],
///   [`PublicationError::Hostile`] and [`PublicationError::Unreadable`] as when
///   protecting; `max_total_bytes` also bounds all the decrypted bytes and
///   `max_ratio` each resource against its encrypted bytes.
/// - [`Unreadable::UnsupportedEncryption`] for an `EncryptedData` that is
///   neither a font obfuscation nor LCP with AES-256-CBC and a `Compression`
///   `Method` of `0` or `8`, or none; for an LCP one that names `mimetype`,
///   `META-INF/encryption.xml` or `META-INF/license.lcpl`, or whose
///   `OriginalLength` is not an unsigned integer; and for an `encryption.xml`
///   with an `EncryptedKey` or another child than `EncryptedData`.
/// - [`PublicationError::Decryption`] when an encrypted entry is missing, the
///   key is wrong or the data damaged, or a resource does not have its
///   `OriginalLength`.
/// - [`PublicationError::Crypto`] or [`PublicationError::Io`] when decrypting,
///   reading or writing fails.
///
/// CBC does not authenticate: on an error, what was written to `output` is not
/// a publication and is to be discarded.
pub fn decrypt<R: Read + Seek, W: Write + Seek>(
    input: R,
    key: &ContentKey,
    output: W,
    limits: &Limits,
) -> Result<DecryptedEpub, PublicationError> {
    let (mut archive, structure) = read(input, limits)?;
    refuse_near_mimetype(&archive)?;
    let plan = plan(structure.encryption.as_ref())?;
    let entries = archive.entries().to_vec();

    let mut package = PackageWriter::new(output);
    let mimetype_modified = structure
        .mimetype_entry
        .and_then(|index| entries.get(index))
        .and_then(|entry| entry.last_modified);
    package.write_stored(MIMETYPE_PATH, EPUB_MIMETYPE, mimetype_modified)?;

    let mut total = 0u64;
    let mut decrypted_resources = 0usize;
    for entry in &entries {
        if NOT_DECRYPTED.contains(&entry.name.as_str()) {
            continue;
        }
        let Some(resource) = plan.resources.get(&entry.index) else {
            package.copy_entry(&mut archive, entry)?;
            continue;
        };
        let sink = package.start_entry(
            &entry.name,
            resource.inflate,
            resource.original_length.unwrap_or(limits.max_entry_bytes),
            entry.last_modified,
        )?;
        let written = pipeline::decrypt_stored_entry(
            &mut archive.reader(entry.index)?,
            key,
            resource.inflate.then_some(entry.compressed_size),
            sink,
            limits,
            &mut total,
            Some(entry.index),
        )?;
        if resource
            .original_length
            .is_some_and(|expected| expected != written)
        {
            return Err(PublicationError::Decryption {
                kind: DecryptionFailure::LengthMismatch,
                entry: Some(entry.index),
            });
        }
        decrypted_resources = decrypted_resources.saturating_add(1);
    }

    if !plan.obfuscations.is_empty() {
        let encryption = encryption_xml::write(&plan.obfuscations, &[]);
        package.write_deflated(ENCRYPTION_PATH, encryption.as_bytes(), None)?;
    }
    package.finish()?.flush().map_err(PublicationError::Io)?;

    Ok(DecryptedEpub {
        decrypted_resources,
    })
}

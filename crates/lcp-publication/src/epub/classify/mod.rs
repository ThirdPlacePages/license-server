//! Which entries of an EPUB stay clear, which are encrypted and which of those
//! are deflated first (LCP §2.1, §2.2; record 0013, EPUB; record 0018,
//! decisions 3, 6 and 11; publication analysis, Clear and encrypted
//! resources).

use std::collections::{HashMap, HashSet};

use crate::epub::media::{self, NCX_MEDIA_TYPE};
use crate::epub::structure::{EncryptedDataEntry, EpubStructure, ManifestItem};
use crate::error::{Hostile, Protection, PublicationError};
use crate::zip_read::EntryInfo;

#[cfg(test)]
mod tests;

const MIMETYPE_PATH: &str = "mimetype";
const ENCRYPTION_PATH: &str = "META-INF/encryption.xml";
const META_INF: &str = "META-INF/";

/// What protection does with one entry.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Treatment {
    /// `mimetype` or `META-INF/encryption.xml`, which protection writes itself.
    Rewrite,
    /// A directory entry, kept.
    Directory,
    /// Copied as it is.
    Clear,
    /// Encrypted, after Deflate when `deflate`.
    Encrypt {
        /// Whether the resource is deflated before it is encrypted.
        deflate: bool,
    },
}

/// What protecting an EPUB does with each entry.
#[derive(Debug, Clone)]
pub(crate) struct ProtectionPlan {
    /// The treatment of each entry, by entry index.
    pub treatments: Vec<Treatment>,
    /// The font obfuscation entries kept, in the order of `encryption.xml`.
    pub obfuscations: Vec<EncryptedDataEntry>,
    /// The title of the first rendition.
    pub title: Option<String>,
    /// The files kept clear only because no manifest lists them, those under
    /// `META-INF/` left out.
    pub unlisted_clear: usize,
}

/// The protection plan of the EPUB whose structure is `structure` and whose
/// entries are `entries`.
///
/// Refused, in this order: a licence entry or encryption data other than font
/// obfuscation ([`PublicationError::AlreadyProtected`]); two `EncryptedData`
/// naming the same resource ([`Hostile::DuplicateEncryptedData`], at
/// `encryption.xml`); an obfuscation entry naming anything but a font
/// ([`Hostile::ObfuscatedNonFont`], at the resource, or at `encryption.xml`
/// when the resource is not in the archive); nothing to encrypt
/// ([`PublicationError::NothingToEncrypt`]).
pub(crate) fn plan_protection(
    structure: &EpubStructure,
    entries: &[EntryInfo],
) -> Result<ProtectionPlan, PublicationError> {
    if structure.license_entry.is_some() {
        return Err(already_protected(Protection::License));
    }

    let mut listings: HashMap<usize, Vec<&ManifestItem>> = HashMap::new();
    let mut clear_items: HashSet<usize> = HashSet::new();
    for rendition in &structure.renditions {
        for item in &rendition.items {
            let Some(entry) = item.entry else {
                continue;
            };
            listings.entry(entry).or_default().push(item);
            let is_cover_meta = item.media_type.starts_with("image/")
                && item
                    .id
                    .as_ref()
                    .is_some_and(|id| rendition.cover_ids.contains(id));
            if is_cover_meta || kept_clear_by_lcp(item) {
                clear_items.insert(entry);
            }
        }
    }

    let obfuscations = check_encryption(structure, &listings)?;
    let obfuscated: HashSet<usize> = obfuscations.iter().filter_map(|d| d.entry).collect();
    let packages: HashSet<usize> = structure
        .renditions
        .iter()
        .map(|r| r.package_entry)
        .collect();

    let mut unlisted_clear = 0usize;
    let treatments = entries
        .iter()
        .map(|entry| {
            let index = entry.index;
            if entry.is_dir {
                return Treatment::Directory;
            }
            if entry.name == MIMETYPE_PATH || entry.name == ENCRYPTION_PATH {
                return Treatment::Rewrite;
            }
            if entry.name.starts_with(META_INF)
                || packages.contains(&index)
                || clear_items.contains(&index)
                || obfuscated.contains(&index)
                || entry.size == 0
            {
                return Treatment::Clear;
            }
            let Some(items) = listings.get(&index) else {
                unlisted_clear = unlisted_clear.saturating_add(1);
                return Treatment::Clear;
            };
            Treatment::Encrypt {
                deflate: items.iter().all(|item| !media::is_codec(&item.media_type)),
            }
        })
        .collect::<Vec<_>>();

    if !treatments
        .iter()
        .any(|t| matches!(t, Treatment::Encrypt { .. }))
    {
        return Err(PublicationError::NothingToEncrypt);
    }

    Ok(ProtectionPlan {
        treatments,
        obfuscations,
        title: structure.renditions.first().and_then(|r| r.title.clone()),
        unlisted_clear,
    })
}

/// LCP-2.1-4 to LCP-2.1-6: a navigation document, an NCX document or a cover
/// image.
fn kept_clear_by_lcp(item: &ManifestItem) -> bool {
    item.media_type == NCX_MEDIA_TYPE
        || item
            .properties
            .iter()
            .any(|p| p == "nav" || p == "cover-image")
}

/// The obfuscation entries to keep, once `encryption.xml` is checked
/// (record 0013, EPUB; record 0018, decision 3).
fn check_encryption(
    structure: &EpubStructure,
    listings: &HashMap<usize, Vec<&ManifestItem>>,
) -> Result<Vec<EncryptedDataEntry>, PublicationError> {
    let Some(encryption) = &structure.encryption else {
        return Ok(Vec::new());
    };
    if encryption.has_encrypted_key {
        return Err(already_protected(Protection::EncryptedKey));
    }
    if encryption.has_other_children {
        return Err(already_protected(Protection::EncryptedData));
    }
    let mut named = HashSet::new();
    for data in &encryption.data {
        if !named.insert(data.cipher_reference.as_str()) {
            return Err(PublicationError::Hostile {
                kind: Hostile::DuplicateEncryptedData,
                entry: Some(encryption.entry),
            });
        }
    }
    if encryption
        .data
        .iter()
        .any(|data| !data.algorithm.as_deref().is_some_and(media::is_obfuscation))
    {
        return Err(already_protected(Protection::EncryptedData));
    }
    for data in &encryption.data {
        let font = data
            .entry
            .and_then(|entry| listings.get(&entry))
            .is_some_and(|items| {
                items
                    .iter()
                    .all(|item| media::may_be_obfuscated(&item.media_type, &data.cipher_reference))
            });
        if !font {
            return Err(PublicationError::Hostile {
                kind: Hostile::ObfuscatedNonFont,
                entry: data.entry.or(Some(encryption.entry)),
            });
        }
    }
    Ok(encryption.data.clone())
}

fn already_protected(kind: Protection) -> PublicationError {
    PublicationError::AlreadyProtected { kind }
}

//! Reading an LCP for PDF package: inspecting it and decrypting its PDF.

use std::io::{Read, Seek, Write};

use lcp_crypto::profile::AES256_CBC_URI;
use lcp_crypto::secret::ContentKey;

use crate::error::{DecryptionFailure, Hostile, PublicationError, Unreadable};
use crate::limits::Limits;
use crate::path::{self, Reference};
use crate::pipeline;
use crate::zip_read::{EntryInfo, EntryMethod, SafeArchive};

use super::manifest::{self, Manifest};
use super::{LCP_SCHEME, LICENSE, MANIFEST, PDF_MEDIA_TYPE};

/// What an LCP for PDF package holds, as its manifest says. Nothing in it was
/// checked against the content, which needs the Content Key.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PdfInspection {
    /// `metadata.title`, when it is a string.
    pub title: Option<String>,
    /// `metadata.numberOfPages`, when it is an integer that fits.
    pub number_of_pages: Option<u32>,
    /// The links of `readingOrder` that have an `href`, in their order.
    pub documents: Vec<PdfResource>,
    /// The `href` of the resource whose `rel` is `cover`.
    pub cover: Option<String>,
    /// Whether the package holds a License Document, `license.lcpl`.
    pub has_license: bool,
}

/// A link of `readingOrder`. A member that is absent or of another JSON type
/// is `None`.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct PdfResource {
    /// The `href`, as written.
    pub href: String,
    /// The `type`.
    pub media_type: Option<String>,
    /// The `size`: bytes before compression and encryption (PDF-10).
    pub size: Option<u64>,
    /// `properties.encrypted.scheme` (PDF-12).
    pub scheme: Option<String>,
    /// `properties.encrypted.algorithm` (PDF-13).
    pub algorithm: Option<String>,
    /// `properties.encrypted.originalLength`.
    pub original_length: Option<u64>,
    /// The index in the central directory of the entry the `href` names, or
    /// `None` when there is none.
    pub entry: Option<usize>,
    /// Whether that entry is stored in the ZIP without compression (PDF-8).
    pub stored: bool,
}

/// Reports what the LCP for PDF package `input` holds, without a key.
///
/// Every link of `readingOrder` must have the type `application/pdf` (PDF-16),
/// and there must be at least one: another Readium package, such as an
/// audiobook, is refused.
///
/// # Errors
///
/// - [`PublicationError::Unreadable`] when the input is not a ZIP, has no
///   `manifest.json`, or its manifest is not a JSON object within the limits
///   of record 0017, and with `UnsupportedPackage` when `readingOrder` is empty
///   or holds a link of another type than `application/pdf`.
/// - [`PublicationError::Hostile`] for a ZIP that another reader could read
///   differently, and for an `href` of `readingOrder` or of the cover that is
///   not a local reference.
/// - [`PublicationError::InputTooLarge`], [`PublicationError::LimitExceeded`]
///   or [`PublicationError::Io`].
pub fn inspect<R: Read + Seek>(
    input: R,
    limits: &Limits,
) -> Result<PdfInspection, PublicationError> {
    let (archive, manifest, manifest_entry) = open(input, limits)?;
    if manifest.reading_order.is_empty()
        || manifest
            .reading_order
            .iter()
            .any(|link| link.media_type.as_deref() != Some(PDF_MEDIA_TYPE))
    {
        return Err(PublicationError::Unreadable {
            kind: Unreadable::UnsupportedPackage,
            entry: Some(manifest_entry),
        });
    }
    let mut documents = Vec::new();
    for link in manifest.reading_order {
        let Some(href) = link.href else {
            continue;
        };
        let entry = entry_of(&archive, &href, manifest_entry)?;
        documents.push(PdfResource {
            entry: entry.map(|entry| entry.index),
            stored: entry.is_some_and(|entry| entry.method == EntryMethod::Stored),
            href,
            media_type: link.media_type,
            size: link.size,
            scheme: link.scheme,
            algorithm: link.algorithm,
            original_length: link.original_length,
        });
    }
    if let Some(href) = &manifest.cover {
        entry_of(&archive, href, manifest_entry)?;
    }
    Ok(PdfInspection {
        title: manifest.title,
        number_of_pages: manifest.number_of_pages,
        documents,
        cover: manifest.cover,
        has_license: archive.find(LICENSE).is_some(),
    })
}

/// Decrypts the PDF of the LCP for PDF package `input` with `key` into
/// `output`, and returns its length.
///
/// The package needs exactly one `readingOrder` link of type
/// `application/pdf`, encrypted by the LCP scheme with AES-256-CBC, and not
/// compressed: LCP for PDF does not compress the PDF (PDF-8), so it is not
/// inflated.
///
/// # Errors
///
/// Those of [`inspect()`] on opening the archive and reading the manifest, and:
///
/// - [`PublicationError::Unreadable`] with `MalformedManifest` for a member of
///   `readingOrder` of the wrong JSON type, `UnsupportedPackage` without
///   exactly one PDF link, `UnsupportedEncryption` for another scheme or
///   algorithm, or an `encrypted.compression` other than `none`.
/// - [`PublicationError::Decryption`] when the entry is missing, the key is
///   wrong or the data damaged, or the result is not as long as
///   `originalLength`, else `size`, says.
///
/// CBC does not authenticate: on an error `output` may already hold bytes,
/// which are to be discarded.
pub fn decrypt<R: Read + Seek, W: Write>(
    input: R,
    key: &ContentKey,
    mut output: W,
    limits: &Limits,
) -> Result<u64, PublicationError> {
    let (mut archive, manifest, manifest_entry) = open(input, limits)?;
    let refuse = |kind| {
        Err(PublicationError::Unreadable {
            kind,
            entry: Some(manifest_entry),
        })
    };
    if !manifest.well_typed {
        return refuse(Unreadable::MalformedManifest);
    }
    let mut documents = manifest
        .reading_order
        .iter()
        .filter(|link| link.media_type.as_deref() == Some(PDF_MEDIA_TYPE));
    let (Some(document), None) = (documents.next(), documents.next()) else {
        return refuse(Unreadable::UnsupportedPackage);
    };
    let Some(href) = &document.href else {
        return refuse(Unreadable::MalformedManifest);
    };
    if document.scheme.as_deref() != Some(LCP_SCHEME)
        || document.algorithm.as_deref() != Some(AES256_CBC_URI)
        || document.compressed
    {
        return refuse(Unreadable::UnsupportedEncryption);
    }
    let index = entry_of(&archive, href, manifest_entry)?
        .ok_or(PublicationError::Decryption {
            kind: DecryptionFailure::MissingEntry,
            entry: None,
        })?
        .index;

    let mut total = 0;
    let written = pipeline::decrypt_entry(
        &mut archive.reader(index)?,
        key,
        false,
        &mut output,
        limits,
        &mut total,
        Some(index),
    )?;
    if document
        .original_length
        .or(document.size)
        .is_some_and(|expected| expected != written)
    {
        return Err(PublicationError::Decryption {
            kind: DecryptionFailure::LengthMismatch,
            entry: Some(index),
        });
    }
    output.flush().map_err(PublicationError::Io)?;
    Ok(written)
}

/// The archive, its manifest and the index of the manifest's entry.
fn open<R: Read + Seek>(
    input: R,
    limits: &Limits,
) -> Result<(SafeArchive<R>, Manifest, usize), PublicationError> {
    let mut archive = SafeArchive::open(input, limits)?;
    let index = archive
        .find(MANIFEST)
        .ok_or(PublicationError::Unreadable {
            kind: Unreadable::UnsupportedPackage,
            entry: None,
        })?
        .index;
    let bytes = archive.read_document(index)?;
    let manifest = manifest::read(&bytes, limits, index)?;
    Ok((archive, manifest, index))
}

/// The entry that `href`, a local reference from the root, names.
fn entry_of<'a, R: Read + Seek>(
    archive: &'a SafeArchive<R>,
    href: &str,
    manifest_entry: usize,
) -> Result<Option<&'a EntryInfo>, PublicationError> {
    let Reference::Local(name) = path::resolve("", href, false, Some(manifest_entry))? else {
        return Err(PublicationError::Hostile {
            kind: Hostile::Reference,
            entry: Some(manifest_entry),
        });
    };
    Ok(archive.find(&name))
}

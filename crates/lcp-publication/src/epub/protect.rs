//! Protecting an EPUB (LCP §2; record 0013, EPUB; record 0018, decision 5;
//! publication analysis, Order of work).

use std::io::{Read, Seek, Write};

use lcp_crypto::secret::ContentKey;

use crate::epub::classify::{self, Treatment};
use crate::epub::encryption_xml::{self, LcpEntry};
use crate::epub::media::EPUB_MIMETYPE;
use crate::epub::structure;
use crate::error::{Hostile, LimitKind, PublicationError};
use crate::limits::Limits;
use crate::pipeline::{self, PackageWriter};
use crate::protected::{ProtectedPublication, PublicationFormat};
use crate::xml;
use crate::zip_read::SafeArchive;

const MIMETYPE_PATH: &str = "mimetype";
const ENCRYPTION_PATH: &str = "META-INF/encryption.xml";
const LICENSE_PATH: &str = "META-INF/license.lcpl";

const WRITTEN_ENTRIES: usize = 2;

/// Protects the EPUB `input` into an LCP-protected EPUB written to `output`,
/// its resources encrypted under `key` (LCP §2).
///
/// # What stays clear
///
/// LCP §2.1 keeps in clear what a reading app needs before it has the key:
/// `mimetype`, everything under `META-INF/`, every package document, the
/// navigation documents, the NCX and the cover images, an EPUB 2 cover
/// included. Obfuscated fonts stay obfuscated, and empty files and files that
/// no manifest lists stay clear too; the latter are counted in
/// [`ProtectedPublication::unlisted_clear_resources`]. Every other resource a
/// manifest lists is encrypted, after raw Deflate when it is not already
/// compressed (LCP-2.2-2 to LCP-2.2-4), and listed in
/// `META-INF/encryption.xml`. The crate documentation,
/// `docs/crates/lcp-publication.md`, gives the full rules.
///
/// # Key and memory
///
/// The Content Key is the caller's: it is used to encrypt and is neither
/// stored nor logged. Encryption uses a fresh IV for each resource. Resources
/// are streamed through fixed buffers, so memory does not grow with their
/// size; the output can be as large as the input, or larger, and is written in
/// one pass. `input` and `output` must not be the same file.
///
/// # Errors
///
/// - [`PublicationError::InputTooLarge`] over
///   [`Limits::max_input_bytes`], and [`PublicationError::LimitExceeded`] over
///   any other limit. The output is held to what [`decrypt`](super::decrypt())
///   would refuse under the same limits: a resource deflated beyond
///   [`Limits::max_ratio`], a `META-INF/encryption.xml` over the document and
///   XML limits, and more entries than [`Limits::max_entries`].
/// - [`PublicationError::Hostile`] or [`PublicationError::Unreadable`] when the
///   input is dangerous or cannot be read as an EPUB. An entry named like
///   `mimetype`, `META-INF/encryption.xml` or `META-INF/license.lcpl` only
///   after canonical normalisation and full case folding, without the exact
///   name, is [`Hostile::AmbiguousReference`]: the publication would hold both
///   names.
/// - [`PublicationError::AlreadyProtected`] when it holds a licence or
///   encryption data other than font obfuscation, and
///   [`PublicationError::NothingToEncrypt`] when no resource would be
///   encrypted.
/// - [`PublicationError::Crypto`] or [`PublicationError::Io`] when encrypting,
///   reading or writing fails.
///
/// On an error, what was written to `output` is not a publication and is to be
/// discarded.
pub fn protect<R: Read + Seek, W: Write + Seek>(
    input: R,
    output: W,
    key: &ContentKey,
    limits: &Limits,
) -> Result<ProtectedPublication, PublicationError> {
    let mut archive = SafeArchive::open(input, limits)?;
    refuse_near_names(&archive)?;
    let structure = structure::read_structure(&mut archive, limits)?;
    let entries = archive.entries().to_vec();
    let plan = classify::plan_protection(&structure, &entries)?;
    let output_entries = plan
        .treatments
        .iter()
        .filter(|treatment| **treatment != Treatment::Rewrite)
        .count()
        .saturating_add(WRITTEN_ENTRIES);
    if output_entries > limits.max_entries {
        return Err(exceeded(LimitKind::Entries));
    }

    let mut package = PackageWriter::new(output);
    let mimetype_modified = structure
        .mimetype_entry
        .and_then(|index| entries.get(index))
        .and_then(|entry| entry.last_modified);
    package.write_stored(MIMETYPE_PATH, EPUB_MIMETYPE, mimetype_modified)?;

    let mut encrypted = Vec::new();
    let mut clear_resources = 0usize;
    for (entry, treatment) in entries.iter().zip(&plan.treatments) {
        match *treatment {
            Treatment::Rewrite => {}
            Treatment::Directory => package.add_directory(&entry.name, entry.last_modified)?,
            Treatment::Clear => {
                package.copy_entry(&mut archive, entry)?;
                clear_resources = clear_resources.saturating_add(1);
            }
            Treatment::Encrypt { deflate } => {
                let lengths = package.encrypt_entry_measured(
                    &entry.name,
                    &mut archive.reader(entry.index)?,
                    entry.size,
                    key,
                    deflate,
                    entry.last_modified,
                )?;
                if deflate && pipeline::over_ratio(lengths.original, lengths.encrypted, limits) {
                    return Err(exceeded(LimitKind::Ratio));
                }
                encrypted.push(LcpEntry {
                    path: entry.name.clone(),
                    deflated: deflate,
                    original_length: lengths.original,
                });
            }
        }
    }

    let encryption = encryption_xml::write(&plan.obfuscations, &encrypted);
    xml::parse(encryption.as_bytes(), limits, None)?;
    package.write_deflated(ENCRYPTION_PATH, encryption.as_bytes(), None)?;
    package.finish()?.flush().map_err(PublicationError::Io)?;

    Ok(ProtectedPublication {
        format: PublicationFormat::Epub,
        title: plan.title,
        number_of_pages: None,
        encrypted_resources: encrypted.len(),
        clear_resources,
        unlisted_clear_resources: plan.unlisted_clear,
    })
}

/// Refuses an entry whose name equals that of a file [`protect`] writes, or of
/// the licence that is embedded later, only after canonical normalisation and
/// full case folding, while the exact name is absent (record 0018,
/// decision 11): the publication would hold two names that are the same to our
/// own reader and to OCF.
fn refuse_near_names<R: Read + Seek>(archive: &SafeArchive<R>) -> Result<(), PublicationError> {
    for written in [MIMETYPE_PATH, ENCRYPTION_PATH, LICENSE_PATH] {
        if archive.find(written).is_none()
            && let Some(near) = archive.find_caseless(written)
        {
            return Err(PublicationError::Hostile {
                kind: Hostile::AmbiguousReference,
                entry: Some(near.index),
            });
        }
    }
    Ok(())
}

fn exceeded(kind: LimitKind) -> PublicationError {
    PublicationError::LimitExceeded { kind }
}

//! Protecting a PDF into an LCP for PDF package.

use std::io::{Read, Seek, SeekFrom, Write};
use std::panic::catch_unwind;

use lcp_crypto::secret::ContentKey;

use crate::error::{LimitKind, PublicationError, Unreadable};
use crate::limits::Limits;
use crate::pipeline::PackageWriter;
use crate::protected::{ProtectedPublication, PublicationFormat};

use super::{MANIFEST, PUBLICATION, manifest};

/// What the input must start with, at offset 0: `lopdf` would accept bytes
/// before the header.
const PDF_HEADER: &[u8] = b"%PDF-";

/// What goes into a package besides the PDF.
#[derive(Debug, Clone, Copy)]
pub struct PdfOptions<'a> {
    /// The title. When `None` or blank, the PDF's own is used, else the file
    /// name without its extension (record 0013).
    pub title: Option<&'a str>,
    /// The name of the input file, with or without directories, used only for
    /// the title.
    pub file_name: &'a str,
    /// The cover, kept in clear (PDF-6, PDF-7). `None` adds none.
    pub cover: Option<Cover<'a>>,
}

/// A cover image supplied by the caller. Its bytes are copied as they are.
#[derive(Debug, Clone, Copy)]
pub struct Cover<'a> {
    /// The format of the image.
    pub media_type: CoverType,
    /// The image file.
    pub bytes: &'a [u8],
}

/// The image format of a cover.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum CoverType {
    /// `image/jpeg`.
    Jpeg,
    /// `image/png`.
    Png,
    /// `image/webp`.
    Webp,
    /// `image/avif`.
    Avif,
}

impl CoverType {
    pub(super) fn media_type(self) -> &'static str {
        match self {
            Self::Jpeg => "image/jpeg",
            Self::Png => "image/png",
            Self::Webp => "image/webp",
            Self::Avif => "image/avif",
        }
    }

    pub(super) fn entry_name(self) -> &'static str {
        match self {
            Self::Jpeg => "cover.jpg",
            Self::Png => "cover.png",
            Self::Webp => "cover.webp",
            Self::Avif => "cover.avif",
        }
    }
}

/// Protects the PDF `input` into an LCP for PDF package written to `output`,
/// the whole document encrypted under `key`.
///
/// The input is read whole into memory.
///
/// # Errors
///
/// - [`PublicationError::InputTooLarge`] over
///   [`Limits::max_input_bytes`], and [`PublicationError::LimitExceeded`] for
///   a cover over [`Limits::max_entry_bytes`] or a manifest, which holds the
///   title, over [`Limits::max_document_bytes`].
/// - [`PublicationError::Unreadable`] when the input does not start with
///   `%PDF-`, cannot be parsed, needs a password to open, has no page or has
///   no title from any source.
/// - [`PublicationError::Crypto`] or [`PublicationError::Io`] when encrypting,
///   reading or writing fails.
///
/// On an error, what was written to `output` is not a package and is to be
/// discarded.
pub fn protect<R: Read + Seek, W: Write + Seek>(
    input: R,
    output: W,
    key: &ContentKey,
    options: &PdfOptions<'_>,
    limits: &Limits,
) -> Result<ProtectedPublication, PublicationError> {
    let pdf = read_input(input, limits)?;
    let (own_title, number_of_pages) = read_metadata(&pdf)?;
    let title = choose_title(options, own_title.as_deref())
        .ok_or_else(|| unreadable(Unreadable::MissingTitle))?;
    if let Some(cover) = options.cover
        && u64::try_from(cover.bytes.len()).map_or(true, |len| len > limits.max_entry_bytes)
    {
        return Err(PublicationError::LimitExceeded {
            kind: LimitKind::EntryBytes,
        });
    }
    let length = u64::try_from(pdf.len()).unwrap_or(u64::MAX);
    let manifest = manifest::write(
        &title,
        number_of_pages,
        length,
        options.cover.map(|cover| cover.media_type),
    )?;
    if u64::try_from(manifest.len()).map_or(true, |len| len > limits.max_document_bytes) {
        return Err(PublicationError::LimitExceeded {
            kind: LimitKind::DocumentBytes,
        });
    }

    let mut package = PackageWriter::new(output);
    package.encrypt_entry(PUBLICATION, &mut pdf.as_slice(), length, key, false, None)?;
    if let Some(cover) = options.cover {
        package.write_stored(cover.media_type.entry_name(), cover.bytes, None)?;
    }
    package.write_deflated(MANIFEST, &manifest, None)?;
    package.finish()?.flush().map_err(PublicationError::Io)?;

    Ok(ProtectedPublication {
        format: PublicationFormat::Pdf,
        title: Some(title),
        number_of_pages: Some(number_of_pages),
        encrypted_resources: 1,
        clear_resources: usize::from(options.cover.is_some()),
        unlisted_clear_resources: 0,
    })
}

fn read_input<R: Read + Seek>(mut input: R, limits: &Limits) -> Result<Vec<u8>, PublicationError> {
    let too_large = || PublicationError::InputTooLarge {
        limit: limits.max_input_bytes,
    };
    let length = input.seek(SeekFrom::End(0)).map_err(PublicationError::Io)?;
    if length > limits.max_input_bytes {
        return Err(too_large());
    }
    input
        .seek(SeekFrom::Start(0))
        .map_err(PublicationError::Io)?;
    let mut bytes = Vec::new();
    input
        .take(limits.max_input_bytes.saturating_add(1))
        .read_to_end(&mut bytes)
        .map_err(PublicationError::Io)?;
    if u64::try_from(bytes.len()).map_or(true, |read| read > limits.max_input_bytes) {
        return Err(too_large());
    }
    Ok(bytes)
}

/// The title of the PDF's metadata, if any, and its number of pages.
///
/// Without a usable password `lopdf` counts no page, so an encrypted PDF with a
/// count of 0 is one that needs a password.
fn read_metadata(pdf: &[u8]) -> Result<(Option<String>, u32), PublicationError> {
    if !pdf.starts_with(PDF_HEADER) {
        return Err(unreadable(Unreadable::NotPdf));
    }
    let Ok(Ok(metadata)) = catch_unwind(|| lopdf::Document::load_metadata_mem(pdf)) else {
        return Err(unreadable(Unreadable::PdfUnreadable));
    };
    if metadata.page_count == 0 {
        return Err(unreadable(if metadata.encrypted {
            Unreadable::PdfPasswordProtected
        } else {
            Unreadable::PdfPageCount
        }));
    }
    Ok((metadata.title, metadata.page_count))
}

fn choose_title(options: &PdfOptions<'_>, own_title: Option<&str>) -> Option<String> {
    let name = options.file_name.rsplit(['/', '\\']).next()?;
    let stem = name.rsplit_once('.').map_or(name, |(stem, _)| stem);
    [options.title, own_title, Some(stem)]
        .into_iter()
        .flatten()
        .map(str::trim)
        .find(|title| !title.is_empty())
        .map(str::to_owned)
}

fn unreadable(kind: Unreadable) -> PublicationError {
    PublicationError::Unreadable { kind, entry: None }
}

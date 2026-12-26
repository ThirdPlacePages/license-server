//! Detecting the format of a protected publication and inspecting it.

use std::io::{Read, Seek, SeekFrom};

use crate::epub::{self, EpubInspection};
use crate::error::{PublicationError, Unreadable};
use crate::limits::Limits;
use crate::pdf::{self, PdfInspection};
use crate::zip_read::SafeArchive;

const CONTAINER_PATH: &str = "META-INF/container.xml";
const MANIFEST_PATH: &str = "manifest.json";

/// What a publication holds, in the terms of its format.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub enum Inspection {
    /// An EPUB.
    Epub(EpubInspection),
    /// An LCP for PDF package.
    Pdf(PdfInspection),
}

/// Detects whether `input` is an EPUB or an LCP for PDF package and reports
/// what it holds, without a key.
///
/// A ZIP with `META-INF/container.xml` is read as an EPUB by
/// [`epub::inspect()`], else one with `manifest.json` at its root as an LCP for
/// PDF package by [`pdf::inspect()`], which refuses the manifest of any other
/// Readium package, such as an audiobook. The format does not say that the
/// publication is protected: the report does.
///
/// # Errors
///
/// - [`PublicationError::Unreadable`] with `NotZip` when the input is not a
///   ZIP, a bare PDF included, and with `UnsupportedPackage` when it holds
///   neither file.
/// - Otherwise those of [`epub::inspect()`] or [`pdf::inspect()`].
pub fn inspect<R: Read + Seek>(
    mut input: R,
    limits: &Limits,
) -> Result<Inspection, PublicationError> {
    let archive = SafeArchive::open(&mut input, limits)?;
    let is_epub = archive.find(CONTAINER_PATH).is_some();
    if !is_epub && archive.find(MANIFEST_PATH).is_none() {
        return Err(PublicationError::Unreadable {
            kind: Unreadable::UnsupportedPackage,
            entry: None,
        });
    }
    drop(archive);
    input
        .seek(SeekFrom::Start(0))
        .map_err(PublicationError::Io)?;
    if is_epub {
        epub::inspect(input, limits).map(Inspection::Epub)
    } else {
        pdf::inspect(input, limits).map(Inspection::Pdf)
    }
}

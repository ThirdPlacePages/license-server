//! What protecting a publication produced.

/// The format of a publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum PublicationFormat {
    /// An EPUB.
    Epub,
    /// A PDF, protected as an LCP for PDF package.
    Pdf,
}

impl PublicationFormat {
    /// The media type of the protected publication: `application/epub+zip`, or
    /// `application/pdf+lcp` for a PDF (PDF-3).
    pub fn media_type(self) -> &'static str {
        match self {
            Self::Epub => "application/epub+zip",
            Self::Pdf => "application/pdf+lcp",
        }
    }

    /// The file extension of the protected publication, without the dot:
    /// `epub`, or `lcpdf` for a PDF (PDF-2).
    pub fn extension(self) -> &'static str {
        match self {
            Self::Epub => "epub",
            Self::Pdf => "lcpdf",
        }
    }
}

/// A publication that was protected.
///
/// The size and hash of the output, which the `publication` link of a licence
/// carries (LCP-3.5-8, LCP-3.5-9), are the caller's to compute from the file.
#[derive(Debug, Clone, PartialEq, Eq)]
#[non_exhaustive]
pub struct ProtectedPublication {
    /// The format of the publication.
    pub format: PublicationFormat,
    /// The publication's title, when it has one.
    pub title: Option<String>,
    /// The number of pages, for a PDF.
    pub number_of_pages: Option<u32>,
    /// The number of resources that were encrypted.
    pub encrypted_resources: usize,
    /// The number of files copied in clear, not counting directories and the
    /// files the crate writes itself.
    pub clear_resources: usize,
    /// The number of those clear files that are clear only because no manifest
    /// lists them, `META-INF/` excluded, so an operator can notice content
    /// left unprotected (record 0018, decision 11).
    pub unlisted_clear_resources: usize,
}

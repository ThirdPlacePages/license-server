//! LCP for PDF packages (LCP for PDF 1.0 Revision 2; publication analysis,
//! LCP for PDF; records 0013 and 0018).
//!
//! A protected PDF is a Readium package of the PDF profile: a ZIP holding
//! `publication.pdf`, encrypted whole under the Content Key and stored, an
//! optional cover in clear and `manifest.json`, with no `mimetype` and no
//! `META-INF`. A licence is added at delivery as `license.lcpl`.
//! [`protect()`] writes a package, [`inspect()`] reports what one holds
//! without a key, and [`decrypt()`] gives back the PDF.
//!
//! The input PDF is held in memory while it is protected. It is parsed by
//! `lopdf`, a third-party crate: a panic in it is caught and reported as an
//! unreadable PDF, which needs the default unwinding panic strategy. The
//! default panic hook still writes the panic's message, which may quote the
//! input, to standard error.

mod manifest;
mod package;
mod protect;

pub use package::{PdfInspection, PdfResource, decrypt, inspect};
pub use protect::{Cover, CoverType, PdfOptions, protect};

const LCP_SCHEME: &str = "http://readium.org/2014/01/lcp";
const PDF_PROFILE: &str = "https://readium.org/webpub-manifest/profiles/pdf";
const CONTEXT: &str = "https://readium.org/webpub-manifest/context.jsonld";
const BOOK_TYPE: &str = "http://schema.org/Book";
const PDF_MEDIA_TYPE: &str = "application/pdf";
const PUBLICATION: &str = "publication.pdf";
const MANIFEST: &str = "manifest.json";
const LICENSE: &str = "license.lcpl";

//! The errors of the crate.
//!
//! A message names the kind of failure and, where there is one, the index of
//! the entry in the central directory. Neither a message nor a source holds an
//! entry name, a reference or any other byte of the input (record 0018,
//! decision 10).

use std::fmt;
use std::io;

use lcp_crypto::error::CryptoError;

/// A publication that could not be protected, inspected or decrypted.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum PublicationError {
    /// The input is longer than
    /// [`Limits::max_input_bytes`](crate::limits::Limits::max_input_bytes).
    #[error("the input is larger than the limit of {limit} bytes")]
    InputTooLarge {
        /// The limit, in bytes.
        limit: u64,
    },
    /// The publication is over a limit other than its input size.
    #[error("the publication is over the limit on {kind}")]
    LimitExceeded {
        /// The limit passed.
        kind: LimitKind,
    },
    /// The input is dangerous to whoever reads it.
    #[error("hostile input in {}: {kind}", Target(.entry))]
    Hostile {
        /// What is dangerous.
        kind: Hostile,
        /// The index of the entry at fault in the central directory, or `None`
        /// for the archive as a whole.
        entry: Option<usize>,
    },
    /// The input cannot be read as a publication.
    #[error("cannot read {}: {kind}", Target(.entry))]
    Unreadable {
        /// Why it cannot be read.
        kind: Unreadable,
        /// The index of the entry at fault in the central directory, or `None`
        /// for the archive as a whole.
        entry: Option<usize>,
    },
    /// The input is already protected.
    #[error("the publication is already protected: it holds {kind}")]
    AlreadyProtected {
        /// What shows that it is.
        kind: Protection,
    },
    /// No resource of the publication would be encrypted.
    #[error("the publication has nothing to encrypt")]
    NothingToEncrypt,
    /// A protected publication could not be decrypted.
    #[error("cannot decrypt {}: {kind}", Target(.entry))]
    Decryption {
        /// What failed.
        kind: DecryptionFailure,
        /// The index of the entry at fault in the central directory, or `None`
        /// for the archive as a whole.
        entry: Option<usize>,
    },
    /// A cryptographic operation failed.
    #[error(transparent)]
    Crypto(#[from] CryptoError),
    /// The publication could not be read or written.
    ///
    /// The source is an error raised by the caller's reader or writer, or one
    /// this crate creates with a fixed message. It is never an error of the
    /// `zip` crate, whose messages embed entry names (record 0018,
    /// decision 10).
    #[error("reading or writing the publication failed")]
    Io(#[source] io::Error),
}

impl PublicationError {
    /// The error carried by an [`io::Error`] that came out of a reader or a
    /// writer while `entry` was processed.
    ///
    /// A [`PublicationError`] inside it is returned as it is. A
    /// [`CryptoError`] for a bad ciphertext or pad length becomes a
    /// [`DecryptionFailure::Padding`] of `entry`, any other one
    /// [`PublicationError::Crypto`], and anything else
    /// [`PublicationError::Io`].
    pub(crate) fn from_io(error: io::Error, entry: Option<usize>) -> Self {
        let error = match error.downcast::<Self>() {
            Ok(inner) => return inner,
            Err(error) => error,
        };
        match error.downcast::<CryptoError>() {
            Ok(CryptoError::InvalidPadding | CryptoError::MalformedCiphertext) => {
                Self::Decryption {
                    kind: DecryptionFailure::Padding,
                    entry,
                }
            }
            Ok(other) => Self::Crypto(other),
            Err(error) => Self::Io(error),
        }
    }
}

struct Target<'a>(&'a Option<usize>);

impl fmt::Display for Target<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Some(index) => write!(f, "entry {index}"),
            None => f.write_str("the archive"),
        }
    }
}

/// A limit of [`Limits`](crate::limits::Limits) that a publication went over.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum LimitKind {
    /// [`Limits::max_entries`](crate::limits::Limits::max_entries).
    Entries,
    /// [`Limits::max_entry_bytes`](crate::limits::Limits::max_entry_bytes).
    EntryBytes,
    /// [`Limits::max_total_bytes`](crate::limits::Limits::max_total_bytes).
    TotalBytes,
    /// [`Limits::max_ratio`](crate::limits::Limits::max_ratio).
    Ratio,
    /// [`Limits::max_document_bytes`](crate::limits::Limits::max_document_bytes).
    DocumentBytes,
    /// [`Limits::max_xml_depth`](crate::limits::Limits::max_xml_depth).
    XmlDepth,
    /// [`Limits::max_xml_attributes`](crate::limits::Limits::max_xml_attributes).
    XmlAttributes,
    /// [`Limits::max_xml_nodes`](crate::limits::Limits::max_xml_nodes).
    XmlNodes,
}

impl fmt::Display for LimitKind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Entries => "the number of entries",
            Self::EntryBytes => "the size of one entry",
            Self::TotalBytes => "the size of all the content",
            Self::Ratio => "the inflation ratio",
            Self::DocumentBytes => "the size of a document",
            Self::XmlDepth => "the XML nesting depth",
            Self::XmlAttributes => "the attributes of an XML element",
            Self::XmlNodes => "the nodes of an XML document",
        })
    }
}

/// What makes an input dangerous (publication analysis, Hostile input).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Hostile {
    /// An entry name that could escape the container: an absolute path, a
    /// drive letter, a `.`, `..` or empty segment, a backslash or a NUL; or
    /// one with a segment over 255 bytes.
    EntryName,
    /// An entry name that is not UTF-8.
    EntryNameNotUtf8,
    /// A Unicode Path or Unicode Comment extra field, which some readers apply
    /// and others do not.
    AlternateEntryName,
    /// Two entry names that are equal, or equal after canonical normalisation
    /// and full case folding, or a name that is both a file and a directory.
    DuplicateEntryName,
    /// Local and central headers that disagree, or entries that overlap.
    InconsistentHeaders,
    /// Data before, between or after the entries that another reader could
    /// read as a second archive, or data in a directory entry.
    DataOutsideEntries,
    /// A symbolic or hard link, or another special file such as a FIFO or a
    /// device.
    LinkEntry,
    /// An entry with ZIP encryption.
    ZipEncryption,
    /// A compression method other than stored or Deflate.
    CompressionMethod,
    /// A ZIP version needed to extract that OCF does not allow.
    VersionNeeded,
    /// A split or spanned archive.
    SplitArchive,
    /// An entry whose size differs from the declared one.
    SizeMismatch,
    /// An entry whose CRC-32 differs from the declared one.
    CrcMismatch,
    /// A reference that leaves the container, or is absolute or remote where
    /// only a local one is allowed, or is not valid once percent-decoded.
    Reference,
    /// A reference with a query or a fragment.
    ReferenceQueryOrFragment,
    /// A reference that names no entry but equals one after canonical
    /// normalisation and full case folding.
    AmbiguousReference,
    /// Two `EncryptedData` elements naming the same resource.
    DuplicateEncryptedData,
    /// An XML document that declares entities.
    XmlEntityDeclaration,
    /// An XML document that uses XInclude.
    XmlInclude,
    /// A reference to an XML entity that is not predefined.
    XmlUndeclaredEntity,
    /// An XML document that is not UTF-8 or UTF-16.
    XmlEncoding,
    /// A font obfuscation entry that names something other than a font.
    ObfuscatedNonFont,
}

impl fmt::Display for Hostile {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::EntryName => "an unsafe entry name",
            Self::EntryNameNotUtf8 => "an entry name that is not UTF-8",
            Self::AlternateEntryName => "a Unicode extra field with a second name or comment",
            Self::DuplicateEntryName => "two entry names that are the same once normalised",
            Self::InconsistentHeaders => "headers that disagree or entries that overlap",
            Self::DataOutsideEntries => "data outside the entries of the archive",
            Self::LinkEntry => "a symbolic or hard link",
            Self::ZipEncryption => "ZIP encryption",
            Self::CompressionMethod => "a compression method other than stored or Deflate",
            Self::VersionNeeded => "an unsupported ZIP version",
            Self::SplitArchive => "a split or spanned archive",
            Self::SizeMismatch => "a size other than the declared one",
            Self::CrcMismatch => "a CRC-32 other than the declared one",
            Self::Reference => "a reference that is not a path inside the container",
            Self::ReferenceQueryOrFragment => "a reference with a query or a fragment",
            Self::AmbiguousReference => {
                "a reference that matches an entry name only once normalised"
            }
            Self::DuplicateEncryptedData => "two encryption entries for the same resource",
            Self::XmlEntityDeclaration => "an XML entity declaration",
            Self::XmlInclude => "an XML inclusion",
            Self::XmlUndeclaredEntity => "a reference to an undeclared XML entity",
            Self::XmlEncoding => "an XML encoding other than UTF-8 or UTF-16",
            Self::ObfuscatedNonFont => "an obfuscation entry for a resource that is not a font",
        })
    }
}

/// Why an input cannot be read as a publication.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Unreadable {
    /// Not a readable ZIP archive, or a corrupt Deflate stream in it.
    NotZip,
    /// A `mimetype` entry that is not `application/epub+zip`.
    InvalidMimetype,
    /// No `META-INF/container.xml`.
    MissingContainer,
    /// A package document that the container names is not there.
    MissingPackageDocument,
    /// An XML document that is not well-formed or not of the expected kind.
    MalformedXml,
    /// A `manifest.json` that is not a valid manifest.
    MalformedManifest,
    /// A file that does not start as a PDF does.
    NotPdf,
    /// A PDF that cannot be parsed.
    PdfUnreadable,
    /// A PDF whose page count cannot be read.
    PdfPageCount,
    /// A PDF that needs a password to open.
    PdfPasswordProtected,
    /// No title, from the caller, the publication or the file name.
    MissingTitle,
    /// Neither an EPUB nor an LCP for PDF package.
    UnsupportedPackage,
    /// Encrypted content with an algorithm or a compression method this crate
    /// does not decrypt.
    UnsupportedEncryption,
}

impl fmt::Display for Unreadable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::NotZip => "not a readable ZIP archive or Deflate stream",
            Self::InvalidMimetype => "the mimetype is not application/epub+zip",
            Self::MissingContainer => "there is no META-INF/container.xml",
            Self::MissingPackageDocument => "a package document is missing",
            Self::MalformedXml => "malformed XML",
            Self::MalformedManifest => "a malformed manifest.json",
            Self::NotPdf => "not a PDF file",
            Self::PdfUnreadable => "a PDF that cannot be parsed",
            Self::PdfPageCount => "a PDF with no readable page count",
            Self::PdfPasswordProtected => "a PDF that needs a password to open",
            Self::MissingTitle => "no title for the publication",
            Self::UnsupportedPackage => "neither an EPUB nor an LCP for PDF package",
            Self::UnsupportedEncryption => "an unsupported encryption or compression method",
        })
    }
}

/// What shows that an input is already protected.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum Protection {
    /// A License Document.
    License,
    /// Encryption data other than font obfuscation.
    EncryptedData,
    /// An encrypted key.
    EncryptedKey,
}

impl fmt::Display for Protection {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::License => "a License Document",
            Self::EncryptedData => "encryption data other than font obfuscation",
            Self::EncryptedKey => "an encrypted key",
        })
    }
}

/// Why a protected publication could not be decrypted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum DecryptionFailure {
    /// A ciphertext of the wrong length, or an invalid pad length: the wrong
    /// key or damaged data.
    Padding,
    /// A resource whose length differs from its `OriginalLength`.
    LengthMismatch,
    /// A resource that does not inflate.
    Inflate,
    /// An encrypted resource that is not in the archive.
    MissingEntry,
}

impl fmt::Display for DecryptionFailure {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Padding => "invalid ciphertext or padding (wrong key or damaged data)",
            Self::LengthMismatch => "a length other than the original length",
            Self::Inflate => "a corrupt Deflate stream",
            Self::MissingEntry => "the encrypted entry is missing",
        })
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;
    use std::io::ErrorKind;

    use super::*;

    macro_rules! every {
        ($kind:ident: $($variant:ident),+ $(,)?) => {{
            let _complete = |kind: $kind| match kind {
                $($kind::$variant)|+ => (),
            };
            [$($kind::$variant.to_string()),+]
        }};
    }

    #[test]
    fn messages_carry_no_input() {
        let kind = Hostile::Reference;
        let at_entry = PublicationError::Hostile {
            kind,
            entry: Some(3),
        };
        let at_archive = PublicationError::Unreadable {
            kind: Unreadable::NotPdf,
            entry: None,
        };
        let decryption = PublicationError::Decryption {
            kind: DecryptionFailure::Inflate,
            entry: Some(3),
        };
        assert_eq!(
            at_entry.to_string(),
            format!("hostile input in entry 3: {kind}")
        );
        assert_eq!(
            at_archive.to_string(),
            format!("cannot read the archive: {}", Unreadable::NotPdf)
        );
        assert_eq!(
            decryption.to_string(),
            format!("cannot decrypt entry 3: {}", DecryptionFailure::Inflate)
        );
        let limit = PublicationError::LimitExceeded {
            kind: LimitKind::Ratio,
        };
        assert!(limit.to_string().contains(&LimitKind::Ratio.to_string()));
        let protected = PublicationError::AlreadyProtected {
            kind: Protection::License,
        };
        assert!(
            protected
                .to_string()
                .contains(&Protection::License.to_string())
        );
        let io = PublicationError::Io(io::Error::other("chapter-name.xhtml"));
        assert!(!io.to_string().contains("chapter-name"));

        let mut messages = Vec::new();
        messages.extend(every!(Hostile:
            EntryName, EntryNameNotUtf8, AlternateEntryName, DuplicateEntryName,
            InconsistentHeaders, DataOutsideEntries, LinkEntry, ZipEncryption,
            CompressionMethod, VersionNeeded, SplitArchive, SizeMismatch, CrcMismatch,
            Reference, ReferenceQueryOrFragment, AmbiguousReference, DuplicateEncryptedData,
            XmlEntityDeclaration, XmlInclude, XmlUndeclaredEntity, XmlEncoding,
            ObfuscatedNonFont,
        ));
        messages.extend(every!(Unreadable:
            NotZip, InvalidMimetype, MissingContainer, MissingPackageDocument, MalformedXml,
            MalformedManifest, NotPdf, PdfUnreadable, PdfPageCount, PdfPasswordProtected,
            MissingTitle, UnsupportedPackage, UnsupportedEncryption,
        ));
        messages.extend(every!(LimitKind:
            Entries, EntryBytes, TotalBytes, Ratio, DocumentBytes, XmlDepth, XmlAttributes,
            XmlNodes,
        ));
        messages.extend(every!(DecryptionFailure:
            Padding, LengthMismatch, Inflate, MissingEntry,
        ));
        assert!(messages.iter().all(|message| !message.is_empty()));
        let distinct: HashSet<&String> = messages.iter().collect();
        assert_eq!(distinct.len(), messages.len());
    }

    #[test]
    fn from_io_unwraps() {
        let wrapped = io::Error::other(PublicationError::Hostile {
            kind: Hostile::CrcMismatch,
            entry: Some(1),
        });
        assert!(matches!(
            PublicationError::from_io(wrapped, Some(2)),
            PublicationError::Hostile {
                kind: Hostile::CrcMismatch,
                entry: Some(1),
            }
        ));

        for cause in [
            CryptoError::InvalidPadding,
            CryptoError::MalformedCiphertext,
        ] {
            let error = io::Error::new(ErrorKind::InvalidData, cause);
            assert!(matches!(
                PublicationError::from_io(error, Some(2)),
                PublicationError::Decryption {
                    kind: DecryptionFailure::Padding,
                    entry: Some(2),
                }
            ));
        }

        let other = io::Error::other(CryptoError::Random);
        assert!(matches!(
            PublicationError::from_io(other, None),
            PublicationError::Crypto(CryptoError::Random)
        ));

        let plain = io::Error::new(ErrorKind::PermissionDenied, "denied");
        assert!(matches!(
            PublicationError::from_io(plain, None),
            PublicationError::Io(error) if error.kind() == ErrorKind::PermissionDenied
        ));
        let bare = io::Error::from(ErrorKind::UnexpectedEof);
        assert!(matches!(
            PublicationError::from_io(bare, None),
            PublicationError::Io(error) if error.kind() == ErrorKind::UnexpectedEof
        ));
    }
}

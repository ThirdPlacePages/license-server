//! Publications: adding, reading, listing, withdrawing and delivering them.
//!
//! A publication is protected when it is added (record 0013): its format is
//! decided by its first bytes, it is encrypted under a new Content Key into a
//! file of the file store, and its row holds the size and SHA-256 of exactly
//! the stored bytes, which never change (record 0011, Delivery). The Content
//! Key goes only to the store, sealed; it is never returned (record 0015).
//!
//! Protection runs on a blocking thread, holding one of
//! `max_concurrent_publications` permits from before an upload is written to
//! disk until the publication is stored.

use std::fs::{self, File};
use std::io::{self, BufReader, BufWriter, Read, Seek, SeekFrom, Write};
use std::path::PathBuf;
use std::sync::Arc;

use lcp_crypto::hash::Sha256;
use lcp_crypto::secret::ContentKey;
use lcp_publication::error::PublicationError;
use lcp_publication::pdf::{Cover, CoverType, PdfOptions};
use lcp_publication::protected::{ProtectedPublication, PublicationFormat};
use lcp_publication::{epub, pdf};
use lcp_store::admin::Page;
use lcp_store::files::{FileStoreError, IncomingFile, new_file_key};
use lcp_store::publication::{NewPublication, PublicationKind, PublicationRecord};
use tokio::sync::OwnedSemaphorePermit;

use crate::error::{AdminError, ReaderError, Resource, admin_from_store, reader_from_store};
use crate::service::{Inner, Service, now};

const PDF_MAGIC: &[u8] = b"%PDF-";
const ZIP_MAGIC: &[u8] = b"PK\x03\x04";
const DEFAULT_FILE_NAME: &str = "publication";

/// The format of a publication from its first bytes: `%PDF-` is a PDF,
/// `PK\x03\x04` (a ZIP archive) an EPUB; anything else is neither.
pub fn detect_format(first_bytes: &[u8]) -> Option<PublicationFormat> {
    if first_bytes.starts_with(PDF_MAGIC) {
        Some(PublicationFormat::Pdf)
    } else if first_bytes.starts_with(ZIP_MAGIC) {
        Some(PublicationFormat::Epub)
    } else {
        None
    }
}

/// A file for an upload, made by [`Service::incoming`], with the permit to
/// process one publication. Dropping it removes the file and frees the
/// permit.
#[derive(Debug)]
pub struct IncomingPublication {
    file: IncomingFile,
    permit: OwnedSemaphorePermit,
}

impl IncomingPublication {
    /// The file to write the upload to.
    ///
    /// # Errors
    ///
    /// [`AdminError::Unavailable`] when the file is closed.
    pub fn file(&mut self) -> Result<&mut File, AdminError> {
        self.file.file().map_err(files_unavailable)
    }
}

/// Where the publication to add is read from.
#[derive(Debug)]
pub enum PublicationSource {
    /// A file of the caller's, which is never removed.
    Path(PathBuf),
    /// An upload, removed once it was read, whatever the outcome.
    Incoming(IncomingPublication),
}

/// A cover image for a PDF (record 0013).
#[derive(Debug, Clone)]
pub struct CoverInput {
    /// The image format.
    pub media_type: CoverType,
    /// The image file.
    pub bytes: Vec<u8>,
}

/// A publication to add.
#[derive(Debug)]
pub struct AddPublication {
    /// Where it is read from.
    pub source: PublicationSource,
    /// The operator's reference, unique among publications.
    pub reference: Option<String>,
    /// The title of a PDF; an EPUB's own title comes first (record 0013).
    pub title: Option<String>,
    /// The name of the uploaded file, the last source of a PDF's title.
    pub file_name: Option<String>,
    /// The cover of a PDF. An EPUB takes none.
    pub cover: Option<CoverInput>,
}

/// A publication that was added.
#[derive(Debug, Clone)]
pub struct PublicationAdded {
    /// The stored publication.
    pub record: PublicationRecord,
    /// What protecting it produced.
    pub protected: ProtectedPublication,
}

/// How a reading app gets a publication (record 0015).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PublicationDelivery {
    /// A redirect to the operator's storage.
    Redirect {
        /// The URL to redirect to.
        location: String,
    },
    /// The stored file, served by this server.
    File {
        /// Its path.
        path: PathBuf,
        /// Its media type.
        media_type: &'static str,
        /// Its size in bytes.
        size: u64,
    },
}

struct Protected {
    publication: ProtectedPublication,
    kind: PublicationKind,
    content_key: ContentKey,
    file_key: String,
    size: u64,
    sha256: [u8; 32],
}

enum Input {
    Path(PathBuf),
    Incoming(IncomingFile),
}

impl Service {
    /// A file to write an upload to.
    ///
    /// It first waits for a permit to process a publication, so that uploads
    /// being written count against `max_concurrent_publications` as
    /// protections running do.
    ///
    /// # Errors
    ///
    /// [`AdminError::Unavailable`] when the file cannot be created;
    /// [`AdminError::Internal`] should the blocking thread fail.
    pub async fn incoming(&self) -> Result<IncomingPublication, AdminError> {
        let permit = self.permit().await?;
        let inner = Arc::clone(&self.inner);
        let file = tokio::task::spawn_blocking(move || inner.files.create_incoming())
            .await
            .map_err(|_| AdminError::Internal {
                what: "publication processing",
            })?
            .map_err(files_unavailable)?;
        Ok(IncomingPublication { file, permit })
    }

    /// Protects and stores a publication.
    ///
    /// # Errors
    ///
    /// - [`AdminError::PublicationTooLarge`] over the input limit.
    /// - [`AdminError::PublicationRejected`] for a file that is neither an
    ///   EPUB nor a PDF, or that is hostile, over another limit or cannot be
    ///   read; the reason holds no byte of the input.
    /// - [`AdminError::Invalid`] for a cover on an EPUB (`cover`), a source
    ///   path that cannot be opened or is not a regular file (`file`), or a
    ///   value the store refuses.
    /// - [`AdminError::Conflict`] when another publication has the reference.
    /// - [`AdminError::Unavailable`] when files or the database fail, and
    ///   [`AdminError::Internal`] when encryption fails.
    ///
    /// When the store refuses the publication, the protected file is removed;
    /// a failure to remove it is not reported, and leaves a stored file
    /// without its row. When the store fails with
    /// [`AdminError::Unavailable`] or [`AdminError::Internal`], the row may
    /// have been written all the same, so the file is kept.
    ///
    /// Once it holds a permit, the work runs in a task of its own, so a
    /// caller that stops waiting leaves no stored file without its row.
    pub async fn add_publication(
        &self,
        request: AddPublication,
    ) -> Result<PublicationAdded, AdminError> {
        let AddPublication {
            source,
            reference,
            title,
            file_name,
            cover,
        } = request;
        let (input, permit) = match source {
            PublicationSource::Path(path) => (Input::Path(path), self.permit().await?),
            PublicationSource::Incoming(incoming) => {
                (Input::Incoming(incoming.file), incoming.permit)
            }
        };
        let service = self.clone();
        tokio::spawn(async move {
            let added = service
                .protect_and_store(input, reference, title, file_name, cover)
                .await;
            drop(permit);
            added
        })
        .await
        .map_err(|_| AdminError::Internal {
            what: "publication processing",
        })?
    }

    async fn protect_and_store(
        &self,
        input: Input,
        reference: Option<String>,
        title: Option<String>,
        file_name: Option<String>,
        cover: Option<CoverInput>,
    ) -> Result<PublicationAdded, AdminError> {
        let inner = Arc::clone(&self.inner);
        let request_title = title.clone();
        let protected =
            tokio::task::spawn_blocking(move || protect(&inner, input, title, file_name, cover))
                .await
                .map_err(|_| AdminError::Internal {
                    what: "publication processing",
                })??;

        let Protected {
            publication,
            kind,
            content_key,
            file_key,
            size,
            sha256,
        } = protected;
        let new = NewPublication {
            reference,
            kind,
            title: publication.title.clone().or(request_title),
            media_type: publication.format.media_type().to_owned(),
            file_key: file_key.clone(),
            size,
            sha256,
        };
        let stored = match now() {
            Ok(at) => self
                .inner
                .store
                .add_publication(new, &content_key, at)
                .await
                .map_err(admin_from_store),
            Err(error) => Err(error),
        };
        drop(content_key);
        match stored {
            Ok(record) => Ok(PublicationAdded {
                record,
                protected: publication,
            }),
            Err(error @ (AdminError::Unavailable { .. } | AdminError::Internal { .. })) => {
                Err(error)
            }
            Err(refusal) => {
                let inner = Arc::clone(&self.inner);
                let _ = tokio::task::spawn_blocking(move || inner.files.remove(&file_key)).await;
                Err(refusal)
            }
        }
    }

    /// The publication with this id.
    ///
    /// # Errors
    ///
    /// [`AdminError::NotFound`] when there is none; the store's refusals of
    /// the id, and database failures.
    pub async fn publication(&self, id: &str) -> Result<PublicationRecord, AdminError> {
        self.inner
            .store
            .publication(id)
            .await
            .map_err(admin_from_store)?
            .ok_or(AdminError::NotFound {
                resource: Resource::Publication,
            })
    }

    /// The publication with this operator reference.
    ///
    /// # Errors
    ///
    /// As for [`Service::publication`].
    pub async fn publication_by_reference(
        &self,
        reference: &str,
    ) -> Result<PublicationRecord, AdminError> {
        self.inner
            .store
            .publication_by_reference(reference)
            .await
            .map_err(admin_from_store)?
            .ok_or(AdminError::NotFound {
                resource: Resource::Publication,
            })
    }

    /// The publications whose id comes after `after`, in ascending id order,
    /// at most `limit` of them.
    ///
    /// # Errors
    ///
    /// [`AdminError::Invalid`] for a `limit` outside 1 to
    /// [`MAX_PAGE`](lcp_store::admin::MAX_PAGE) or an `after` the store
    /// refuses; database failures.
    pub async fn list_publications(
        &self,
        after: Option<String>,
        limit: u32,
    ) -> Result<Vec<PublicationRecord>, AdminError> {
        self.inner
            .store
            .list_publications(&Page { after, limit })
            .await
            .map_err(admin_from_store)
    }

    /// Withdraws a publication: it issues no new licence, and its existing
    /// licences and file stay served (record 0015). Withdrawing again keeps
    /// the first time.
    ///
    /// # Errors
    ///
    /// As for [`Service::publication`].
    pub async fn withdraw_publication(&self, id: &str) -> Result<PublicationRecord, AdminError> {
        let at = now()?;
        self.inner
            .store
            .withdraw_publication(id, at)
            .await
            .map_err(admin_from_store)
    }

    /// How a reading app gets the publication with this id: a redirect to the
    /// operator's storage when `publication_redirect_base` is set, else the
    /// stored file. A withdrawn publication is still delivered (record 0015).
    ///
    /// # Errors
    ///
    /// [`ReaderError::not_found`] for an id that is not a lower-case UUID,
    /// without a lookup, and for an unknown one; a 503 or 500 when the
    /// database fails.
    pub async fn publication_delivery(&self, id: &str) -> Result<PublicationDelivery, ReaderError> {
        if !is_lower_case_uuid(id) {
            return Err(ReaderError::not_found());
        }
        let record = self
            .inner
            .store
            .publication(id)
            .await
            .map_err(|error| reader_from_store(error, None))?
            .ok_or_else(ReaderError::not_found)?;
        if let Some(base) = &self.inner.settings.publication_redirect_base {
            return Ok(PublicationDelivery::Redirect {
                location: format!("{base}/{}", record.file_key),
            });
        }
        let media_type = match record.kind {
            PublicationKind::Epub => PublicationFormat::Epub.media_type(),
            PublicationKind::Pdf => PublicationFormat::Pdf.media_type(),
            _ => return Err(ReaderError::server()),
        };
        let path = self
            .inner
            .files
            .path_of(&record.file_key)
            .map_err(|_| ReaderError::server())?;
        Ok(PublicationDelivery::File {
            path,
            media_type,
            size: record.size,
        })
    }

    async fn permit(&self) -> Result<OwnedSemaphorePermit, AdminError> {
        Arc::clone(&self.inner.permits)
            .acquire_owned()
            .await
            .map_err(|_| AdminError::Internal {
                what: "publication processing",
            })
    }
}

fn protect(
    inner: &Inner,
    input: Input,
    title: Option<String>,
    file_name: Option<String>,
    cover: Option<CoverInput>,
) -> Result<Protected, AdminError> {
    let limits = inner.settings.publication_limits;
    let (mut source, _incoming) = match input {
        Input::Path(path) => {
            let not_a_file = AdminError::Invalid {
                field: "file",
                reason: "not a regular file",
            };
            let unopened = |_| AdminError::Invalid {
                field: "file",
                reason: "cannot be opened",
            };
            if !fs::metadata(&path).map_err(unopened)?.is_file() {
                return Err(not_a_file);
            }
            let file = File::open(path).map_err(unopened)?;
            if !file.metadata().map_err(unopened)?.is_file() {
                return Err(not_a_file);
            }
            (file, None)
        }
        Input::Incoming(mut incoming) => {
            let file = incoming
                .file()
                .map_err(files_unavailable)?
                .try_clone()
                .map_err(|_| unavailable_files())?;
            (file, Some(incoming))
        }
    };
    let length = source.metadata().map_err(|_| unavailable_files())?.len();
    if length > limits.max_input_bytes {
        return Err(AdminError::PublicationTooLarge {
            limit: limits.max_input_bytes,
        });
    }
    source
        .seek(SeekFrom::Start(0))
        .map_err(|_| unavailable_files())?;
    let mut first_bytes = Vec::with_capacity(PDF_MAGIC.len());
    (&mut source)
        .take(5)
        .read_to_end(&mut first_bytes)
        .map_err(|_| unavailable_files())?;
    source
        .seek(SeekFrom::Start(0))
        .map_err(|_| unavailable_files())?;
    let format = detect_format(&first_bytes).ok_or_else(|| AdminError::PublicationRejected {
        reason: "not an EPUB or a PDF".to_owned(),
    })?;
    if format == PublicationFormat::Epub && cover.is_some() {
        return Err(AdminError::Invalid {
            field: "cover",
            reason: "only a PDF takes a cover",
        });
    }

    let content_key = ContentKey::generate().map_err(|_| AdminError::Internal {
        what: "random generator",
    })?;
    let mut output = inner.files.create_incoming().map_err(files_unavailable)?;
    let reader = BufReader::new(source);
    let publication = {
        let mut writer = BufWriter::new(output.file().map_err(files_unavailable)?);
        let protected = match format {
            PublicationFormat::Pdf => {
                let options = PdfOptions {
                    title: title.as_deref(),
                    file_name: file_name.as_deref().unwrap_or(DEFAULT_FILE_NAME),
                    cover: cover.as_ref().map(|cover| Cover {
                        media_type: cover.media_type,
                        bytes: &cover.bytes,
                    }),
                };
                pdf::protect(reader, &mut writer, &content_key, &options, &limits)
            }
            PublicationFormat::Epub => epub::protect(reader, &mut writer, &content_key, &limits),
            _ => {
                return Err(AdminError::Internal {
                    what: "publication format",
                });
            }
        }
        .map_err(from_publication)?;
        writer.flush().map_err(|_| unavailable_files())?;
        protected
    };
    let file = output.file().map_err(files_unavailable)?;
    let size = file.metadata().map_err(|_| unavailable_files())?.len();
    file.seek(SeekFrom::Start(0))
        .map_err(|_| unavailable_files())?;
    let mut hasher = Sha256::new();
    io::copy(file, &mut hasher).map_err(|_| unavailable_files())?;
    let sha256 = hasher.finalize();

    let kind = kind_of(format)?;
    let file_key = new_file_key(format.extension()).map_err(|_| AdminError::Internal {
        what: "random generator",
    })?;
    output
        .commit(&inner.files, &file_key)
        .map_err(|error| match error {
            FileStoreError::Exists | FileStoreError::InvalidKey => {
                AdminError::Internal { what: "file store" }
            }
            other => files_unavailable(other),
        })?;
    Ok(Protected {
        publication,
        kind,
        content_key,
        file_key,
        size,
        sha256,
    })
}

fn kind_of(format: PublicationFormat) -> Result<PublicationKind, AdminError> {
    match format {
        PublicationFormat::Epub => Ok(PublicationKind::Epub),
        PublicationFormat::Pdf => Ok(PublicationKind::Pdf),
        _ => Err(AdminError::Internal {
            what: "publication format",
        }),
    }
}

fn from_publication(error: PublicationError) -> AdminError {
    match error {
        PublicationError::InputTooLarge { limit } => AdminError::PublicationTooLarge { limit },
        PublicationError::Crypto(_) => AdminError::Internal {
            what: "publication encryption",
        },
        PublicationError::Io(_) => AdminError::Internal {
            what: "publication processing",
        },
        other => AdminError::PublicationRejected {
            reason: other.to_string(),
        },
    }
}

fn files_unavailable(_: FileStoreError) -> AdminError {
    unavailable_files()
}

fn unavailable_files() -> AdminError {
    AdminError::Unavailable { what: "files" }
}

fn is_lower_case_uuid(id: &str) -> bool {
    id.len() == 36
        && id.bytes().enumerate().all(|(index, byte)| match index {
            8 | 13 | 18 | 23 => byte == b'-',
            _ => matches!(byte, b'0'..=b'9' | b'a'..=b'f'),
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_from_first_bytes() {
        assert_eq!(detect_format(b"%PDF-1.7"), Some(PublicationFormat::Pdf));
        assert_eq!(
            detect_format(b"PK\x03\x04\x14"),
            Some(PublicationFormat::Epub)
        );
        assert_eq!(detect_format(b"%PDF"), None);
        assert_eq!(detect_format(b"PK\x05\x06"), None);
        assert_eq!(detect_format(b""), None);
        assert_eq!(detect_format(b"hello"), None);
    }

    #[test]
    fn uuids() {
        assert!(is_lower_case_uuid("0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2c"));
        for id in [
            "0B9A4C2E-1F3D-4E5A-8B6C-7D8E9F0A1B2C",
            "0b9a4c2e1f3d4e5a8b6c7d8e9f0a1b2c",
            "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2",
            "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2cc",
            "0b9a4c2e-1f3d-4e5a-8b6c_7d8e9f0a1b2c",
            "0b9a4c2e-1f3d-4e5a-8b6c-7d8e9f0a1b2g",
            "../../../../../../../../etc/passwd00",
            "",
        ] {
            assert!(!is_lower_case_uuid(id), "{id}");
        }
    }
}

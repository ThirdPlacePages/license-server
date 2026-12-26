//! The files of protected publications, kept in one directory.
//!
//! A file is written under a temporary name in `incoming/`, synced, and then
//! linked under its key in the directory, which never replaces a file that is
//! already there. A stored file never changes: the `length` and `hash` of a
//! licence's `publication` link describe its bytes (record 0011, Delivery).
//! An incoming file that is not committed is removed when it drops, and those
//! an aborted process left are swept by [`FileStore::remove_stale_incoming`].
//!
//! The calls are blocking (`std::fs`); an async caller runs them on a blocking
//! thread. No error holds a path.

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use lcp_crypto::error::CryptoError;

const INCOMING: &str = "incoming";
const INCOMING_EXTENSION: &str = "part";
const MAX_KEY_LENGTH: usize = 128;

/// Why the file store failed.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum FileStoreError {
    /// The storage directory is not a directory.
    #[error("the storage directory is not a directory")]
    NotADirectory,
    /// A key is not 1 to 128 characters of `a` to `z`, `0` to `9`, `.` and
    /// `-`, or starts with `.`.
    #[error(
        "the file key is not 1 to 128 characters of a-z, 0-9, '.' and '-' that do not start with '.'"
    )]
    InvalidKey,
    /// A file is already stored under the key.
    #[error("a file is already stored under the key")]
    Exists,
    /// A file operation failed.
    #[error("the file store could not {operation}")]
    Io {
        /// What was being done.
        operation: &'static str,
        /// The error of the operating system.
        #[source]
        source: io::Error,
    },
    /// The random generator failed.
    #[error(transparent)]
    Random(#[from] CryptoError),
}

fn io_error(operation: &'static str) -> impl FnOnce(io::Error) -> FileStoreError {
    move |source| FileStoreError::Io { operation, source }
}

/// The directory of protected publication files.
#[derive(Debug)]
pub struct FileStore {
    root: PathBuf,
}

impl FileStore {
    /// Opens the storage directory `root`, which must exist, and creates its
    /// `incoming/` directory (mode `0700` on Unix) if it is not there.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::NotADirectory`] when `root` is not a directory;
    /// [`FileStoreError::Io`] when it cannot be read or `incoming/` cannot be
    /// created.
    pub fn open(root: impl Into<PathBuf>) -> Result<Self, FileStoreError> {
        let root = root.into();
        let metadata = fs::metadata(&root).map_err(io_error("read the storage directory"))?;
        if !metadata.is_dir() {
            return Err(FileStoreError::NotADirectory);
        }
        let incoming = root.join(INCOMING);
        let mut builder = fs::DirBuilder::new();
        #[cfg(unix)]
        std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
        match builder.create(&incoming) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                let metadata = fs::symlink_metadata(&incoming)
                    .map_err(io_error("read the incoming directory"))?;
                if !metadata.is_dir() {
                    return Err(FileStoreError::NotADirectory);
                }
            }
            Err(error) => return Err(io_error("create the incoming directory")(error)),
        }
        Ok(Self { root })
    }

    /// Creates a new, empty file in `incoming/`, readable and writable by its
    /// owner only (mode `0600` on Unix).
    ///
    /// # Errors
    ///
    /// [`FileStoreError::Random`] when no name can be drawn;
    /// [`FileStoreError::Io`] when the file cannot be created.
    pub fn create_incoming(&self) -> Result<IncomingFile, FileStoreError> {
        let path = self
            .root
            .join(INCOMING)
            .join(new_file_key(INCOMING_EXTENSION)?);
        let mut options = OpenOptions::new();
        options.read(true).write(true).create_new(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        let file = options
            .open(&path)
            .map_err(io_error("create an incoming file"))?;
        Ok(IncomingFile {
            path,
            file: Some(file),
            kept: false,
        })
    }

    /// The path of the file stored under `key`.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::InvalidKey`] for a key that is not valid.
    pub fn path_of(&self, key: &str) -> Result<PathBuf, FileStoreError> {
        check_key(key)?;
        Ok(self.root.join(key))
    }

    /// Opens the file stored under `key` for reading.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::InvalidKey`] for a key that is not valid;
    /// [`FileStoreError::Io`] when the file cannot be opened.
    pub fn open_file(&self, key: &str) -> Result<File, FileStoreError> {
        File::open(self.path_of(key)?).map_err(io_error("open a stored file"))
    }

    /// Removes the file stored under `key`. A key with no file is not an
    /// error.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::InvalidKey`] for a key that is not valid;
    /// [`FileStoreError::Io`] when the file cannot be removed.
    pub fn remove(&self, key: &str) -> Result<(), FileStoreError> {
        match fs::remove_file(self.path_of(key)?) {
            Ok(()) => Ok(()),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(error) => Err(io_error("remove a stored file")(error)),
        }
    }

    /// Checks that files can be written: creates, syncs and removes an
    /// incoming file.
    ///
    /// # Errors
    ///
    /// The [`FileStoreError`] of the step that failed.
    pub fn probe(&self) -> Result<(), FileStoreError> {
        let mut incoming = self.create_incoming()?;
        incoming
            .file()?
            .sync_all()
            .map_err(io_error("sync an incoming file"))?;
        incoming.discard()
    }

    /// Removes the files of `incoming/` with the `.part` extension that were
    /// last modified longer than `older_than` ago, and returns how many.
    ///
    /// Several instances may share the directory, so a file that is younger,
    /// or that another instance removed first, is left alone.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::Io`] when `incoming/` cannot be read or an old file
    /// cannot be removed.
    pub fn remove_stale_incoming(&self, older_than: Duration) -> Result<u64, FileStoreError> {
        let cutoff = SystemTime::now()
            .checked_sub(older_than)
            .unwrap_or(SystemTime::UNIX_EPOCH);
        let entries = fs::read_dir(self.root.join(INCOMING))
            .map_err(io_error("read the incoming directory"))?;
        let mut removed = 0u64;
        for entry in entries {
            let entry = entry.map_err(io_error("read the incoming directory"))?;
            let path = entry.path();
            if path.extension().and_then(|e| e.to_str()) != Some(INCOMING_EXTENSION) {
                continue;
            }
            let metadata = match fs::symlink_metadata(&path) {
                Ok(metadata) => metadata,
                Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
                Err(error) => return Err(io_error("read an incoming file")(error)),
            };
            if !metadata.is_file() {
                continue;
            }
            let modified = metadata
                .modified()
                .map_err(io_error("read the time of an incoming file"))?;
            if modified >= cutoff {
                continue;
            }
            match fs::remove_file(&path) {
                Ok(()) => removed = removed.saturating_add(1),
                Err(error) if error.kind() == io::ErrorKind::NotFound => {}
                Err(error) => return Err(io_error("remove an incoming file")(error)),
            }
        }
        Ok(removed)
    }
}

/// A file being written in `incoming/`. It is removed when it drops, unless
/// it was committed.
#[derive(Debug)]
pub struct IncomingFile {
    path: PathBuf,
    file: Option<File>,
    kept: bool,
}

impl IncomingFile {
    /// The path of the file.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The open file, for reading and writing.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::Io`] once the file was closed.
    pub fn file(&mut self) -> Result<&mut File, FileStoreError> {
        self.file.as_mut().ok_or_else(|| FileStoreError::Io {
            operation: "write an incoming file",
            source: io::Error::other("the incoming file is closed"),
        })
    }

    /// Syncs the file and stores it under `key` in `store`, then removes its
    /// incoming name and syncs the directory (on Unix).
    ///
    /// The file is linked, not renamed, so a file already stored under `key`
    /// is never replaced. On an error nothing is stored under `key` by this
    /// call, and the incoming file is removed.
    ///
    /// # Errors
    ///
    /// [`FileStoreError::InvalidKey`] for a key that is not valid;
    /// [`FileStoreError::Exists`] when a file is stored under `key`;
    /// [`FileStoreError::Io`] when a step fails.
    pub fn commit(mut self, store: &FileStore, key: &str) -> Result<(), FileStoreError> {
        let target = store.path_of(key)?;
        self.file()?
            .sync_all()
            .map_err(io_error("sync an incoming file"))?;
        self.file = None;
        match fs::hard_link(&self.path, &target) {
            Ok(()) => {}
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {
                return Err(FileStoreError::Exists);
            }
            Err(error) => return Err(io_error("store a file")(error)),
        }
        let finished = fs::remove_file(&self.path)
            .map_err(io_error("remove an incoming file"))
            .and_then(|()| sync_directory(&store.root));
        match finished {
            Ok(()) => {
                self.kept = true;
                Ok(())
            }
            Err(error) => {
                let _ = fs::remove_file(&target);
                Err(error)
            }
        }
    }

    fn discard(mut self) -> Result<(), FileStoreError> {
        self.file = None;
        self.kept = true;
        fs::remove_file(&self.path).map_err(io_error("remove an incoming file"))
    }
}

impl Drop for IncomingFile {
    fn drop(&mut self) {
        self.file = None;
        if !self.kept {
            let _ = fs::remove_file(&self.path);
        }
    }
}

#[cfg(unix)]
fn sync_directory(directory: &Path) -> Result<(), FileStoreError> {
    File::open(directory)
        .and_then(|directory| directory.sync_all())
        .map_err(io_error("sync the storage directory"))
}

#[cfg(not(unix))]
fn sync_directory(_directory: &Path) -> Result<(), FileStoreError> {
    Ok(())
}

/// A new random key: 32 lower-case hex digits, `.` and `extension`.
///
/// # Errors
///
/// [`FileStoreError::Random`] when the random generator fails;
/// [`FileStoreError::InvalidKey`] when `extension` makes the key invalid.
pub fn new_file_key(extension: &str) -> Result<String, FileStoreError> {
    let mut bytes = [0u8; 16];
    lcp_crypto::random::fill(&mut bytes)?;
    let key = format!("{}.{extension}", hex::encode(bytes));
    check_key(&key)?;
    Ok(key)
}

fn check_key(key: &str) -> Result<(), FileStoreError> {
    let allowed = |byte: &u8| matches!(byte, b'a'..=b'z' | b'0'..=b'9' | b'.' | b'-');
    let valid = (1..=MAX_KEY_LENGTH).contains(&key.len())
        && !key.starts_with('.')
        && key.bytes().all(|byte| allowed(&byte));
    if valid {
        Ok(())
    } else {
        Err(FileStoreError::InvalidKey)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys() {
        for key in ["a", "0f.epub", "abc-def.lcpdf", "a..b", &"a".repeat(128)] {
            assert!(check_key(key).is_ok(), "{key}");
        }
        for key in [
            "",
            ".hidden",
            "..",
            "../x",
            "a/b",
            "a\\b",
            "A.epub",
            "a\0b",
            "é",
            &"a".repeat(129),
        ] {
            assert!(
                matches!(check_key(key), Err(FileStoreError::InvalidKey)),
                "{key:?}"
            );
        }
    }

    #[test]
    fn new_keys_are_valid_and_distinct() {
        let a = new_file_key("epub").unwrap_or_default();
        let b = new_file_key("epub").unwrap_or_default();
        assert_eq!(a.len(), 32 + 5);
        assert!(a.ends_with(".epub"));
        assert_ne!(a, b);
        assert!(matches!(
            new_file_key("EPUB"),
            Err(FileStoreError::InvalidKey)
        ));
    }
}

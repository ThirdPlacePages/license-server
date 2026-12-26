//! Tests of the file store of protected publications.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::fs;
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use lcp_store::files::{FileStore, FileStoreError, new_file_key};

static DIRS: AtomicU64 = AtomicU64::new(0);

struct TempDir(PathBuf);

impl TempDir {
    fn new() -> Self {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "lcp-store-files-{}-{}-{nanos}",
            std::process::id(),
            DIRS.fetch_add(1, Ordering::Relaxed)
        ));
        fs::create_dir_all(&dir).unwrap();
        Self(dir)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let _ = fs::set_permissions(&self.0, fs::Permissions::from_mode(0o700));
            let _ = fs::set_permissions(self.0.join("incoming"), fs::Permissions::from_mode(0o700));
        }
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<String> = fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn incoming_names(dir: &Path) -> Vec<String> {
    names(&dir.join("incoming"))
}

#[test]
fn writes_commits_and_reads_back() {
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    let mut incoming = store.create_incoming().unwrap();
    assert!(incoming.path().starts_with(dir.0.join("incoming")));
    assert_eq!(
        incoming.path().extension().and_then(|e| e.to_str()),
        Some("part")
    );
    incoming
        .file()
        .unwrap()
        .write_all(b"protected bytes")
        .unwrap();
    let key = new_file_key("epub").unwrap();
    incoming.commit(&store, &key).unwrap();

    let mut contents = Vec::new();
    store
        .open_file(&key)
        .unwrap()
        .read_to_end(&mut contents)
        .unwrap();
    assert_eq!(contents, b"protected bytes");
    assert_eq!(store.path_of(&key).unwrap(), dir.0.join(&key));
    assert!(incoming_names(&dir.0).is_empty());
    assert_eq!(names(&dir.0), vec![key.clone(), "incoming".to_owned()]);

    store.remove(&key).unwrap();
    assert!(!dir.0.join(&key).exists());
    store.remove(&key).unwrap();
}

#[cfg(unix)]
#[test]
fn files_and_incoming_are_private() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    let mode = fs::metadata(dir.0.join("incoming"))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o700);
    let incoming = store.create_incoming().unwrap();
    let mode = fs::metadata(incoming.path()).unwrap().permissions().mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn reads_back_through_the_incoming_handle() {
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    let mut incoming = store.create_incoming().unwrap();
    let file = incoming.file().unwrap();
    file.write_all(b"abc").unwrap();
    file.seek(SeekFrom::Start(0)).unwrap();
    let mut contents = String::new();
    file.read_to_string(&mut contents).unwrap();
    assert_eq!(contents, "abc");
}

#[test]
fn drop_without_commit_removes_the_file() {
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    let mut incoming = store.create_incoming().unwrap();
    incoming.file().unwrap().write_all(b"partial").unwrap();
    let path = incoming.path().to_owned();
    assert!(path.exists());
    drop(incoming);
    assert!(!path.exists());
    assert!(incoming_names(&dir.0).is_empty());
}

#[test]
fn commit_never_replaces_a_stored_file() {
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    let key = new_file_key("epub").unwrap();
    let mut first = store.create_incoming().unwrap();
    first.file().unwrap().write_all(b"first").unwrap();
    first.commit(&store, &key).unwrap();

    let mut second = store.create_incoming().unwrap();
    second.file().unwrap().write_all(b"second").unwrap();
    assert!(matches!(
        second.commit(&store, &key),
        Err(FileStoreError::Exists)
    ));
    assert_eq!(fs::read(dir.0.join(&key)).unwrap(), b"first");
    assert!(incoming_names(&dir.0).is_empty());
}

#[test]
fn removes_only_stale_incoming_files() {
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    let incoming = dir.0.join("incoming");
    let two_days_ago = SystemTime::now() - Duration::from_secs(2 * 24 * 3600);
    let make = |name: &str, old: bool| {
        let file = fs::File::create(incoming.join(name)).unwrap();
        if old {
            file.set_modified(two_days_ago).unwrap();
        }
    };
    make("old.part", true);
    make("fresh.part", false);
    make("old.other", true);

    let removed = store
        .remove_stale_incoming(Duration::from_secs(24 * 3600))
        .unwrap();
    assert_eq!(removed, 1);
    assert_eq!(incoming_names(&dir.0), vec!["fresh.part", "old.other"]);
    assert_eq!(
        store
            .remove_stale_incoming(Duration::from_secs(24 * 3600))
            .unwrap(),
        0
    );
}

#[test]
fn refuses_invalid_keys_before_any_file_call() {
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    fs::write(dir.0.join("victim"), b"keep").unwrap();
    fs::write(dir.0.join(".hidden"), b"keep").unwrap();
    let long = "a".repeat(129);
    for key in [
        "../x",
        "a/b",
        ".hidden",
        "A.epub",
        "",
        long.as_str(),
        "..",
        "a\0b",
    ] {
        assert!(
            matches!(store.path_of(key), Err(FileStoreError::InvalidKey)),
            "{key:?}"
        );
        assert!(
            matches!(store.open_file(key), Err(FileStoreError::InvalidKey)),
            "{key:?}"
        );
        assert!(
            matches!(store.remove(key), Err(FileStoreError::InvalidKey)),
            "{key:?}"
        );
        let incoming = store.create_incoming().unwrap();
        let path = incoming.path().to_owned();
        assert!(
            matches!(
                incoming.commit(&store, key),
                Err(FileStoreError::InvalidKey)
            ),
            "{key:?}"
        );
        assert!(!path.exists());
    }
    assert_eq!(fs::read(dir.0.join("victim")).unwrap(), b"keep");
    assert_eq!(fs::read(dir.0.join(".hidden")).unwrap(), b"keep");
    assert_eq!(names(&dir.0), vec![".hidden", "incoming", "victim"]);
}

#[test]
fn probe_succeeds_and_leaves_nothing() {
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    store.probe().unwrap();
    assert!(incoming_names(&dir.0).is_empty());
    assert_eq!(names(&dir.0), vec!["incoming"]);
}

#[cfg(unix)]
#[test]
fn stale_incoming_files_that_cannot_be_removed_are_skipped() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    let incoming = dir.0.join("incoming");
    let two_days_ago = SystemTime::now() - Duration::from_secs(2 * 24 * 3600);
    for name in ["one.part", "two.part"] {
        let file = fs::File::create(incoming.join(name)).unwrap();
        file.set_modified(two_days_ago).unwrap();
    }
    fs::set_permissions(&incoming, fs::Permissions::from_mode(0o500)).unwrap();
    let removed = store.remove_stale_incoming(Duration::from_secs(24 * 3600));
    fs::set_permissions(&incoming, fs::Permissions::from_mode(0o700)).unwrap();
    assert_eq!(removed.unwrap(), 0);
    assert_eq!(incoming_names(&dir.0), vec!["one.part", "two.part"]);
}

#[cfg(unix)]
#[test]
fn probe_fails_on_a_read_only_directory() {
    use std::os::unix::fs::PermissionsExt;
    let dir = TempDir::new();
    let store = FileStore::open(&dir.0).unwrap();
    let read_only = fs::Permissions::from_mode(0o500);
    fs::set_permissions(dir.0.join("incoming"), read_only.clone()).unwrap();
    fs::set_permissions(&dir.0, read_only).unwrap();
    assert!(matches!(store.probe(), Err(FileStoreError::Io { .. })));
}

#[test]
fn open_refuses_a_file_and_a_missing_directory() {
    let dir = TempDir::new();
    let file = dir.0.join("not-a-directory");
    fs::write(&file, b"x").unwrap();
    assert!(matches!(
        FileStore::open(&file),
        Err(FileStoreError::NotADirectory)
    ));
    assert!(matches!(
        FileStore::open(dir.0.join("missing")),
        Err(FileStoreError::Io { .. })
    ));
    fs::write(dir.0.join("incoming"), b"x").unwrap();
    assert!(matches!(
        FileStore::open(&dir.0),
        Err(FileStoreError::NotADirectory)
    ));
}

#[test]
fn messages_name_no_path() {
    let dir = TempDir::new();
    let error = FileStore::open(dir.0.join("missing")).unwrap_err();
    let mut text = error.to_string();
    let mut source = std::error::Error::source(&error);
    while let Some(inner) = source {
        text.push_str(&inner.to_string());
        source = inner.source();
    }
    assert!(!text.contains("missing"), "{text}");
    assert!(!text.contains(&*dir.0.to_string_lossy()), "{text}");
}

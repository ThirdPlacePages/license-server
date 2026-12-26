//! Publications exchanged with OpenSSL and EDRLab's `lcpencrypt` through the
//! directory `LCP_INTEROP_DIR` names, run by
//! `.agents/scripts/interop-lcpencrypt.sh`: our samples and their protected
//! forms, and the decryption of what `lcpencrypt` made of the samples. The
//! directory holds Content Keys and is the script's to remove.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use std::collections::BTreeMap;
use std::fs::{self, OpenOptions};
use std::io::{Cursor, Read, Write};
use std::path::{Path, PathBuf};

use flate2::read::DeflateDecoder;
use lcp_crypto::secret::ContentKey;
use lcp_publication::epub::{self, EntryState};
use lcp_publication::limits::Limits;
use lcp_publication::pdf::{self, PdfOptions};
use lcp_test_support::epub::EpubBuilder;
use lcp_test_support::pdf::sample_pdf;

const ENCRYPTION: &str = "META-INF/encryption.xml";

fn work_directory() -> PathBuf {
    std::env::var_os("LCP_INTEROP_DIR")
        .expect("LCP_INTEROP_DIR names the work directory")
        .into()
}

fn write_key(path: &Path, key: &ContentKey) {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options
        .open(path)
        .unwrap()
        .write_all(key.expose_secret())
        .unwrap();
}

#[test]
#[ignore = "run by .agents/scripts/interop-lcpencrypt.sh"]
fn write_samples() {
    let work = work_directory();
    let (input, ours) = (work.join("input"), work.join("ours"));
    fs::create_dir_all(&input).unwrap();
    fs::create_dir_all(&ours).unwrap();
    let limits = Limits::default();

    let publication = EpubBuilder::epub3().build();
    fs::write(input.join("sample.epub"), &publication).unwrap();
    let key = ContentKey::generate().unwrap();
    let mut output = Cursor::new(Vec::new());
    epub::protect(Cursor::new(&publication), &mut output, &key, &limits).unwrap();
    fs::write(ours.join("sample.epub"), output.into_inner()).unwrap();
    write_key(&ours.join("sample.epub.key"), &key);

    let document = sample_pdf(2, Some("Interop sample"));
    fs::write(input.join("sample.pdf"), &document).unwrap();
    let key = ContentKey::generate().unwrap();
    let options = PdfOptions {
        title: None,
        file_name: "sample.pdf",
        cover: None,
    };
    let mut output = Cursor::new(Vec::new());
    pdf::protect(Cursor::new(&document), &mut output, &key, &options, &limits).unwrap();
    fs::write(ours.join("sample.lcpdf"), output.into_inner()).unwrap();
    write_key(&ours.join("sample.lcpdf.key"), &key);
}

/// The lines of `rust-lcpencrypt.txt`. Neither they nor the errors in them
/// hold key material.
#[derive(Default)]
struct Report {
    lines: Vec<String>,
    failed: bool,
}

impl Report {
    fn check<T>(&mut self, name: &str, outcome: Result<T, String>) -> Option<T> {
        match outcome {
            Ok(value) => {
                self.lines.push(format!("PASS {name}"));
                Some(value)
            }
            Err(why) => {
                self.lines.push(format!("FAIL {name}: {why}"));
                self.failed = true;
                None
            }
        }
    }

    fn info(&mut self, line: String) {
        self.lines.push(format!("INFO {line}"));
    }
}

fn read(path: &Path) -> Result<Vec<u8>, String> {
    fs::read(path).map_err(|e| format!("cannot read {}: {e}", path.display()))
}

fn read_key(path: &Path) -> Result<ContentKey, String> {
    ContentKey::from_slice(&read(path)?).map_err(|e| e.to_string())
}

/// The uncompressed bytes of every entry, by name.
fn files(archive: &[u8]) -> BTreeMap<String, Vec<u8>> {
    common::zip_entries(archive)
        .into_iter()
        .map(|(name, method, raw)| {
            if method != 8 {
                return (name, raw);
            }
            let mut inflated = Vec::new();
            DeflateDecoder::new(raw.as_slice())
                .read_to_end(&mut inflated)
                .unwrap();
            (name, inflated)
        })
        .collect()
}

/// The paths the inspection reports as encrypted, all of them by LCP.
fn encrypted_paths(protected: &[u8]) -> Result<Vec<String>, String> {
    let inspection =
        epub::inspect(Cursor::new(protected), &Limits::default()).map_err(|e| e.to_string())?;
    if !inspection.lcp_protected {
        return Err("not reported as LCP protected".to_owned());
    }
    let mut paths = Vec::new();
    for entry in inspection.entries {
        if let EntryState::Encrypted(resource) = entry.state {
            if !resource.lcp {
                return Err(format!("{} is encrypted but not by LCP", entry.path));
            }
            paths.push(entry.path);
        }
    }
    if paths.is_empty() {
        return Err("no encrypted entry".to_owned());
    }
    Ok(paths)
}

fn check_epub(report: &mut Report, work: &Path) {
    let original = files(&read(&work.join("input/sample.epub")).unwrap());
    let protected = read(&work.join("lcpencrypt/sample.epub"));

    let paths = report.check(
        "epub: every encrypted entry is reported as LCP",
        protected.clone().and_then(|bytes| encrypted_paths(&bytes)),
    );
    let decrypted = report.check(
        "epub: decrypts",
        protected.clone().and_then(|bytes| {
            let key = read_key(&work.join("lcpencrypt/sample.epub.key"))?;
            let mut output = Cursor::new(Vec::new());
            epub::decrypt(Cursor::new(bytes), &key, &mut output, &Limits::default())
                .map_err(|e| e.to_string())?;
            Ok(files(&output.into_inner()))
        }),
    );
    let (Some(paths), Some(decrypted), Ok(protected)) = (paths, decrypted, protected) else {
        report.check::<()>(
            "epub: decrypted entries equal the input",
            Err("nothing to compare".to_owned()),
        );
        return;
    };

    let different: Vec<&String> = paths
        .iter()
        .filter(|path| !original.contains_key(*path) || decrypted.get(*path) != original.get(*path))
        .collect();
    report.check(
        "epub: decrypted entries equal the input",
        if different.is_empty() {
            Ok(())
        } else {
            Err(format!("different: {different:?}"))
        },
    );

    for path in &paths {
        report.info(format!("epub: lcpencrypt encrypted {path}"));
    }
    let protected = files(&protected);
    for (path, bytes) in &original {
        if !paths.contains(path) && protected.get(path) != Some(bytes) {
            report.info(format!("epub: lcpencrypt changed or dropped clear {path}"));
        }
    }
    for path in protected.keys() {
        if path != ENCRYPTION && !original.contains_key(path) {
            report.info(format!("epub: lcpencrypt added {path}"));
        }
    }
}

fn check_pdf(report: &mut Report, work: &Path) {
    let original = read(&work.join("input/sample.pdf")).unwrap();
    let package = read(&work.join("lcpencrypt/sample.lcpdf"));
    let limits = Limits::default();

    report.check(
        "pdf: inspection reports 2 pages and one document",
        package.clone().and_then(|bytes| {
            let inspection =
                pdf::inspect(Cursor::new(bytes), &limits).map_err(|e| e.to_string())?;
            match (inspection.number_of_pages, inspection.documents.len()) {
                (Some(2), 1) => Ok(()),
                (pages, documents) => Err(format!("{pages:?} pages and {documents} documents")),
            }
        }),
    );
    report.check(
        "pdf: decrypted PDF equals the input",
        package.and_then(|bytes| {
            let key = read_key(&work.join("lcpencrypt/sample.lcpdf.key"))?;
            let mut output = Vec::new();
            pdf::decrypt(Cursor::new(bytes), &key, &mut output, &limits)
                .map_err(|e| e.to_string())?;
            if output == original {
                Ok(())
            } else {
                Err("the bytes differ".to_owned())
            }
        }),
    );
}

#[test]
#[ignore = "run by .agents/scripts/interop-lcpencrypt.sh"]
fn decrypt_lcpencrypt_outputs() {
    let work = work_directory();
    let mut report = Report::default();
    check_epub(&mut report, &work);
    check_pdf(&mut report, &work);

    let text = format!("{}\n", report.lines.join("\n"));
    fs::write(work.join("rust-lcpencrypt.txt"), &text).unwrap();
    assert!(!report.failed, "{text}");
}

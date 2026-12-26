//! Detecting the format of a publication: an EPUB, an LCP for PDF package, and
//! input that is neither or is hostile.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::io::Cursor;

use lcp_crypto::secret::ContentKey;
use lcp_publication::error::{Hostile, PublicationError, Unreadable};
use lcp_publication::inspect::{Inspection, inspect};
use lcp_publication::limits::Limits;
use lcp_publication::{epub, pdf};
use lcp_test_support::epub::{EpubBuilder, Method};
use lcp_test_support::pdf::sample_pdf;
use lcp_test_support::raw_zip::{RawEntry, RawZip};

fn detect(input: &[u8]) -> Result<Inspection, PublicationError> {
    inspect(Cursor::new(input), &Limits::default())
}

fn raw_zip(name: &str) -> Vec<u8> {
    RawZip {
        entries: vec![RawEntry::stored(name, b"x")],
        ..RawZip::default()
    }
    .build()
}

fn detected_epub(input: &[u8]) -> epub::EpubInspection {
    match detect(input).unwrap() {
        Inspection::Epub(inspection) => inspection,
        other => panic!("detected as {other:?}"),
    }
}

#[test]
fn detects_formats() {
    let unprotected = EpubBuilder::epub3().build();
    assert!(!detected_epub(&unprotected).lcp_protected);

    let key = ContentKey::generate().unwrap();
    let mut protected = Cursor::new(Vec::new());
    epub::protect(
        Cursor::new(&unprotected),
        &mut protected,
        &key,
        &Limits::default(),
    )
    .unwrap();
    assert!(detected_epub(protected.get_ref()).lcp_protected);

    let both = EpubBuilder::epub3()
        .entry("manifest.json", "{}", Method::Stored)
        .build();
    detected_epub(&both);

    let document = sample_pdf(2, Some("Sample"));
    let options = pdf::PdfOptions {
        title: None,
        file_name: "sample.pdf",
        cover: None,
    };
    let mut package = Cursor::new(Vec::new());
    pdf::protect(
        Cursor::new(&document),
        &mut package,
        &key,
        &options,
        &Limits::default(),
    )
    .unwrap();
    match detect(package.get_ref()).unwrap() {
        Inspection::Pdf(inspection) => assert_eq!(inspection.number_of_pages, Some(2)),
        other => panic!("detected as {other:?}"),
    }

    assert!(matches!(
        detect(&document),
        Err(PublicationError::Unreadable {
            kind: Unreadable::NotZip,
            ..
        })
    ));
    assert!(matches!(
        detect(&raw_zip("a.txt")),
        Err(PublicationError::Unreadable {
            kind: Unreadable::UnsupportedPackage,
            entry: None,
        })
    ));
    let audiobook = RawZip {
        entries: vec![RawEntry::stored(
            "manifest.json",
            br#"{"metadata":{"title":"Heard"},
                "readingOrder":[{"href":"track.mp3","type":"audio/mpeg"}]}"#,
        )],
        ..RawZip::default()
    }
    .build();
    assert!(matches!(
        detect(&audiobook),
        Err(PublicationError::Unreadable {
            kind: Unreadable::UnsupportedPackage,
            entry: Some(0),
        })
    ));
    assert!(matches!(
        detect(&raw_zip("../x")),
        Err(PublicationError::Hostile {
            kind: Hostile::EntryName,
            ..
        })
    ));
}

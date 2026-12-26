//! LCP for PDF packages: protecting, decrypting and inspecting, against the
//! specification's schema, an independent decryptor and hostile input.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use std::io::{self, Cursor, Read, Seek, SeekFrom, Write};

use aes::Aes256;
use cbc::cipher::block_padding::NoPadding;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use flate2::read::DeflateDecoder;
use lcp_crypto::resource::{ResourceEncryptor, encrypted_resource_len};
use lcp_crypto::secret::ContentKey;
use lcp_publication::error::{DecryptionFailure, Hostile, LimitKind, PublicationError, Unreadable};
use lcp_publication::limits::Limits;
use lcp_publication::pdf::{Cover, CoverType, PdfOptions, decrypt, inspect, protect};
use lcp_publication::protected::{ProtectedPublication, PublicationFormat};
use lcp_test_support::pdf::{
    aes256_empty_password_pdf, aes256_password_protected_pdf, empty_password_pdf,
    password_protected_pdf, sample_pdf,
};
use lcp_test_support::png::{jpeg_stub, png_1x1};
use proptest::prelude::*;
use serde_json::{Value, json};
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipWriter};

const LCP: &str = "http://readium.org/2014/01/lcp";
const AES256_CBC: &str = "http://www.w3.org/2001/04/xmlenc#aes256-cbc";

fn options<'a>(title: Option<&'a str>, file_name: &'a str) -> PdfOptions<'a> {
    PdfOptions {
        title,
        file_name,
        cover: None,
    }
}

fn protect_with(
    pdf: &[u8],
    key: &ContentKey,
    options: &PdfOptions<'_>,
    limits: &Limits,
) -> Result<(ProtectedPublication, Vec<u8>), PublicationError> {
    let mut output = Cursor::new(Vec::new());
    let protected = protect(Cursor::new(pdf), &mut output, key, options, limits)?;
    Ok((protected, output.into_inner()))
}

fn protected_sample(key: &ContentKey) -> (Vec<u8>, Vec<u8>) {
    let pdf = sample_pdf(2, Some("Sample"));
    let (_, package) =
        protect_with(&pdf, key, &options(None, "sample.pdf"), &Limits::default()).unwrap();
    (pdf, package)
}

fn decrypted(package: &[u8], key: &ContentKey) -> Result<Vec<u8>, PublicationError> {
    let mut output = Vec::new();
    let length = decrypt(Cursor::new(package), key, &mut output, &Limits::default())?;
    assert_eq!(length, output.len() as u64);
    Ok(output)
}

fn manifest_of(package: &[u8]) -> Value {
    let (_, method, raw) = common::zip_entries(package)
        .into_iter()
        .find(|(name, ..)| name == "manifest.json")
        .unwrap();
    assert_eq!(method, 8);
    let mut bytes = Vec::new();
    DeflateDecoder::new(raw.as_slice())
        .read_to_end(&mut bytes)
        .unwrap();
    serde_json::from_slice(&bytes).unwrap()
}

fn refusal<T: std::fmt::Debug>(result: Result<T, PublicationError>) -> Unreadable {
    match result {
        Err(PublicationError::Unreadable { kind, .. }) => kind,
        other => panic!("not unreadable: {other:?}"),
    }
}

fn hostile<T: std::fmt::Debug>(result: Result<T, PublicationError>) -> Hostile {
    match result {
        Err(PublicationError::Hostile { kind, .. }) => kind,
        other => panic!("not hostile: {other:?}"),
    }
}

fn decryption<T: std::fmt::Debug>(result: Result<T, PublicationError>) -> DecryptionFailure {
    match result {
        Err(PublicationError::Decryption { kind, .. }) => kind,
        other => panic!("not a decryption failure: {other:?}"),
    }
}

#[test]
fn protects_sample_pdf() {
    let key = ContentKey::generate().unwrap();
    let pdf = sample_pdf(2, Some("Sample"));
    let (protected, package) =
        protect_with(&pdf, &key, &options(None, "sample.pdf"), &Limits::default()).unwrap();

    assert_eq!(protected.format, PublicationFormat::Pdf);
    assert_eq!(protected.title.as_deref(), Some("Sample"));
    assert_eq!(protected.number_of_pages, Some(2));
    assert_eq!(protected.encrypted_resources, 1);
    assert_eq!(protected.clear_resources, 0);
    assert_eq!(protected.unlisted_clear_resources, 0);

    let entries = common::zip_entries(&package);
    let listed: Vec<(&str, u16)> = entries
        .iter()
        .map(|(name, method, _)| (name.as_str(), *method))
        .collect();
    assert_eq!(listed, [("publication.pdf", 0), ("manifest.json", 8)]);

    let encrypted = &entries[0].2;
    assert_eq!(
        Some(encrypted.len() as u64),
        encrypted_resource_len(pdf.len() as u64)
    );
    assert_eq!(common::cbc_decrypt(key.expose_secret(), encrypted), pdf);

    let manifest = manifest_of(&package);
    assert_eq!(
        manifest,
        json!({
            "@context": "https://readium.org/webpub-manifest/context.jsonld",
            "metadata": {
                "@type": "http://schema.org/Book",
                "title": "Sample",
                "numberOfPages": 2,
                "conformsTo": "https://readium.org/webpub-manifest/profiles/pdf"
            },
            "readingOrder": [{
                "href": "publication.pdf",
                "type": "application/pdf",
                "size": pdf.len(),
                "properties": { "encrypted": {
                    "scheme": LCP,
                    "algorithm": AES256_CBC,
                    "originalLength": pdf.len()
                } }
            }]
        })
    );
    let validator = common::lcpdf_validator();
    assert!(validator.is_valid(&manifest));
    let mut not_pdf = manifest.clone();
    not_pdf["readingOrder"][0]["type"] = json!("text/html");
    assert!(!validator.is_valid(&not_pdf));
    let mut string_length = manifest.clone();
    string_length["readingOrder"][0]["properties"]["encrypted"]["originalLength"] = json!("10");
    assert!(!validator.is_valid(&string_length));
    let mut no_algorithm = manifest.clone();
    no_algorithm["readingOrder"][0]["properties"]["encrypted"]
        .as_object_mut()
        .unwrap()
        .remove("algorithm");
    assert!(!validator.is_valid(&no_algorithm));
    let mut untitled = manifest;
    untitled["metadata"]
        .as_object_mut()
        .unwrap()
        .remove("title");
    assert!(!validator.is_valid(&untitled));

    let inspection = inspect(Cursor::new(&package), &Limits::default()).unwrap();
    assert_eq!(inspection.title.as_deref(), Some("Sample"));
    assert_eq!(inspection.number_of_pages, Some(2));
    assert_eq!(inspection.cover, None);
    assert!(!inspection.has_license);
    let [document] = inspection.documents.as_slice() else {
        panic!("not one document");
    };
    assert_eq!(document.href, "publication.pdf");
    assert_eq!(document.media_type.as_deref(), Some("application/pdf"));
    assert_eq!(document.size, Some(pdf.len() as u64));
    assert_eq!(document.original_length, Some(pdf.len() as u64));
    assert_eq!(document.scheme.as_deref(), Some(LCP));
    assert_eq!(document.algorithm.as_deref(), Some(AES256_CBC));
    assert_eq!(document.entry, Some(0));
    assert!(document.stored);
}

#[test]
fn protects_with_cover() {
    let key = ContentKey::generate().unwrap();
    let pdf = sample_pdf(1, Some("Covered"));
    let png = png_1x1();
    let with_cover = |media_type, bytes| PdfOptions {
        cover: Some(Cover { media_type, bytes }),
        ..options(None, "covered.pdf")
    };

    let (protected, package) = protect_with(
        &pdf,
        &key,
        &with_cover(CoverType::Png, &png),
        &Limits::default(),
    )
    .unwrap();
    assert_eq!(protected.clear_resources, 1);
    let entries = common::zip_entries(&package);
    let listed: Vec<(&str, u16)> = entries
        .iter()
        .map(|(name, method, _)| (name.as_str(), *method))
        .collect();
    assert_eq!(
        listed,
        [
            ("publication.pdf", 0),
            ("cover.png", 0),
            ("manifest.json", 8)
        ]
    );
    assert_eq!(entries[1].2, png);
    let manifest = manifest_of(&package);
    assert_eq!(
        manifest["resources"],
        json!([{ "href": "cover.png", "type": "image/png", "rel": "cover" }])
    );
    assert!(common::lcpdf_validator().is_valid(&manifest));
    let inspection = inspect(Cursor::new(&package), &Limits::default()).unwrap();
    assert_eq!(inspection.cover.as_deref(), Some("cover.png"));
    assert_eq!(decrypted(&package, &key).unwrap(), pdf);

    let jpeg = jpeg_stub();
    for (media_type, name, mime) in [
        (CoverType::Jpeg, "cover.jpg", "image/jpeg"),
        (CoverType::Webp, "cover.webp", "image/webp"),
        (CoverType::Avif, "cover.avif", "image/avif"),
    ] {
        let (_, package) = protect_with(
            &pdf,
            &key,
            &with_cover(media_type, &jpeg),
            &Limits::default(),
        )
        .unwrap();
        assert_eq!(common::zip_entries(&package)[1].0, name);
        assert_eq!(manifest_of(&package)["resources"][0]["type"], mime);
    }

    let limits = Limits {
        max_entry_bytes: png.len() as u64 - 1,
        ..Limits::default()
    };
    assert!(matches!(
        protect_with(&pdf, &key, &with_cover(CoverType::Png, &png), &limits),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::EntryBytes
        })
    ));
}

#[test]
fn title_precedence() {
    let key = ContentKey::generate().unwrap();
    let titled = sample_pdf(1, Some("Own"));
    let untitled = sample_pdf(1, None);
    let blank = sample_pdf(1, Some("  "));
    let title = |pdf: &[u8], given, file_name| {
        let (protected, package) =
            protect_with(pdf, &key, &options(given, file_name), &Limits::default())?;
        let written = manifest_of(&package)["metadata"]["title"].clone();
        assert_eq!(written.as_str(), protected.title.as_deref());
        Ok::<_, PublicationError>(protected.title.unwrap())
    };

    assert_eq!(title(&titled, Some("Given"), "f.pdf").unwrap(), "Given");
    assert_eq!(title(&titled, None, "f.pdf").unwrap(), "Own");
    assert_eq!(title(&titled, Some(" "), "f.pdf").unwrap(), "Own");
    assert_eq!(
        title(&untitled, None, "dir/My Book.pdf").unwrap(),
        "My Book"
    );
    assert_eq!(title(&blank, None, "dir\\My Book.pdf").unwrap(), "My Book");
    assert_eq!(title(&untitled, None, "v1.2.pdf").unwrap(), "v1.2");
    assert_eq!(title(&untitled, None, "README").unwrap(), "README");
    for file_name in [".pdf", "dir/.pdf", "dir/", ""] {
        assert_eq!(
            refusal(title(&untitled, None, file_name)),
            Unreadable::MissingTitle,
            "{file_name}"
        );
    }
}

#[test]
fn refuses_hostile_pdfs() {
    let key = ContentKey::generate().unwrap();
    let refused = |pdf: &[u8]| {
        refusal(protect_with(
            pdf,
            &key,
            &options(None, "f.pdf"),
            &Limits::default(),
        ))
    };
    assert_eq!(refused(b""), Unreadable::NotPdf);
    assert_eq!(refused(b"%PDX"), Unreadable::NotPdf);
    let mut prefixed = b"x".to_vec();
    prefixed.extend(sample_pdf(1, None));
    assert_eq!(refused(&prefixed), Unreadable::NotPdf);
    assert_eq!(
        refused(b"%PDF-1.7\nnot a document\n"),
        Unreadable::PdfUnreadable
    );
    for locked in [password_protected_pdf(), aes256_password_protected_pdf()] {
        assert_eq!(refused(&locked), Unreadable::PdfPasswordProtected);
    }
    assert_eq!(refused(&sample_pdf(0, None)), Unreadable::PdfPageCount);

    let pdf = sample_pdf(1, None);
    let limits = Limits {
        max_input_bytes: pdf.len() as u64 - 1,
        ..Limits::default()
    };
    assert!(matches!(
        protect_with(&pdf, &key, &options(None, "f.pdf"), &limits),
        Err(PublicationError::InputTooLarge { limit }) if limit == pdf.len() as u64 - 1
    ));
    let limits = Limits {
        max_input_bytes: pdf.len() as u64,
        ..Limits::default()
    };
    assert!(protect_with(&pdf, &key, &options(None, "f.pdf"), &limits).is_ok());

    for open in [empty_password_pdf(), aes256_empty_password_pdf()] {
        let (protected, package) =
            protect_with(&open, &key, &options(None, "f.pdf"), &Limits::default()).unwrap();
        assert_eq!(protected.number_of_pages, Some(1));
        assert_eq!(decrypted(&package, &key).unwrap(), open);
    }
}

#[test]
fn refuses_a_manifest_over_the_document_limit() {
    let key = ContentKey::generate().unwrap();
    let pdf = sample_pdf(1, Some(&"x".repeat(1000)));
    let within = |max_document_bytes| Limits {
        max_document_bytes,
        ..Limits::default()
    };
    let protected = |max| protect_with(&pdf, &key, &options(None, "f.pdf"), &within(max));

    let (_, package) = protected(u64::MAX).unwrap();
    let length = serde_json::to_vec(&manifest_of(&package)).unwrap().len() as u64;
    assert!(matches!(
        protected(length - 1),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::DocumentBytes
        })
    ));
    let (_, package) = protected(length).unwrap();
    assert!(inspect(Cursor::new(&package), &within(length)).is_ok());
}

/// A key under which the last byte of the last block of `entry` is no pad
/// length, so that decrypting with it fails on the padding every time.
fn wrong_key(entry: &[u8]) -> ContentKey {
    let (iv, ciphertext) = entry.split_at(16);
    loop {
        let key = ContentKey::generate().unwrap();
        let plain = cbc::Decryptor::<Aes256>::new_from_slices(key.expose_secret(), iv)
            .unwrap()
            .decrypt_padded_vec::<NoPadding>(ciphertext)
            .unwrap();
        if !(1..=16).contains(plain.last().unwrap()) {
            return key;
        }
    }
}

#[test]
fn decrypts_package() {
    let key = ContentKey::generate().unwrap();
    let (pdf, package) = protected_sample(&key);
    assert_eq!(decrypted(&package, &key).unwrap(), pdf);

    let other = wrong_key(&common::zip_entries(&package)[0].2);
    assert_eq!(
        decryption(decrypted(&package, &other)),
        DecryptionFailure::Padding
    );
}

/// A writer that fails when flushed.
struct Unflushable(Cursor<Vec<u8>>);

impl Write for Unflushable {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::from(io::ErrorKind::StorageFull))
    }
}

impl Seek for Unflushable {
    fn seek(&mut self, position: SeekFrom) -> io::Result<u64> {
        self.0.seek(position)
    }
}

#[test]
fn reports_a_failed_flush() {
    let key = ContentKey::generate().unwrap();
    let (pdf, package) = protected_sample(&key);
    let full = |result: Result<(), PublicationError>| matches!(result, Err(PublicationError::Io(error)) if error.kind() == io::ErrorKind::StorageFull);
    assert!(full(
        protect(
            Cursor::new(&pdf),
            Unflushable(Cursor::new(Vec::new())),
            &key,
            &options(None, "f.pdf"),
            &Limits::default(),
        )
        .map(drop)
    ));
    assert!(full(
        decrypt(
            Cursor::new(&package),
            &key,
            Unflushable(Cursor::new(Vec::new())),
            &Limits::default(),
        )
        .map(drop)
    ));
}

fn zip_of(entries: &[(&str, CompressionMethod, &[u8])]) -> Vec<u8> {
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for (name, method, bytes) in entries {
        writer
            .start_file(
                *name,
                SimpleFileOptions::default().compression_method(*method),
            )
            .unwrap();
        writer.write_all(bytes).unwrap();
    }
    writer.finish().unwrap().into_inner()
}

fn encrypted(key: &ContentKey, bytes: &[u8]) -> Vec<u8> {
    let mut encryptor = ResourceEncryptor::new(key, Vec::new()).unwrap();
    encryptor.write_all(bytes).unwrap();
    encryptor.finish().unwrap()
}

/// The package `lcpencrypt` writes, by hand from OBS-12: a deflated cover
/// first, the PDF, then a manifest with `originalLength` and no `size`.
#[test]
fn reads_lcpencrypt_shape() {
    let key = ContentKey::generate().unwrap();
    let pdf = sample_pdf(2, Some("Observed"));
    let manifest = json!({
        "@context": "https://readium.org/webpub-manifest/context.jsonld",
        "metadata": {
            "@type": "http://schema.org/Book",
            "conformsTo": "https://readium.org/webpub-manifest/profiles/pdf",
            "title": "Observed",
            "author": "Somebody",
            "numberOfPages": 2
        },
        "readingOrder": [{
            "href": "publication.pdf",
            "type": "application/pdf",
            "title": "publication",
            "properties": { "encrypted": {
                "scheme": LCP,
                "algorithm": AES256_CBC,
                "originalLength": pdf.len()
            } }
        }],
        "resources": [{ "href": "cover.jpg", "rel": "cover" }]
    });
    let package = zip_of(&[
        ("cover.jpg", CompressionMethod::Deflated, &jpeg_stub()),
        (
            "publication.pdf",
            CompressionMethod::Stored,
            &encrypted(&key, &pdf),
        ),
        (
            "manifest.json",
            CompressionMethod::Deflated,
            manifest.to_string().as_bytes(),
        ),
    ]);

    let inspection = inspect(Cursor::new(&package), &Limits::default()).unwrap();
    assert_eq!(inspection.title.as_deref(), Some("Observed"));
    assert_eq!(inspection.number_of_pages, Some(2));
    assert_eq!(inspection.cover.as_deref(), Some("cover.jpg"));
    let [document] = inspection.documents.as_slice() else {
        panic!("not one document");
    };
    assert_eq!(document.size, None);
    assert_eq!(document.original_length, Some(pdf.len() as u64));
    assert_eq!(document.entry, Some(1));
    assert!(document.stored);
    assert_eq!(decrypted(&package, &key).unwrap(), pdf);
}

#[test]
fn refuses_hostile_packages() {
    let key = ContentKey::generate().unwrap();
    let pdf = sample_pdf(1, None);
    let entry = encrypted(&key, &pdf);
    let link = json!({
        "href": "publication.pdf",
        "type": "application/pdf",
        "size": pdf.len(),
        "properties": { "encrypted": {
            "scheme": LCP,
            "algorithm": AES256_CBC,
            "originalLength": pdf.len()
        } }
    });
    let manifest = json!({
        "metadata": { "title": "Hostile" },
        "readingOrder": [link.clone()]
    });
    let package = |manifest: &str| {
        zip_of(&[
            ("publication.pdf", CompressionMethod::Stored, &entry),
            (
                "manifest.json",
                CompressionMethod::Deflated,
                manifest.as_bytes(),
            ),
        ])
    };
    let changed = |change: &dyn Fn(&mut Value)| {
        let mut manifest = manifest.clone();
        change(&mut manifest);
        package(&manifest.to_string())
    };
    let inspected = |package: &[u8]| inspect(Cursor::new(package), &Limits::default());

    assert_eq!(
        decrypted(&package(&manifest.to_string()), &key).unwrap(),
        pdf
    );

    let deep = format!(
        r#"{{"readingOrder":[],"deep":{}{}}}"#,
        "[".repeat(120),
        "]".repeat(120)
    );
    for text in [
        r#"{"readingOrder":[],"readingOrder":[]}"#,
        "[]",
        "{",
        deep.as_str(),
    ] {
        let package = package(text);
        assert_eq!(refusal(inspected(&package)), Unreadable::MalformedManifest);
        let limits = Limits {
            max_xml_depth: 1000,
            ..Limits::default()
        };
        assert_eq!(
            refusal(decrypt(Cursor::new(&package), &key, io::sink(), &limits)),
            Unreadable::MalformedManifest
        );
    }

    let two = changed(&|m| m["readingOrder"] = json!([link.clone(), link.clone()]));
    assert_eq!(
        refusal(decrypted(&two, &key)),
        Unreadable::UnsupportedPackage
    );
    assert_eq!(inspected(&two).unwrap().documents.len(), 2);
    let none = changed(&|m| m["readingOrder"][0]["type"] = json!("text/html"));
    assert_eq!(
        refusal(decrypted(&none, &key)),
        Unreadable::UnsupportedPackage
    );
    let mixed = changed(&|m| {
        m["readingOrder"] = json!([link.clone(), { "href": "a.mp3", "type": "audio/mpeg" }]);
    });
    let untyped = changed(&|m| {
        m["readingOrder"][0].as_object_mut().unwrap().remove("type");
    });
    let empty = changed(&|m| m["readingOrder"] = json!([]));
    let absent = changed(&|m| {
        m.as_object_mut().unwrap().remove("readingOrder");
    });
    for package in [&none, &mixed, &untyped, &empty, &absent] {
        assert_eq!(refusal(inspected(package)), Unreadable::UnsupportedPackage);
    }

    for member in ["scheme", "algorithm"] {
        let other = changed(&|m| {
            m["readingOrder"][0]["properties"]["encrypted"][member] = json!("http://other");
        });
        assert_eq!(
            refusal(decrypted(&other, &key)),
            Unreadable::UnsupportedEncryption
        );
    }
    let clear = changed(&|m| {
        m["readingOrder"][0]
            .as_object_mut()
            .unwrap()
            .remove("properties");
    });
    assert_eq!(
        refusal(decrypted(&clear, &key)),
        Unreadable::UnsupportedEncryption
    );

    let compression = |value: Value| {
        changed(&|m| {
            let encrypted = &mut m["readingOrder"][0]["properties"]["encrypted"];
            encrypted["compression"] = value.clone();
            encrypted.as_object_mut().unwrap().remove("originalLength");
            m["readingOrder"][0].as_object_mut().unwrap().remove("size");
        })
    };
    for value in [json!("deflate"), json!("None"), json!(8), json!(null)] {
        let compressed = compression(value.clone());
        let mut output = Vec::new();
        let result = decrypt(
            Cursor::new(&compressed),
            &key,
            &mut output,
            &Limits::default(),
        );
        assert_eq!(
            refusal(result),
            Unreadable::UnsupportedEncryption,
            "{value}"
        );
        assert!(output.is_empty());
    }
    assert_eq!(decrypted(&compression(json!("none")), &key).unwrap(), pdf);

    for (href, kind) in [
        ("../x.pdf", Hostile::Reference),
        ("/publication.pdf", Hostile::Reference),
        ("http://example.org/publication.pdf", Hostile::Reference),
        ("publication.pdf#page=2", Hostile::ReferenceQueryOrFragment),
    ] {
        let package = changed(&|m| m["readingOrder"][0]["href"] = json!(href));
        assert_eq!(hostile(decrypted(&package, &key)), kind, "{href}");
        assert_eq!(hostile(inspected(&package)), kind, "{href}");
    }
    let cover = changed(&|m| m["resources"] = json!([{ "href": "../c.jpg", "rel": ["cover"] }]));
    assert_eq!(hostile(inspected(&cover)), Hostile::Reference);

    let missing = changed(&|m| m["readingOrder"][0]["href"] = json!("other.pdf"));
    assert_eq!(
        decryption(decrypted(&missing, &key)),
        DecryptionFailure::MissingEntry
    );
    let document = inspected(&missing).unwrap().documents.remove(0);
    assert_eq!(document.entry, None);
    assert!(!document.stored);

    let longer = changed(&|m| {
        m["readingOrder"][0]["properties"]["encrypted"]["originalLength"] = json!(pdf.len() + 1);
    });
    assert_eq!(
        decryption(decrypted(&longer, &key)),
        DecryptionFailure::LengthMismatch
    );
    let size_only = changed(&|m| {
        m["readingOrder"][0]["size"] = json!(pdf.len() - 1);
        m["readingOrder"][0]["properties"]["encrypted"]
            .as_object_mut()
            .unwrap()
            .remove("originalLength");
    });
    assert_eq!(
        decryption(decrypted(&size_only, &key)),
        DecryptionFailure::LengthMismatch
    );

    let mistyped = changed(&|m| {
        m["readingOrder"][0]["properties"]["encrypted"]["originalLength"] = json!("10");
    });
    assert_eq!(
        refusal(decrypted(&mistyped, &key)),
        Unreadable::MalformedManifest
    );
    let document = inspected(&mistyped).unwrap().documents.remove(0);
    assert_eq!(document.original_length, None);
    for order in [json!({}), json!(["publication.pdf"])] {
        let package = changed(&|m| m["readingOrder"] = order.clone());
        assert_eq!(
            refusal(decrypted(&package, &key)),
            Unreadable::MalformedManifest
        );
        assert_eq!(refusal(inspected(&package)), Unreadable::UnsupportedPackage);
    }

    let localised = changed(&|m| m["metadata"]["title"] = json!({ "en": "Hostile" }));
    assert_eq!(inspected(&localised).unwrap().title, None);
    assert_eq!(decrypted(&localised, &key).unwrap(), pdf);

    let bare = zip_of(&[("publication.pdf", CompressionMethod::Stored, &entry)]);
    assert_eq!(
        refusal(decrypted(&bare, &key)),
        Unreadable::UnsupportedPackage
    );
    assert_eq!(refusal(inspected(&bare)), Unreadable::UnsupportedPackage);

    let limits = Limits {
        max_document_bytes: 16,
        ..Limits::default()
    };
    assert!(matches!(
        inspect(Cursor::new(package(&manifest.to_string())), &limits),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::DocumentBytes
        })
    ));

    let licensed = zip_of(&[
        (
            "manifest.json",
            CompressionMethod::Deflated,
            manifest.to_string().as_bytes(),
        ),
        ("license.lcpl", CompressionMethod::Deflated, b"{}"),
    ]);
    assert!(inspected(&licensed).unwrap().has_license);
}

/// `bytes` with each byte of `changes` written somewhere over it.
fn overwritten(mut bytes: Vec<u8>, changes: &[(prop::sample::Index, u8)]) -> Vec<u8> {
    for (at, byte) in changes {
        let at = at.index(bytes.len());
        bytes[at] = *byte;
    }
    bytes
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn never_panics(
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..=16)
    ) {
        let key = ContentKey::from_bytes([7; 32]);
        let (pdf, package) = protected_sample(&key);
        let limits = Limits::default();

        let pdf = overwritten(pdf, &changes);
        let _ = protect_with(&pdf, &key, &options(Some("T"), "t.pdf"), &limits);

        let package = overwritten(package, &changes);
        let _ = inspect(Cursor::new(&package), &limits);
        let _ = decrypt(Cursor::new(&package), &key, io::sink(), &limits);
    }
}

//! Tests that the builders of `lcp-test-support` make what they say: the sample EPUBs, the hand-written ZIPs, the certificate chains, the CRLs and the PDFs.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::io::{Cursor, Read};

use lcp_test_support::certs::{self, ChainOptions, CrlOptions, ExtendedChainOptions};
use lcp_test_support::epub::{EpubBuilder, Method, PACKAGE_PATH};
use lcp_test_support::pdf::{
    aes256_empty_password_pdf, aes256_password_protected_pdf, empty_password_pdf,
    password_protected_pdf, sample_pdf,
};
use lcp_test_support::png::{jpeg_stub, png_1x1};
use lcp_test_support::raw_zip::{RawEntry, RawZip};
use time::{Date, Duration, Month, OffsetDateTime};
use x509_cert::der::Decode;
use x509_cert::der::asn1::ObjectIdentifier;
use zip::read::{ArchiveOffset, Config};
use zip::result::ZipResult;
use zip::{CompressionMethod, ZipArchive};

fn open(bytes: Vec<u8>) -> ZipArchive<Cursor<Vec<u8>>> {
    ZipArchive::new(Cursor::new(bytes)).unwrap()
}

fn open_strictly(bytes: Vec<u8>) -> ZipResult<()> {
    let config = Config {
        archive_offset: ArchiveOffset::Known(0),
    };
    ZipArchive::with_config(config, Cursor::new(bytes))?.validate_header_consistency()
}

fn content<'a>(entries: &'a [(String, Vec<u8>)], path: &str) -> &'a [u8] {
    let entry = entries.iter().find(|(name, _)| name == path);
    &entry.unwrap_or_else(|| panic!("no entry {path}")).1
}

fn names(entries: &[(String, Vec<u8>)]) -> Vec<&str> {
    entries.iter().map(|(name, _)| name.as_str()).collect()
}

fn assert_archive_holds(builder: &EpubBuilder) {
    let mut archive = open(builder.build());
    let entries = builder.entries();
    assert_eq!(archive.len(), entries.len());
    for (index, (path, bytes)) in entries.iter().enumerate() {
        let mut file = archive.by_index(index).unwrap();
        assert_eq!(file.name().unwrap(), path.as_str());
        let mut read = Vec::new();
        file.read_to_end(&mut read).unwrap();
        assert_eq!(&read, bytes, "{path}");
    }
}

#[test]
fn sample_epub_opens() {
    let builder = EpubBuilder::epub3();
    let bytes = builder.build();

    // The `mimetype` local header: method, extra field length, name and data.
    assert_eq!(bytes[8..10], [0, 0]);
    assert_eq!(bytes[28..30], [0, 0]);
    assert_eq!(&bytes[30..38], b"mimetype");
    assert_eq!(&bytes[38..58], b"application/epub+zip");

    assert_archive_holds(&builder);
    open(bytes.clone()).validate_header_consistency().unwrap();
    open_strictly(bytes).unwrap();

    let entries = builder.entries();
    let mut sorted = names(&entries);
    sorted.sort_unstable();
    assert_eq!(
        sorted,
        [
            "META-INF/com.apple.ibooks.display-options.xml",
            "META-INF/container.xml",
            "OEBPS/audio/clip.mp3",
            "OEBPS/css/style.css",
            "OEBPS/fonts/font.otf",
            "OEBPS/images/cover.png",
            "OEBPS/images/figure.png",
            "OEBPS/nav.xhtml",
            "OEBPS/package.opf",
            "OEBPS/text/chapitre 3 é.xhtml",
            "OEBPS/text/chapter1.xhtml",
            "OEBPS/text/chapter2.xhtml",
            "OEBPS/text/empty.xhtml",
            "OEBPS/toc.ncx",
            "mimetype",
        ]
    );
    assert_eq!(entries[0].0, "mimetype");
    assert_eq!(
        content(&entries, "OEBPS/text/chapter1.xhtml"),
        content(&entries, "OEBPS/text/chapter2.xhtml")
    );
    assert!(content(&entries, "OEBPS/text/empty.xhtml").is_empty());
    assert_eq!(content(&entries, "OEBPS/images/cover.png"), png_1x1());
    assert!(png_1x1().starts_with(b"\x89PNG\r\n\x1a\n"));
    let package = String::from_utf8(content(&entries, PACKAGE_PATH).to_vec()).unwrap();
    assert!(package.contains(r#"href="text/chapitre%203%20%C3%A9.xhtml""#));
    assert!(package.contains(r#"properties="nav""#));
    assert!(package.contains(r#"properties="cover-image""#));

    let mut archive = open(builder.build());
    let stored = |archive: &mut ZipArchive<_>, name: &str| {
        archive.by_name(name).unwrap().compression() == CompressionMethod::Stored
    };
    assert!(stored(&mut archive, "OEBPS/images/figure.png"));
    assert!(stored(&mut archive, "OEBPS/audio/clip.mp3"));
    assert!(stored(&mut archive, "OEBPS/fonts/font.otf"));
    assert!(!stored(&mut archive, "OEBPS/text/chapter1.xhtml"));

    let epub2 = EpubBuilder::epub2();
    assert_archive_holds(&epub2);
    open_strictly(epub2.build()).unwrap();
    let entries = epub2.entries();
    assert_eq!(content(&entries, "OEBPS/images/cover.jpg"), jpeg_stub());
    assert!(!names(&entries).contains(&"OEBPS/nav.xhtml"));
    let package = String::from_utf8(content(&entries, PACKAGE_PATH).to_vec()).unwrap();
    assert!(package.contains(r#"<meta name="cover" content="cover"/>"#));
}

#[test]
fn epub_overrides_change_the_sample() {
    let builder = EpubBuilder::epub3()
        .mimetype(None)
        .remove("OEBPS/css/style.css")
        .entry("OEBPS/audio/clip.mp3", b"other", Method::Stored)
        .item(
            "OEBPS/extra.xhtml",
            "extra.xhtml",
            "application/xhtml+xml",
            Some("scripted"),
            b"<html/>",
        )
        .second_rendition("OEBPS2/package.opf", "<package/>")
        .encryption_xml("<encryption/>")
        .license(b"{}");
    assert_archive_holds(&builder);

    let entries = builder.entries();
    let names = names(&entries);
    assert_eq!(names[0], "META-INF/container.xml");
    assert!(!names.contains(&"OEBPS/css/style.css"));
    assert_eq!(content(&entries, "OEBPS/audio/clip.mp3"), b"other");
    assert_eq!(content(&entries, "OEBPS2/package.opf"), b"<package/>");
    assert_eq!(
        content(&entries, "META-INF/encryption.xml"),
        b"<encryption/>"
    );
    assert_eq!(content(&entries, "META-INF/license.lcpl"), b"{}");
    let container =
        String::from_utf8(content(&entries, "META-INF/container.xml").to_vec()).unwrap();
    assert!(container.contains(r#"full-path="OEBPS2/package.opf""#));
    let package = String::from_utf8(content(&entries, PACKAGE_PATH).to_vec()).unwrap();
    assert!(package.contains(r#"href="css/style.css""#));
    assert!(package.contains(r#"href="audio/clip.mp3""#));
    assert!(package.contains(r#"properties="scripted""#));

    let replaced = EpubBuilder::epub3()
        .container_xml("<container/>")
        .package_document("<package/>")
        .mimetype(Some(b"text/plain"))
        .entries();
    assert_eq!(content(&replaced, "mimetype"), b"text/plain");
    assert_eq!(
        content(&replaced, "META-INF/container.xml"),
        b"<container/>"
    );
    assert_eq!(content(&replaced, PACKAGE_PATH), b"<package/>");
}

#[test]
fn raw_zip_benign_opens() {
    let plain = "beta beta beta beta";
    let benign = RawZip {
        entries: vec![
            RawEntry::stored("a.txt", "alpha"),
            RawEntry::deflated("dir/b.txt", plain),
        ],
        ..RawZip::default()
    };
    let mut archive = open(benign.build());
    assert_eq!(archive.len(), 2);
    for (name, expected) in [("a.txt", "alpha"), ("dir/b.txt", plain)] {
        let mut file = archive.by_name(name).unwrap();
        assert_eq!(file.crc32(), crc32fast::hash(expected.as_bytes()));
        let mut read = String::new();
        file.read_to_string(&mut read).unwrap();
        assert_eq!(read, expected);
    }
    open_strictly(benign.build()).unwrap();

    // Bytes before the archive whose offsets do not count them.
    let shifted = [b"prefix".to_vec(), benign.build()].concat();
    assert!(open_strictly(shifted).is_err());

    // A `prefix` the offsets do count is refused when it hides a local header.
    let hidden = RawZip {
        entries: vec![RawEntry::stored("hidden", "x")],
        ..RawZip::default()
    };
    let (hidden, layout) = hidden.build_with_layout();
    let prefixed = RawZip {
        prefix: hidden[layout.local_headers[0].clone()].to_vec(),
        ..benign.clone()
    };
    assert!(open_strictly(prefixed.build()).is_err());

    let mut mismatched = benign.clone();
    mismatched.entries[0].local_name = Some(b"z.txt".to_vec());
    assert!(open_strictly(mismatched.build()).is_err());

    let overlapping = RawZip {
        extra_central_records: vec![(0, b"copy.txt".to_vec())],
        ..benign
    };
    assert!(open_strictly(overlapping.build()).is_err());
}

#[test]
fn chain_shape() {
    let first = certs::chain();
    let second = certs::chain();
    for certificate in [&first.root, &first.provider] {
        assert_eq!(certificate.certificate_der[0], 0x30);
        assert_eq!(certificate.private_key_pkcs8_der[0], 0x30);
        assert_eq!(certificate.private_key_pkcs1_der[0], 0x30);
        let labels = [
            (&certificate.certificate_pem, "CERTIFICATE"),
            (&certificate.private_key_pkcs8_pem, "PRIVATE KEY"),
            (&certificate.private_key_pkcs1_pem, "RSA PRIVATE KEY"),
        ];
        for (pem, label) in labels {
            assert!(pem.starts_with(&format!("-----BEGIN {label}-----")));
            assert!(pem.trim_end().ends_with(&format!("-----END {label}-----")));
        }
    }
    assert_ne!(
        first.provider.private_key_pkcs8_der,
        second.provider.private_key_pkcs8_der
    );
    let debug = format!("{first:?}");
    assert!(debug.contains("<redacted>"));
    assert!(!debug.contains("PRIVATE KEY"));

    let date = |year| {
        Date::from_calendar_date(year, Month::January, 1)
            .unwrap()
            .midnight()
            .assume_utc()
    };
    let chosen = certs::chain_with(&ChainOptions {
        provider_not_before: date(2030),
        provider_not_after: date(2031),
    });
    // RFC 5280 §4.1.2.5.1: dates before 2050 are UTCTime.
    let holds = |der: &[u8], time: &[u8]| der.windows(time.len()).any(|window| window == time);
    assert!(holds(&chosen.provider.certificate_der, b"300101000000Z"));
    assert!(holds(&chosen.provider.certificate_der, b"310101000000Z"));
    assert!(!holds(&chosen.root.certificate_der, b"300101000000Z"));

    assert!(std::ptr::eq(certs::shared_chain(), certs::shared_chain()));
    assert_eq!(certs::ec_certificate_der()[0], 0x30);
}

const EXTENDED_KEY_USAGE: ObjectIdentifier = ObjectIdentifier::new_unwrap("2.5.29.37");
const SERVER_AUTH: ObjectIdentifier = ObjectIdentifier::new_unwrap("1.3.6.1.5.5.7.3.1");

fn read_certificate(der: &[u8]) -> x509_cert::Certificate {
    x509_cert::Certificate::from_der(der).unwrap()
}

#[test]
fn extended_chains() {
    let direct = certs::extended_chain(&ExtendedChainOptions::default());
    assert!(direct.intermediate.is_none());
    let root = read_certificate(&direct.root.certificate_der);
    let provider = read_certificate(&direct.provider.certificate_der);
    assert_eq!(
        provider.tbs_certificate().issuer(),
        root.tbs_certificate().subject()
    );
    assert!(
        provider
            .tbs_certificate()
            .extensions()
            .is_none_or(|extensions| {
                extensions
                    .iter()
                    .all(|extension| extension.extn_id != EXTENDED_KEY_USAGE)
            })
    );

    let through = certs::extended_chain(&ExtendedChainOptions {
        intermediate: true,
        server_auth: true,
        ..ExtendedChainOptions::default()
    });
    let root = read_certificate(&through.root.certificate_der);
    let intermediate = read_certificate(&through.intermediate.as_ref().unwrap().certificate_der);
    let provider = read_certificate(&through.provider.certificate_der);
    assert_eq!(
        intermediate.tbs_certificate().issuer(),
        root.tbs_certificate().subject()
    );
    assert_eq!(
        provider.tbs_certificate().issuer(),
        intermediate.tbs_certificate().subject()
    );
    assert_ne!(
        intermediate.tbs_certificate().subject(),
        root.tbs_certificate().subject()
    );
    let eku = provider
        .tbs_certificate()
        .extensions()
        .unwrap()
        .iter()
        .find(|extension| extension.extn_id == EXTENDED_KEY_USAGE)
        .unwrap();
    let server_auth = SERVER_AUTH.as_bytes();
    assert!(
        eku.extn_value
            .as_bytes()
            .windows(server_auth.len())
            .any(|window| window == server_auth)
    );
}

#[test]
fn crls() {
    let chain = certs::chain();
    let next_update = OffsetDateTime::from_unix_timestamp(
        (OffsetDateTime::now_utc() + Duration::days(3)).unix_timestamp(),
    )
    .unwrap();
    let options = CrlOptions {
        next_update,
        ..CrlOptions::default()
    };
    let der = certs::crl(&chain.root, &[&chain.provider], &options);
    let list = <x509_cert::crl::CertificateList>::from_der(&der).unwrap();
    let root = read_certificate(&chain.root.certificate_der);
    assert_eq!(&list.tbs_cert_list.issuer, root.tbs_certificate().subject());
    let provider = read_certificate(&chain.provider.certificate_der);
    let revoked = list.tbs_cert_list.revoked_certificates.unwrap();
    assert_eq!(revoked.len(), 1);
    assert_eq!(
        revoked[0].serial_number.as_bytes(),
        provider.tbs_certificate().serial_number().as_bytes()
    );
    let read_next_update = list.tbs_cert_list.next_update.unwrap().to_unix_duration();
    assert_eq!(
        i64::try_from(read_next_update.as_secs()).unwrap(),
        next_update.unix_timestamp()
    );

    let empty = certs::crl(&chain.root, &[], &CrlOptions::default());
    let empty = <x509_cert::crl::CertificateList>::from_der(&empty).unwrap();
    assert!(
        empty
            .tbs_cert_list
            .revoked_certificates
            .is_none_or(|revoked| revoked.is_empty())
    );
}

#[test]
fn pdfs() {
    let load = |bytes: Vec<u8>| lopdf::Document::load_metadata_mem(&bytes).unwrap();

    let sample = load(sample_pdf(3, Some("T")));
    assert_eq!(sample.page_count, 3);
    assert_eq!(sample.title.as_deref(), Some("T"));
    assert!(!sample.encrypted);

    for locked in [password_protected_pdf(), aes256_password_protected_pdf()] {
        let locked = load(locked);
        assert!(locked.encrypted);
        assert_eq!(locked.page_count, 0);
    }
    for open in [empty_password_pdf(), aes256_empty_password_pdf()] {
        let open = load(open);
        assert!(open.encrypted);
        assert_eq!(open.page_count, 1);
    }

    for aes256 in [aes256_password_protected_pdf(), aes256_empty_password_pdf()] {
        assert!(aes256.windows(6).any(|window| window == b"/AESV3"));
    }
}

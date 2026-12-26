//! Decrypting and inspecting a protected EPUB: after our own protection, after
//! one written by hand in the shape of the observed server (OBS-8 to OBS-11)
//! with RustCrypto and `flate2`, plus hostile and inconsistent input.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use std::io::{Cursor, Read, Write};
use std::sync::LazyLock;

use aes::Aes256;
use cbc::cipher::block_padding::NoPadding;
use cbc::cipher::{BlockModeEncrypt, KeyIvInit};
use flate2::read::DeflateDecoder;
use lcp_crypto::random;
use lcp_crypto::secret::ContentKey;
use lcp_publication::epub::{
    DecryptedEpub, EntryInspection, EntryState, EpubInspection, ZipMethod, decrypt, inspect,
    protect,
};
use lcp_publication::error::{DecryptionFailure, Hostile, LimitKind, PublicationError, Unreadable};
use lcp_publication::limits::Limits;
use lcp_publication::protected::ProtectedPublication;
use lcp_test_support::epub::{EpubBuilder, Method};
use lcp_test_support::raw_zip::deflate;
use proptest::prelude::*;
use zip::write::SimpleFileOptions;
use zip::{ZipArchive, ZipWriter};

const ENCRYPTION: &str = "META-INF/encryption.xml";
const LICENSE: &str = "META-INF/license.lcpl";
const PACKAGE: &str = "OEBPS/package.opf";
const FONT: &str = "OEBPS/fonts/font.otf";
const CHAPTER1: &str = "OEBPS/text/chapter1.xhtml";
const CHAPTER2: &str = "OEBPS/text/chapter2.xhtml";
const CHAPTER3: &str = "OEBPS/text/chapitre 3 \u{e9}.xhtml";
const STYLE: &str = "OEBPS/css/style.css";
const FIGURE: &str = "OEBPS/images/figure.png";
const AUDIO: &str = "OEBPS/audio/clip.mp3";
const TITLE: &str = "lcp-test-support sample";
const AES256_CBC: &str = "http://www.w3.org/2001/04/xmlenc#aes256-cbc";
const IDPF: &str = "http://www.idpf.org/2008/embedding";
const ADOBE: &str = "http://ns.adobe.com/pdf/enc#RC";
const KEY: [u8; 32] = [0x5c; 32];

/// The entries the sample encrypts, each with whether it is deflated first.
const ENCRYPTED: [(&str, bool); 7] = [
    (FIGURE, false),
    (STYLE, true),
    (CHAPTER1, true),
    (CHAPTER2, true),
    (CHAPTER3, true),
    (FONT, true),
    (AUDIO, false),
];

fn protected(builder: &EpubBuilder) -> (ContentKey, ProtectedPublication, Vec<u8>) {
    let key = ContentKey::generate().unwrap();
    let mut output = Cursor::new(Vec::new());
    let protected = protect(
        Cursor::new(builder.build()),
        &mut output,
        &key,
        &Limits::default(),
    )
    .unwrap();
    (key, protected, output.into_inner())
}

fn decrypt_with(
    epub: &[u8],
    key: &ContentKey,
    limits: &Limits,
) -> Result<(DecryptedEpub, Vec<u8>), PublicationError> {
    let mut output = Cursor::new(Vec::new());
    let decrypted = decrypt(Cursor::new(epub), key, &mut output, limits)?;
    Ok((decrypted, output.into_inner()))
}

fn inspected(epub: &[u8]) -> EpubInspection {
    inspect(Cursor::new(epub), &Limits::default()).unwrap()
}

fn state<'a>(inspection: &'a EpubInspection, path: &str) -> &'a EntryState {
    &entry(inspection, path).state
}

fn entry<'a>(inspection: &'a EpubInspection, path: &str) -> &'a EntryInspection {
    inspection
        .entries
        .iter()
        .find(|entry| entry.path == path)
        .unwrap_or_else(|| panic!("no entry {path}"))
}

/// The name and uncompressed bytes of each entry, in central directory order.
fn files(epub: &[u8]) -> Vec<(String, Vec<u8>)> {
    common::zip_entries(epub)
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

fn file(epub: &[u8], name: &str) -> Vec<u8> {
    files(epub)
        .into_iter()
        .find(|(found, _)| found == name)
        .unwrap_or_else(|| panic!("no entry {name}"))
        .1
}

fn without(files: Vec<(String, Vec<u8>)>, name: &str) -> Vec<(String, Vec<u8>)> {
    files
        .into_iter()
        .filter(|(found, _)| found != name)
        .collect()
}

/// The length of the file `name` as `builder` writes it.
fn original_length(builder: &EpubBuilder, name: &str) -> u64 {
    let (_, bytes) = builder
        .entries()
        .into_iter()
        .find(|(found, _)| found == name)
        .unwrap();
    bytes.len() as u64
}

/// `epub` with the content of the entry `name` passed through `edit`, the
/// other entries copied as they are.
fn rewrite(epub: &[u8], name: &str, edit: impl FnOnce(Vec<u8>) -> Vec<u8>) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(epub)).unwrap();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    let mut edit = Some(edit);
    for index in 0..archive.len() {
        if archive.by_index_raw(index).unwrap().name().unwrap() != name {
            writer
                .raw_copy_file(archive.by_index_raw(index).unwrap())
                .unwrap();
            continue;
        }
        let mut entry = archive.by_index(index).unwrap();
        let options = SimpleFileOptions::default().compression_method(entry.compression());
        let mut bytes = Vec::new();
        entry.read_to_end(&mut bytes).unwrap();
        writer.start_file(name, options).unwrap();
        writer.write_all(&edit.take().unwrap()(bytes)).unwrap();
    }
    assert!(edit.is_none(), "no entry {name}");
    writer.finish().unwrap().into_inner()
}

/// `epub` with the entry `name` added at its end.
fn append(epub: &[u8], name: &str, bytes: &[u8]) -> Vec<u8> {
    let mut archive = ZipArchive::new(Cursor::new(epub)).unwrap();
    let mut writer = ZipWriter::new(Cursor::new(Vec::new()));
    for index in 0..archive.len() {
        writer
            .raw_copy_file(archive.by_index_raw(index).unwrap())
            .unwrap();
    }
    writer
        .start_file(name, SimpleFileOptions::default())
        .unwrap();
    writer.write_all(bytes).unwrap();
    writer.finish().unwrap().into_inner()
}

/// `epub` with the first `from` of its `encryption.xml` replaced by `to`.
fn edit_encryption(epub: &[u8], from: &str, to: &str) -> Vec<u8> {
    rewrite(epub, ENCRYPTION, |xml| {
        let xml = String::from_utf8(xml).unwrap();
        assert!(xml.contains(from), "{from}");
        xml.replacen(from, to, 1).into_bytes()
    })
}

/// An `encryption.xml` with one `EncryptedData` per `(algorithm, URI)`.
fn encryption_xml(data: &[(&str, &str)]) -> String {
    let data: String = data
        .iter()
        .map(|(algorithm, uri)| {
            format!(
                r#"  <e:EncryptedData>
    <e:EncryptionMethod Algorithm="{algorithm}"/>
    <e:CipherData><e:CipherReference URI="{uri}"/></e:CipherData>
  </e:EncryptedData>
"#
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"
    xmlns:e="http://www.w3.org/2001/04/xmlenc#">
{data}</encryption>"#
    )
}

#[test]
fn decrypts_our_protection() {
    let builder = EpubBuilder::epub3();
    let (key, protected, output) = protected(&builder);
    let (decrypted, bytes) = decrypt_with(&output, &key, &Limits::default()).unwrap();

    assert_eq!(decrypted.decrypted_resources, protected.encrypted_resources);
    assert_eq!(decrypted.decrypted_resources, ENCRYPTED.len());
    assert_eq!(files(&bytes), builder.entries());
    assert_eq!(
        common::zip_entries(&bytes)[0],
        ("mimetype".to_owned(), 0, b"application/epub+zip".to_vec())
    );
}

#[test]
fn decrypt_keeps_obfuscation_and_drops_licence() {
    let builder = EpubBuilder::epub3().encryption_xml(&encryption_xml(&[(IDPF, FONT)]));
    let (key, protected, output) = protected(&builder);
    let licensed = append(&output, LICENSE, b"{}");
    assert!(inspected(&licensed).has_license);
    let (decrypted, bytes) = decrypt_with(&licensed, &key, &Limits::default()).unwrap();

    assert_eq!(decrypted.decrypted_resources, protected.encrypted_resources);
    assert_eq!(
        without(files(&bytes), ENCRYPTION),
        without(builder.entries(), ENCRYPTION)
    );
    let xml = String::from_utf8(file(&bytes, ENCRYPTION)).unwrap();
    assert_eq!(xml.matches("<enc:EncryptedData>").count(), 1, "{xml}");
    assert!(xml.contains(&format!("Algorithm=\"{IDPF}\"")), "{xml}");
    assert!(xml.contains(&format!("URI=\"{FONT}\"")), "{xml}");
    assert!(!xml.contains("license.lcpl"), "{xml}");
}

/// A resource as the observed server writes it (OBS-8, OBS-10): the IV, then
/// AES-256-CBC of `plaintext` padded with N−1 arbitrary bytes and a byte N.
fn observed_resource(plaintext: &[u8]) -> Vec<u8> {
    let mut iv = [0u8; 16];
    random::fill(&mut iv).unwrap();
    let n = 16 - plaintext.len() % 16;
    assert!(n > 1, "a pad that PKCS#7 would refuse needs two bytes");
    let mut pad = vec![0u8; n];
    random::fill(&mut pad).unwrap();
    let last = u8::try_from(n).unwrap();
    pad[0] = !last;
    pad[n - 1] = last;

    let padded = [plaintext, &pad].concat();
    let ciphertext = cbc::Encryptor::<Aes256>::new_from_slices(&KEY, &iv)
        .unwrap()
        .encrypt_padded_vec::<NoPadding>(&padded);
    [iv.as_slice(), &ciphertext].concat()
}

/// An `EncryptedData` as the observed server writes it (OBS-11): every element
/// redeclares its namespace as the default, empty ones with an end tag.
fn observed_data(uri: &str, method: &str, original_length: usize) -> String {
    let enc = r#"xmlns="http://www.w3.org/2001/04/xmlenc#""#;
    let ds = r#"xmlns="http://www.w3.org/2000/09/xmldsig#""#;
    let comp = r#"xmlns="http://www.idpf.org/2016/encryption#compression""#;
    format!(
        "<EncryptedData {enc}>\
         <EncryptionMethod {enc} Algorithm=\"{AES256_CBC}\"></EncryptionMethod>\
         <KeyInfo {ds}>\
         <RetrievalMethod {ds} URI=\"license.lcpl#/encryption/content_key\" \
         Type=\"http://readium.org/2014/01/lcp#EncryptedContentKey\"></RetrievalMethod>\
         </KeyInfo>\
         <CipherData {enc}><CipherReference {enc} URI=\"{uri}\"></CipherReference></CipherData>\
         <EncryptionProperties {enc}><EncryptionProperty {enc}>\
         <Compression {comp} Method=\"{method}\" OriginalLength=\"{original_length}\"></Compression>\
         </EncryptionProperty></EncryptionProperties>\
         </EncryptedData>"
    )
}

#[test]
fn decrypts_observed_shape() {
    let sample = EpubBuilder::epub3();
    let chapter = file(&sample.build(), CHAPTER1);
    let figure = file(&sample.build(), FIGURE);
    let xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <encryption xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">{}{}</encryption>",
        observed_data(CHAPTER1, "8", chapter.len()),
        observed_data(FIGURE, "0", figure.len()),
    );
    let epub = sample
        .clone()
        .entry(
            CHAPTER1,
            observed_resource(&deflate(&chapter)),
            Method::Stored,
        )
        .entry(FIGURE, observed_resource(&figure), Method::Stored)
        .encryption_xml(&xml)
        .build();
    let deflated_encryption = common::zip_entries(&epub)
        .iter()
        .any(|(name, method, _)| name == ENCRYPTION && *method == 8);
    assert!(deflated_encryption);

    let inspection = inspected(&epub);
    assert!(inspection.lcp_protected);
    for (path, method, length) in [(CHAPTER1, "8", chapter.len()), (FIGURE, "0", figure.len())] {
        let EntryState::Encrypted(resource) = state(&inspection, path) else {
            panic!("{path} is not encrypted");
        };
        assert!(resource.lcp);
        assert_eq!(resource.algorithm.as_deref(), Some(AES256_CBC));
        assert_eq!(resource.compression_method.as_deref(), Some(method));
        assert_eq!(resource.original_length, Some(length as u64));
    }

    let key = ContentKey::from_bytes(KEY);
    let (decrypted, bytes) = decrypt_with(&epub, &key, &Limits::default()).unwrap();
    assert_eq!(decrypted.decrypted_resources, 2);
    assert_eq!(files(&bytes), sample.entries());
}

#[test]
fn decrypt_refuses() {
    // With only deflated resources left, another key fails on the pad or on
    // inflation, never by giving a result of the wrong length.
    let builder = EpubBuilder::epub3().remove(FIGURE).remove(AUDIO);
    let (key, _, output) = protected(&builder);
    let defaults = Limits::default();
    let refused = |epub: &[u8]| decrypt_with(epub, &key, &defaults).expect_err("accepted");

    let other = ContentKey::from_bytes(KEY);
    assert!(matches!(
        decrypt_with(&output, &other, &defaults),
        Err(PublicationError::Decryption {
            kind: DecryptionFailure::Padding | DecryptionFailure::Inflate,
            entry: Some(_),
        })
    ));

    let length = original_length(&builder, CHAPTER1);
    let longer = edit_encryption(
        &output,
        &format!("OriginalLength=\"{length}\""),
        &format!("OriginalLength=\"{}\"", length + 1),
    );
    assert!(matches!(
        refused(&longer),
        PublicationError::Decryption {
            kind: DecryptionFailure::LengthMismatch,
            entry: Some(_),
        }
    ));

    let style = format!("URI=\"{STYLE}\"");
    let absent = edit_encryption(&output, &style, "URI=\"OEBPS/css/absent.css\"");
    assert!(matches!(
        refused(&absent),
        PublicationError::Decryption {
            kind: DecryptionFailure::MissingEntry,
            ..
        }
    ));

    let escaping = edit_encryption(&output, &style, "URI=\"../x\"");
    assert!(matches!(
        refused(&escaping),
        PublicationError::Hostile {
            kind: Hostile::Reference,
            ..
        }
    ));

    for (from, to) in [
        ("xmlenc#aes256-cbc", "xmlenc#aes128-cbc"),
        ("Method=\"8\"", "Method=\"9\""),
        (
            "license.lcpl#/encryption/content_key",
            "other.xml#/content_key",
        ),
    ] {
        let unsupported = edit_encryption(&output, from, to);
        assert!(
            matches!(
                refused(&unsupported),
                PublicationError::Unreadable {
                    kind: Unreadable::UnsupportedEncryption,
                    entry: Some(_),
                }
            ),
            "{to}"
        );
    }

    let truncated = rewrite(&output, STYLE, |mut bytes| {
        bytes.pop();
        bytes
    });
    assert!(matches!(
        refused(&truncated),
        PublicationError::Decryption {
            kind: DecryptionFailure::Padding,
            entry: Some(_),
        }
    ));

    let twice = edit_encryption(
        &output,
        "</encryption>",
        &format!(
            "<enc:EncryptedData><enc:EncryptionMethod Algorithm=\"{IDPF}\"/>\
             <enc:CipherData><enc:CipherReference URI=\"{FONT}\"/></enc:CipherData>\
             </enc:EncryptedData></encryption>"
        ),
    );
    assert!(matches!(
        refused(&twice),
        PublicationError::Hostile {
            kind: Hostile::DuplicateEncryptedData,
            ..
        }
    ));

    let near = EpubBuilder::epub3()
        .mimetype(None)
        .entry("Mimetype", b"application/epub+zip", Method::Stored)
        .build();
    assert!(matches!(
        refused(&near),
        PublicationError::Hostile {
            kind: Hostile::AmbiguousReference,
            ..
        }
    ));
}

#[test]
fn decrypt_stays_within_limits() {
    let defaults = Limits::default();

    let zeros = vec![0u8; 4 << 20];
    let builder = EpubBuilder::epub3().entry(CHAPTER1, &zeros, Method::Stored);
    let key = ContentKey::generate().unwrap();
    let mut output = Cursor::new(Vec::new());
    let loose = Limits {
        max_ratio: 2_000,
        ..defaults
    };
    protect(Cursor::new(builder.build()), &mut output, &key, &loose).unwrap();
    let output = output.into_inner();
    let limits = Limits {
        max_ratio: 10,
        ..defaults
    };
    assert!(matches!(
        decrypt_with(&output, &key, &limits),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::Ratio
        })
    ));

    let zeros = vec![0u8; 1 << 20];
    let builder = [CHAPTER1, CHAPTER2, STYLE]
        .into_iter()
        .fold(EpubBuilder::epub3(), |builder, path| {
            builder.entry(path, &zeros, Method::Stored)
        });
    let (key, _, output) = protected(&builder);
    let total = |max_total_bytes| Limits {
        max_total_bytes,
        ..defaults
    };
    assert!(matches!(
        decrypt_with(&output, &key, &total(2 << 20)),
        Err(PublicationError::LimitExceeded {
            kind: LimitKind::TotalBytes
        })
    ));
    decrypt_with(&output, &key, &total(4 << 20)).unwrap();
}

#[test]
fn refuses_what_it_cannot_reproduce() {
    let builder = EpubBuilder::epub3();
    let (key, _, output) = protected(&builder);
    let defaults = Limits::default();
    #[track_caller]
    fn assert_unsupported(epub: &[u8], key: &ContentKey) {
        assert!(matches!(
            decrypt_with(epub, key, &Limits::default()),
            Err(PublicationError::Unreadable {
                kind: Unreadable::UnsupportedEncryption,
                entry: Some(_),
            })
        ));
    }

    let style = format!("URI=\"{STYLE}\"");
    for name in ["mimetype", ENCRYPTION, LICENSE] {
        let named = edit_encryption(&output, &style, &format!("URI=\"{name}\""));
        assert_unsupported(&named, &key);
        assert_unsupported(&append(&named, LICENSE, b"{}"), &key);
    }
    for child in ["<enc:EncryptedKey/>", "<ds:Signature/>", "<EncryptedData/>"] {
        let other = edit_encryption(&output, "</encryption>", &format!("{child}</encryption>"));
        assert_unsupported(&other, &key);
        assert!(inspect(Cursor::new(&other), &defaults).is_ok());
    }

    let length = original_length(&builder, CHAPTER1);
    for invalid in ["", "-1", "12 ", "1.5", "99999999999999999999"] {
        let unparsable = edit_encryption(
            &output,
            &format!("OriginalLength=\"{length}\""),
            &format!("OriginalLength=\"{invalid}\""),
        );
        assert_unsupported(&unparsable, &key);
        let inspection = inspected(&unparsable);
        assert_eq!(inspection.invalid_original_lengths, 1, "{invalid:?}");
        let invalid_entries = inspection
            .entries
            .iter()
            .filter(|entry| {
                matches!(
                    &entry.state,
                    EntryState::Encrypted(resource) if resource.original_length.is_none()
                )
            })
            .count();
        assert_eq!(invalid_entries, 1, "{invalid:?}");
    }
}

#[test]
fn inspects_protected() {
    let builder = EpubBuilder::epub3();
    let (_, _, output) = protected(&builder);
    let inspection = inspected(&output);

    assert!(inspection.lcp_protected);
    assert!(!inspection.has_license);
    assert_eq!(inspection.title.as_deref(), Some(TITLE));
    assert_eq!(inspection.renditions, [PACKAGE]);
    assert_eq!(inspection.remote_resources, 0);
    assert_eq!(inspection.invalid_original_lengths, 0);
    assert_eq!(inspection.unmatched_encrypted_data, 0);

    let written = common::zip_entries(&output);
    assert_eq!(inspection.entries.len(), written.len());
    for (index, (entry, (name, method, raw))) in inspection.entries.iter().zip(&written).enumerate()
    {
        assert_eq!(entry.index, index);
        assert_eq!(&entry.path, name);
        let zip_method = if *method == 8 {
            ZipMethod::Deflated
        } else {
            ZipMethod::Stored
        };
        assert_eq!(entry.zip_method, zip_method, "{name}");
        assert_eq!(entry.compressed_size, raw.len() as u64, "{name}");

        let Some((_, deflated)) = ENCRYPTED.iter().find(|(path, _)| path == name) else {
            assert_eq!(entry.state, EntryState::Clear, "{name}");
            continue;
        };
        let EntryState::Encrypted(resource) = &entry.state else {
            panic!("{name} is not encrypted");
        };
        assert!(resource.lcp, "{name}");
        assert_eq!(resource.algorithm.as_deref(), Some(AES256_CBC), "{name}");
        assert_eq!(
            resource.compression_method.as_deref(),
            Some(if *deflated { "8" } else { "0" }),
            "{name}"
        );
        assert_eq!(
            resource.original_length,
            Some(original_length(&builder, name)),
            "{name}"
        );
        assert_eq!(entry.size, entry.compressed_size, "{name}");
    }
    assert_eq!(inspection.entries[0].path, "mimetype");
}

#[test]
fn inspects_unprotected_and_foreign() {
    let builder = EpubBuilder::epub3().entry("OEBPS/dir/", b"", Method::Stored);
    let inspection = inspected(&builder.build());
    assert!(!inspection.lcp_protected);
    assert!(!inspection.has_license);
    assert_eq!(inspection.entries.len(), builder.entries().len());
    for entry in &inspection.entries {
        let expected = if entry.path == "OEBPS/dir/" {
            EntryState::Directory
        } else {
            EntryState::Clear
        };
        assert_eq!(entry.state, expected, "{}", entry.path);
    }

    for algorithm in [IDPF, ADOBE] {
        let epub = EpubBuilder::epub3()
            .encryption_xml(&encryption_xml(&[(algorithm, FONT)]))
            .build();
        let inspection = inspected(&epub);
        assert!(!inspection.lcp_protected);
        assert_eq!(
            state(&inspection, FONT),
            &EntryState::Obfuscated {
                algorithm: algorithm.to_owned()
            }
        );
    }

    let unknown = "urn:example:unknown-algorithm";
    let epub = EpubBuilder::epub3()
        .encryption_xml(&encryption_xml(&[(unknown, CHAPTER1)]))
        .build();
    let inspection = inspected(&epub);
    assert!(!inspection.lcp_protected);
    let EntryState::Encrypted(resource) = state(&inspection, CHAPTER1) else {
        panic!("not encrypted");
    };
    assert!(!resource.lcp);
    assert_eq!(resource.algorithm.as_deref(), Some(unknown));
    assert_eq!(resource.compression_method, None);
    assert_eq!(resource.original_length, None);

    let epub = EpubBuilder::epub3()
        .encryption_xml(&encryption_xml(&[
            (IDPF, FONT),
            (IDPF, "OEBPS/fonts/absent.otf"),
            (unknown, "OEBPS/absent.xhtml"),
        ]))
        .build();
    let inspection = inspected(&epub);
    assert_eq!(inspection.unmatched_encrypted_data, 2);
    assert_eq!(
        inspection.entries.len(),
        EpubBuilder::epub3().entries().len() + 1
    );

    let epub = EpubBuilder::epub3()
        .encryption_xml(&encryption_xml(&[(IDPF, FONT), (unknown, FONT)]))
        .build();
    assert!(matches!(
        inspect(Cursor::new(epub), &Limits::default()),
        Err(PublicationError::Hostile {
            kind: Hostile::DuplicateEncryptedData,
            entry: Some(_),
        })
    ));

    let epub = EpubBuilder::epub3()
        .item(
            AUDIO,
            "https://example.org/clip.mp3",
            "audio/mpeg",
            None,
            b"ID3",
        )
        .license(b"{}")
        .build();
    let inspection = inspected(&epub);
    assert_eq!(inspection.remote_resources, 1);
    assert!(inspection.has_license);
}

static SAMPLE: LazyLock<Vec<u8>> = LazyLock::new(|| {
    let mut output = Cursor::new(Vec::new());
    protect(
        Cursor::new(EpubBuilder::epub3().build()),
        &mut output,
        &ContentKey::from_bytes(KEY),
        &Limits::default(),
    )
    .unwrap();
    output.into_inner()
});

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn never_panics(
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..=16)
    ) {
        let mut epub = SAMPLE.clone();
        for (at, byte) in &changes {
            let at = at.index(epub.len());
            epub[at] = *byte;
        }
        let _ = inspect(Cursor::new(&epub), &Limits::default());
        let _ = decrypt_with(&epub, &ContentKey::from_bytes(KEY), &Limits::default());
    }
}

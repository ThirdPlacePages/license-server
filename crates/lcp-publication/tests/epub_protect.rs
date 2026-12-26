//! Protecting an EPUB: the output read with the `zip` and `quick-xml` crates and
//! decrypted with RustCrypto and `flate2`, not with our own code, plus
//! refusals through the public function and mutated input.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use std::io::{Cursor, Read};

use flate2::read::DeflateDecoder;
use lcp_crypto::secret::ContentKey;
use lcp_publication::epub::{decrypt, protect};
use lcp_publication::error::{Hostile, LimitKind, Protection, PublicationError};
use lcp_publication::limits::Limits;
use lcp_publication::protected::{ProtectedPublication, PublicationFormat};
use lcp_test_support::epub::{EpubBuilder, Method};
use lcp_test_support::raw_zip::{RawEntry, RawZip};
use proptest::prelude::*;
use quick_xml::events::{BytesStart, Event};
use quick_xml::{Reader, XmlVersion};
use zip::ZipArchive;
use zip::read::{ArchiveOffset, Config};

const ENCRYPTION: &str = "META-INF/encryption.xml";
const AES256_CBC: &str = "http://www.w3.org/2001/04/xmlenc#aes256-cbc";
const IDPF: &str = "http://www.idpf.org/2008/embedding";
const ADOBE: &str = "http://ns.adobe.com/pdf/enc#RC";
const RETRIEVAL_URI: &str = "license.lcpl#/encryption/content_key";
const RETRIEVAL_TYPE: &str = "http://readium.org/2014/01/lcp#EncryptedContentKey";
const COMPRESSION_NS: &str = "http://www.idpf.org/2016/encryption#compression";

/// The entries the sample keeps clear, `mimetype` left out.
const CLEAR: [&str; 7] = [
    "META-INF/container.xml",
    "OEBPS/package.opf",
    "OEBPS/nav.xhtml",
    "OEBPS/toc.ncx",
    "OEBPS/images/cover.png",
    "OEBPS/text/empty.xhtml",
    "META-INF/com.apple.ibooks.display-options.xml",
];

/// The entries the sample encrypts, in its order, each with its
/// `CipherReference` and `Compression` `Method`.
const ENCRYPTED: [(&str, &str, &str); 7] = [
    ("OEBPS/images/figure.png", "OEBPS/images/figure.png", "0"),
    ("OEBPS/css/style.css", "OEBPS/css/style.css", "8"),
    (
        "OEBPS/text/chapter1.xhtml",
        "OEBPS/text/chapter1.xhtml",
        "8",
    ),
    (
        "OEBPS/text/chapter2.xhtml",
        "OEBPS/text/chapter2.xhtml",
        "8",
    ),
    (
        "OEBPS/text/chapitre 3 \u{e9}.xhtml",
        "OEBPS/text/chapitre%203%20%C3%A9.xhtml",
        "8",
    ),
    ("OEBPS/fonts/font.otf", "OEBPS/fonts/font.otf", "8"),
    ("OEBPS/audio/clip.mp3", "OEBPS/audio/clip.mp3", "0"),
];

/// Name, ZIP method and data as stored.
type Entry = (String, u16, Vec<u8>);

/// An element of an XML document: its depth, qualified name and attributes.
#[derive(Debug, PartialEq, Eq)]
struct Element {
    depth: usize,
    name: String,
    attributes: Vec<(String, String)>,
}

fn element(depth: usize, name: &str, attributes: &[(&str, &str)]) -> Element {
    Element {
        depth,
        name: name.to_owned(),
        attributes: attributes
            .iter()
            .map(|(key, value)| ((*key).to_owned(), (*value).to_owned()))
            .collect(),
    }
}

fn read_element(depth: usize, start: &BytesStart<'_>) -> Element {
    Element {
        depth,
        name: start.name().as_ref().to_owned(),
        attributes: start
            .attributes()
            .map(|attribute| {
                let attribute = attribute.unwrap();
                let value = attribute.normalized_value(XmlVersion::Implicit1_0).unwrap();
                (attribute.key.as_ref().to_owned(), value.into_owned())
            })
            .collect(),
    }
}

/// The `EncryptedData` elements of an `encryption.xml`, each with its
/// descendants, after checking its declaration and root.
fn encrypted_data(xml: &str) -> Vec<Vec<Element>> {
    assert!(xml.starts_with(r#"<?xml version="1.0" encoding="UTF-8"?>"#));
    let mut reader = Reader::from_str(xml);
    let mut depth = 0;
    let mut elements = Vec::new();
    loop {
        match reader.read_event().unwrap() {
            Event::Start(start) => {
                elements.push(read_element(depth, &start));
                depth += 1;
            }
            Event::Empty(start) => elements.push(read_element(depth, &start)),
            Event::End(_) => depth -= 1,
            Event::Eof => break,
            _ => {}
        }
    }
    assert_eq!(depth, 0);

    let mut elements = elements.into_iter();
    assert_eq!(
        elements.next().unwrap(),
        element(
            0,
            "encryption",
            &[
                ("xmlns", "urn:oasis:names:tc:opendocument:xmlns:container"),
                ("xmlns:enc", "http://www.w3.org/2001/04/xmlenc#"),
                ("xmlns:ds", "http://www.w3.org/2000/09/xmldsig#"),
            ]
        )
    );
    let mut data: Vec<Vec<Element>> = Vec::new();
    for element in elements {
        if element.depth == 1 {
            data.push(Vec::new());
        }
        data.last_mut().unwrap().push(element);
    }
    data
}

/// The `EncryptedData` of an LCP resource (LCP §2.2; publication analysis,
/// `META-INF/encryption.xml`).
fn lcp_data(uri: &str, method: &str, original_length: usize) -> Vec<Element> {
    let length = original_length.to_string();
    vec![
        element(1, "enc:EncryptedData", &[]),
        element(2, "enc:EncryptionMethod", &[("Algorithm", AES256_CBC)]),
        element(2, "ds:KeyInfo", &[]),
        element(
            3,
            "ds:RetrievalMethod",
            &[("URI", RETRIEVAL_URI), ("Type", RETRIEVAL_TYPE)],
        ),
        element(2, "enc:CipherData", &[]),
        element(3, "enc:CipherReference", &[("URI", uri)]),
        element(2, "enc:EncryptionProperties", &[]),
        element(
            3,
            "enc:EncryptionProperty",
            &[("xmlns:comp", COMPRESSION_NS)],
        ),
        element(
            4,
            "comp:Compression",
            &[("Method", method), ("OriginalLength", &length)],
        ),
    ]
}

/// The `EncryptedData` of a font that stays obfuscated.
fn obfuscation_data(algorithm: &str, uri: &str) -> Vec<Element> {
    vec![
        element(1, "enc:EncryptedData", &[]),
        element(2, "enc:EncryptionMethod", &[("Algorithm", algorithm)]),
        element(2, "enc:CipherData", &[]),
        element(3, "enc:CipherReference", &[("URI", uri)]),
    ]
}

fn protect_with(
    epub: &[u8],
    key: &ContentKey,
    limits: &Limits,
) -> Result<(ProtectedPublication, Vec<u8>), PublicationError> {
    let mut output = Cursor::new(Vec::new());
    let protected = protect(Cursor::new(epub), &mut output, key, limits)?;
    Ok((protected, output.into_inner()))
}

fn protected(builder: &EpubBuilder) -> (ContentKey, ProtectedPublication, Vec<u8>, Vec<u8>) {
    let key = ContentKey::generate().unwrap();
    let input = builder.build();
    let (protected, output) = protect_with(&input, &key, &Limits::default()).unwrap();
    (key, protected, input, output)
}

fn find<'a>(entries: &'a [Entry], name: &str) -> &'a Entry {
    entries
        .iter()
        .find(|(found, ..)| found == name)
        .unwrap_or_else(|| panic!("no entry {name}"))
}

fn inflate(bytes: &[u8]) -> Vec<u8> {
    let mut inflated = Vec::new();
    DeflateDecoder::new(bytes)
        .read_to_end(&mut inflated)
        .unwrap();
    inflated
}

/// The uncompressed bytes of an entry.
fn content((_, method, raw): &Entry) -> Vec<u8> {
    if *method == 8 {
        inflate(raw)
    } else {
        raw.clone()
    }
}

/// The original bytes of an encrypted entry, `method` being that of its
/// `Compression` element.
fn decrypted((name, zip_method, raw): &Entry, key: &ContentKey, method: &str) -> Vec<u8> {
    assert_eq!(*zip_method, 0, "{name} is stored");
    let plain = common::cbc_decrypt(key.expose_secret(), raw);
    if method == "8" {
        inflate(&plain)
    } else {
        plain
    }
}

fn encryption_of(entries: &[Entry]) -> Vec<Vec<Element>> {
    let xml = String::from_utf8(content(find(entries, ENCRYPTION))).unwrap();
    encrypted_data(&xml)
}

/// The entry `name` is in both archives with the same method and bytes.
fn assert_unchanged(input: &[Entry], output: &[Entry], name: &str) {
    let (before, after) = (find(input, name), find(output, name));
    assert_eq!(after.1, before.1, "{name} keeps its method");
    assert_eq!(content(after), content(before), "{name}");
}

#[test]
fn protects_sample() {
    let (key, protected, input, output) = protected(&EpubBuilder::epub3());
    assert_eq!(protected.format, PublicationFormat::Epub);
    assert_eq!(protected.title.as_deref(), Some("lcp-test-support sample"));
    assert_eq!(protected.number_of_pages, None);
    assert_eq!(protected.encrypted_resources, ENCRYPTED.len());
    assert_eq!(protected.clear_resources, CLEAR.len());
    assert_eq!(protected.unlisted_clear_resources, 0);

    assert_eq!(&output[..4], b"PK\x03\x04");
    assert_eq!(&output[28..30], [0, 0], "mimetype has no extra field");
    assert_eq!(&output[30..38], b"mimetype");

    let before = common::zip_entries(&input);
    let after = common::zip_entries(&output);
    assert_eq!(
        after[0],
        ("mimetype".to_owned(), 0, b"application/epub+zip".to_vec())
    );
    let names = |entries: &[Entry]| -> Vec<String> {
        entries.iter().map(|(name, ..)| name.clone()).collect()
    };
    let mut expected = names(&before);
    expected.push(ENCRYPTION.to_owned());
    assert_eq!(names(&after), expected);
    assert_eq!(after.last().unwrap().1, 8, "encryption.xml is deflated");
    assert_eq!(before.len(), 1 + CLEAR.len() + ENCRYPTED.len());

    for name in CLEAR {
        assert_unchanged(&before, &after, name);
    }

    let mut data = Vec::new();
    for (name, uri, method) in ENCRYPTED {
        let original = content(find(&before, name));
        assert_eq!(
            decrypted(find(&after, name), &key, method),
            original,
            "{name}"
        );
        data.push(lcp_data(uri, method, original.len()));
    }
    assert_eq!(encryption_of(&after), data);

    let chapters = ["OEBPS/text/chapter1.xhtml", "OEBPS/text/chapter2.xhtml"];
    let [first, second] = chapters.map(|name| content(find(&before, name)));
    assert_eq!(first, second);
    let [first, second] = chapters.map(|name| find(&after, name).2.clone());
    assert_ne!(first[..16], second[..16], "a fresh IV each time");
    assert_ne!(first, second);
}

#[test]
fn protected_zip_is_clean() {
    let builder = EpubBuilder::epub3().entry("OEBPS/dir/", b"", Method::Stored);
    let (_, _, _, output) = protected(&builder);

    let config = Config {
        archive_offset: ArchiveOffset::Known(0),
    };
    let mut archive = ZipArchive::with_config(config, Cursor::new(&output)).unwrap();
    archive.validate_header_consistency().unwrap();

    let mut non_ascii = 0;
    let mut directories = 0;
    for index in 0..archive.len() {
        let entry = archive.by_index_raw(index).unwrap();
        let local = usize::try_from(entry.header_start()).unwrap();
        let local_flags = u16::from_le_bytes([output[local + 6], output[local + 7]]);
        for flags in [entry.flags().as_u16(), local_flags] {
            assert_eq!(flags & (1 << 3), 0, "no data descriptor");
            if !entry.name_raw().is_ascii() {
                assert_ne!(flags & (1 << 11), 0, "the name is marked as UTF-8");
            }
        }
        non_ascii += usize::from(!entry.name_raw().is_ascii());
        directories += usize::from(entry.name_raw() == b"OEBPS/dir/");
    }
    assert_eq!(non_ascii, 1);
    assert_eq!(directories, 1);
}

/// An input `encryption.xml` with one obfuscation entry, holding more than the
/// output keeps.
fn obfuscation_xml(algorithm: &str, uri: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"
    xmlns:e="http://www.w3.org/2001/04/xmlenc#">
  <e:EncryptedData Id="font">
    <e:EncryptionMethod Algorithm="{algorithm}"/>
    <e:CipherData><e:CipherReference URI="{uri}"/></e:CipherData>
    <e:EncryptionProperties>
      <e:EncryptionProperty xmlns:c="http://www.idpf.org/2016/encryption#compression">
        <c:Compression Method="8" OriginalLength="not a number"/>
      </e:EncryptionProperty>
    </e:EncryptionProperties>
  </e:EncryptedData>
</encryption>"#
    )
}

#[test]
fn keeps_obfuscated_font() {
    let spaced = EpubBuilder::epub3().item(
        "OEBPS/fonts/my font.otf",
        "fonts/my%20font.otf",
        "application/vnd.ms-opentype",
        None,
        b"OTTO obfuscated",
    );
    let cases = [
        (
            EpubBuilder::epub3(),
            IDPF,
            "OEBPS/fonts/font.otf",
            "OEBPS/fonts/font.otf",
        ),
        (
            spaced,
            ADOBE,
            "OEBPS/fonts/my font.otf",
            "OEBPS/fonts/my%20font.otf",
        ),
    ];
    for (builder, algorithm, font, uri) in cases {
        let builder = builder.encryption_xml(&obfuscation_xml(algorithm, uri));
        let (_, protected, input, output) = protected(&builder);
        let before = common::zip_entries(&input);
        let after = common::zip_entries(&output);

        assert_unchanged(&before, &after, font);
        let data = encryption_of(&after);
        assert_eq!(data[0], obfuscation_data(algorithm, uri));
        assert_eq!(data.len(), 1 + protected.encrypted_resources);
        let references_font = |data: &&Vec<Element>| {
            data.iter()
                .any(|e| e.name == "enc:CipherReference" && e.attributes[0].1 == uri)
        };
        assert_eq!(data.iter().filter(references_font).count(), 1, "{font}");
        assert_eq!(protected.clear_resources, CLEAR.len() + 1);
        assert_eq!(protected.unlisted_clear_resources, 0);
    }
}

#[test]
fn escapes_names_in_encryption_xml() {
    let name = "OEBPS/text/a&b's+(c,d).xhtml";
    let builder = EpubBuilder::epub3().item(
        name,
        "text/a&b's+(c,d).xhtml",
        "application/xhtml+xml",
        None,
        b"<html/>",
    );
    let (key, _, _, output) = protected(&builder);
    let after = common::zip_entries(&output);
    let data = encryption_of(&after);
    assert!(data.contains(&lcp_data(name, "8", 7)));
    assert_eq!(decrypted(find(&after, name), &key, "8"), b"<html/>");
}

#[test]
fn counts_unlisted() {
    let builder = EpubBuilder::epub3().entry("OEBPS/extra.txt", b"extra", Method::Deflated);
    let (_, protected, input, output) = protected(&builder);
    assert_eq!(protected.unlisted_clear_resources, 1);
    assert_eq!(protected.clear_resources, CLEAR.len() + 1);
    assert_unchanged(
        &common::zip_entries(&input),
        &common::zip_entries(&output),
        "OEBPS/extra.txt",
    );
}

#[test]
fn epub2_cover_clear() {
    let (_, protected, input, output) = protected(&EpubBuilder::epub2());
    let after = common::zip_entries(&output);
    assert_unchanged(
        &common::zip_entries(&input),
        &after,
        "OEBPS/images/cover.jpg",
    );
    let data = encryption_of(&after);
    assert_eq!(data.len(), protected.encrypted_resources);
    assert_eq!(protected.encrypted_resources, 2);
    assert!(
        data.iter()
            .flatten()
            .flat_map(|e| &e.attributes)
            .all(|(_, value)| !value.contains("cover"))
    );
}

#[test]
fn refuses_through_protect() {
    let key = ContentKey::generate().unwrap();
    let refused = |epub: &[u8], limits: &Limits| match protect_with(epub, &key, limits) {
        Ok(_) => panic!("accepted"),
        Err(error) => error,
    };
    let defaults = Limits::default();

    let licensed = EpubBuilder::epub3().license(b"{}").build();
    assert!(matches!(
        refused(&licensed, &defaults),
        PublicationError::AlreadyProtected {
            kind: Protection::License
        }
    ));

    let traversal = RawZip {
        entries: vec![
            RawEntry::stored("mimetype", "application/epub+zip"),
            RawEntry::stored("../evil", "x"),
        ],
        ..RawZip::default()
    };
    assert!(matches!(
        refused(&traversal.build(), &defaults),
        PublicationError::Hostile {
            kind: Hostile::EntryName,
            ..
        }
    ));

    let nav_and_cover = EpubBuilder::epub3()
        .package_document(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0">
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="cover" href="images/cover.png" media-type="image/png" properties="cover-image"/>
  </manifest>
</package>"#,
        )
        .build();
    assert!(matches!(
        refused(&nav_and_cover, &defaults),
        PublicationError::NothingToEncrypt
    ));

    let sample = EpubBuilder::epub3().build();
    let limit = sample.len() as u64 - 1;
    let limits = Limits {
        max_input_bytes: limit,
        ..defaults
    };
    assert!(matches!(
        refused(&sample, &limits),
        PublicationError::InputTooLarge { limit: found } if found == limit
    ));
}

#[test]
fn refuses_near_names_of_written_entries() {
    let key = ContentKey::generate().unwrap();
    let cases = [
        (
            EpubBuilder::epub3().mimetype(None).entry(
                "Mimetype",
                b"application/epub+zip",
                Method::Stored,
            ),
            "Mimetype",
        ),
        (
            EpubBuilder::epub3().entry("META-INF/Encryption.xml", b"x", Method::Deflated),
            "META-INF/Encryption.xml",
        ),
        (
            EpubBuilder::epub3().entry("META-INF/License.lcpl", b"x", Method::Deflated),
            "META-INF/License.lcpl",
        ),
        (
            EpubBuilder::epub3().entry("meta-inf/LICENSE.LCPL", b"x", Method::Stored),
            "meta-inf/LICENSE.LCPL",
        ),
    ];
    for (builder, name) in cases {
        let input = builder.build();
        let index = common::zip_entries(&input)
            .iter()
            .position(|(found, ..)| found == name)
            .unwrap();
        match protect_with(&input, &key, &Limits::default()) {
            Err(PublicationError::Hostile {
                kind: Hostile::AmbiguousReference,
                entry,
            }) => assert_eq!(entry, Some(index), "{name}"),
            other => panic!("{name}: {:?}", other.map(|_| ())),
        }
    }
}

#[track_caller]
fn assert_limit(input: &[u8], limits: &Limits, expected: LimitKind) {
    let key = ContentKey::from_bytes([7; 32]);
    match protect_with(input, &key, limits) {
        Err(PublicationError::LimitExceeded { kind }) => assert_eq!(kind, expected),
        other => panic!("{:?}", other.map(|_| ())),
    }
}

#[track_caller]
fn assert_round_trip(input: &[u8], limits: &Limits) {
    let key = ContentKey::from_bytes([7; 32]);
    let (_, output) = protect_with(input, &key, limits).unwrap();
    let mut decrypted = Cursor::new(Vec::new());
    decrypt(Cursor::new(output), &key, &mut decrypted, limits).unwrap();
}

#[test]
fn refuses_a_ratio_that_decryption_would_refuse() {
    let chapter = "OEBPS/text/chapter1.xhtml";
    let zeros = vec![0u8; 4 << 20];
    let input = EpubBuilder::epub3()
        .entry(chapter, &zeros, Method::Stored)
        .build();
    let defaults = Limits::default();
    assert_limit(&input, &defaults, LimitKind::Ratio);
    let loose = Limits {
        max_ratio: 2_000,
        ..defaults
    };
    assert_round_trip(&input, &loose);

    let mut mostly_zeros = zeros.clone();
    mostly_zeros.resize(16 << 20, 0);
    mostly_zeros.extend(pseudo_random(1 << 20));
    let input = EpubBuilder::epub3()
        .entry(chapter, &mostly_zeros, Method::Stored)
        .build();
    assert_round_trip(&input, &defaults);

    let input = EpubBuilder::epub3()
        .entry(chapter, &zeros[..1 << 20], Method::Stored)
        .build();
    assert_round_trip(&input, &defaults);
}

#[test]
fn refuses_an_encryption_xml_that_decryption_would_refuse() {
    let input = EpubBuilder::epub3().build();
    let defaults = Limits::default();
    let bytes = |max_document_bytes| Limits {
        max_document_bytes,
        ..defaults
    };
    assert_limit(&input, &bytes(3_000), LimitKind::DocumentBytes);
    assert_round_trip(&input, &bytes(8_000));
    let nodes = |max_xml_nodes| Limits {
        max_xml_nodes,
        ..defaults
    };
    assert_limit(&input, &nodes(63), LimitKind::XmlNodes);
    assert_round_trip(&input, &nodes(64));
}

#[test]
fn refuses_more_entries_than_decryption_would_accept() {
    let entries = |max_entries| Limits {
        max_entries,
        ..Limits::default()
    };
    for builder in [EpubBuilder::epub3(), EpubBuilder::epub3().mimetype(None)] {
        let input = builder.build();
        let written = if builder.entries()[0].0 == "mimetype" {
            builder.entries().len() + 1
        } else {
            builder.entries().len() + 2
        };
        assert_limit(&input, &entries(written - 1), LimitKind::Entries);
        assert_round_trip(&input, &entries(written));
    }
}

#[test]
fn writes_an_exact_mimetype() {
    let builder = EpubBuilder::epub3().mimetype(Some(b"application/epub+zip\r\n"));
    let (_, _, _, output) = protected(&builder);
    assert_eq!(
        common::zip_entries(&output)[0],
        ("mimetype".to_owned(), 0, b"application/epub+zip".to_vec())
    );
}

/// `length` bytes from a xorshift64 generator.
fn pseudo_random(length: usize) -> Vec<u8> {
    let mut state = 0x2545_F491_4F6C_DD1D_u64;
    let mut bytes = Vec::with_capacity(length + 8);
    while bytes.len() < length {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        bytes.extend_from_slice(&state.to_le_bytes());
    }
    bytes.truncate(length);
    bytes
}

#[test]
fn streams_large_resource() {
    let audio = "OEBPS/audio/clip.mp3";
    let large = pseudo_random(24 << 20);
    let builder = EpubBuilder::epub3().entry(audio, &large, Method::Stored);
    let (key, _, _, output) = protected(&builder);
    let after = common::zip_entries(&output);
    assert!(encryption_of(&after).contains(&lcp_data(audio, "0", large.len())));
    assert!(decrypted(find(&after, audio), &key, "0") == large);
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(64))]

    #[test]
    fn never_panics(
        changes in prop::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..=16)
    ) {
        let key = ContentKey::from_bytes([7; 32]);
        let mut epub = EpubBuilder::epub3().build();
        for (at, byte) in &changes {
            let at = at.index(epub.len());
            epub[at] = *byte;
        }
        let _ = protect_with(&epub, &key, &Limits::default());
    }
}

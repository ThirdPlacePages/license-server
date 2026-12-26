use std::io::Cursor;

use lcp_test_support::epub::{EpubBuilder, PACKAGE_PATH};

use super::*;
use crate::epub::media::LCP_RETRIEVAL_TYPE;
use crate::epub::media::LCP_RETRIEVAL_URI;

type Archive = SafeArchive<Cursor<Vec<u8>>>;

const CONTAINER: &str = "META-INF/container.xml";
const ENCRYPTION: &str = "META-INF/encryption.xml";
const XHTML: &str = "application/xhtml+xml";

fn open(builder: &EpubBuilder) -> Archive {
    SafeArchive::open(Cursor::new(builder.build()), &Limits::default()).unwrap()
}

fn read(builder: &EpubBuilder) -> (Archive, Result<EpubStructure, PublicationError>) {
    let mut archive = open(builder);
    let structure = read_structure(&mut archive, &Limits::default());
    (archive, structure)
}

fn index(archive: &Archive, name: &str) -> usize {
    archive.find(name).unwrap_or_else(|| panic!("{name}")).index
}

#[track_caller]
fn assert_error(result: Result<EpubStructure, PublicationError>, expected: &PublicationError) {
    match result {
        Ok(structure) => panic!("accepted as {structure:?}, expected {expected:?}"),
        Err(error) => assert_eq!(format!("{error:?}"), format!("{expected:?}")),
    }
}

fn container_with(rootfile: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    {rootfile}
  </rootfiles>
</container>"#
    )
}

fn encryption_with(data: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"
    xmlns:enc="http://www.w3.org/2001/04/xmlenc#"
    xmlns:ds="http://www.w3.org/2000/09/xmldsig#">
{data}
</encryption>"#
    )
}

/// LCP 1.0 §2.2, Example 1, with the `CipherReference` and `OriginalLength`
/// given.
fn lcp_example(uri: &str, original_length: &str) -> String {
    encryption_with(&format!(
        r#"    <enc:EncryptedData Id="ED1">
        <enc:EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes256-cbc"/>
        <ds:KeyInfo>
            <ds:RetrievalMethod URI="license.lcpl#/encryption/content_key"
                Type="http://readium.org/2014/01/lcp#EncryptedContentKey"/>
        </ds:KeyInfo>
        <enc:CipherData>
            <enc:CipherReference URI="{uri}"/>
        </enc:CipherData>
        <enc:EncryptionProperties>
          <enc:EncryptionProperty xmlns:ns="http://www.idpf.org/2016/encryption#compression">
              <ns:Compression Method="0" OriginalLength="{original_length}"/>
          </enc:EncryptionProperty>
      </enc:EncryptionProperties>
    </enc:EncryptedData>"#
    ))
}

fn hostile_at(kind: Hostile, entry: usize) -> PublicationError {
    PublicationError::Hostile {
        kind,
        entry: Some(entry),
    }
}

fn unreadable_at(kind: Unreadable, entry: Option<usize>) -> PublicationError {
    PublicationError::Unreadable { kind, entry }
}

#[test]
fn reads_sample() {
    let (archive, structure) = read(&EpubBuilder::epub3());
    let structure = structure.unwrap();
    assert_eq!(structure.mimetype_entry, Some(index(&archive, "mimetype")));
    assert!(structure.encryption.is_none());
    assert_eq!(structure.license_entry, None);
    assert_eq!(structure.renditions.len(), 1);

    let rendition = &structure.renditions[0];
    assert_eq!(rendition.package_path, PACKAGE_PATH);
    assert_eq!(rendition.package_entry, index(&archive, PACKAGE_PATH));
    assert_eq!(rendition.title.as_deref(), Some("lcp-test-support sample"));
    assert!(rendition.cover_ids.is_empty());

    let expected = [
        ("nav", "OEBPS/nav.xhtml", XHTML, &["nav"][..]),
        ("ncx", "OEBPS/toc.ncx", "application/x-dtbncx+xml", &[]),
        (
            "cover",
            "OEBPS/images/cover.png",
            "image/png",
            &["cover-image"],
        ),
        ("figure", "OEBPS/images/figure.png", "image/png", &[]),
        ("css", "OEBPS/css/style.css", "text/css", &[]),
        ("chapter1", "OEBPS/text/chapter1.xhtml", XHTML, &[]),
        ("chapter2", "OEBPS/text/chapter2.xhtml", XHTML, &[]),
        ("chapter3", "OEBPS/text/chapitre 3 \u{e9}.xhtml", XHTML, &[]),
        ("empty", "OEBPS/text/empty.xhtml", XHTML, &[]),
        ("font", "OEBPS/fonts/font.otf", "font/otf", &[]),
        ("audio", "OEBPS/audio/clip.mp3", "audio/mpeg", &[]),
    ];
    assert_eq!(rendition.items.len(), expected.len());
    for (item, (id, name, media_type, properties)) in rendition.items.iter().zip(expected) {
        assert_eq!(item.id.as_deref(), Some(id));
        assert_eq!(item.reference, Reference::Local(name.to_owned()));
        assert_eq!(item.entry, Some(index(&archive, name)), "{name}");
        assert_eq!(item.media_type, media_type);
        assert_eq!(item.properties, properties);
    }
}

#[test]
fn accepts_a_mimetype_with_trailing_whitespace() {
    for mimetype in [
        &b"application/epub+zip\n"[..],
        b"application/epub+zip\r\n",
        b"application/epub+zip \t\x0c",
    ] {
        let builder = EpubBuilder::epub3().mimetype(Some(mimetype));
        assert!(read(&builder).1.is_ok(), "{mimetype:?}");
    }
}

#[test]
fn reads_every_manifest_and_metadata() {
    let package = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="2.0">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <meta name="cover" content="first"/>
    <dc:title> </dc:title>
  </metadata>
  <manifest>
    <item id="a" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>From the second</dc:title>
    <meta name="cover" content="second"/>
  </metadata>
  <manifest>
    <item id="b" href="text/chapter2.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
</package>"#;
    let builder = EpubBuilder::epub3().package_document(package);
    let structure = read(&builder).1.unwrap();
    let rendition = &structure.renditions[0];
    assert_eq!(rendition.title.as_deref(), Some("From the second"));
    assert_eq!(
        rendition.cover_ids,
        ["first", "second"].map(str::to_owned).into()
    );
    let ids: Vec<_> = rendition
        .items
        .iter()
        .filter_map(|item| item.id.as_deref())
        .collect();
    assert_eq!(ids, ["a", "b"]);
}

#[test]
fn trims_whitespace_around_references() {
    let rootfile = r#"<rootfile full-path=" OEBPS/package.opf "/>"#;
    let builder = EpubBuilder::epub3()
        .container_xml(&container_with(rootfile))
        .item("OEBPS/x.xhtml", " x.xhtml\n", XHTML, None, b"<x/>")
        .encryption_xml(&lcp_example(" OEBPS/x.xhtml ", "1"));
    let (archive, structure) = read(&builder);
    let structure = structure.unwrap();
    let x = index(&archive, "OEBPS/x.xhtml");
    let item = structure.renditions[0].items.last().unwrap();
    assert_eq!(item.entry, Some(x));
    assert_eq!(structure.encryption.unwrap().data[0].entry, Some(x));

    let builder = EpubBuilder::epub3().item("OEBPS/x.xhtml", "x&#10;.xhtml", XHTML, None, b"<x/>");
    let package = builder
        .entries()
        .into_iter()
        .find(|(name, _)| name == PACKAGE_PATH)
        .unwrap()
        .1;
    let package = String::from_utf8(package)
        .unwrap()
        .replace("&amp;#10;", "&#10;");
    let builder = builder.package_document(&package);
    let (archive, structure) = read(&builder);
    assert_error(
        structure,
        &hostile_at(Hostile::Reference, index(&archive, PACKAGE_PATH)),
    );
}

#[test]
fn reads_a_container_with_many_rootfiles() {
    let path = |n: u32| format!("OEBPS/{n:06}.opf");
    let rootfiles: String = (0..99_000)
        .chain([0, 98_999])
        .map(|n| format!(r#"<rootfile full-path="{}"/>"#, path(n)))
        .collect();
    let builder = EpubBuilder::epub3().container_xml(&container_with(&rootfiles));
    let mut archive = open(&builder);
    let container = index(&archive, CONTAINER);
    let paths = read_container(&mut archive, container, &Limits::default()).unwrap();
    assert_eq!(paths, (0..99_000).map(path).collect::<Vec<_>>());
}

#[test]
fn reads_encryption_xml() {
    let builder =
        EpubBuilder::epub3().encryption_xml(&lcp_example("OEBPS/images/figure.png", "450100"));
    let (archive, structure) = read(&builder);
    let encryption = structure.unwrap().encryption.unwrap();
    assert_eq!(encryption.entry, index(&archive, ENCRYPTION));
    assert!(!encryption.has_encrypted_key && !encryption.has_other_children);
    assert_eq!(
        encryption.data,
        [EncryptedDataEntry {
            algorithm: Some("http://www.w3.org/2001/04/xmlenc#aes256-cbc".to_owned()),
            cipher_reference: "OEBPS/images/figure.png".to_owned(),
            entry: Some(index(&archive, "OEBPS/images/figure.png")),
            retrieval_uri: Some(LCP_RETRIEVAL_URI.to_owned()),
            retrieval_type: Some(LCP_RETRIEVAL_TYPE.to_owned()),
            compression_method: Some("0".to_owned()),
            original_length: Some(450_100),
            invalid_original_length: false,
        }]
    );

    let builder = EpubBuilder::epub3().encryption_xml(&lcp_example("absent%20file.png", "-1"));
    let data = read(&builder).1.unwrap().encryption.unwrap().data;
    assert_eq!(data[0].cipher_reference, "absent file.png");
    assert_eq!(data[0].entry, None);
    assert_eq!(data[0].original_length, None);
    assert!(data[0].invalid_original_length);

    let builder = EpubBuilder::epub3().encryption_xml(&encryption_with(
        r#"<enc:EncryptedData><enc:CipherData><enc:CipherReference URI="a"/></enc:CipherData></enc:EncryptedData>"#,
    ));
    let data = read(&builder).1.unwrap().encryption.unwrap().data;
    assert_eq!(data[0].original_length, None);
    assert!(!data[0].invalid_original_length);

    let builder = EpubBuilder::epub3().encryption_xml(&encryption_with(
        r#"<enc:EncryptedKey/><ds:Signature/>
        <enc:EncryptedData><enc:CipherData/></enc:EncryptedData>"#,
    ));
    let (archive, structure) = read(&builder);
    assert_error(
        structure,
        &unreadable_at(Unreadable::MalformedXml, Some(index(&archive, ENCRYPTION))),
    );

    let builder = EpubBuilder::epub3()
        .encryption_xml(&encryption_with(r#"<enc:EncryptedKey/><ds:Signature/>"#));
    let encryption = read(&builder).1.unwrap().encryption.unwrap();
    assert!(encryption.has_encrypted_key && encryption.has_other_children);
    assert!(encryption.data.is_empty());

    let builder = EpubBuilder::epub3()
        .encryption_xml(r#"<encryption xmlns="urn:example"><EncryptedData/></encryption>"#);
    let (archive, structure) = read(&builder);
    assert_error(
        structure,
        &unreadable_at(Unreadable::MalformedXml, Some(index(&archive, ENCRYPTION))),
    );
}

#[test]
fn refuses_unreadable() {
    let builder = EpubBuilder::epub3().remove(CONTAINER);
    assert_error(
        read(&builder).1,
        &unreadable_at(Unreadable::MissingContainer, None),
    );

    for rootfile in [
        r#"<rootfile full-path="OEBPS/package.opf" media-type="application/pdf"/>"#,
        r#"<rootfile full-path="OEBPS/missing.opf" media-type="application/oebps-package+xml"/>"#,
        r#"<rootfile media-type="application/oebps-package+xml"/>"#,
        "",
    ] {
        let builder = EpubBuilder::epub3().container_xml(&container_with(rootfile));
        let (archive, structure) = read(&builder);
        assert_error(
            structure,
            &unreadable_at(
                Unreadable::MissingPackageDocument,
                Some(index(&archive, CONTAINER)),
            ),
        );
    }

    let builder = EpubBuilder::epub3().container_xml(
        r#"<container xmlns="urn:example"><rootfiles><rootfile full-path="OEBPS/package.opf"/></rootfiles></container>"#,
    );
    let (archive, structure) = read(&builder);
    assert_error(
        structure,
        &unreadable_at(Unreadable::MalformedXml, Some(index(&archive, CONTAINER))),
    );

    let builder = EpubBuilder::epub3().mimetype(Some(b"application/zip"));
    let (archive, structure) = read(&builder);
    assert_error(
        structure,
        &unreadable_at(
            Unreadable::InvalidMimetype,
            Some(index(&archive, "mimetype")),
        ),
    );

    for mimetype in [
        &b" application/epub+zip"[..],
        b"application/epub+zip\0",
        b"application/epub+zip\nx",
        b"\n",
    ] {
        let builder = EpubBuilder::epub3().mimetype(Some(mimetype));
        let (archive, structure) = read(&builder);
        assert_error(
            structure,
            &unreadable_at(
                Unreadable::InvalidMimetype,
                Some(index(&archive, "mimetype")),
            ),
        );
    }

    let builder = EpubBuilder::epub3()
        .package_document(r#"<html xmlns="http://www.w3.org/1999/xhtml"><body/></html>"#);
    let (archive, structure) = read(&builder);
    assert_error(
        structure,
        &unreadable_at(
            Unreadable::MalformedXml,
            Some(index(&archive, PACKAGE_PATH)),
        ),
    );

    let structure = read(&EpubBuilder::epub3().mimetype(None)).1.unwrap();
    assert_eq!(structure.mimetype_entry, None);
    assert_eq!(structure.renditions.len(), 1);

    let rootfile = r#"<rootfile full-path="OEBPS/package.opf"/>
    <rootfile full-path="OEBPS/./package.opf" media-type="Application/OEBPS-Package+XML"/>"#;
    let builder = EpubBuilder::epub3().container_xml(&container_with(rootfile));
    assert_eq!(read(&builder).1.unwrap().renditions.len(), 1);
}

#[test]
fn refuses_hostile_references() {
    let package_type = "application/oebps-package+xml";
    for (full_path, kind) in [
        ("../x.opf", Hostile::Reference),
        ("/OEBPS/package.opf", Hostile::Reference),
        ("http://example.org/package.opf", Hostile::Reference),
        ("OEBPS/package.opf?a", Hostile::ReferenceQueryOrFragment),
    ] {
        let rootfile =
            format!(r#"<rootfile full-path="{full_path}" media-type="{package_type}"/>"#);
        let builder = EpubBuilder::epub3().container_xml(&container_with(&rootfile));
        let (archive, structure) = read(&builder);
        assert_error(structure, &hostile_at(kind, index(&archive, CONTAINER)));
    }

    for (href, kind) in [
        ("../../x.xhtml", Hostile::Reference),
        ("x.xhtml#f", Hostile::ReferenceQueryOrFragment),
    ] {
        let builder = EpubBuilder::epub3().item("OEBPS/x.xhtml", href, XHTML, None, b"<x/>");
        let (archive, structure) = read(&builder);
        assert_error(structure, &hostile_at(kind, index(&archive, PACKAGE_PATH)));
    }

    for uri in ["/etc/passwd", "../x", "http://example.org/x"] {
        let builder = EpubBuilder::epub3().encryption_xml(&lcp_example(uri, "1"));
        let (archive, structure) = read(&builder);
        assert_error(
            structure,
            &hostile_at(Hostile::Reference, index(&archive, ENCRYPTION)),
        );
    }

    let builder = EpubBuilder::epub3().container_xml(
        r#"<?xml version="1.0"?>
<!DOCTYPE container [<!ENTITY x "y">]>
<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"><rootfiles><rootfile full-path="OEBPS/package.opf"/></rootfiles></container>"#,
    );
    let (archive, structure) = read(&builder);
    assert_error(
        structure,
        &hostile_at(Hostile::XmlEntityDeclaration, index(&archive, CONTAINER)),
    );
}

#[test]
fn refuses_ambiguous_references() {
    let chapter = "OEBPS/text/chapter1.xhtml";
    let builder = EpubBuilder::epub3().item(chapter, "Text/Chapter1.xhtml", XHTML, None, b"<x/>");
    let (archive, structure) = read(&builder);
    assert_error(
        structure,
        &hostile_at(Hostile::AmbiguousReference, index(&archive, chapter)),
    );

    let decomposed = "OEBPS/text/cafe\u{301}.xhtml";
    for href in ["text/caf%C3%A9.xhtml", "text/caf\u{e9}.xhtml"] {
        let builder = EpubBuilder::epub3().item(decomposed, href, XHTML, None, b"<x/>");
        let (archive, structure) = read(&builder);
        assert_error(
            structure,
            &hostile_at(Hostile::AmbiguousReference, index(&archive, decomposed)),
        );
    }

    let builder =
        EpubBuilder::epub3().item(decomposed, "text/cafe%CC%81.xhtml", XHTML, None, b"<x/>");
    let (archive, structure) = read(&builder);
    let structure = structure.unwrap();
    let item = structure.renditions[0].items.last().unwrap();
    assert_eq!(item.entry, Some(index(&archive, decomposed)));
}

proptest::proptest! {
    #[test]
    fn no_document_panics(package in ".{0,400}", encryption in ".{0,400}") {
        let builder = EpubBuilder::epub3()
            .package_document(&package)
            .encryption_xml(&encryption);
        let mut archive = open(&builder);
        if let Ok(structure) = read_structure(&mut archive, &Limits::default()) {
            let _ = crate::epub::classify::plan_protection(&structure, archive.entries());
        }
    }
}

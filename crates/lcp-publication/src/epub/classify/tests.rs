use std::io::Cursor;

use lcp_test_support::epub::{EpubBuilder, Method};

use super::*;
use crate::epub::media::{ADOBE_OBFUSCATION, IDPF_OBFUSCATION};
use crate::epub::structure::read_structure;
use crate::limits::Limits;
use crate::path::Reference;
use crate::zip_read::SafeArchive;

type Archive = SafeArchive<Cursor<Vec<u8>>>;

const ENCRYPTION: &str = "META-INF/encryption.xml";
const FONT: &str = "OEBPS/fonts/font.otf";
const CHAPTER1: &str = "OEBPS/text/chapter1.xhtml";
const CHAPTER2: &str = "OEBPS/text/chapter2.xhtml";
const AES_CBC: &str = "http://www.w3.org/2001/04/xmlenc#aes256-cbc";
const XHTML: &str = "application/xhtml+xml";

fn planned(builder: &EpubBuilder) -> (Archive, Result<ProtectionPlan, PublicationError>) {
    let mut archive = SafeArchive::open(Cursor::new(builder.build()), &Limits::default()).unwrap();
    let structure = read_structure(&mut archive, &Limits::default()).unwrap();
    let plan = plan_protection(&structure, archive.entries());
    (archive, plan)
}

fn index(archive: &Archive, name: &str) -> usize {
    archive.find(name).unwrap_or_else(|| panic!("{name}")).index
}

fn treatment(archive: &Archive, plan: &ProtectionPlan, name: &str) -> Treatment {
    plan.treatments[index(archive, name)]
}

#[track_caller]
fn assert_error(result: Result<ProtectionPlan, PublicationError>, expected: &PublicationError) {
    match result {
        Ok(plan) => panic!("accepted as {plan:?}, expected {expected:?}"),
        Err(error) => assert_eq!(format!("{error:?}"), format!("{expected:?}")),
    }
}

fn opf(metadata: &str, manifest: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="id">urn:uuid:00000000-0000-4000-8000-000000000000</dc:identifier>
    <dc:title>Second</dc:title>
    {metadata}
  </metadata>
  <manifest>
    {manifest}
  </manifest>
  <spine/>
</package>"#
    )
}

/// An `encryption.xml` with one `EncryptedData` per `(algorithm, URI)`.
fn encryption(data: &[(&str, &str)]) -> String {
    let data: String = data
        .iter()
        .map(|(algorithm, uri)| {
            format!(
                r#"  <enc:EncryptedData>
    <enc:EncryptionMethod Algorithm="{algorithm}"/>
    <enc:CipherData><enc:CipherReference URI="{uri}"/></enc:CipherData>
  </enc:EncryptedData>
"#
            )
        })
        .collect();
    format!(
        r#"<encryption xmlns="urn:oasis:names:tc:opendocument:xmlns:container"
    xmlns:enc="http://www.w3.org/2001/04/xmlenc#"
    xmlns:ds="http://www.w3.org/2000/09/xmldsig#">
{data}</encryption>"#
    )
}

fn hostile_at(kind: Hostile, entry: usize) -> PublicationError {
    PublicationError::Hostile {
        kind,
        entry: Some(entry),
    }
}

fn already(kind: Protection) -> PublicationError {
    PublicationError::AlreadyProtected { kind }
}

#[test]
fn sample_sets() {
    let (archive, plan) = planned(&EpubBuilder::epub3());
    let plan = plan.unwrap();
    assert_eq!(plan.title.as_deref(), Some("lcp-test-support sample"));
    assert!(plan.obfuscations.is_empty());
    assert_eq!(plan.treatments.len(), archive.entries().len());

    let expected = [
        ("mimetype", Treatment::Rewrite),
        ("META-INF/container.xml", Treatment::Clear),
        (
            "META-INF/com.apple.ibooks.display-options.xml",
            Treatment::Clear,
        ),
        ("OEBPS/package.opf", Treatment::Clear),
        ("OEBPS/nav.xhtml", Treatment::Clear),
        ("OEBPS/toc.ncx", Treatment::Clear),
        ("OEBPS/images/cover.png", Treatment::Clear),
        ("OEBPS/text/empty.xhtml", Treatment::Clear),
        ("OEBPS/css/style.css", Treatment::Encrypt { deflate: true }),
        (CHAPTER1, Treatment::Encrypt { deflate: true }),
        (CHAPTER2, Treatment::Encrypt { deflate: true }),
        (
            "OEBPS/text/chapitre 3 \u{e9}.xhtml",
            Treatment::Encrypt { deflate: true },
        ),
        (FONT, Treatment::Encrypt { deflate: true }),
        (
            "OEBPS/images/figure.png",
            Treatment::Encrypt { deflate: false },
        ),
        (
            "OEBPS/audio/clip.mp3",
            Treatment::Encrypt { deflate: false },
        ),
    ];
    assert_eq!(expected.len(), archive.entries().len());
    for (name, wanted) in expected {
        assert_eq!(treatment(&archive, &plan, name), wanted, "{name}");
    }

    let builder = EpubBuilder::epub3().encryption_xml(&encryption(&[])).entry(
        "OEBPS/dir/",
        b"",
        Method::Stored,
    );
    let (archive, plan) = planned(&builder);
    let plan = plan.unwrap();
    assert_eq!(treatment(&archive, &plan, ENCRYPTION), Treatment::Rewrite);
    assert_eq!(
        treatment(&archive, &plan, "OEBPS/dir/"),
        Treatment::Directory
    );
    assert_eq!(plan.unlisted_clear, 0);
}

#[test]
fn epub2_cover_stays_clear() {
    let (archive, plan) = planned(&EpubBuilder::epub2());
    let plan = plan.unwrap();
    assert_eq!(
        treatment(&archive, &plan, "OEBPS/images/cover.jpg"),
        Treatment::Clear
    );
    assert_eq!(
        treatment(&archive, &plan, "OEBPS/toc.ncx"),
        Treatment::Clear
    );
    for chapter in [CHAPTER1, CHAPTER2] {
        assert_eq!(
            treatment(&archive, &plan, chapter),
            Treatment::Encrypt { deflate: true }
        );
    }
}

#[test]
fn renditions_and_classes() {
    let second = opf(
        "",
        r#"<item id="n" href="text/chapter1.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="o" href="odd.xhtml" media-type="image/png"/>
    <item id="r" href="https://example.org/a.mp3" media-type="audio/mpeg"/>
    <item id="m" href="missing.xhtml" media-type="application/xhtml+xml"/>"#,
    );
    let builder = EpubBuilder::epub3()
        .item("OEBPS/odd.xhtml", "odd.xhtml", XHTML, None, b"<x/>")
        .second_rendition("OEBPS/second.opf", &second);
    let mut archive = SafeArchive::open(Cursor::new(builder.build()), &Limits::default()).unwrap();
    let structure = read_structure(&mut archive, &Limits::default()).unwrap();
    let items = &structure.renditions[1].items;
    assert_eq!(items[2].reference, Reference::Remote);
    assert_eq!(items[2].entry, None);
    assert_eq!(
        items[3].reference,
        Reference::Local("OEBPS/missing.xhtml".to_owned())
    );
    assert_eq!(items[3].entry, None);

    let plan = plan_protection(&structure, archive.entries()).unwrap();
    assert_eq!(plan.title.as_deref(), Some("lcp-test-support sample"));
    assert_eq!(plan.unlisted_clear, 0);
    assert_eq!(treatment(&archive, &plan, CHAPTER1), Treatment::Clear);
    assert_eq!(
        treatment(&archive, &plan, CHAPTER2),
        Treatment::Encrypt { deflate: true }
    );
    assert_eq!(
        treatment(&archive, &plan, "OEBPS/odd.xhtml"),
        Treatment::Encrypt { deflate: false }
    );
    assert_eq!(
        treatment(&archive, &plan, "OEBPS/second.opf"),
        Treatment::Clear
    );
    assert_eq!(plan.treatments.len(), archive.entries().len());
}

#[test]
fn already_protected() {
    let (_, result) = planned(&EpubBuilder::epub3().license(b"{}"));
    assert_error(result, &already(Protection::License));

    let (_, result) = planned(
        &EpubBuilder::epub3()
            .license(b"{}")
            .encryption_xml(&encryption(&[(IDPF_OBFUSCATION, CHAPTER1)])),
    );
    assert_error(result, &already(Protection::License));

    for algorithm in [AES_CBC, "urn:example:drm", ""] {
        let builder = EpubBuilder::epub3().encryption_xml(&encryption(&[(algorithm, CHAPTER1)]));
        assert_error(planned(&builder).1, &already(Protection::EncryptedData));
    }
    let builder = EpubBuilder::epub3().encryption_xml(&encryption(&[
        (IDPF_OBFUSCATION, FONT),
        (AES_CBC, CHAPTER1),
    ]));
    assert_error(planned(&builder).1, &already(Protection::EncryptedData));

    let no_algorithm = encryption(&[(IDPF_OBFUSCATION, FONT)]).replace(
        &format!(r#"<enc:EncryptionMethod Algorithm="{IDPF_OBFUSCATION}"/>"#),
        "",
    );
    let builder = EpubBuilder::epub3().encryption_xml(&no_algorithm);
    assert_error(planned(&builder).1, &already(Protection::EncryptedData));

    let with_key = encryption(&[(IDPF_OBFUSCATION, FONT)])
        .replace("</encryption>", "<enc:EncryptedKey/></encryption>");
    let builder = EpubBuilder::epub3().encryption_xml(&with_key);
    assert_error(planned(&builder).1, &already(Protection::EncryptedKey));

    let with_signature = encryption(&[(IDPF_OBFUSCATION, FONT)])
        .replace("</encryption>", "<ds:Signature/></encryption>");
    let builder = EpubBuilder::epub3().encryption_xml(&with_signature);
    assert_error(planned(&builder).1, &already(Protection::EncryptedData));
}

#[test]
fn obfuscation() {
    for algorithm in [IDPF_OBFUSCATION, ADOBE_OBFUSCATION] {
        let builder = EpubBuilder::epub3().encryption_xml(&encryption(&[(algorithm, FONT)]));
        let (archive, plan) = planned(&builder);
        let plan = plan.unwrap();
        assert_eq!(treatment(&archive, &plan, FONT), Treatment::Clear);
        assert_eq!(plan.obfuscations.len(), 1);
        assert_eq!(plan.obfuscations[0].algorithm.as_deref(), Some(algorithm));
        assert_eq!(plan.obfuscations[0].entry, Some(index(&archive, FONT)));
        assert_eq!(plan.unlisted_clear, 0);

        let builder = EpubBuilder::epub3().encryption_xml(&encryption(&[(algorithm, CHAPTER1)]));
        let (archive, result) = planned(&builder);
        assert_error(
            result,
            &hostile_at(Hostile::ObfuscatedNonFont, index(&archive, CHAPTER1)),
        );

        let extra = "OEBPS/fonts/extra.otf";
        let builder = EpubBuilder::epub3()
            .entry(extra, b"OTTO", Method::Stored)
            .encryption_xml(&encryption(&[(algorithm, extra)]));
        let (archive, result) = planned(&builder);
        assert_error(
            result,
            &hostile_at(Hostile::ObfuscatedNonFont, index(&archive, extra)),
        );

        let builder = EpubBuilder::epub3()
            .encryption_xml(&encryption(&[(algorithm, "OEBPS/fonts/absent.otf")]));
        let (archive, result) = planned(&builder);
        assert_error(
            result,
            &hostile_at(Hostile::ObfuscatedNonFont, index(&archive, ENCRYPTION)),
        );
    }

    let second = opf(
        "",
        r#"<item id="f" href="fonts/font.otf" media-type="application/xhtml+xml"/>"#,
    );
    let builder = EpubBuilder::epub3()
        .second_rendition("OEBPS/second.opf", &second)
        .encryption_xml(&encryption(&[(IDPF_OBFUSCATION, FONT)]));
    let (archive, result) = planned(&builder);
    assert_error(
        result,
        &hostile_at(Hostile::ObfuscatedNonFont, index(&archive, FONT)),
    );

    for pair in [
        [(IDPF_OBFUSCATION, FONT), (AES_CBC, FONT)],
        [
            (IDPF_OBFUSCATION, FONT),
            (IDPF_OBFUSCATION, "OEBPS/fonts/./font.otf"),
        ],
    ] {
        let builder = EpubBuilder::epub3().encryption_xml(&encryption(&pair));
        let (archive, result) = planned(&builder);
        assert_error(
            result,
            &hostile_at(Hostile::DuplicateEncryptedData, index(&archive, ENCRYPTION)),
        );
    }
}

#[test]
fn cover_meta_keeps_only_an_image_clear() {
    let second = opf(
        r#"<meta name="cover" content="page"/><meta name="cover" content="art"/>"#,
        r#"<item id="page" href="text/chapter1.xhtml" media-type="application/xhtml+xml"/>
    <item id="art" href="images/figure.png" media-type="IMAGE/PNG"/>"#,
    );
    let builder = EpubBuilder::epub3().second_rendition("OEBPS/second.opf", &second);
    let (archive, plan) = planned(&builder);
    let plan = plan.unwrap();
    assert_eq!(
        treatment(&archive, &plan, CHAPTER1),
        Treatment::Encrypt { deflate: true }
    );
    assert_eq!(
        treatment(&archive, &plan, "OEBPS/images/figure.png"),
        Treatment::Clear
    );
}

#[test]
fn obfuscated_fonts_of_other_media_types() {
    for media_type in [
        "application/x-font-woff",
        "application/font-woff2",
        "application/x-font-woff2",
        "application/x-otf",
    ] {
        let font = "OEBPS/fonts/other.bin";
        let builder = EpubBuilder::epub3()
            .item(font, "fonts/other.bin", media_type, None, b"OTTO")
            .encryption_xml(&encryption(&[(IDPF_OBFUSCATION, font)]));
        let (archive, plan) = planned(&builder);
        assert_eq!(
            treatment(&archive, &plan.unwrap(), font),
            Treatment::Clear,
            "{media_type}"
        );
    }

    let octets = "application/octet-stream";
    for extension in ["ttf", "OTF", "Woff", "woff2"] {
        let font = format!("OEBPS/fonts/other.{extension}");
        let href = format!("fonts/other.{extension}");
        let builder = EpubBuilder::epub3()
            .item(&font, &href, octets, None, b"OTTO")
            .encryption_xml(&encryption(&[(ADOBE_OBFUSCATION, &font)]));
        let (archive, plan) = planned(&builder);
        assert_eq!(
            treatment(&archive, &plan.unwrap(), &font),
            Treatment::Clear,
            "{extension}"
        );

        let builder = EpubBuilder::epub3().item(&font, &href, octets, None, b"OTTO");
        let (archive, plan) = planned(&builder);
        assert_eq!(
            treatment(&archive, &plan.unwrap(), &font),
            Treatment::Encrypt { deflate: true },
            "{extension}"
        );
    }

    let other = "OEBPS/fonts/other.bin";
    let builder = EpubBuilder::epub3()
        .item(other, "fonts/other.bin", octets, None, b"OTTO")
        .encryption_xml(&encryption(&[(IDPF_OBFUSCATION, other)]));
    let (archive, result) = planned(&builder);
    assert_error(
        result,
        &hostile_at(Hostile::ObfuscatedNonFont, index(&archive, other)),
    );
}

#[test]
fn per_rendition_cover_and_counts() {
    let second = opf(
        r#"<meta name="cover" content="chapter1"/>"#,
        r#"<item id="c" href="images/figure.png" media-type="image/png"/>"#,
    );
    let builder = EpubBuilder::epub3().second_rendition("OEBPS/second.opf", &second);
    let (archive, plan) = planned(&builder);
    let plan = plan.unwrap();
    assert_eq!(
        treatment(&archive, &plan, CHAPTER1),
        Treatment::Encrypt { deflate: true }
    );
    assert_eq!(
        treatment(&archive, &plan, "OEBPS/images/figure.png"),
        Treatment::Encrypt { deflate: false }
    );

    let second = opf(
        r#"<meta name="cover" content="c"/>"#,
        r#"<item id="c" href="images/figure.png" media-type="image/png"/>"#,
    );
    let builder = EpubBuilder::epub3().second_rendition("OEBPS/second.opf", &second);
    let (archive, plan) = planned(&builder);
    assert_eq!(
        treatment(&archive, &plan.unwrap(), "OEBPS/images/figure.png"),
        Treatment::Clear
    );

    assert_eq!(plan_of(&EpubBuilder::epub3()).unlisted_clear, 0);
    let builder = EpubBuilder::epub3()
        .entry("OEBPS/extra.txt", b"extra", Method::Deflated)
        .entry("OEBPS/empty.txt", b"", Method::Deflated)
        .entry("META-INF/extra.xml", b"<x/>", Method::Deflated);
    let (archive, plan) = planned(&builder);
    let plan = plan.unwrap();
    assert_eq!(plan.unlisted_clear, 1);
    assert_eq!(
        treatment(&archive, &plan, "OEBPS/extra.txt"),
        Treatment::Clear
    );
}

fn plan_of(builder: &EpubBuilder) -> ProtectionPlan {
    planned(builder).1.unwrap()
}

#[test]
fn nothing_to_encrypt() {
    let only_nav_and_cover = opf(
        "",
        r#"<item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="cover" href="images/cover.png" media-type="image/png" properties="cover-image"/>"#,
    );
    let builder = EpubBuilder::epub3().package_document(&only_nav_and_cover);
    let (_, result) = planned(&builder);
    assert_error(result, &PublicationError::NothingToEncrypt);
}

use lcp_test_support::epub::{EpubBuilder, PACKAGE_PATH};
use proptest::prelude::*;

use super::*;

const ENTRY: Option<usize> = Some(7);
const CONTAINER_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:container";
const OPF: &str = "http://www.idpf.org/2007/opf";
const DC: &str = "http://purl.org/dc/elements/1.1/";

fn parse_str(xml: &str) -> Result<Element, PublicationError> {
    parse(xml.as_bytes(), &Limits::default(), ENTRY)
}

#[track_caller]
fn assert_error(result: Result<Element, PublicationError>, expected: &PublicationError) {
    match result {
        Ok(root) => panic!("accepted as {root:?}, expected {expected:?}"),
        Err(error) => assert_eq!(format!("{error:?}"), format!("{expected:?}")),
    }
}

fn attribute_in<'a>(element: &'a Element, namespace: &str, name: &str) -> Option<&'a str> {
    element
        .attributes
        .iter()
        .find(|a| a.namespace.as_deref() == Some(namespace) && a.name == name)
        .map(|a| a.value.as_str())
}

fn h(kind: Hostile) -> PublicationError {
    PublicationError::Hostile { kind, entry: ENTRY }
}

fn malformed() -> PublicationError {
    PublicationError::Unreadable {
        kind: Unreadable::MalformedXml,
        entry: ENTRY,
    }
}

fn over(kind: LimitKind) -> PublicationError {
    PublicationError::LimitExceeded { kind }
}

fn nested(depth: usize) -> String {
    format!("{}{}", "<a>".repeat(depth), "</a>".repeat(depth))
}

#[test]
fn parses_container_and_namespaces() {
    let container = r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
    <rootfile full-path="OEBPS/package.opf" media-type="application/oebps-package+xml"/>
  </rootfiles>
</container>"#;
    let root = parse_str(container).unwrap();
    assert_eq!(root.name, "container");
    assert_eq!(root.namespace.as_deref(), Some(CONTAINER_NS));
    assert_eq!(root.attribute("version"), Some("1.0"));
    assert!(root.attributes.iter().all(|a| a.name != "xmlns"));
    let rootfile = root
        .child(Some(CONTAINER_NS), "rootfiles")
        .and_then(|r| r.child(Some(CONTAINER_NS), "rootfile"))
        .unwrap();
    assert_eq!(rootfile.attribute("full-path"), Some("OEBPS/package.opf"));
    assert_eq!(rootfile.attribute("missing"), None);
    assert!(root.child(None, "rootfiles").is_none());

    let package = r#"<?xml version="1.0"?>
<opf:package xmlns:opf="http://www.idpf.org/2007/opf" xmlns:dc="http://purl.org/dc/elements/1.1/" version="3.0" xml:lang="fr">
  <opf:metadata>
    <dc:title>Tom &amp; Jerry, caf&#233; caf&#xE9; <![CDATA[<raw> & co]]></dc:title>
    <dc:creator opf:role="aut" id="c">A &lt;B&gt; &quot;C&quot; &apos;D&apos;</dc:creator>
  </opf:metadata>
  <manifest xmlns="http://www.idpf.org/2007/opf">
    <item id="a" href="a%20b.xhtml" media-type="application/xhtml+xml"/>
    <item id="b" href="b.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
</opf:package>"#;
    let root = parse_str(package).unwrap();
    assert_eq!(root.name, "package");
    assert_eq!(root.namespace.as_deref(), Some(OPF));
    assert_eq!(
        attribute_in(&root, "http://www.w3.org/XML/1998/namespace", "lang"),
        Some("fr")
    );
    assert_eq!(root.attribute("lang"), None);
    let metadata = root.child(Some(OPF), "metadata").unwrap();
    let title = metadata.child(Some(DC), "title").unwrap();
    assert_eq!(title.text(), "Tom & Jerry, café café <raw> & co");
    assert_eq!(title.children.len(), 1);
    let creator = metadata.child(Some(DC), "creator").unwrap();
    assert_eq!(creator.text(), "A <B> \"C\" 'D'");
    assert_eq!(attribute_in(creator, OPF, "role"), Some("aut"));
    assert_eq!(creator.attribute("role"), None);
    assert_eq!(creator.attribute("id"), Some("c"));
    let manifest = root.child(Some(OPF), "manifest").unwrap();
    let ids: Vec<_> = manifest
        .children(Some(OPF), "item")
        .filter_map(|i| i.attribute("id"))
        .collect();
    assert_eq!(ids, ["a", "b"]);

    let attributes = parse_str(r#"<a v="x &amp; &#233;&#xE9; &lt;"/>"#).unwrap();
    assert_eq!(attributes.attribute("v"), Some("x & éé <"));
}

#[test]
fn refuses_entities() {
    for xml in [
        r#"<!DOCTYPE a [<!ENTITY a "x">]><a>&a;</a>"#,
        r#"<!DOCTYPE a [<!ENTITY % p "x">]><a/>"#,
        r#"<!DOCTYPE a [<!ENTITY x SYSTEM "file:///etc/passwd">]><a>&x;</a>"#,
        r#"<?xml version="1.0"?>
<!DOCTYPE lolz [
 <!ENTITY lol "lol">
 <!ENTITY lol1 "&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;&lol;">
 <!ENTITY lol2 "&lol1;&lol1;&lol1;&lol1;&lol1;&lol1;&lol1;&lol1;&lol1;&lol1;">
 <!ENTITY lol3 "&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;&lol2;">
]>
<lolz>&lol3;</lolz>"#,
    ] {
        assert_error(parse_str(xml), &h(Hostile::XmlEntityDeclaration));
    }
    for xml in ["<a>&undeclared;</a>", r#"<a b="&undeclared;"/>"#] {
        assert_error(parse_str(xml), &h(Hostile::XmlUndeclaredEntity));
    }
}

#[test]
fn allows_plain_doctype() {
    let html = parse_str("<!DOCTYPE html><html><body/></html>").unwrap();
    assert_eq!(html.name, "html");
    let xhtml11 = r#"<?xml version="1.0" encoding="utf-8"?>
<!DOCTYPE html PUBLIC "-//W3C//DTD XHTML 1.1//EN" "http://www.w3.org/TR/xhtml11/DTD/xhtml11.dtd">
<html xmlns="http://www.w3.org/1999/xhtml"><head><title>T</title></head></html>"#;
    let root = parse_str(xhtml11).unwrap();
    assert_eq!(
        root.namespace.as_deref(),
        Some("http://www.w3.org/1999/xhtml")
    );
}

#[test]
fn refuses_xinclude() {
    for xml in [
        r#"<a xmlns:xi="http://www.w3.org/2001/XInclude"><xi:include href="/etc/passwd" parse="text"/></a>"#,
        r#"<include xmlns="http://www.w3.org/2001/XInclude" href="x"/>"#,
    ] {
        assert_error(parse_str(xml), &h(Hostile::XmlInclude));
    }
}

#[test]
fn enforces_xml_limits() {
    assert!(parse_str(&nested(32)).is_ok());
    assert_error(parse_str(&nested(33)), &over(LimitKind::XmlDepth));

    let attributes = |n: usize| {
        let list: String = (0..n).map(|i| format!(" a{i}=\"v\"")).collect();
        format!("<e{list}/>")
    };
    assert!(parse_str(&attributes(64)).is_ok());
    assert_error(parse_str(&attributes(65)), &over(LimitKind::XmlAttributes));

    let many = format!("<r>{}</r>", "<e/>".repeat(100_001));
    assert_error(parse_str(&many), &over(LimitKind::XmlNodes));
    let enough = format!("<r>{}</r>", "<e/>".repeat(99_999));
    assert!(parse_str(&enough).is_ok());

    let small = Limits {
        max_document_bytes: 10,
        ..Limits::default()
    };
    assert!(parse(b"<a>123</a>", &small, ENTRY).is_ok());
    assert_error(
        parse(b"<a>1234</a>", &small, ENTRY),
        &over(LimitKind::DocumentBytes),
    );

    let deep = Limits {
        max_xml_depth: 1000,
        ..Limits::default()
    };
    assert!(parse(nested(256).as_bytes(), &deep, ENTRY).is_ok());
    assert_error(
        parse(nested(257).as_bytes(), &deep, ENTRY),
        &over(LimitKind::XmlDepth),
    );
}

fn utf16(text: &str, big_endian: bool) -> Vec<u8> {
    let mut bytes = if big_endian {
        vec![0xFE, 0xFF]
    } else {
        vec![0xFF, 0xFE]
    };
    for unit in text.encode_utf16() {
        bytes.extend(if big_endian {
            unit.to_be_bytes()
        } else {
            unit.to_le_bytes()
        });
    }
    bytes
}

#[test]
fn encodings() {
    let body = "<a b=\"é\">日本 &amp; ü</a>";
    let expected = parse_str(body).unwrap();
    let utf8_decl = format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>{body}");
    let mut bom = vec![0xEF, 0xBB, 0xBF];
    bom.extend_from_slice(utf8_decl.as_bytes());
    let utf16_decl = format!("<?xml version=\"1.0\" encoding=\"UTF-16\"?>{body}");
    for bytes in [
        utf8_decl.clone().into_bytes(),
        bom,
        utf16(&utf16_decl, false),
        utf16(&utf16_decl, true),
        utf16(body, true),
        utf16(body, false),
        utf16(
            &format!("<?xml version=\"1.0\" encoding=\"utf-16le\"?>{body}"),
            false,
        ),
    ] {
        assert_eq!(parse(&bytes, &Limits::default(), ENTRY).unwrap(), expected);
    }

    let latin1 = format!("<?xml version=\"1.0\" encoding=\"ISO-8859-1\"?>{body}");
    let mut odd = utf16(body, false);
    odd.push(b'x');
    let mut lone = utf16("<a>", false);
    lone.extend(0xD800u16.to_le_bytes());
    lone.extend(utf16("</a>", false).get(2..).unwrap());
    let no_bom: Vec<u8> = body.encode_utf16().flat_map(u16::to_le_bytes).collect();
    for bytes in [
        latin1.into_bytes(),
        utf16(&utf8_decl, false),
        no_bom,
        b"<a>\xE9</a>".to_vec(),
        b"<a>\0</a>".to_vec(),
        odd,
        lone,
    ] {
        assert_error(
            parse(&bytes, &Limits::default(), ENTRY),
            &h(Hostile::XmlEncoding),
        );
    }
}

#[test]
fn refuses_malformed() {
    for xml in [
        "<a></b>",
        "<a/><b/>",
        "<a>",
        "<a><b></a>",
        "text<a/>",
        "<a/>text",
        "",
        "   ",
        "<a b='1' b='2'/>",
        "<p:a/>",
        "<a p:b='1'/>",
        "<a>&#0;</a>",
        "<a>&#1;</a>",
        "<a b='&#1;'/>",
        "<a>&amp</a>",
        "<a/><?xml version='1.0'?>",
        "&amp;<a/>",
        "<a/><!DOCTYPE a>",
        "<!DOCTYPE a><!DOCTYPE a><a/>",
        "</a>",
    ] {
        assert_error(parse_str(xml), &malformed());
    }
    assert!(parse_str("<!-- c --><?pi x?>\n<a><!-- c --><?pi?></a>\n<!-- c -->").is_ok());
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(256))]

    #[test]
    fn never_panics(
        text in "\\PC{0,2048}",
        markup in "[<>/ab:=\"'&;#x0-9!?\\[\\]DOCTYPENTIY%-]{0,2048}",
    ) {
        let _ = parse_str(&text);
        let _ = parse_str(&markup);
    }

    #[test]
    fn never_panics_on_damaged_package(
        edits in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..16)
    ) {
        let mut bytes = package_document();
        for (at, byte) in edits {
            let index = at.index(bytes.len());
            bytes[index] = byte;
        }
        let _ = parse(&bytes, &Limits::default(), ENTRY);
    }
}

fn package_document() -> Vec<u8> {
    let entries = EpubBuilder::epub3().entries();
    let (_, bytes) = entries
        .into_iter()
        .find(|(name, _)| name == PACKAGE_PATH)
        .unwrap();
    assert!(parse(&bytes, &Limits::default(), ENTRY).is_ok());
    bytes
}

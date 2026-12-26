use std::rc::Rc;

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
fn refuses_attribute_list_declarations() {
    for xml in [
        r#"<!DOCTYPE a [<!ATTLIST a b CDATA "c">]><a/>"#,
        r#"<!DOCTYPE container [<!ATTLIST rootfile full-path CDATA #FIXED "x.opf">]><container/>"#,
        r#"<!DOCTYPE a [<!ELEMENT a EMPTY> <!ATTLIST a b ID #IMPLIED>]><a/>"#,
    ] {
        assert_error(parse_str(xml), &h(Hostile::XmlEntityDeclaration));
    }
    assert!(parse_str("<!DOCTYPE a [<!ELEMENT a EMPTY>]><a/>").is_ok());
}

#[test]
fn refuses_characters_xml_does_not_allow() {
    for c in [
        '\u{1}', '\u{8}', '\u{B}', '\u{C}', '\u{1F}', '\u{FFFE}', '\u{FFFF}',
    ] {
        for xml in [
            format!("<a>x{c}</a>"),
            format!("<a b='{c}'/>"),
            format!("<a><!-- {c} --></a>"),
            format!("<a><![CDATA[{c}]]></a>"),
            format!("<a xmlns='u{c}'/>"),
            format!("<a/>{c}"),
        ] {
            assert_error(parse_str(&xml), &malformed());
            assert_error(
                parse(&utf16(&xml, false), &Limits::default(), ENTRY),
                &malformed(),
            );
        }
    }
    assert!(parse_str("<a>\t\r\n \u{7F}\u{85}\u{FEFF}\u{FFFD}\u{10000}</a>").is_ok());
}

#[test]
fn refuses_two_attributes_with_one_expanded_name() {
    for xml in [
        r#"<a xmlns:p="u" xmlns:q="u" p:b="1" q:b="2"/>"#,
        r#"<a p:b="1" q:b="2" xmlns:p="u" xmlns:q="u"/>"#,
        r#"<r xmlns:p="u"><a xmlns:q="&#117;" p:b="1" q:b="2"/></r>"#,
    ] {
        assert_error(parse_str(xml), &malformed());
    }
    let root =
        parse_str(r#"<a xmlns="u" xmlns:p="u" xmlns:q="v" b="1" p:b="2" q:b="3"/>"#).unwrap();
    assert_eq!(root.attributes.len(), 3);
}

#[test]
fn resolves_namespaces_in_scope() {
    let root = parse_str(
        r#"<a xmlns="one" xmlns:p="two"><b xmlns="" xmlns:p="three"><p:c/></b><p:d/><e/></a>"#,
    )
    .unwrap();
    let unbound = root.child(None, "b").unwrap();
    assert!(unbound.child(Some("three"), "c").is_some());
    assert!(root.child(Some("two"), "d").is_some());
    assert!(root.child(Some("one"), "e").is_some());
    for xml in [
        r#"<a><b xmlns:p="u"/><p:c/></a>"#,
        r#"<a><b xmlns:p="u"></b><c p:d="1"/></a>"#,
        r#"<a xmlns:p="u"><b xmlns:p=""><p:c/></b></a>"#,
        r#"<:a/>"#,
    ] {
        assert_error(parse_str(xml), &malformed());
    }
    let xinclude = r#"<a xmlns:xi="http://www.w3.org/2001/&#88;Include"><xi:include/></a>"#;
    assert_error(parse_str(xinclude), &h(Hostile::XmlInclude));
}

#[test]
fn shares_one_copy_of_each_namespace() {
    let default = "u".repeat(1 << 20);
    let prefixed = "v".repeat(1 << 16);
    let children = r#"<c p:x="1"/>"#.repeat(50_000);
    let xml = format!(
        r#"<r xmlns="{default}" xmlns:p="{prefixed}">{children}<c xmlns="{default}" xmlns:q="{prefixed}" q:x="1"/></r>"#
    );
    let root = parse_str(&xml).unwrap();
    let element_namespace = root.namespace.clone().unwrap();
    assert_eq!(*element_namespace, *default);
    let attribute_namespace = root
        .child(Some(&default), "c")
        .and_then(|child| child.attributes.first())
        .and_then(|attribute| attribute.namespace.clone())
        .unwrap();
    assert_eq!(*attribute_namespace, *prefixed);

    let mut seen = 0;
    for child in root.children.iter().filter_map(|node| match node {
        Node::Element(element) => Some(element),
        Node::Text(_) => None,
    }) {
        assert!(Rc::ptr_eq(
            child.namespace.as_ref().unwrap(),
            &element_namespace
        ));
        assert!(Rc::ptr_eq(
            child.attributes[0].namespace.as_ref().unwrap(),
            &attribute_namespace
        ));
        seen += 1;
    }
    assert_eq!(seen, 50_001);
}

fn texts(element: &Element) -> Vec<&str> {
    element
        .children
        .iter()
        .filter_map(|node| match node {
            Node::Text(text) => Some(text.as_str()),
            Node::Element(_) => None,
        })
        .collect()
}

#[test]
fn drops_whitespace_that_only_separates_elements() {
    let root = parse_str(
        "<r>\n  <a/>\r\n  <!-- c -->\n  <b> <c/> </b>\n  <d> </d><e>\n<!-- c --> </e>\n</r>",
    )
    .unwrap();
    assert!(texts(&root).is_empty());
    assert!(texts(root.child(None, "a").unwrap()).is_empty());
    assert!(texts(root.child(None, "b").unwrap()).is_empty());
    assert_eq!(root.child(None, "d").unwrap().text(), " ");
    assert_eq!(root.child(None, "e").unwrap().text(), "\n ");

    for (xml, expected) in [
        ("<a>  x  </a>", "  x  "),
        ("<a> &amp; </a>", " & "),
        ("<a> &#32; </a>", "   "),
        ("<a> <![CDATA[ ]]> </a>", "   "),
        ("<a> <!-- c --> x</a>", "  x"),
    ] {
        assert_eq!(texts(&parse_str(xml).unwrap()), [expected], "{xml}");
    }
    for (xml, expected) in [
        ("<a> &amp; <b/> </a>", " & "),
        ("<a> <![CDATA[x]]> <b/> </a>", " x "),
        ("<a> <b/> x</a>", " x"),
        ("<a>x <b/> </a>", "x "),
    ] {
        assert_eq!(texts(&parse_str(xml).unwrap()), [expected], "{xml}");
    }

    let nodes = |max_xml_nodes| Limits {
        max_xml_nodes,
        ..Limits::default()
    };
    assert!(parse(b"<a> <b/> <b/> </a>", &nodes(3), ENTRY).is_ok());
    assert!(parse(b"<a> </a>", &nodes(2), ENTRY).is_ok());
    assert_error(
        parse(b"<a> </a>", &nodes(1), ENTRY),
        &over(LimitKind::XmlNodes),
    );
    assert_error(
        parse(b"<a> &amp;</a>", &nodes(1), ENTRY),
        &over(LimitKind::XmlNodes),
    );
}

#[test]
fn reads_a_large_indented_encryption_document() {
    let data: String = (0..10_000)
        .map(|n| {
            format!(
                r#"  <enc:EncryptedData>
    <enc:EncryptionMethod Algorithm="http://www.w3.org/2001/04/xmlenc#aes256-cbc"/>
    <ds:KeyInfo>
      <ds:RetrievalMethod URI="license.lcpl#/encryption/content_key"/>
    </ds:KeyInfo>
    <enc:CipherData>
      <enc:CipherReference URI="OEBPS/{n}.xhtml"/>
    </enc:CipherData>
    <enc:EncryptionProperties>
      <enc:EncryptionProperty xmlns:comp="http://www.idpf.org/2016/encryption#compression">
        <comp:Compression Method="8" OriginalLength="1000"/>
      </enc:EncryptionProperty>
    </enc:EncryptionProperties>
  </enc:EncryptedData>
"#
            )
        })
        .collect();
    let document = format!(
        r#"<encryption xmlns="{CONTAINER_NS}" xmlns:enc="http://www.w3.org/2001/04/xmlenc#"
    xmlns:ds="http://www.w3.org/2000/09/xmldsig#">
{data}</encryption>"#
    );
    let root = parse_str(&document).unwrap();
    assert_eq!(root.children.len(), 10_000);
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

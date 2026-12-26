//! Reading XML documents within limits (publication analysis, Hostile input;
//! record 0018, decision 1).
//!
//! A document is read whole into a small owned tree. It is refused when it is
//! larger than [`Limits::max_document_bytes`], is not UTF-8 or UTF-16, declares
//! entities, uses XInclude, refers to an entity that is not predefined, or
//! goes over the depth, attribute or node limits. No entity is expanded and no
//! external resource is ever fetched.

use quick_xml::NsReader;
use quick_xml::XmlVersion;
use quick_xml::errors::Error as XmlError;
use quick_xml::escape::{EscapeError, resolve_xml_entity};
use quick_xml::events::{BytesStart, Event};
use quick_xml::name::{Namespace, ResolveResult};

use crate::error::{Hostile, LimitKind, PublicationError, Unreadable};
use crate::limits::{Limits, MAX_XML_DEPTH_CEILING};

#[cfg(test)]
mod tests;

/// The XInclude namespace, whose elements are refused.
const XINCLUDE: &str = "http://www.w3.org/2001/XInclude";

/// An element: its local name, the URI of its namespace, its attributes other
/// than namespace declarations, and its children in document order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Element {
    pub namespace: Option<String>,
    pub name: String,
    pub attributes: Vec<Attribute>,
    pub children: Vec<Node>,
}

/// An attribute: its local name, the URI of its namespace and its value with
/// references replaced.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Attribute {
    pub namespace: Option<String>,
    pub name: String,
    pub value: String,
}

/// A child of an element. Adjacent text, CDATA sections and references form
/// one text node.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Node {
    Element(Element),
    Text(String),
}

impl Element {
    /// The value of the attribute `name` in no namespace.
    pub fn attribute(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|a| a.namespace.is_none() && a.name == name)
            .map(|a| a.value.as_str())
    }

    /// The value of the attribute `name` in `namespace`.
    pub fn attribute_ns(&self, namespace: &str, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|a| a.namespace.as_deref() == Some(namespace) && a.name == name)
            .map(|a| a.value.as_str())
    }

    /// The child elements named `name` in `namespace`.
    pub fn children<'a>(
        &'a self,
        namespace: Option<&str>,
        name: &str,
    ) -> impl Iterator<Item = &'a Element> {
        self.children.iter().filter_map(move |node| match node {
            Node::Element(e) if e.namespace.as_deref() == namespace && e.name == name => Some(e),
            _ => None,
        })
    }

    /// The first child element named `name` in `namespace`.
    pub fn child(&self, namespace: Option<&str>, name: &str) -> Option<&Element> {
        self.children(namespace, name).next()
    }

    /// The direct text children, joined.
    pub fn text(&self) -> String {
        self.children
            .iter()
            .filter_map(|node| match node {
                Node::Text(t) => Some(t.as_str()),
                Node::Element(_) => None,
            })
            .collect()
    }
}

/// The encoding a document was found in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Encoding {
    Utf8,
    Utf16,
}

/// Parses `bytes`, the whole document of entry `entry`, and returns its root
/// element.
pub(crate) fn parse(
    bytes: &[u8],
    limits: &Limits,
    entry: Option<usize>,
) -> Result<Element, PublicationError> {
    if u64::try_from(bytes.len()).map_or(true, |len| len > limits.max_document_bytes) {
        return Err(limit(LimitKind::DocumentBytes));
    }
    let (text, encoding) = decode(bytes).ok_or_else(|| hostile(Hostile::XmlEncoding, entry))?;
    Parser::new(limits, entry).run(&text, encoding)
}

/// The text of the document and its encoding, or `None` when it is neither
/// UTF-8 nor UTF-16 with a byte-order mark, or holds a NUL.
fn decode(bytes: &[u8]) -> Option<(String, Encoding)> {
    let (text, encoding) = if let Some(body) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        (std::str::from_utf8(body).ok()?.to_owned(), Encoding::Utf8)
    } else if let Some(body) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        (utf16(body, u16::from_le_bytes)?, Encoding::Utf16)
    } else if let Some(body) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        (utf16(body, u16::from_be_bytes)?, Encoding::Utf16)
    } else {
        (std::str::from_utf8(bytes).ok()?.to_owned(), Encoding::Utf8)
    };
    (!text.contains('\0')).then_some((text, encoding))
}

fn utf16(body: &[u8], unit: fn([u8; 2]) -> u16) -> Option<String> {
    let (pairs, rest) = body.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    char::decode_utf16(pairs.iter().map(|pair| unit(*pair)))
        .collect::<Result<String, _>>()
        .ok()
}

/// Whether the `encoding` of the XML declaration names `found`.
fn declares(declared: &str, found: Encoding) -> bool {
    let names: &[&str] = match found {
        Encoding::Utf8 => &["UTF-8"],
        Encoding::Utf16 => &["UTF-16", "UTF-16LE", "UTF-16BE"],
    };
    names.iter().any(|name| name.eq_ignore_ascii_case(declared))
}

/// XML 1.0 §2.2, `Char`.
fn is_xml_char(c: char) -> bool {
    matches!(c, '\u{9}' | '\u{A}' | '\u{D}' | '\u{20}'..='\u{D7FF}' | '\u{E000}'..='\u{FFFD}' | '\u{10000}'..)
}

/// XML 1.0 §2.3, `S`.
fn is_xml_space(text: &str) -> bool {
    text.chars().all(|c| matches!(c, ' ' | '\t' | '\r' | '\n'))
}

fn limit(kind: LimitKind) -> PublicationError {
    PublicationError::LimitExceeded { kind }
}

fn hostile(kind: Hostile, entry: Option<usize>) -> PublicationError {
    PublicationError::Hostile { kind, entry }
}

/// The URI of a resolved namespace, `None` when unbound, or `Err` for an
/// undeclared prefix.
fn owned_namespace(resolved: ResolveResult<'_>) -> Result<Option<String>, ()> {
    match resolved {
        ResolveResult::Bound(Namespace(uri)) => Ok(Some(uri.to_owned())),
        ResolveResult::Unbound => Ok(None),
        ResolveResult::Unknown(_) => Err(()),
    }
}

/// Where the parser is in the document.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Phase {
    Prolog,
    Root,
    Epilog,
}

/// Builds the tree from the events, without recursion: the open elements are
/// on `stack`.
struct Parser<'l> {
    limits: &'l Limits,
    entry: Option<usize>,
    max_depth: usize,
    nodes: usize,
    stack: Vec<Element>,
    root: Option<Element>,
    phase: Phase,
    seen_event: bool,
    seen_doctype: bool,
}

impl<'l> Parser<'l> {
    fn new(limits: &'l Limits, entry: Option<usize>) -> Self {
        Self {
            limits,
            entry,
            max_depth: limits.max_xml_depth.min(MAX_XML_DEPTH_CEILING),
            nodes: 0,
            stack: Vec::new(),
            root: None,
            phase: Phase::Prolog,
            seen_event: false,
            seen_doctype: false,
        }
    }

    fn malformed(&self) -> PublicationError {
        PublicationError::Unreadable {
            kind: Unreadable::MalformedXml,
            entry: self.entry,
        }
    }

    fn hostile(&self, kind: Hostile) -> PublicationError {
        hostile(kind, self.entry)
    }

    fn xml_error(&self, error: &XmlError) -> PublicationError {
        match error {
            XmlError::Escape(EscapeError::UnrecognizedEntity(..)) => {
                self.hostile(Hostile::XmlUndeclaredEntity)
            }
            _ => self.malformed(),
        }
    }

    fn run(mut self, text: &str, encoding: Encoding) -> Result<Element, PublicationError> {
        let mut reader = NsReader::from_str(text);
        reader.config_mut().enable_all_checks(true);
        loop {
            let (namespace, event) = match reader.read_resolved_event() {
                Ok((resolved, event)) => (owned_namespace(resolved), event),
                Err(error) => return Err(self.xml_error(&error)),
            };
            let first = !self.seen_event;
            self.seen_event = true;
            match event {
                Event::Decl(decl) => {
                    if !first {
                        return Err(self.malformed());
                    }
                    match decl.encoding() {
                        None => {}
                        Some(Ok(declared)) if declares(&declared, encoding) => {}
                        Some(Ok(_)) => return Err(self.hostile(Hostile::XmlEncoding)),
                        Some(Err(_)) => return Err(self.malformed()),
                    }
                }
                Event::DocType(doctype) => {
                    if self.phase != Phase::Prolog || self.seen_doctype {
                        return Err(self.malformed());
                    }
                    self.seen_doctype = true;
                    if doctype.contains("<!ENTITY") {
                        return Err(self.hostile(Hostile::XmlEntityDeclaration));
                    }
                }
                Event::Start(start) => {
                    let element = self.element(&reader, namespace, &start)?;
                    self.open(element)?;
                }
                Event::Empty(start) => {
                    let element = self.element(&reader, namespace, &start)?;
                    self.open(element)?;
                    self.close()?;
                }
                Event::End(_) => self.close()?,
                Event::Text(t) => self.text(&t.xml10_content())?,
                Event::CData(c) => self.text(&c.xml10_content())?,
                Event::GeneralRef(r) => {
                    let resolved = match r.resolve_char_ref() {
                        Ok(Some(c)) if is_xml_char(c) => c.to_string(),
                        Ok(Some(_)) | Err(_) => return Err(self.malformed()),
                        Ok(None) => resolve_xml_entity(&r)
                            .ok_or_else(|| self.hostile(Hostile::XmlUndeclaredEntity))?
                            .to_owned(),
                    };
                    if self.phase != Phase::Root {
                        return Err(self.malformed());
                    }
                    self.text(&resolved)?;
                }
                Event::Comment(_) | Event::PI(_) => {}
                Event::Eof => break,
            }
        }
        if self.phase != Phase::Epilog {
            return Err(self.malformed());
        }
        self.root.take().ok_or_else(|| self.malformed())
    }

    fn element(
        &self,
        reader: &NsReader<&[u8]>,
        namespace: Result<Option<String>, ()>,
        start: &BytesStart<'_>,
    ) -> Result<Element, PublicationError> {
        let namespace = namespace.map_err(|()| self.malformed())?;
        if namespace.as_deref() == Some(XINCLUDE) {
            return Err(self.hostile(Hostile::XmlInclude));
        }
        let mut attributes = Vec::new();
        for (count, attribute) in start.attributes().enumerate() {
            if count >= self.limits.max_xml_attributes {
                return Err(limit(LimitKind::XmlAttributes));
            }
            let attribute = attribute.map_err(|_| self.malformed())?;
            if attribute.key.as_namespace_binding().is_some() {
                continue;
            }
            if attribute.value.contains('<') {
                return Err(self.malformed());
            }
            let (resolved, local) = reader.resolver().resolve_attribute(attribute.key);
            let namespace = owned_namespace(resolved).map_err(|()| self.malformed())?;
            let value = attribute
                .normalized_value_with(XmlVersion::Implicit1_0, 1, resolve_xml_entity)
                .map_err(|e| self.xml_error(&e))?;
            if !value.chars().all(is_xml_char) {
                return Err(self.malformed());
            }
            attributes.push(Attribute {
                namespace,
                name: local.as_ref().to_owned(),
                value: value.into_owned(),
            });
        }
        Ok(Element {
            namespace,
            name: start.local_name().as_ref().to_owned(),
            attributes,
            children: Vec::new(),
        })
    }

    fn count_node(&mut self) -> Result<(), PublicationError> {
        self.nodes = self.nodes.saturating_add(1);
        if self.nodes > self.limits.max_xml_nodes {
            return Err(limit(LimitKind::XmlNodes));
        }
        Ok(())
    }

    fn open(&mut self, element: Element) -> Result<(), PublicationError> {
        match self.phase {
            Phase::Prolog => self.phase = Phase::Root,
            Phase::Root => {}
            Phase::Epilog => return Err(self.malformed()),
        }
        if self.stack.len() >= self.max_depth {
            return Err(limit(LimitKind::XmlDepth));
        }
        self.count_node()?;
        self.stack.push(element);
        Ok(())
    }

    fn close(&mut self) -> Result<(), PublicationError> {
        let element = self.stack.pop().ok_or_else(|| self.malformed())?;
        match self.stack.last_mut() {
            Some(parent) => parent.children.push(Node::Element(element)),
            None => {
                self.root = Some(element);
                self.phase = Phase::Epilog;
            }
        }
        Ok(())
    }

    fn text(&mut self, text: &str) -> Result<(), PublicationError> {
        if self.phase != Phase::Root {
            return if is_xml_space(text) {
                Ok(())
            } else {
                Err(self.malformed())
            };
        }
        if text.is_empty() {
            return Ok(());
        }
        let extended = match self.stack.last_mut() {
            Some(parent) => match parent.children.last_mut() {
                Some(Node::Text(last)) => {
                    last.push_str(text);
                    true
                }
                _ => false,
            },
            None => return Err(self.malformed()),
        };
        if !extended {
            self.count_node()?;
            if let Some(parent) = self.stack.last_mut() {
                parent.children.push(Node::Text(text.to_owned()));
            }
        }
        Ok(())
    }
}

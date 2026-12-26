//! Reading the structure of an EPUB: its container, every package document,
//! an existing `encryption.xml` and the licence entry (publication analysis,
//! Order of work, steps 1 and 2).
//!
//! What is read here is shared by protection and inspection. Every XML
//! document goes through [`xml::parse`] and every reference through
//! [`path::resolve`]; errors carry the index of the entry being read.

use std::collections::HashSet;
use std::io::{Read, Seek};

use crate::epub::media::{
    self, COMPRESSION_NS, CONTAINER_NS, DC_NS, EPUB_MIMETYPE, OPF_NS, PACKAGE_MEDIA_TYPE,
    XMLDSIG_NS, XMLENC_NS,
};
use crate::error::{Hostile, PublicationError, Unreadable};
use crate::limits::Limits;
use crate::path::{self, Reference};
use crate::xml::{self, Element, Node};
use crate::zip_read::SafeArchive;

#[cfg(test)]
mod tests;

const MIMETYPE_PATH: &str = "mimetype";
const CONTAINER_PATH: &str = "META-INF/container.xml";
const ENCRYPTION_PATH: &str = "META-INF/encryption.xml";
const LICENSE_PATH: &str = "META-INF/license.lcpl";

/// The structure of an EPUB, by entry index in the central directory.
#[derive(Debug, Clone)]
pub(crate) struct EpubStructure {
    /// The `mimetype` entry, when there is one.
    pub mimetype_entry: Option<usize>,
    /// The renditions, in the order of the container's `rootfile`s.
    pub renditions: Vec<Rendition>,
    /// `META-INF/encryption.xml`, when there is one.
    pub encryption: Option<EncryptionXml>,
    /// `META-INF/license.lcpl`, when there is one.
    pub license_entry: Option<usize>,
}

/// One rendition: a package document and what it lists.
#[derive(Debug, Clone)]
pub(crate) struct Rendition {
    /// The entry name of the package document.
    pub package_path: String,
    /// The entry of the package document.
    pub package_entry: usize,
    /// The first non-empty `dc:title` of any `metadata`, trimmed.
    pub title: Option<String>,
    /// The manifest items that have an `href`, in document order.
    pub items: Vec<ManifestItem>,
    /// The ids an EPUB 2 `<meta name="cover">` names, local to this package
    /// document.
    pub cover_ids: HashSet<String>,
}

/// One manifest `item`.
#[derive(Debug, Clone)]
pub(crate) struct ManifestItem {
    /// Its `id`.
    pub id: Option<String>,
    /// What its `href` names once resolved.
    pub reference: Reference,
    /// The entry it names, when it is local and in the archive.
    pub entry: Option<usize>,
    /// Its `media-type`, normalised ([`media::normalise`]); `""` when absent.
    pub media_type: String,
    /// Its `properties`, split on ASCII whitespace.
    pub properties: Vec<String>,
}

/// An existing `META-INF/encryption.xml`.
#[derive(Debug, Clone)]
pub(crate) struct EncryptionXml {
    /// Its entry.
    pub entry: usize,
    /// Its `EncryptedData` children, in document order.
    pub data: Vec<EncryptedDataEntry>,
    /// Whether it has an `EncryptedKey` child.
    pub has_encrypted_key: bool,
    /// Whether it has a child element other than `EncryptedData` and
    /// `EncryptedKey`.
    pub has_other_children: bool,
}

/// One `EncryptedData` of `encryption.xml`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct EncryptedDataEntry {
    /// `EncryptionMethod/@Algorithm`.
    pub algorithm: Option<String>,
    /// `CipherData/CipherReference/@URI`, resolved from the container root.
    pub cipher_reference: String,
    /// The entry the reference names, when it is in the archive.
    pub entry: Option<usize>,
    /// `KeyInfo/RetrievalMethod/@URI`.
    pub retrieval_uri: Option<String>,
    /// `KeyInfo/RetrievalMethod/@Type`.
    pub retrieval_type: Option<String>,
    /// `Compression/@Method`.
    pub compression_method: Option<String>,
    /// `Compression/@OriginalLength`, when it is an unsigned integer.
    pub original_length: Option<u64>,
    /// Whether there is an `OriginalLength` that is not an unsigned integer.
    pub invalid_original_length: bool,
}

/// Reads the structure of the EPUB in `archive`, in this order: `mimetype`,
/// `META-INF/container.xml`, each package document, `META-INF/encryption.xml`
/// and `META-INF/license.lcpl`.
///
/// A `mimetype` other than `application/epub+zip`, trailing ASCII whitespace
/// aside, is [`Unreadable::InvalidMimetype`]; a missing one is accepted
/// (record 0018, decision 5). A manifest `href` that names no entry while an entry equal to
/// it after canonical normalisation and full case folding exists is
/// [`Hostile::AmbiguousReference`] of that entry (record 0018, decision 11).
pub(crate) fn read_structure<R: Read + Seek>(
    archive: &mut SafeArchive<R>,
    limits: &Limits,
) -> Result<EpubStructure, PublicationError> {
    let mimetype_entry = archive.find(MIMETYPE_PATH).map(|e| e.index);
    if let Some(index) = mimetype_entry
        && archive.read_document(index)?.trim_ascii_end() != EPUB_MIMETYPE
    {
        return Err(unreadable(Unreadable::InvalidMimetype, Some(index)));
    }

    let container_entry = archive
        .find(CONTAINER_PATH)
        .map(|e| e.index)
        .ok_or_else(|| unreadable(Unreadable::MissingContainer, None))?;
    let package_paths = read_container(archive, container_entry, limits)?;

    let mut renditions = Vec::with_capacity(package_paths.len());
    for package_path in package_paths {
        let package_entry = archive
            .find(&package_path)
            .map(|e| e.index)
            .ok_or_else(|| unreadable(Unreadable::MissingPackageDocument, Some(container_entry)))?;
        renditions.push(read_package(archive, package_path, package_entry, limits)?);
    }

    let encryption = match archive.find(ENCRYPTION_PATH).map(|e| e.index) {
        Some(entry) => Some(read_encryption(archive, entry, limits)?),
        None => None,
    };
    let license_entry = archive.find(LICENSE_PATH).map(|e| e.index);

    Ok(EpubStructure {
        mimetype_entry,
        renditions,
        encryption,
        license_entry,
    })
}

/// The entry names of the package documents `container.xml` lists, each
/// once, in order: the `full-path` of every `rootfile` whose `media-type` is
/// absent or that of a package document.
fn read_container<R: Read + Seek>(
    archive: &mut SafeArchive<R>,
    entry: usize,
    limits: &Limits,
) -> Result<Vec<String>, PublicationError> {
    let at = Some(entry);
    let root = xml::parse(&archive.read_document(entry)?, limits, at)?;
    if !is(&root, CONTAINER_NS, "container") {
        return Err(unreadable(Unreadable::MalformedXml, at));
    }
    let mut paths: Vec<String> = Vec::new();
    let mut listed = HashSet::new();
    let rootfiles = root
        .children(Some(CONTAINER_NS), "rootfiles")
        .flat_map(|rootfiles| rootfiles.children(Some(CONTAINER_NS), "rootfile"));
    for rootfile in rootfiles {
        let package_type = rootfile
            .attribute("media-type")
            .is_none_or(|media_type| media::normalise(media_type) == PACKAGE_MEDIA_TYPE);
        let Some(full_path) = rootfile.attribute("full-path") else {
            continue;
        };
        if !package_type {
            continue;
        }
        let Reference::Local(path) = path::resolve("", full_path, false, at)? else {
            return Err(hostile(Hostile::Reference, at));
        };
        if listed.insert(path.clone()) {
            paths.push(path);
        }
    }
    if paths.is_empty() {
        return Err(unreadable(Unreadable::MissingPackageDocument, at));
    }
    Ok(paths)
}

fn read_package<R: Read + Seek>(
    archive: &mut SafeArchive<R>,
    package_path: String,
    package_entry: usize,
    limits: &Limits,
) -> Result<Rendition, PublicationError> {
    let at = Some(package_entry);
    let root = xml::parse(&archive.read_document(package_entry)?, limits, at)?;
    if !is(&root, OPF_NS, "package") {
        return Err(unreadable(Unreadable::MalformedXml, at));
    }

    let metadata = || root.children(Some(OPF_NS), "metadata");
    let title = metadata()
        .flat_map(|metadata| metadata.children(Some(DC_NS), "title"))
        .map(|title| title.text().trim().to_owned())
        .find(|title| !title.is_empty());
    let cover_ids = metadata()
        .flat_map(|metadata| metadata.children(Some(OPF_NS), "meta"))
        .filter(|meta| meta.attribute("name") == Some("cover"))
        .filter_map(|meta| meta.attribute("content"))
        .map(str::to_owned)
        .collect();

    let base = path::directory_of(&package_path);
    let mut items = Vec::new();
    let manifest_items = root
        .children(Some(OPF_NS), "manifest")
        .flat_map(|manifest| manifest.children(Some(OPF_NS), "item"));
    for item in manifest_items {
        let Some(href) = item.attribute("href") else {
            continue;
        };
        let reference = path::resolve(base, href, true, at)?;
        let entry = match &reference {
            Reference::Local(name) => match archive.find(name) {
                Some(found) => Some(found.index),
                None => {
                    if let Some(near) = archive.find_caseless(name) {
                        return Err(hostile(Hostile::AmbiguousReference, Some(near.index)));
                    }
                    None
                }
            },
            Reference::Remote => None,
        };
        items.push(ManifestItem {
            id: item.attribute("id").map(str::to_owned),
            reference,
            entry,
            media_type: media::normalise(item.attribute("media-type").unwrap_or_default()),
            properties: item
                .attribute("properties")
                .unwrap_or_default()
                .split_ascii_whitespace()
                .map(str::to_owned)
                .collect(),
        });
    }

    Ok(Rendition {
        package_path,
        package_entry,
        title,
        items,
        cover_ids,
    })
}

fn read_encryption<R: Read + Seek>(
    archive: &mut SafeArchive<R>,
    entry: usize,
    limits: &Limits,
) -> Result<EncryptionXml, PublicationError> {
    let at = Some(entry);
    let root = xml::parse(&archive.read_document(entry)?, limits, at)?;
    if !is(&root, CONTAINER_NS, "encryption") {
        return Err(unreadable(Unreadable::MalformedXml, at));
    }
    let mut encryption = EncryptionXml {
        entry,
        data: Vec::new(),
        has_encrypted_key: false,
        has_other_children: false,
    };
    for child in root.children.iter().filter_map(|node| match node {
        Node::Element(element) => Some(element),
        Node::Text(_) => None,
    }) {
        if is(child, XMLENC_NS, "EncryptedData") {
            let data = read_encrypted_data(child, at)?;
            let entry = archive.find(&data.cipher_reference).map(|e| e.index);
            encryption.data.push(EncryptedDataEntry { entry, ..data });
        } else if is(child, XMLENC_NS, "EncryptedKey") {
            encryption.has_encrypted_key = true;
        } else {
            encryption.has_other_children = true;
        }
    }
    Ok(encryption)
}

/// One `EncryptedData`, with no entry looked up yet.
fn read_encrypted_data(
    data: &Element,
    at: Option<usize>,
) -> Result<EncryptedDataEntry, PublicationError> {
    let enc = Some(XMLENC_NS);
    let owned = |value: Option<&str>| value.map(str::to_owned);
    let algorithm = data
        .child(enc, "EncryptionMethod")
        .and_then(|method| method.attribute("Algorithm"));
    let retrieval = data
        .child(Some(XMLDSIG_NS), "KeyInfo")
        .and_then(|info| info.child(Some(XMLDSIG_NS), "RetrievalMethod"));
    let uri = data
        .child(enc, "CipherData")
        .and_then(|cipher| cipher.child(enc, "CipherReference"))
        .and_then(|reference| reference.attribute("URI"))
        .ok_or_else(|| unreadable(Unreadable::MalformedXml, at))?;
    let Reference::Local(cipher_reference) = path::resolve("", uri, false, at)? else {
        return Err(hostile(Hostile::Reference, at));
    };
    let compression = data
        .children(enc, "EncryptionProperties")
        .flat_map(|properties| properties.children(enc, "EncryptionProperty"))
        .find_map(|property| property.child(Some(COMPRESSION_NS), "Compression"));
    let declared_length = compression.and_then(|c| c.attribute("OriginalLength"));
    let original_length = declared_length.and_then(|length| length.parse().ok());
    Ok(EncryptedDataEntry {
        algorithm: owned(algorithm),
        cipher_reference,
        entry: None,
        retrieval_uri: owned(retrieval.and_then(|r| r.attribute("URI"))),
        retrieval_type: owned(retrieval.and_then(|r| r.attribute("Type"))),
        compression_method: owned(compression.and_then(|c| c.attribute("Method"))),
        original_length,
        invalid_original_length: declared_length.is_some() && original_length.is_none(),
    })
}

fn is(element: &Element, namespace: &str, name: &str) -> bool {
    element.namespace.as_deref() == Some(namespace) && element.name == name
}

fn unreadable(kind: Unreadable, entry: Option<usize>) -> PublicationError {
    PublicationError::Unreadable { kind, entry }
}

fn hostile(kind: Hostile, entry: Option<usize>) -> PublicationError {
    PublicationError::Hostile { kind, entry }
}

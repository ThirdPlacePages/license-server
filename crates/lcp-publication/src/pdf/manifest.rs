//! `manifest.json` of an LCP for PDF package: the one we write (publication
//! analysis, LCP for PDF) and what we read from any.

use std::io;

use lcp_crypto::profile::AES256_CBC_URI;
use lcp_protocol::json::{self, Number, Object, Value};
use serde_json::json;

use crate::error::{PublicationError, Unreadable};
use crate::limits::Limits;

use super::{BOOK_TYPE, CONTEXT, CoverType, LCP_SCHEME, PDF_MEDIA_TYPE, PDF_PROFILE, PUBLICATION};

/// The manifest of a package whose PDF was `length` bytes long.
pub(super) fn write(
    title: &str,
    number_of_pages: u32,
    length: u64,
    cover: Option<CoverType>,
) -> Result<Vec<u8>, PublicationError> {
    let mut manifest = json!({
        "@context": CONTEXT,
        "metadata": {
            "@type": BOOK_TYPE,
            "title": title,
            "numberOfPages": number_of_pages,
            "conformsTo": PDF_PROFILE,
        },
        "readingOrder": [{
            "href": PUBLICATION,
            "type": PDF_MEDIA_TYPE,
            "size": length,
            "properties": { "encrypted": {
                "scheme": LCP_SCHEME,
                "algorithm": AES256_CBC_URI,
                "originalLength": length,
            } },
        }],
    });
    if let Some(cover) = cover
        && let Some(members) = manifest.as_object_mut()
    {
        members.insert(
            "resources".to_owned(),
            json!([{ "href": cover.entry_name(), "type": cover.media_type(), "rel": "cover" }]),
        );
    }
    serde_json::to_vec(&manifest)
        .map_err(|_| PublicationError::Io(io::Error::other("the manifest could not be serialised")))
}

/// What we read from a manifest.
pub(super) struct Manifest {
    pub title: Option<String>,
    pub number_of_pages: Option<u32>,
    pub reading_order: Vec<Link>,
    /// The `href` of the first resource whose `rel` is `cover`.
    pub cover: Option<String>,
    /// Whether `readingOrder` and every member of its links that we read have
    /// the expected JSON type.
    pub well_typed: bool,
}

/// A link of `readingOrder`, with the members that are absent or of another
/// JSON type as `None`.
pub(super) struct Link {
    pub href: Option<String>,
    pub media_type: Option<String>,
    pub size: Option<u64>,
    pub scheme: Option<String>,
    pub algorithm: Option<String>,
    pub original_length: Option<u64>,
    /// Whether `properties.encrypted.compression` is there and is not `none`.
    pub compressed: bool,
}

/// Reads the manifest held by entry `entry`, refusing what is not strict JSON
/// (record 0017) or not an object.
pub(super) fn read(
    bytes: &[u8],
    limits: &Limits,
    entry: usize,
) -> Result<Manifest, PublicationError> {
    let malformed = || PublicationError::Unreadable {
        kind: Unreadable::MalformedManifest,
        entry: Some(entry),
    };
    let json_limits = json::Limits {
        max_bytes: usize::try_from(limits.max_document_bytes).unwrap_or(usize::MAX),
        max_depth: limits.max_xml_depth,
    };
    let document = json::parse(bytes, json_limits).map_err(|_| malformed())?;
    let root = document.as_object().ok_or_else(malformed)?;
    let metadata = root.get("metadata").and_then(Value::as_object);

    let mut well_typed = true;
    let reading_order = member(Some(root), "readingOrder", Value::as_array, &mut well_typed)
        .unwrap_or_default()
        .iter()
        .map(|value| link(value, &mut well_typed))
        .collect();

    Ok(Manifest {
        title: metadata
            .and_then(|metadata| metadata.get("title"))
            .and_then(string),
        number_of_pages: metadata
            .and_then(|metadata| metadata.get("numberOfPages"))
            .and_then(integer)
            .and_then(|pages| u32::try_from(pages).ok()),
        reading_order,
        cover: root
            .get("resources")
            .and_then(Value::as_array)
            .and_then(cover),
        well_typed,
    })
}

fn link(value: &Value, well_typed: &mut bool) -> Link {
    let link = value.as_object();
    *well_typed &= link.is_some();
    let properties = member(link, "properties", Value::as_object, well_typed);
    let encrypted = member(properties, "encrypted", Value::as_object, well_typed);
    Link {
        href: member(link, "href", string, well_typed),
        media_type: member(link, "type", string, well_typed),
        size: member(link, "size", integer, well_typed),
        scheme: member(encrypted, "scheme", string, well_typed),
        algorithm: member(encrypted, "algorithm", string, well_typed),
        original_length: member(encrypted, "originalLength", integer, well_typed),
        compressed: encrypted
            .and_then(|encrypted| encrypted.get("compression"))
            .is_some_and(|compression| compression.as_str() != Some("none")),
    }
}

/// The member `name` of `object` as `read` gives it. A member that is there
/// and that `read` cannot give clears `well_typed`.
fn member<'a, T>(
    object: Option<&'a Object>,
    name: &str,
    read: impl FnOnce(&'a Value) -> Option<T>,
    well_typed: &mut bool,
) -> Option<T> {
    let value = read(object?.get(name)?);
    *well_typed &= value.is_some();
    value
}

fn string(value: &Value) -> Option<String> {
    value.as_str().map(str::to_owned)
}

fn integer(value: &Value) -> Option<u64> {
    value.as_number().and_then(Number::as_u64)
}

fn cover(resources: &[Value]) -> Option<String> {
    let is_cover = |rel: &Value| match rel {
        Value::Array(values) => values.iter().any(|value| value.as_str() == Some("cover")),
        value => value.as_str() == Some("cover"),
    };
    resources
        .iter()
        .filter_map(Value::as_object)
        .filter(|link| link.get("rel").is_some_and(is_cover))
        .find_map(|link| link.get("href").and_then(string))
}

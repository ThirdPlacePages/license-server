//! The limits that bound what reading a publication may cost (record 0013,
//! Size and processing limits; record 0018, decision 1).

/// The number of inflated bytes past which [`Limits::max_ratio`] is checked.
pub const RATIO_FLOOR_BYTES: u64 = 1 << 20;

/// The deepest XML nesting accepted, whatever [`Limits::max_xml_depth`] says.
pub const MAX_XML_DEPTH_CEILING: usize = 256;

/// The limits a publication is read within. An operator may raise or lower
/// each one. Every limit must be positive: zero refuses publications that any
/// positive value would accept, down to all of them.
///
/// Going over [`Limits::max_input_bytes`] is
/// [`InputTooLarge`](crate::error::PublicationError::InputTooLarge); going
/// over any other is
/// [`LimitExceeded`](crate::error::PublicationError::LimitExceeded) with the
/// matching [`LimitKind`](crate::error::LimitKind). Parse time is not limited.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The length of the input, in bytes. Over it: `InputTooLarge`.
    pub max_input_bytes: u64,
    /// The number of entries in the archive. Over it: `LimitKind::Entries`.
    pub max_entries: usize,
    /// The inflated size of one entry, in bytes. Over it:
    /// `LimitKind::EntryBytes`.
    pub max_entry_bytes: u64,
    /// The size of all the content, in bytes: what is inflated from the input,
    /// and what decryption writes. Over it: `LimitKind::TotalBytes`.
    pub max_total_bytes: u64,
    /// The inflated bytes allowed per compressed byte, checked once more than
    /// [`RATIO_FLOOR_BYTES`] are inflated. Over it: `LimitKind::Ratio`.
    pub max_ratio: u64,
    /// The size of an XML or JSON document read whole, in bytes. Over it:
    /// `LimitKind::DocumentBytes`.
    pub max_document_bytes: u64,
    /// The nesting depth of an XML document, never more than
    /// [`MAX_XML_DEPTH_CEILING`]. Over it: `LimitKind::XmlDepth`. The nesting
    /// of a PDF package's `manifest.json` is held to the same value, and a
    /// deeper one is a malformed manifest.
    pub max_xml_depth: usize,
    /// The number of attributes of one XML element. Over it:
    /// `LimitKind::XmlAttributes`.
    pub max_xml_attributes: usize,
    /// The number of elements and text nodes of one XML document. Over it:
    /// `LimitKind::XmlNodes`.
    pub max_xml_nodes: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            max_input_bytes: 1 << 30,
            max_entries: 10_000,
            max_entry_bytes: 1 << 30,
            max_total_bytes: 4 << 30,
            max_ratio: 200,
            max_document_bytes: 16 << 20,
            max_xml_depth: 32,
            max_xml_attributes: 64,
            max_xml_nodes: 100_000,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_limits() {
        let gib: u64 = 1024 * 1024 * 1024;
        assert_eq!(
            Limits::default(),
            Limits {
                max_input_bytes: gib,
                max_entries: 10_000,
                max_entry_bytes: gib,
                max_total_bytes: 4 * gib,
                max_ratio: 200,
                max_document_bytes: 16 * 1024 * 1024,
                max_xml_depth: 32,
                max_xml_attributes: 64,
                max_xml_nodes: 100_000,
            }
        );
        assert_eq!(RATIO_FLOOR_BYTES, 1024 * 1024);
        assert_eq!(MAX_XML_DEPTH_CEILING, 256);
    }
}

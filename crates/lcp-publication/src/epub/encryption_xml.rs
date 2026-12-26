//! Writing `META-INF/encryption.xml` (LCP §2.2; publication analysis,
//! `META-INF/encryption.xml`; record 0018, decision 4).
//!
//! The document is written without whitespace between elements: every text
//! node counts towards [`Limits::max_xml_nodes`](crate::limits::Limits), and
//! indentation would leave a publication of a few thousand resources too large
//! for the default.

use lcp_crypto::profile::AES256_CBC_URI;
use quick_xml::escape::escape;

use crate::epub::media::{
    COMPRESSION_NS, CONTAINER_NS, LCP_RETRIEVAL_TYPE, LCP_RETRIEVAL_URI, XMLDSIG_NS, XMLENC_NS,
};
use crate::epub::structure::EncryptedDataEntry;
use crate::path;

/// A resource that protection encrypted.
#[derive(Debug, Clone)]
pub(crate) struct LcpEntry {
    /// Its entry name.
    pub path: String,
    /// Whether it was deflated before it was encrypted.
    pub deflated: bool,
    /// Its size before compression and encryption.
    pub original_length: u64,
}

/// The `encryption.xml` of a protected EPUB: each kept font obfuscation with
/// its algorithm and reference only, then one LCP entry per encrypted
/// resource (LCP-2.2-1, LCP-2.2-5 to LCP-2.2-9).
pub(crate) fn write(obfuscations: &[EncryptedDataEntry], lcp: &[LcpEntry]) -> String {
    let mut xml = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <encryption xmlns=\"{CONTAINER_NS}\" xmlns:enc=\"{XMLENC_NS}\" \
         xmlns:ds=\"{XMLDSIG_NS}\">"
    );
    for obfuscation in obfuscations {
        let algorithm = escape(obfuscation.algorithm.as_deref().unwrap_or_default());
        let uri = cipher_reference(&obfuscation.cipher_reference);
        xml.push_str(&format!(
            "<enc:EncryptedData>\
             <enc:EncryptionMethod Algorithm=\"{algorithm}\"/>\
             <enc:CipherData><enc:CipherReference URI=\"{uri}\"/></enc:CipherData>\
             </enc:EncryptedData>"
        ));
    }
    for entry in lcp {
        let uri = cipher_reference(&entry.path);
        let method = if entry.deflated { "8" } else { "0" };
        let length = entry.original_length;
        xml.push_str(&format!(
            "<enc:EncryptedData>\
             <enc:EncryptionMethod Algorithm=\"{AES256_CBC_URI}\"/>\
             <ds:KeyInfo>\
             <ds:RetrievalMethod URI=\"{LCP_RETRIEVAL_URI}\" Type=\"{LCP_RETRIEVAL_TYPE}\"/>\
             </ds:KeyInfo>\
             <enc:CipherData><enc:CipherReference URI=\"{uri}\"/></enc:CipherData>\
             <enc:EncryptionProperties>\
             <enc:EncryptionProperty xmlns:comp=\"{COMPRESSION_NS}\">\
             <comp:Compression Method=\"{method}\" OriginalLength=\"{length}\"/>\
             </enc:EncryptionProperty>\
             </enc:EncryptionProperties>\
             </enc:EncryptedData>"
        ));
    }
    xml.push_str("</encryption>\n");
    xml
}

/// The entry name `name` as an escaped `CipherReference/@URI` value.
fn cipher_reference(name: &str) -> String {
    escape(path::encode(name)).into_owned()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::limits::Limits;
    use crate::xml;

    #[test]
    fn largest_archive_stays_within_the_default_xml_limits() {
        let limits = Limits::default();
        let entries: Vec<LcpEntry> = (0..limits.max_entries)
            .map(|n| LcpEntry {
                path: format!("OEBPS/text/chapter{n}.xhtml"),
                deflated: true,
                original_length: 1 << 30,
            })
            .collect();
        let document = write(&[], &entries);
        assert!(xml::parse(document.as_bytes(), &limits, None).is_ok());
    }
}

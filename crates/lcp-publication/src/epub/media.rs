//! Media types, algorithms and namespaces of an EPUB (publication analysis,
//! Compression before encryption and AMB-PUB-1; record 0018, decision 3).

/// The media type of an NCX document (LCP-2.1-5).
pub(crate) const NCX_MEDIA_TYPE: &str = "application/x-dtbncx+xml";
/// The media type of a package document (OCF §3.5.1).
pub(crate) const PACKAGE_MEDIA_TYPE: &str = "application/oebps-package+xml";
/// The contents of the `mimetype` file (OCF §4.3).
pub(crate) const EPUB_MIMETYPE: &[u8] = b"application/epub+zip";

/// The IDPF font obfuscation algorithm (OCF §5.4).
pub(crate) const IDPF_OBFUSCATION: &str = "http://www.idpf.org/2008/embedding";
/// Adobe's font obfuscation algorithm (publication analysis, AMB-PUB-2).
pub(crate) const ADOBE_OBFUSCATION: &str = "http://ns.adobe.com/pdf/enc#RC";

/// The `RetrievalMethod/@URI` of an LCP resource (LCP-2.2-8).
pub(crate) const LCP_RETRIEVAL_URI: &str = "license.lcpl#/encryption/content_key";
/// The `RetrievalMethod/@Type` of an LCP resource (LCP-2.2-9).
pub(crate) const LCP_RETRIEVAL_TYPE: &str = "http://readium.org/2014/01/lcp#EncryptedContentKey";

/// The OCF container namespace, of `container.xml` and `encryption.xml`.
pub(crate) const CONTAINER_NS: &str = "urn:oasis:names:tc:opendocument:xmlns:container";
/// The OPF namespace, of package documents.
pub(crate) const OPF_NS: &str = "http://www.idpf.org/2007/opf";
/// The Dublin Core namespace, of `dc:title`.
pub(crate) const DC_NS: &str = "http://purl.org/dc/elements/1.1/";
/// The XML Encryption namespace.
pub(crate) const XMLENC_NS: &str = "http://www.w3.org/2001/04/xmlenc#";
/// The XML Signature namespace, of `KeyInfo`.
pub(crate) const XMLDSIG_NS: &str = "http://www.w3.org/2000/09/xmldsig#";
/// The namespace of the `Compression` element (OCF §3.5.2.2.1).
pub(crate) const COMPRESSION_NS: &str = "http://www.idpf.org/2016/encryption#compression";

/// `media_type` without its parameters and surrounding spaces, in ASCII
/// lower case: `"Text/HTML; charset=utf-8"` gives `"text/html"`.
pub(crate) fn normalise(media_type: &str) -> String {
    let essence = media_type.split(';').next().unwrap_or_default();
    essence.trim().to_ascii_lowercase()
}

/// Whether a normalised media type is Codec, stored without Deflate before
/// encryption (LCP-2.2-4; publication analysis, AMB-PUB-1). Unknown types
/// are Non-Codec.
pub(crate) fn is_codec(normalised: &str) -> bool {
    normalised.starts_with("audio/")
        || normalised.starts_with("video/")
        || matches!(
            normalised,
            "image/png"
                | "image/jpeg"
                | "image/gif"
                | "image/webp"
                | "image/avif"
                | "image/jxl"
                | "font/woff"
                | "font/woff2"
                | "application/font-woff"
                | "application/pdf"
                | "application/zip"
        )
}

/// Whether a normalised media type is a font's (record 0018, decision 3).
pub(crate) fn is_font(normalised: &str) -> bool {
    normalised.starts_with("font/")
        || matches!(
            normalised,
            "application/font-sfnt"
                | "application/font-woff"
                | "application/font-woff2"
                | "application/vnd.ms-opentype"
                | "application/x-font-ttf"
                | "application/x-font-otf"
                | "application/x-font-truetype"
                | "application/x-font-opentype"
                | "application/x-font-woff"
                | "application/x-font-woff2"
                | "application/x-otf"
        )
}

/// Whether the resource `name`, of normalised media type `normalised`, is a font
/// that an obfuscation entry may name: its media type is a font's, or it is
/// `application/octet-stream` and `name` has a font's extension (record 0018,
/// decision 3).
pub(crate) fn may_be_obfuscated(normalised: &str, name: &str) -> bool {
    is_font(normalised)
        || (normalised == "application/octet-stream"
            && name.rsplit_once('.').is_some_and(|(_, extension)| {
                ["ttf", "otf", "woff", "woff2"]
                    .iter()
                    .any(|font| font.eq_ignore_ascii_case(extension))
            }))
}

/// Whether `algorithm` is a font obfuscation algorithm, IDPF's or Adobe's.
pub(crate) fn is_obfuscation(algorithm: &str) -> bool {
    algorithm == IDPF_OBFUSCATION || algorithm == ADOBE_OBFUSCATION
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalises() {
        assert_eq!(normalise(" Text/HTML ; charset=utf-8"), "text/html");
        assert_eq!(normalise("image/PNG"), "image/png");
        assert_eq!(normalise(""), "");
    }

    #[test]
    fn classes() {
        for codec in [
            "audio/mpeg",
            "video/mp4",
            "image/png",
            "image/jxl",
            "font/woff2",
        ] {
            assert!(is_codec(codec), "{codec}");
        }
        for other in [
            "application/xhtml+xml",
            "text/css",
            "image/svg+xml",
            "font/otf",
            "",
        ] {
            assert!(!is_codec(other), "{other}");
        }
        for font in [
            "font/otf",
            "application/vnd.ms-opentype",
            "application/x-font-ttf",
            "application/x-font-woff",
            "application/font-woff2",
            "application/x-font-woff2",
            "application/x-otf",
        ] {
            assert!(is_font(font), "{font}");
        }
        for name in ["a.ttf", "b/c.OTF", "d.Woff", "e.wOfF2"] {
            assert!(
                may_be_obfuscated("application/octet-stream", name),
                "{name}"
            );
            assert!(!may_be_obfuscated("application/xhtml+xml", name), "{name}");
        }
        for name in ["a.bin", "ttf", "a.ttf.xhtml", "a.ttf/b", "a.ttc", ""] {
            assert!(
                !may_be_obfuscated("application/octet-stream", name),
                "{name}"
            );
        }
        assert!(may_be_obfuscated("font/ttf", "a.bin"));
        for other in [
            "application/xhtml+xml",
            "image/png",
            "application/octet-stream",
        ] {
            assert!(!is_font(other), "{other}");
        }
        assert!(is_obfuscation(IDPF_OBFUSCATION) && is_obfuscation(ADOBE_OBFUSCATION));
        assert!(!is_obfuscation(
            "http://www.w3.org/2001/04/xmlenc#aes256-cbc"
        ));
    }
}

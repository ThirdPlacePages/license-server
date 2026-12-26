//! Sample EPUBs, built in code, with knobs to make them odd or hostile.

use std::io::{Cursor, Write};

use zip::CompressionMethod;
use zip::write::SimpleFileOptions;

use crate::png::{jpeg_stub, png_1x1};

/// Path of the package document of the first rendition.
pub const PACKAGE_PATH: &str = "OEBPS/package.opf";

const MIMETYPE_PATH: &str = "mimetype";
const MIMETYPE: &[u8] = b"application/epub+zip";
const CONTAINER_PATH: &str = "META-INF/container.xml";
const ENCRYPTION_PATH: &str = "META-INF/encryption.xml";
const LICENSE_PATH: &str = "META-INF/license.lcpl";
const DISPLAY_OPTIONS_PATH: &str = "META-INF/com.apple.ibooks.display-options.xml";

const PACKAGE_MEDIA_TYPE: &str = "application/oebps-package+xml";
const NCX_MEDIA_TYPE: &str = "application/x-dtbncx+xml";
const XHTML_MEDIA_TYPE: &str = "application/xhtml+xml";

const IDENTIFIER: &str = "urn:uuid:7f2c1a44-5d0e-4b8a-9c3f-2a6b1e8d4c10";
const TITLE: &str = "lcp-test-support sample";

/// The third chapter: its name needs percent-encoding in a URL.
const CHAPTER_3_PATH: &str = "OEBPS/text/chapitre 3 \u{e9}.xhtml";
const CHAPTER_3_HREF: &str = "text/chapitre%203%20%C3%A9.xhtml";

/// How an entry is written into the ZIP.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    /// Stored, method 0.
    Stored,
    /// Deflate, method 8.
    Deflated,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Version {
    Epub2,
    Epub3,
}

#[derive(Debug, Clone)]
struct Item {
    id: String,
    href: String,
    media_type: String,
    properties: Option<String>,
}

#[derive(Debug, Clone)]
enum Content {
    Bytes(Vec<u8>),
    /// `META-INF/container.xml`, generated from the renditions.
    Container,
    /// The first package document, generated from the listed items.
    Package,
    /// Removed from the archive; a listing stays in the manifest.
    Absent,
}

#[derive(Debug, Clone)]
struct Entry {
    path: String,
    content: Content,
    method: Method,
    item: Option<Item>,
}

/// An EPUB to build: the `mimetype` file, then an ordered list of entries, some
/// of them listed in the manifest of the first package document.
///
/// `META-INF/container.xml` and the first package document are generated when
/// the archive is built, unless replaced.
#[derive(Debug, Clone)]
pub struct EpubBuilder {
    version: Version,
    mimetype: Option<Vec<u8>>,
    entries: Vec<Entry>,
    spine: Vec<String>,
    other_renditions: Vec<String>,
    added_items: u32,
}

impl EpubBuilder {
    /// A valid EPUB 3 with one of each kind of resource LCP §2.1 keeps clear,
    /// among others that are encrypted.
    ///
    /// Under `OEBPS/`: `nav.xhtml`, `toc.ncx`, `images/cover.png` (the cover),
    /// `images/figure.png`, `css/style.css`, `text/chapter1.xhtml` and
    /// `text/chapter2.xhtml` (the same bytes), `text/chapitre 3 é.xhtml`,
    /// `text/empty.xhtml` (no bytes, not in the spine), `fonts/font.otf` and
    /// `audio/clip.mp3` (arbitrary bytes). Also one file no manifest lists,
    /// `META-INF/com.apple.ibooks.display-options.xml`. Images, audio and the
    /// font are stored, the rest deflated.
    pub fn epub3() -> Self {
        let chapters = [
            ("text/chapter1.xhtml", "Chapter 1"),
            ("text/chapter2.xhtml", "Chapter 2"),
            (CHAPTER_3_HREF, "Chapitre 3 \u{e9}"),
        ];
        let chapter = xhtml3("Chapter", CHAPTER_BODY);
        let mut builder = Self::skeleton(Version::Epub3);
        builder.listed("nav", "nav.xhtml", XHTML_MEDIA_TYPE, &nav(&chapters));
        builder.set_properties("nav", "nav");
        builder.listed("ncx", "toc.ncx", NCX_MEDIA_TYPE, &ncx(&chapters));
        builder.listed("cover", "images/cover.png", "image/png", &png_1x1());
        builder.set_properties("cover", "cover-image");
        builder.listed("figure", "images/figure.png", "image/png", &png_1x1());
        builder.listed("css", "css/style.css", "text/css", STYLE.as_bytes());
        for (id, path) in [
            ("chapter1", "text/chapter1.xhtml"),
            ("chapter2", "text/chapter2.xhtml"),
        ] {
            builder.listed(id, path, XHTML_MEDIA_TYPE, chapter.as_bytes());
        }
        builder.listed_at(
            "chapter3",
            CHAPTER_3_PATH,
            CHAPTER_3_HREF,
            XHTML_MEDIA_TYPE,
            xhtml3("Chapitre 3 \u{e9}", CHAPTER_3_BODY).as_bytes(),
        );
        builder.listed("empty", "text/empty.xhtml", XHTML_MEDIA_TYPE, &[]);
        builder.listed("font", "fonts/font.otf", "font/otf", &arbitrary(b"OTTO"));
        builder.listed("audio", "audio/clip.mp3", "audio/mpeg", &arbitrary(b"ID3"));
        builder.spine = ["chapter1", "chapter2", "chapter3"]
            .map(String::from)
            .to_vec();
        builder.entry(
            DISPLAY_OPTIONS_PATH,
            DISPLAY_OPTIONS.as_bytes(),
            Method::Deflated,
        )
    }

    /// A valid EPUB 2: the cover is the JPEG stub `OEBPS/images/cover.jpg`,
    /// named by `<meta name="cover" content="cover"/>`; an NCX, no navigation
    /// document, two chapters.
    pub fn epub2() -> Self {
        let chapters = [
            ("text/chapter1.xhtml", "Chapter 1"),
            ("text/chapter2.xhtml", "Chapter 2"),
        ];
        let mut builder = Self::skeleton(Version::Epub2);
        builder.listed("cover", "images/cover.jpg", "image/jpeg", &jpeg_stub());
        builder.listed("ncx", "toc.ncx", NCX_MEDIA_TYPE, &ncx(&chapters));
        for (id, (path, title)) in ["chapter1", "chapter2"].into_iter().zip(chapters) {
            builder.listed(id, path, XHTML_MEDIA_TYPE, xhtml2(title).as_bytes());
        }
        builder.spine = ["chapter1", "chapter2"].map(String::from).to_vec();
        builder
    }

    /// Adds the entry `path_in_zip` and lists it in the first package document
    /// as `href`, written as given. Images other than SVG, audio, video and
    /// fonts are stored, everything else deflated. An entry already at `path_in_zip` is replaced,
    /// and keeps its `id` if it was listed. An added item is not in the spine.
    #[must_use]
    pub fn item(
        mut self,
        path_in_zip: &str,
        href: &str,
        media_type: &str,
        properties: Option<&str>,
        bytes: impl AsRef<[u8]>,
    ) -> Self {
        let id = match self.find(path_in_zip).and_then(|entry| entry.item.as_ref()) {
            Some(item) => item.id.clone(),
            None => {
                self.added_items += 1;
                format!("added{}", self.added_items)
            }
        };
        let item = Item {
            id,
            href: href.to_owned(),
            media_type: media_type.to_owned(),
            properties: properties.map(str::to_owned),
        };
        let content = Content::Bytes(bytes.as_ref().to_vec());
        let entry = self.upsert(path_in_zip, content, method_for(media_type));
        entry.item = Some(item);
        self
    }

    /// Adds an entry without listing it, or replaces the bytes and method of
    /// the entry at `path`, whose listing stays. For `mimetype`, which is
    /// always written first and stored, `method` is ignored.
    #[must_use]
    pub fn entry(mut self, path: &str, bytes: impl AsRef<[u8]>, method: Method) -> Self {
        let bytes = bytes.as_ref().to_vec();
        if path == MIMETYPE_PATH {
            self.mimetype = Some(bytes);
        } else {
            self.upsert(path, Content::Bytes(bytes), method);
        }
        self
    }

    /// Removes the entry at `path` from the archive. A manifest item listing it
    /// stays, which also makes an item whose entry is absent.
    ///
    /// # Panics
    ///
    /// Panics if there is no entry at `path`.
    #[must_use]
    pub fn remove(mut self, path: &str) -> Self {
        if path == MIMETYPE_PATH {
            self.mimetype = None;
        } else {
            self.entries
                .iter_mut()
                .find(|entry| entry.path == path)
                .expect("the entry to remove exists")
                .content = Content::Absent;
        }
        self
    }

    /// Sets the bytes of the `mimetype` file, or leaves it out.
    #[must_use]
    pub fn mimetype(mut self, bytes: Option<&[u8]>) -> Self {
        self.mimetype = bytes.map(<[u8]>::to_vec);
        self
    }

    /// Replaces `META-INF/container.xml`.
    #[must_use]
    pub fn container_xml(self, xml: &str) -> Self {
        self.entry(CONTAINER_PATH, xml, Method::Deflated)
    }

    /// Replaces the first package document; listed items no longer appear in
    /// it.
    #[must_use]
    pub fn package_document(self, opf_xml: &str) -> Self {
        self.entry(PACKAGE_PATH, opf_xml, Method::Deflated)
    }

    /// Adds another rendition: a `rootfile` in the generated `container.xml`,
    /// with `package_path` as its `full-path`, and the package document.
    #[must_use]
    pub fn second_rendition(mut self, package_path: &str, opf_xml: &str) -> Self {
        self.other_renditions.push(package_path.to_owned());
        self.entry(package_path, opf_xml, Method::Deflated)
    }

    /// Adds or replaces `META-INF/encryption.xml`.
    #[must_use]
    pub fn encryption_xml(self, xml: &str) -> Self {
        self.entry(ENCRYPTION_PATH, xml, Method::Deflated)
    }

    /// Adds or replaces `META-INF/license.lcpl`.
    #[must_use]
    pub fn license(self, bytes: impl AsRef<[u8]>) -> Self {
        self.entry(LICENSE_PATH, bytes, Method::Deflated)
    }

    /// The ZIP archive: `mimetype` first and stored, then the entries in order.
    pub fn build(&self) -> Vec<u8> {
        let mut writer = zip::ZipWriter::new(Cursor::new(Vec::new()));
        for (path, bytes, method) in self.files() {
            let method = match method {
                Method::Stored => CompressionMethod::Stored,
                Method::Deflated => CompressionMethod::Deflated,
            };
            let options = SimpleFileOptions::default().compression_method(method);
            writer
                .start_file(path, options)
                .expect("the entry is started");
            writer
                .write_all(&bytes)
                .expect("writing to memory succeeds");
        }
        writer
            .finish()
            .expect("the archive is finished")
            .into_inner()
    }

    /// Every file [`EpubBuilder::build`] writes, in order, uncompressed.
    pub fn entries(&self) -> Vec<(String, Vec<u8>)> {
        self.files()
            .into_iter()
            .map(|(path, bytes, _)| (path.to_owned(), bytes))
            .collect()
    }

    fn skeleton(version: Version) -> Self {
        let generated = |path: &str, content| Entry {
            path: path.to_owned(),
            content,
            method: Method::Deflated,
            item: None,
        };
        Self {
            version,
            mimetype: Some(MIMETYPE.to_vec()),
            entries: vec![
                generated(CONTAINER_PATH, Content::Container),
                generated(PACKAGE_PATH, Content::Package),
            ],
            spine: Vec::new(),
            other_renditions: Vec::new(),
            added_items: 0,
        }
    }

    /// Lists a sample resource whose path under `OEBPS/` is its `href`.
    fn listed(&mut self, id: &str, href: &str, media_type: &str, bytes: &[u8]) {
        self.listed_at(id, &format!("OEBPS/{href}"), href, media_type, bytes);
    }

    fn listed_at(&mut self, id: &str, path: &str, href: &str, media_type: &str, bytes: &[u8]) {
        let item = Item {
            id: id.to_owned(),
            href: href.to_owned(),
            media_type: media_type.to_owned(),
            properties: None,
        };
        let content = Content::Bytes(bytes.to_vec());
        self.upsert(path, content, method_for(media_type)).item = Some(item);
    }

    fn set_properties(&mut self, id: &str, properties: &str) {
        self.entries
            .iter_mut()
            .filter_map(|entry| entry.item.as_mut())
            .find(|item| item.id == id)
            .expect("the item is listed")
            .properties = Some(properties.to_owned());
    }

    fn find(&self, path: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.path == path)
    }

    fn upsert(&mut self, path: &str, content: Content, method: Method) -> &mut Entry {
        let index = self
            .entries
            .iter()
            .position(|entry| entry.path == path)
            .unwrap_or_else(|| {
                self.entries.push(Entry {
                    path: path.to_owned(),
                    content: Content::Absent,
                    method,
                    item: None,
                });
                self.entries.len() - 1
            });
        let entry = self
            .entries
            .get_mut(index)
            .expect("the index was just found");
        entry.content = content;
        entry.method = method;
        entry
    }

    fn files(&self) -> Vec<(&str, Vec<u8>, Method)> {
        let mimetype = self
            .mimetype
            .iter()
            .map(|bytes| (MIMETYPE_PATH, bytes.clone(), Method::Stored));
        let entries = self.entries.iter().filter_map(|entry| {
            let bytes = match &entry.content {
                Content::Bytes(bytes) => bytes.clone(),
                Content::Container => self.container().into_bytes(),
                Content::Package => self.package().into_bytes(),
                Content::Absent => return None,
            };
            Some((entry.path.as_str(), bytes, entry.method))
        });
        mimetype.chain(entries).collect()
    }

    fn container(&self) -> String {
        let rootfiles: String = std::iter::once(PACKAGE_PATH)
            .chain(self.other_renditions.iter().map(String::as_str))
            .map(|path| {
                let path = escape(path);
                format!(
                    "    <rootfile full-path=\"{path}\" media-type=\"{PACKAGE_MEDIA_TYPE}\"/>\n"
                )
            })
            .collect();
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<container version="1.0" xmlns="urn:oasis:names:tc:opendocument:xmlns:container">
  <rootfiles>
{rootfiles}  </rootfiles>
</container>
"#
        )
    }

    fn package(&self) -> String {
        let items = || self.entries.iter().filter_map(|entry| entry.item.as_ref());
        let manifest: String = items()
            .map(|item| {
                let properties = item.properties.as_ref().map_or_else(String::new, |value| {
                    format!(" properties=\"{}\"", escape(value))
                });
                format!(
                    "    <item id=\"{}\" href=\"{}\" media-type=\"{}\"{properties}/>\n",
                    escape(&item.id),
                    escape(&item.href),
                    escape(&item.media_type),
                )
            })
            .collect();
        let toc = items()
            .find(|item| item.media_type == NCX_MEDIA_TYPE)
            .map_or_else(String::new, |ncx| format!(" toc=\"{}\"", escape(&ncx.id)));
        let spine: String = self
            .spine
            .iter()
            .filter(|id| items().any(|item| &item.id == *id))
            .map(|id| format!("    <itemref idref=\"{}\"/>\n", escape(id)))
            .collect();
        let (version, meta) = match self.version {
            Version::Epub2 => ("2.0", r#"<meta name="cover" content="cover"/>"#),
            Version::Epub3 => (
                "3.0",
                r#"<meta property="dcterms:modified">2026-01-01T00:00:00Z</meta>"#,
            ),
        };
        format!(
            r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="{version}" unique-identifier="pub-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:identifier id="pub-id">{IDENTIFIER}</dc:identifier>
    <dc:title>{TITLE}</dc:title>
    <dc:language>en</dc:language>
    {meta}
  </metadata>
  <manifest>
{manifest}  </manifest>
  <spine{toc}>
{spine}  </spine>
</package>
"#
        )
    }
}

fn method_for(media_type: &str) -> Method {
    let binary = ["image/", "audio/", "video/", "font/"]
        .iter()
        .any(|prefix| media_type.starts_with(prefix));
    if binary && media_type != "image/svg+xml" {
        Method::Stored
    } else {
        Method::Deflated
    }
}

fn escape(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

/// `magic` followed by bytes of no meaning.
fn arbitrary(magic: &[u8]) -> Vec<u8> {
    let filler = (0..=u8::MAX).cycle().take(2048);
    magic.iter().copied().chain(filler).collect()
}

const CHAPTER_BODY: &str = r#"    <h1>Chapter</h1>
    <p>It was a bright cold day, and the clocks were striking the hour. It was a bright cold day, and the clocks were striking the hour.</p>
    <p><img src="../images/figure.png" alt="A dot"/></p>
    <p><audio src="../audio/clip.mp3" controls="controls"></audio></p>"#;

const CHAPTER_3_BODY: &str = r#"    <h1>Chapitre 3 é</h1>
    <p>Un troisième chapitre, dont le nom doit être encodé.</p>"#;

const STYLE: &str = r#"@font-face { font-family: "Sample"; src: url("../fonts/font.otf"); }
body { font-family: "Sample", serif; }
"#;

const DISPLAY_OPTIONS: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<display_options>
  <platform name="*">
    <option name="specified-fonts">true</option>
  </platform>
</display_options>
"#;

fn xhtml3(title: &str, body: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en" lang="en">
  <head>
    <title>{title}</title>
    <link rel="stylesheet" type="text/css" href="../css/style.css"/>
  </head>
  <body>
{body}
  </body>
</html>
"#
    )
}

fn xhtml2(title: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xml:lang="en">
  <head>
    <title>{title}</title>
  </head>
  <body>
    <h1>{title}</h1>
    <p>It was a bright cold day, and the clocks were striking the hour.</p>
  </body>
</html>
"#
    )
}

fn nav(chapters: &[(&str, &str)]) -> Vec<u8> {
    let links: String = chapters
        .iter()
        .map(|(href, title)| format!("        <li><a href=\"{href}\">{title}</a></li>\n"))
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE html>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" xml:lang="en" lang="en">
  <head>
    <title>Contents</title>
  </head>
  <body>
    <nav epub:type="toc">
      <h1>Contents</h1>
      <ol>
{links}      </ol>
    </nav>
  </body>
</html>
"#
    )
    .into_bytes()
}

fn ncx(chapters: &[(&str, &str)]) -> Vec<u8> {
    let points: String = chapters
        .iter()
        .zip(1..)
        .map(|((href, title), order)| {
            format!(
                "    <navPoint id=\"point{order}\" playOrder=\"{order}\">\n      <navLabel><text>{title}</text></navLabel>\n      <content src=\"{href}\"/>\n    </navPoint>\n"
            )
        })
        .collect();
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<ncx xmlns="http://www.daisy.org/z3986/2005/ncx/" version="2005-1">
  <head>
    <meta name="dtb:uid" content="{IDENTIFIER}"/>
  </head>
  <docTitle><text>{TITLE}</text></docTitle>
  <navMap>
{points}  </navMap>
</ncx>
"#
    )
    .into_bytes()
}

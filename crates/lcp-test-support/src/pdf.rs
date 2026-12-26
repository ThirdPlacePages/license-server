//! Sample PDFs, written with `lopdf`.

use std::collections::BTreeMap;
use std::sync::Arc;

use lopdf::content::{Content, Operation};
use lopdf::encryption::crypt_filters::{Aes256CryptFilter, CryptFilter};
use lopdf::{
    Document, EncryptionState, EncryptionVersion, Object, Permissions, Stream, StringFormat,
    dictionary, text_string,
};

const FILE_ID: &[u8; 16] = b"lcp-test-support";
const FILE_ENCRYPTION_KEY: [u8; 32] = [0x42; 32];
const CRYPT_FILTER: &[u8] = b"StdCF";

/// A PDF 1.7 of `pages` pages, each showing `Page n` in Helvetica, with `title`
/// in its Info dictionary.
pub fn sample_pdf(pages: u32, title: Option<&str>) -> Vec<u8> {
    save(document(pages, title))
}

/// A one-page PDF that the standard security handler locks with a user
/// password, under RC4.
pub fn password_protected_pdf() -> Vec<u8> {
    encrypted_pdf("user")
}

/// A one-page PDF encrypted under RC4 with an empty user password, which
/// readers open without asking.
pub fn empty_password_pdf() -> Vec<u8> {
    encrypted_pdf("")
}

/// Like [`password_protected_pdf`], under AES-256 (`V` 5, revision 6).
pub fn aes256_password_protected_pdf() -> Vec<u8> {
    aes256_encrypted_pdf("user")
}

/// Like [`empty_password_pdf`], under AES-256 (`V` 5, revision 6).
pub fn aes256_empty_password_pdf() -> Vec<u8> {
    aes256_encrypted_pdf("")
}

fn encrypted_pdf(user_password: &str) -> Vec<u8> {
    let document = document(1, None);
    let state = EncryptionState::try_from(EncryptionVersion::V2 {
        document: &document,
        owner_password: "owner",
        user_password,
        key_length: 128,
        permissions: Permissions::all(),
    })
    .expect("the security handler is set up");
    encrypt_and_save(document, &state)
}

fn aes256_encrypted_pdf(user_password: &str) -> Vec<u8> {
    let filter: Arc<dyn CryptFilter> = Arc::new(Aes256CryptFilter);
    let state = EncryptionState::try_from(EncryptionVersion::V5 {
        encrypt_metadata: true,
        crypt_filters: BTreeMap::from([(CRYPT_FILTER.to_vec(), filter)]),
        file_encryption_key: &FILE_ENCRYPTION_KEY,
        stream_filter: CRYPT_FILTER.to_vec(),
        string_filter: CRYPT_FILTER.to_vec(),
        owner_password: "owner",
        user_password,
        permissions: Permissions::all(),
    })
    .expect("the security handler is set up");
    encrypt_and_save(document(1, None), &state)
}

fn encrypt_and_save(mut document: Document, state: &EncryptionState) -> Vec<u8> {
    document.encrypt(state).expect("the document is encrypted");
    save(document)
}

fn document(pages: u32, title: Option<&str>) -> Document {
    let mut document = Document::with_version("1.7");
    let pages_id = document.new_object_id();
    let font_id = document.add_object(dictionary! {
        "Type" => "Font",
        "Subtype" => "Type1",
        "BaseFont" => "Helvetica",
    });
    let resources_id = document.add_object(dictionary! {
        "Font" => dictionary! { "F1" => font_id },
    });

    let mut kids = Vec::new();
    for number in 1..=pages {
        let content = Content {
            operations: vec![
                Operation::new("BT", vec![]),
                Operation::new("Tf", vec!["F1".into(), 24.into()]),
                Operation::new("Td", vec![72.into(), 720.into()]),
                Operation::new("Tj", vec![Object::string_literal(format!("Page {number}"))]),
                Operation::new("ET", vec![]),
            ],
        };
        let content = content.encode().expect("the page content is encoded");
        let content_id = document.add_object(Stream::new(dictionary! {}, content));
        let page_id = document.add_object(dictionary! {
            "Type" => "Page",
            "Parent" => pages_id,
            "MediaBox" => vec![0.into(), 0.into(), 612.into(), 792.into()],
            "Resources" => resources_id,
            "Contents" => content_id,
        });
        kids.push(Object::from(page_id));
    }

    document.objects.insert(
        pages_id,
        Object::Dictionary(dictionary! {
            "Type" => "Pages",
            "Count" => i64::from(pages),
            "Kids" => kids,
        }),
    );
    let catalog_id = document.add_object(dictionary! {
        "Type" => "Catalog",
        "Pages" => pages_id,
    });
    document.trailer.set("Root", catalog_id);
    if let Some(title) = title {
        let info_id = document.add_object(dictionary! { "Title" => text_string(title) });
        document.trailer.set("Info", info_id);
    }
    let id = Object::String(FILE_ID.to_vec(), StringFormat::Hexadecimal);
    document.trailer.set("ID", vec![id.clone(), id]);
    document
}

fn save(mut document: Document) -> Vec<u8> {
    let mut bytes = Vec::new();
    document
        .save_to(&mut bytes)
        .expect("writing to memory succeeds");
    bytes
}

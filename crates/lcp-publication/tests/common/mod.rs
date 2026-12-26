//! Helpers the integration tests share: the LCP for PDF schema validator, the
//! entries of a ZIP as the `zip` crate gives them, and an AES-256-CBC
//! decryptor that is not ours.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::io::{Cursor, Read};
use std::path::{Path, PathBuf};

use aes::Aes256;
use cbc::cipher::block_padding::Pkcs7;
use cbc::cipher::{BlockModeDecrypt, KeyIvInit};
use serde_json::Value;
use zip::{CompressionMethod, ZipArchive};

/// The LCP for PDF schema, with the Readium Web Publication Manifest schemas it
/// refers to, offline.
pub fn lcpdf_validator() -> jsonschema::Validator {
    let fixtures = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures");
    let webpub = fixtures.join("readium/webpub-manifest");
    let mut schemas: Vec<(String, Value)> = files_under(&webpub)
        .iter()
        .map(|path| {
            let name = path.strip_prefix(&webpub).unwrap().to_str().unwrap();
            (
                format!("https://readium.org/webpub-manifest/schema/{name}"),
                json_file(path),
            )
        })
        .collect();
    schemas.push((
        "https://specs.opds.io/schema/properties.schema.json".to_owned(),
        json_file(&fixtures.join("hand/opds-properties.schema.json")),
    ));
    let registry = jsonschema::Registry::new()
        .extend(schemas)
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::draft7::options()
        .offline()
        .should_validate_formats(true)
        .with_registry(&registry)
        .build(&json_file(
            &fixtures.join("readium/lcp-specs/lcpdf.schema.json"),
        ))
        .unwrap()
}

fn files_under(directory: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(directory)
        .unwrap()
        .flat_map(|entry| {
            let path = entry.unwrap().path();
            if path.is_dir() {
                files_under(&path)
            } else {
                vec![path]
            }
        })
        .collect()
}

fn json_file(path: &Path) -> Value {
    serde_json::from_slice(&std::fs::read(path).unwrap()).unwrap()
}

/// The entries of `bytes` in central directory order, each with its name, its
/// ZIP method and its data as stored.
pub fn zip_entries(bytes: &[u8]) -> Vec<(String, u16, Vec<u8>)> {
    let mut archive = ZipArchive::new(Cursor::new(bytes)).unwrap();
    (0..archive.len())
        .map(|index| {
            let mut entry = archive.by_index_raw(index).unwrap();
            let name = entry.name().unwrap().into_owned();
            let method = match entry.compression() {
                CompressionMethod::Stored => 0,
                CompressionMethod::Deflated => 8,
                other => panic!("method {other:?}"),
            };
            let mut raw = Vec::new();
            entry.read_to_end(&mut raw).unwrap();
            (name, method, raw)
        })
        .collect()
}

/// The plaintext of an encrypted resource, the IV first, its PKCS#7 padding
/// checked and removed.
pub fn cbc_decrypt(key: &[u8; 32], entry: &[u8]) -> Vec<u8> {
    let (iv, ciphertext) = entry.split_at(16);
    cbc::Decryptor::<Aes256>::new_from_slices(key, iv)
        .unwrap()
        .decrypt_padded_vec::<Pkcs7>(ciphertext)
        .unwrap()
}

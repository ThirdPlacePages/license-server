//! Helpers of the integration tests: fixtures, the Readium JSON schemas and truncated inputs.
#![allow(dead_code)]
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::path::Path;

pub fn fixture(path: &str) -> Vec<u8> {
    let path = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/")).join(path);
    std::fs::read(&path).unwrap_or_else(|error| panic!("{}: {error}", path.display()))
}

pub fn status_schema() -> jsonschema::Validator {
    validator("status.schema.json")
}

pub fn license_schema() -> jsonschema::Validator {
    validator("license.schema.json")
}

pub fn schema_valid(validator: &jsonschema::Validator, bytes: &[u8]) -> bool {
    validator.is_valid(&serde_json::from_slice(bytes).unwrap())
}

pub fn proper_prefixes(bytes: &[u8]) -> impl Iterator<Item = &[u8]> {
    let trimmed = bytes.trim_ascii_end();
    (0..trimmed.len()).map(move |end| &trimmed[..end])
}

fn schema(name: &str) -> serde_json::Value {
    serde_json::from_slice(&fixture(&format!("readium/schema/{name}"))).unwrap()
}

fn validator(name: &str) -> jsonschema::Validator {
    let registry = jsonschema::Registry::new()
        .add(
            "https://readium.org/lcp-specs/schema/link.schema.json",
            schema("link.schema.json"),
        )
        .unwrap()
        .prepare()
        .unwrap();
    jsonschema::draft7::options()
        .offline()
        .should_validate_formats(true)
        .with_registry(&registry)
        .build(&schema(name))
        .unwrap()
}

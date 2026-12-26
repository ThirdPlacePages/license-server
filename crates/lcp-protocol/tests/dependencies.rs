//! The normal dependencies of the crate: it takes no HTTP framework, database or async runtime.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

/// What the crate may depend on outside its tests, in the order of the manifest.
const ALLOWED: [&str; 7] = [
    "base64",
    "hex",
    "iri-string",
    "serde",
    "serde_json",
    "thiserror",
    "time",
];

#[test]
fn normal_dependencies_are_the_allowed_set() {
    let manifest =
        std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/Cargo.toml")).unwrap();
    let lines = || manifest.lines().map(str::trim);

    // A table of its own, or one for a target, would escape the list below.
    let tables: Vec<&str> = lines()
        .filter(|line| line.starts_with('[') && line.contains("dependencies"))
        .collect();
    assert_eq!(tables, ["[dependencies]", "[dev-dependencies]"]);

    let names: Vec<&str> = lines()
        .skip_while(|line| *line != "[dependencies]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .filter_map(|line| line.split(['.', '=']).next())
        .map(str::trim)
        .collect();
    assert_eq!(
        names, ALLOWED,
        "a new normal dependency must not be an HTTP framework, database or async runtime, and \
         must be added to this list"
    );
}

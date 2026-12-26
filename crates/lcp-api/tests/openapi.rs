//! The committed OpenAPI snapshot matches the server, and the document
//! describes every admin route (record 0027).
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use serde_json::Value;

const SNAPSHOT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/openapi.json");

/// The admin routes and their methods.
const ROUTES: &[(&str, &[&str])] = &[
    ("/admin/v1/publications", &["get", "post"]),
    ("/admin/v1/publications/{id}", &["get"]),
    ("/admin/v1/publications/{id}/withdraw", &["post"]),
];

#[test]
fn snapshot_matches_server() {
    let snapshot = std::fs::read_to_string(SNAPSHOT).unwrap();
    let server = format!("{}\n", lcp_api::openapi::json());
    assert!(
        snapshot == server,
        "crates/lcp-api/openapi.json differs from the server: run .agents/scripts/regen-openapi.sh"
    );
}

#[test]
fn document_describes_the_routes() {
    let document: Value = serde_json::from_str(&lcp_api::openapi::json()).unwrap();
    assert_eq!(document["openapi"], "3.1.0");
    assert_eq!(
        document["components"]["securitySchemes"]["bearer"]["scheme"],
        "bearer"
    );
    let paths = document["paths"].as_object().unwrap();
    for (path, methods) in ROUTES {
        let item = paths.get(*path).unwrap_or_else(|| panic!("{path} missing"));
        for method in *methods {
            let operation = &item[*method];
            assert!(operation.is_object(), "{method} {path} missing");
            assert_eq!(
                operation["security"],
                serde_json::json!([{"bearer": []}]),
                "{method} {path}"
            );
            let responses = operation["responses"].as_object().unwrap();
            assert!(responses.contains_key("401"), "{method} {path}");
            for (code, response) in responses {
                if code.starts_with('4') {
                    assert_eq!(
                        response["content"]["application/problem+json"]["schema"]["$ref"],
                        "#/components/schemas/ProblemJson",
                        "{method} {path} {code}"
                    );
                }
            }
        }
    }
    for path in paths.keys() {
        assert!(path.starts_with("/admin/v1/"), "{path}");
    }
    let upload = &paths["/admin/v1/publications"]["post"]["requestBody"]["content"];
    assert!(upload["application/octet-stream"].is_object(), "{upload}");
}

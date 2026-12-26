#!/usr/bin/env bash
# Rewrite crates/lcp-api/openapi.json, the committed OpenAPI snapshot of the
# admin API, from the server's route declarations (`lcp-api openapi`). Run it
# after any change to the admin HTTP contract; crates/lcp-api/tests/openapi.rs
# fails while the snapshot differs from the server.
set -euo pipefail

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
cd "$REPO_ROOT"

cargo run -q -p lcp-api -- openapi > crates/lcp-api/openapi.json.tmp
mv crates/lcp-api/openapi.json.tmp crates/lcp-api/openapi.json

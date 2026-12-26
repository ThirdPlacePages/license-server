#!/usr/bin/env bash
# Run the workspace checks of AGENTS.md (Testing and merging) on this checkout.
set -euo pipefail
cd "$(dirname "${BASH_SOURCE[0]}")/../.."
run() { echo "==> $*"; "$@"; }
run cargo fmt --all --check
run cargo clippy --workspace --all-targets --all-features -- -D warnings
run cargo test --workspace --all-features
echo "All workspace checks passed."

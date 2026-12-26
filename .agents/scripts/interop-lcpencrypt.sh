#!/usr/bin/env bash
# Check our protected EPUB and LCP for PDF, and our RSA signatures, against
# OpenSSL, and our decryption against EDRLab's lcpencrypt, in containers, outside
# `cargo test` (docs/implementation/interoperability.md). Needs Docker, cargo and
# a clone of edrlab/lcp-server outside the repository (record 0016), at
# $LCP_SERVER_SRC or ../tpp_drm_refs/lcp-server beside the main checkout. Nothing
# it writes is kept, except with --keep or --record.
#   --record  append the results to docs/implementation/interoperability.md
#   --keep    keep the work directory, which holds throwaway keys
#   --clean   also remove the tpp-interop-gomod volume
# Exit status: 0 every check passed, 1 a check failed, 2 not run.
set -euo pipefail
shopt -s nullglob

RECORD=false
KEEP=false
CLEAN=false
for argument in "$@"; do
    case "$argument" in
        --record) RECORD=true ;;
        --keep) KEEP=true ;;
        --clean) CLEAN=true ;;
        *)
            echo "Usage: $0 [--record] [--keep] [--clean]" >&2
            exit 2
            ;;
    esac
done

not_run() {
    echo "not run: $1" >&2
    exit 2
}

SCRIPT_DIR="$(cd "$(dirname "${BASH_SOURCE[0]}")" && pwd)"
REPO_ROOT="$(cd "$SCRIPT_DIR/../.." && pwd)"
# In a worktree, the clone is beside the main checkout, not beside the worktree.
MAIN_ROOT="$(dirname "$(git -C "$REPO_ROOT" rev-parse --path-format=absolute --git-common-dir)")"
DOC="$REPO_ROOT/docs/implementation/interoperability.md"
BUILD_CONTAINER=tpp-interop-build
RUN_CONTAINER=tpp-interop-run
GO_IMAGE=golang:1.24-trixie@sha256:5835f052b784aa39f2fe9070def3568605c8bc3fcd810f10402066348b61e716
DEBIAN_DIGEST=faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
DEBIAN_IMAGE=debian:trixie-slim@sha256:$DEBIAN_DIGEST
# Named after the base, so that a new digest builds a new image.
IMAGE=tpp-interop-runtime:${DEBIAN_DIGEST:0:12}
VOLUME=tpp-interop-gomod
TESTED_COMMIT=27d193dcf5d51d2e9a61073d708ec7cfac1c2db4

docker info >/dev/null 2>&1 || not_run "Docker unavailable"
command -v cargo >/dev/null || not_run "cargo not found"
SOURCE="${LCP_SERVER_SRC:-$MAIN_ROOT/../tpp_drm_refs/lcp-server}"
[[ -f "$SOURCE/go.mod" ]] || not_run "no lcp-server clone at $SOURCE (set LCP_SERVER_SRC)"
SOURCE="$(cd "$SOURCE" && pwd)"
COMMIT="$(git -C "$SOURCE" rev-parse HEAD)"
TAG="$(git -C "$SOURCE" describe --tags 2>/dev/null || echo untagged)"
[[ "$COMMIT" == "$TESTED_COMMIT" ]] || echo "warning: lcp-server is at $TAG ($COMMIT), not v2.1.0" >&2
for name in "$BUILD_CONTAINER" "$RUN_CONTAINER"; do
    if docker container inspect "$name" >/dev/null 2>&1; then
        not_run "the container $name exists; is another run in progress?"
    fi
done

WORK="$(mktemp -d "${TMPDIR:-/tmp}/tpp-interop.XXXXXX")"
WORK="$(cd "$WORK" && pwd -P)"
cleanup() {
    docker rm -f "$BUILD_CONTAINER" >/dev/null 2>&1 || true
    docker rm -f "$RUN_CONTAINER" >/dev/null 2>&1 || true
    if [[ "$KEEP" == true ]]; then
        echo "work directory kept, it holds throwaway keys: $WORK" >&2
    else
        rm -rf "$WORK"
    fi
    if [[ "$CLEAN" == true ]]; then
        docker volume rm "$VOLUME" >/dev/null 2>&1 || true
    fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM
mkdir -p "$WORK/bin" "$WORK/lcpencrypt" "$WORK/lcpencrypt-out" "$WORK/rsa/openssl"

cargo_test() {
    (cd "$REPO_ROOT" && LCP_INTEROP_DIR="$WORK" cargo test -p "$1" --test "$2" -- --ignored --exact "$3")
}

# Runs a command in the runtime image, without a network, as the caller so that
# the files it writes are the caller's. Options of `docker run` come first.
in_runtime() {
    docker run --rm --name "$RUN_CONTAINER" --network none --user "$(id -u):$(id -g)" "$@"
}

cargo_test lcp-publication interop write_samples
cargo_test lcp-crypto interop_openssl write_signature

echo "Building lcpencrypt from $TAG."
docker run --rm --name "$BUILD_CONTAINER" \
    -v "$SOURCE":/src:ro -v "$WORK/bin":/out -v "$VOLUME":/go/pkg/mod \
    -e GOFLAGS=-buildvcs=false -e CGO_ENABLED=1 -w /src "$GO_IMAGE" bash -c '
    apt-get update -qq && apt-get install -y -qq gcc libc6-dev libmupdf-dev >/dev/null &&
    GOCACHE=/tmp/gocache go build -o /out/lcpencrypt ./cmd/lcpencrypt &&
    go version /out/lcpencrypt >/out/go-version'
read -r _ GO_VERSION _ <"$WORK/bin/go-version"

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
    docker build -t "$IMAGE" - <<DOCKERFILE
FROM $DEBIAN_IMAGE
RUN apt-get update && apt-get install -y --no-install-recommends openssl python3 && rm -rf /var/lib/apt/lists/*
DOCKERFILE
fi

# encrypt <input file> <extension of the output>
encrypt() {
    local log="$WORK/lcpencrypt-$1.log" key outputs
    # The notification fails by design: -lcpsv is what makes it print the key.
    in_runtime -v "$WORK/bin":/app:ro -v "$WORK/input":/input:ro -v "$WORK/lcpencrypt-out":/storage \
        "$IMAGE" /app/lcpencrypt -input "/input/$1" -storage /storage \
        -url http://interop.invalid/files -lcpsv http://interop:interop@127.0.0.1:9 -verbose \
        >"$log" 2>&1 || true
    # The log holds the Content Key: it is never shown.
    key="$(sed -n 's/.*"encryption_key": *"\([^"]*\)".*/\1/p' "$log" | head -n 1)"
    outputs=("$WORK/lcpencrypt-out"/*."$2")
    if [[ -n "$key" && ${#outputs[@]} -eq 1 ]]; then
        (umask 077 && printf '%s' "$key" | base64 -d >"$WORK/lcpencrypt/sample.$2.key")
        mv "${outputs[0]}" "$WORK/lcpencrypt/sample.$2"
    else
        echo "FAIL lcpencrypt $1: no single output file or no key; its log ends with:" >&2
        grep -vi key "$log" | tail -n 15 >&2 || true
    fi
}
encrypt sample.epub epub
encrypt sample.pdf lcpdf

OPENSSL_VERSION="$(in_runtime "$IMAGE" openssl version)"
in_runtime -v "$WORK":/work -v "$SCRIPT_DIR/interop":/scripts:ro \
    "$IMAGE" python3 -I /scripts/openssl_check.py /work || true

cargo_test lcp-publication interop decrypt_lcpencrypt_outputs || true
cat "$WORK/rust-lcpencrypt.txt" 2>/dev/null || true
RSA_LOG="$WORK/rsa-openssl.log"
cargo_test lcp-crypto interop_openssl verify_openssl_material 2>&1 | tee "$RSA_LOG" || true

FAILED=false
# verdict <command>: PASS or FAIL in VERDICT.
verdict() {
    if "$@"; then
        VERDICT=PASS
    else
        VERDICT=FAIL
        FAILED=true
    fi
}
openssl_passed() {
    grep -qxF "PASS $1" "$WORK/openssl-checks.txt" 2>/dev/null
}
# lcpencrypt_passed <publication> <last check>
lcpencrypt_passed() {
    local report="$WORK/rust-lcpencrypt.txt"
    grep -qxF "PASS $1: $2" "$report" 2>/dev/null && ! grep -q "^FAIL $1:" "$report"
}
rsa_openssl_passed() {
    grep -q "test result: ok. 1 passed" "$RSA_LOG"
}

verdict openssl_passed ours-openssl-epub
OURS_EPUB=$VERDICT
verdict openssl_passed ours-openssl-pdf
OURS_PDF=$VERDICT
verdict lcpencrypt_passed epub "decrypted entries equal the input"
THEIRS_EPUB=$VERDICT
verdict lcpencrypt_passed pdf "decrypted PDF equals the input"
THEIRS_PDF=$VERDICT
verdict openssl_passed chain-openssl-verify
CHAIN=$VERDICT
verdict openssl_passed rsa-ours-openssl
RSA_OURS=$VERDICT
verdict rsa_openssl_passed
RSA_THEIRS=$VERDICT
DATE="$(date -u +%Y-%m-%d)"

tee "$WORK/result.md" <<RESULT

- ours to OpenSSL, EPUB: $OURS_EPUB
- ours to OpenSSL, LCP for PDF: $OURS_PDF
- lcpencrypt to ours, EPUB: $THEIRS_EPUB
- lcpencrypt to ours, LCP for PDF: $THEIRS_PDF
- certificate chain, openssl verify: $CHAIN
- RSA signature, ours to OpenSSL: $RSA_OURS
- RSA signature, OpenSSL to ours: $RSA_THEIRS
- lcp-server: $TAG ($COMMIT)
- Go that built lcpencrypt: $GO_VERSION
- OpenSSL in the container: $OPENSSL_VERSION
- date: $DATE
RESULT

if [[ "$RECORD" == true ]]; then
    [[ "$(tail -n 1 "$DOC")" == "|"* ]] || {
        echo "not recorded: the results table must end $DOC" >&2
        exit 1
    }
    read -r _ VERSION _ <<<"$OPENSSL_VERSION"
    echo "| $DATE | $TAG \`${COMMIT:0:7}\` | ${GO_VERSION#go} | $VERSION | $OURS_EPUB | $OURS_PDF | $THEIRS_EPUB | $THEIRS_PDF | $CHAIN | $RSA_OURS | $RSA_THEIRS |" >>"$DOC"
    echo "Recorded in $DOC."
fi

[[ "$FAILED" == false ]]

#!/usr/bin/env bash
# Have EDRLab's lcpchecker 2.1.0, built with the run's throwaway root, check the
# licences our server issues and its Status Document interactions at level 4,
# against our lcp-api running in a container on a private Docker network with
# throwaway keys (docs/implementation/interoperability.md#server, record 0016).
# Needs Docker, cargo, python3 and a clone of edrlab/lcp-server outside the
# repository, at $LCP_SERVER_SRC or ../tpp_drm_refs/lcp-server beside the main
# checkout; of the clone, only go.mod, go.sum, cmd/ and pkg/ without pkg/test/
# enter a container. Nothing it or lcpchecker writes is kept, except with --keep
# or --record.
#   --record  add the results to docs/implementation/interoperability.md
#   --keep    keep the work directory, which holds throwaway keys
# Exit status: 0 the script ran to the end (what lcpchecker reports is a result,
# not a failure of the script), 1 a step of the script failed, 2 not run.
set -Eeuo pipefail
shopt -s nullglob

# The step under way, named when the script fails. It goes to the script's own
# stderr, as the failing function or subshell may have redirected its own.
exec 3>&2
STEP="checking the prerequisites"
trap 'echo "FAIL: $STEP" >&3; exit 1' ERR

RECORD=false
KEEP=false
for argument in "$@"; do
    case "$argument" in
        --record) RECORD=true ;;
        --keep) KEEP=true ;;
        *)
            echo "Usage: $0 [--record] [--keep]" >&2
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
BUILD_CONTAINER=tpp-interop-srv-build
GOBUILD_CONTAINER=tpp-interop-srv-gobuild
SERVER_CONTAINER=tpp-interop-srv-server
CLIENT_CONTAINER=tpp-interop-srv-client
CONTAINERS=("$BUILD_CONTAINER" "$GOBUILD_CONTAINER" "$SERVER_CONTAINER" "$CLIENT_CONTAINER")
NETWORK=tpp-interop-srv-net
CARGO_VOLUME=tpp-interop-srv-cargo
TARGET_VOLUME=tpp-interop-srv-target
# No rust:1.101.0-trixie image exists; rust-toolchain.toml makes rustup fetch
# 1.101.0 into the Cargo volume on the first build.
RUST_IMAGE=rust:1-trixie@sha256:d8efef4176c256ac3b3a94cb964ce570e37906df5a818b4e8a0993a886b5932f
# The images and the volume of interop-lcpencrypt.sh.
GO_IMAGE=golang:1.24-trixie@sha256:5835f052b784aa39f2fe9070def3568605c8bc3fcd810f10402066348b61e716
DEBIAN_DIGEST=faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
DEBIAN_IMAGE=debian:trixie-slim@sha256:$DEBIAN_DIGEST
IMAGE=tpp-interop-runtime:${DEBIAN_DIGEST:0:12}
GO_VOLUME=tpp-interop-gomod
TESTED_COMMIT=27d193dcf5d51d2e9a61073d708ec7cfac1c2db4
TEST_ROOT=pkg/check/data/cacert-edrlab-test.pem
READER_URL="http://$SERVER_CONTAINER:8080"
ADMIN_URL="http://$SERVER_CONTAINER:8081"

docker info >/dev/null 2>&1 || not_run "Docker unavailable"
command -v cargo >/dev/null || not_run "cargo not found"
command -v python3 >/dev/null || not_run "python3 not found"
SOURCE="${LCP_SERVER_SRC:-$MAIN_ROOT/../tpp_drm_refs/lcp-server}"
[[ -f "$SOURCE/go.mod" ]] || not_run "no lcp-server clone at $SOURCE (set LCP_SERVER_SRC)"
[[ -f "$SOURCE/$TEST_ROOT" ]] || not_run "the clone at $SOURCE has no $TEST_ROOT"
SOURCE="$(cd "$SOURCE" && pwd -P)"
COMMIT="$(git -C "$SOURCE" rev-parse HEAD)"
TAG="$(git -C "$SOURCE" describe --tags 2>/dev/null || echo untagged)"
[[ "$COMMIT" == "$TESTED_COMMIT" ]] || echo "warning: lcp-server is at $TAG ($COMMIT), not v2.1.0" >&2
for name in "${CONTAINERS[@]}"; do
    if docker container inspect "$name" >/dev/null 2>&1; then
        not_run "the container $name exists; is another run in progress?"
    fi
done
if docker network inspect "$NETWORK" >/dev/null 2>&1; then
    not_run "the network $NETWORK exists; is another run in progress?"
fi

WORK="$(mktemp -d "${TMPDIR:-/tmp}/tpp-interop-srv.XXXXXX")"
WORK="$(cd "$WORK" && pwd -P)"
cleanup() {
    local name
    for name in "${CONTAINERS[@]}"; do
        docker rm -f "$name" >/dev/null 2>&1 || true
    done
    docker network rm "$NETWORK" >/dev/null 2>&1 || true
    if [[ "$KEEP" == true ]]; then
        echo "work directory kept, it holds throwaway keys: $WORK" >&2
    else
        rm -rf "$WORK"
    fi
}
trap cleanup EXIT
trap 'exit 130' INT TERM

STEP="writing the throwaway material"
(cd "$REPO_ROOT" && LCP_INTEROP_DIR="$WORK" cargo test -p lcp-api --test interop \
    -- --ignored --exact write_server_material) >"$WORK/material.log" 2>&1
grep -q "test result: ok. 1 passed" "$WORK/material.log"
mkdir -p "$WORK"/{bin,lcpchecker}

STEP="building the runtime image"
if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
    echo "Building the runtime image."
    docker build -t "$IMAGE" - >"$WORK/image.log" 2>&1 <<DOCKERFILE || { tail -n 30 "$WORK/image.log" >&2; false; }
FROM $DEBIAN_IMAGE
RUN apt-get update && apt-get install -y --no-install-recommends openssl python3 && rm -rf /var/lib/apt/lists/*
DOCKERFILE
fi

echo "Building lcp-api and lcp for Linux."
STEP="building lcp-api and lcp"
# .dev/ holds the local set-up's keys: an empty tmpfs hides it from the container.
LOCAL_HIDDEN=()
[[ ! -d "$REPO_ROOT/.dev" ]] || LOCAL_HIDDEN=(--tmpfs /src/.dev)
docker run --rm --name "$BUILD_CONTAINER" \
    -v "$REPO_ROOT":/src:ro ${LOCAL_HIDDEN[@]+"${LOCAL_HIDDEN[@]}"} -v "$WORK/bin":/out \
    -v "$CARGO_VOLUME":/cache -v "$TARGET_VOLUME":/target \
    -e CARGO_HOME=/cache/cargo -e RUSTUP_HOME=/cache/rustup -e CARGO_TARGET_DIR=/target \
    -w /src "$RUST_IMAGE" bash -ec '
    cargo build --release --locked -p lcp-api -p lcp-cli
    cp /target/release/lcp-api /target/release/lcp /out/
    rustc --version >/out/rust-version' >"$WORK/build.log" 2>&1 || {
    tail -n 30 "$WORK/build.log" >&2
    false
}
read -r _ RUST_VERSION _ <"$WORK/bin/rust-version"

echo "Building lcpchecker from $TAG with the run's root."
STEP="building lcpchecker"
# pkg/test/ holds a private key: an empty tmpfs hides it from the container.
HIDDEN=()
[[ ! -d "$SOURCE/pkg/test" ]] || HIDDEN=(--tmpfs /src/pkg/test)
# Built from a copy in which the one data file that holds EDRLab's test root is
# replaced by the run's root (record 0016).
docker run --rm --name "$GOBUILD_CONTAINER" \
    -v "$SOURCE/go.mod":/src/go.mod:ro -v "$SOURCE/go.sum":/src/go.sum:ro \
    -v "$SOURCE/cmd":/src/cmd:ro -v "$SOURCE/pkg":/src/pkg:ro ${HIDDEN[@]+"${HIDDEN[@]}"} \
    -v "$WORK/bin":/out -v "$GO_VOLUME":/go/pkg/mod -v "$WORK/chain/root.pem":/chain/root.pem:ro \
    -e GOFLAGS=-buildvcs=false -e CGO_ENABLED=1 -e GOCACHE=/tmp/gocache \
    -e TEST_ROOT="$TEST_ROOT" -w /src "$GO_IMAGE" bash -ec '
    apt-get update -qq
    apt-get install -y -qq gcc libc6-dev libmupdf-dev >/dev/null
    cp -r /src /build
    cp /chain/root.pem "/build/$TEST_ROOT"
    cd /build
    go build -o /out/lcpchecker ./cmd/lcpchecker
    go version /out/lcpchecker >/out/go-version' >"$WORK/gobuild.log" 2>&1 || {
    tail -n 30 "$WORK/gobuild.log" >&2
    false
}
read -r _ GO_VERSION _ <"$WORK/bin/go-version"

# Run a command in the runtime image as the caller, on the private network,
# with the work directory at /work. Options of `docker run` come first.
in_client() {
    docker run --rm --name "$CLIENT_CONTAINER" --network "$NETWORK" \
        --user "$(id -u):$(id -g)" -v "$WORK":/work "$@"
}

STEP="creating the network"
docker network create --internal "$NETWORK" >/dev/null

echo "Starting our server."
STEP="migrating the database"
in_client -e LCP_CONFIG=/work/lcp.toml "$IMAGE" /work/bin/lcp db migrate >"$WORK/migrate.log" 2>&1 || {
    cat "$WORK/migrate.log" >&2
    false
}
STEP="starting lcp-api"
docker run -d --name "$SERVER_CONTAINER" --network "$NETWORK" \
    --user "$(id -u):$(id -g)" -v "$WORK":/work \
    "$IMAGE" /work/bin/lcp-api --config /work/lcp.toml >/dev/null
STEP="issuing licences through the admin API"
in_client -v "$SCRIPT_DIR/interop":/scripts:ro "$IMAGE" \
    python3 -I /scripts/server_flow.py /work "$READER_URL" "$ADMIN_URL" || {
    # The server logs no token or key; the check guards against a regression.
    docker logs --tail 10 "$SERVER_CONTAINER" >"$WORK/server-tail.log" 2>&1 || true
    if grep -qF -f "$WORK/token.txt" -f "$WORK/user-key.hex" -f "$WORK/passphrase.txt" \
        "$WORK/server-tail.log"; then
        echo "the server's log holds a secret of the run; not shown" >&2
    else
        echo "the server's log ends with:" >&2
        cat "$WORK/server-tail.log" >&2
    fi
    false
}

echo "Checking the licences with lcpchecker at level 4."
STEP="running lcpchecker"
PASSPHRASE="$(cat "$WORK/passphrase.txt")"
for name in loan purchase; do
    in_client "$IMAGE" /work/bin/lcpchecker -verbose -level 4 -passphrase "$PASSPHRASE" \
        "/work/ours/$name.lcpl" >"$WORK/lcpchecker/$name.lcpl.log" 2>&1 || true
done
STEP="reading lcpchecker's logs"
in_client -v "$SCRIPT_DIR/interop":/scripts:ro "$IMAGE" \
    python3 -I /scripts/server_report.py /work/lcpchecker >/dev/null

STEP="checking the server's log"
docker logs "$SERVER_CONTAINER" >"$WORK/server.log" 2>&1
LOG_CHECK=PASS
for secret in "$(cat "$WORK/token.txt")" "$(cat "$WORK/user-key.hex")" "$PASSPHRASE" \
    "$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["loan"])' "$WORK/ours/ids.json")" \
    "$(python3 -I -c 'import json, sys; print(json.load(open(sys.argv[1]))["purchase"])' "$WORK/ours/ids.json")"; do
    [[ -n "$secret" ]] || LOG_CHECK=FAIL
    ! grep -qF -- "$secret" "$WORK/server.log" || LOG_CHECK=FAIL
done
unset secret

STEP="stopping the server"
docker rm -f "$SERVER_CONTAINER" >/dev/null
docker network rm "$NETWORK" >/dev/null

STEP="writing the result"
DATE="$(date -u +%Y-%m-%d)"
{
    echo
    cat "$WORK/lcpchecker/summary.txt"
    echo "- the server's log holds no licence id, admin token, User Key or passphrase: $LOG_CHECK"
    echo "- lcp-server: $TAG ($COMMIT)"
    echo "- Go that built lcpchecker: $GO_VERSION"
    echo "- Rust that built our server: $RUST_VERSION"
    echo "- date: $DATE"
} | tee "$WORK/result.md"

# record_rows <file of rows>: adds them after the last table row of the section
# `## Server`.
record_rows() {
    awk -v rows="$1" '
        /^## / { section = $0 }
        { line[NR] = $0 }
        section == "## Server" && /^\|/ { last = NR }
        END {
            if (!last) exit 1
            for (i = 1; i <= NR; i++) {
                print line[i]
                if (i == last) while ((getline row < rows) > 0) print row
            }
        }' "$DOC" >"$WORK/interoperability.md" && cat "$WORK/interoperability.md" >"$DOC"
}

if [[ "$RECORD" == true ]]; then
    STEP="recording the result"
    sed -e "s/^/| $DATE | $TAG \`${COMMIT:0:7}\` | ${GO_VERSION#go} | /" \
        -e "s/\$/ | $LOG_CHECK |/" "$WORK/lcpchecker/rows.txt" >"$WORK/rows.md"
    record_rows "$WORK/rows.md" || {
        echo "not recorded: no results table under ## Server in $DOC" >&2
        exit 1
    }
    echo "Recorded in $DOC."
fi

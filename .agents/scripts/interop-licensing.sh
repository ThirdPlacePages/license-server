#!/usr/bin/env bash
# Check the licences we issue against OpenSSL and EDRLab's lcpchecker, and our
# verifier against the licences EDRLab's lcpserver signs, in containers, outside
# `cargo test`, with throwaway keys only
# (docs/implementation/interoperability.md, record 0016). Needs Docker, cargo
# and a clone of edrlab/lcp-server outside the repository, at $LCP_SERVER_SRC or
# ../tpp_drm_refs/lcp-server beside the main checkout; of the clone, only
# go.mod, go.sum, cmd/ and pkg/ without pkg/test/ enter a container. Nothing it
# or the Go tools write is kept, except with --keep or --record.
#   --record  add the results to docs/implementation/interoperability.md
#   --keep    keep the work directory, which holds throwaway keys
# A failed build of the Go tools leaves their checks not run; OpenSSL's still run.
# Exit status: 0 every check that ran passed, 1 a check failed, 2 nothing ran.
set -euo pipefail
shopt -s nullglob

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
BUILD_CONTAINER=tpp-interop-lic-build
RUN_CONTAINER=tpp-interop-lic-run
SERVER_CONTAINER=tpp-interop-lic-server
CLIENT_CONTAINER=tpp-interop-lic-client
CONTAINERS=("$BUILD_CONTAINER" "$RUN_CONTAINER" "$SERVER_CONTAINER" "$CLIENT_CONTAINER")
NETWORK=tpp-interop-lic-net
# The images and the volume of interop-lcpencrypt.sh.
GO_IMAGE=golang:1.24-trixie@sha256:5835f052b784aa39f2fe9070def3568605c8bc3fcd810f10402066348b61e716
DEBIAN_DIGEST=faa19aad47c2bab02ff384beff2e98af8a452d6a089015a639b502e123d48979
DEBIAN_IMAGE=debian:trixie-slim@sha256:$DEBIAN_DIGEST
IMAGE=tpp-interop-runtime:${DEBIAN_DIGEST:0:12}
VOLUME=tpp-interop-gomod
TESTED_COMMIT=27d193dcf5d51d2e9a61073d708ec7cfac1c2db4
TEST_ROOT=pkg/check/data/cacert-edrlab-test.pem

docker info >/dev/null 2>&1 || not_run "Docker unavailable"
command -v cargo >/dev/null || not_run "cargo not found"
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

WORK="$(mktemp -d "${TMPDIR:-/tmp}/tpp-interop-lic.XXXXXX")"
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
mkdir -p "$WORK"/{bin,lcpchecker,controls-logs,server,db,storage,observed}

# cargo_test <test>: runs one ignored test of lcp-license, and fails unless it
# ran and passed.
cargo_test() {
    local log="$WORK/$1.log"
    (cd "$REPO_ROOT" && LCP_INTEROP_DIR="$WORK" cargo test -p lcp-license --test interop \
        -- --ignored --exact "$1") 2>&1 | tee "$log" &&
        grep -q "test result: ok. 1 passed" "$log"
}

# Run a command in the runtime image as the caller, so that the files it writes
# are the caller's; in_runtime without a network, in_client on the script's.
# Options of `docker run` come first.
in_runtime() {
    docker run --rm --name "$RUN_CONTAINER" --network none --user "$(id -u):$(id -g)" "$@"
}
in_client() {
    docker run --rm --name "$CLIENT_CONTAINER" --network "$NETWORK" --user "$(id -u):$(id -g)" "$@"
}

cargo_test write_licences || {
    echo "FAIL: write_licences" >&2
    exit 1
}

if ! docker image inspect "$IMAGE" >/dev/null 2>&1; then
    docker build -t "$IMAGE" - <<DOCKERFILE || not_run "building the runtime image failed"
FROM $DEBIAN_IMAGE
RUN apt-get update && apt-get install -y --no-install-recommends openssl python3 && rm -rf /var/lib/apt/lists/*
DOCKERFILE
fi

echo "Checking our licences with OpenSSL."
OPENSSL_VERSION="$(in_runtime "$IMAGE" openssl version)" || not_run "the runtime image does not run"
in_runtime -v "$WORK":/work -v "$SCRIPT_DIR/interop":/scripts:ro \
    "$IMAGE" python3 -I /scripts/license_openssl_check.py /work || true

# Why the checks that need the Go tools are not run, if they are not.
GO_NOT_RUN=""
echo "Building lcpserver, lcpencrypt and lcpchecker from $TAG."
# pkg/test/ holds a private key: an empty tmpfs hides it from the container.
HIDDEN=()
[[ ! -d "$SOURCE/pkg/test" ]] || HIDDEN=(--tmpfs /src/pkg/test)
# The last build is from a copy in which the one data file that holds EDRLab's
# test root is replaced by the run's root (record 0016).
docker run --rm --name "$BUILD_CONTAINER" \
    -v "$SOURCE/go.mod":/src/go.mod:ro -v "$SOURCE/go.sum":/src/go.sum:ro \
    -v "$SOURCE/cmd":/src/cmd:ro -v "$SOURCE/pkg":/src/pkg:ro ${HIDDEN[@]+"${HIDDEN[@]}"} \
    -v "$WORK/bin":/out -v "$VOLUME":/go/pkg/mod -v "$WORK/chain/root.pem":/chain/root.pem:ro \
    -e GOFLAGS=-buildvcs=false -e CGO_ENABLED=1 -e GOCACHE=/tmp/gocache \
    -e TEST_ROOT="$TEST_ROOT" -w /src "$GO_IMAGE" bash -ec '
    apt-get update -qq
    apt-get install -y -qq gcc libc6-dev libmupdf-dev >/dev/null
    go build -o /out/lcpserver ./cmd/lcpserver
    go build -o /out/lcpencrypt ./cmd/lcpencrypt
    go build -o /out/lcpchecker-stock ./cmd/lcpchecker
    cp -r /src /build
    cp /chain/root.pem "/build/$TEST_ROOT"
    cd /build
    go build -o /out/lcpchecker ./cmd/lcpchecker
    go version /out/lcpserver >/out/go-version' || GO_NOT_RUN="building the Go tools failed"
GO_VERSION="not built"
[[ -n "$GO_NOT_RUN" ]] || read -r _ GO_VERSION _ <"$WORK/bin/go-version"

PASSPHRASE="$(cat "$WORK/passphrase.txt")"
# checker <binary> <passphrase> <licence in the work directory> <log>
checker() {
    in_runtime -v "$WORK/bin":/app:ro -v "$WORK":/work:ro "$IMAGE" \
        "/app/$1" -verbose -level 1 -passphrase "$2" "/work/$3" >"$4" 2>&1 || true
}
check_with_lcpchecker() {
    local licence name
    echo "Checking our licences with lcpchecker."
    # The negative controls: each must be refused for its own reason.
    checker lcpchecker "$PASSPHRASE" controls/tampered.lcpl "$WORK/controls-logs/signature.log"
    checker lcpchecker wrong ours/loan.lcpl "$WORK/controls-logs/passphrase.log"
    checker lcpchecker-stock "$PASSPHRASE" ours/loan.lcpl "$WORK/controls-logs/stock.log"
    for licence in "$WORK"/ours/*.lcpl; do
        name="$(basename "$licence")"
        checker lcpchecker "$PASSPHRASE" "ours/$name" "$WORK/lcpchecker/$name.log"
    done
    in_runtime -v "$WORK":/work -v "$SCRIPT_DIR/interop":/scripts:ro \
        "$IMAGE" python3 -I /scripts/lcpchecker_report.py /work/lcpchecker || true
}
[[ -n "$GO_NOT_RUN" ]] || check_with_lcpchecker

PASSWORD="$(head -c 24 /dev/urandom | od -An -tx1 | tr -d ' \n')"
KEY_FORM="none"
# The step of the lcpserver checks under way, for the summary if they fail.
STEP=""

# write_config <private key file in chain/>
write_config() {
    (umask 077 && cat >"$WORK/server/lcpserver.yaml" <<CONFIG
log_level: "info"
public_base_url: "http://$SERVER_CONTAINER:8989"
port: 8989
dsn: "sqlite3:///db/lcp.db"
access:
  username: "interop"
  password: "$PASSWORD"
certificate:
  cert: "/chain/provider.pem"
  private_key: "/chain/$1"
license:
  provider: "https://provider.example"
  profile: "http://readium.org/lcp/basic-profile"
  hint_link: "https://provider.example/hint/{license_id}"
status:
  fresh_license_link: "http://$SERVER_CONTAINER:8989/licenses/{license_id}"
  renew_max_days: 40
  renew_default_days: 7
resources: "/storage"
CONFIG
    )
}

# start_server <private key file in chain/>: waits at most 30 s for an answer.
start_server() {
    local deadline
    docker rm -f "$SERVER_CONTAINER" >/dev/null 2>&1 || true
    write_config "$1" || return 1
    docker run -d --name "$SERVER_CONTAINER" --network "$NETWORK" --user "$(id -u):$(id -g)" \
        -e LCPSERVER_CONFIG=/config/lcpserver.yaml \
        -v "$WORK/bin":/app:ro -v "$WORK/server":/config:ro -v "$WORK/chain":/chain:ro \
        -v "$WORK/db":/db -v "$WORK/storage":/storage \
        "$IMAGE" /app/lcpserver >/dev/null || return 1
    deadline=$((SECONDS + 30))
    while ((SECONDS < deadline)); do
        [[ "$(docker inspect -f '{{.State.Running}}' "$SERVER_CONTAINER" 2>/dev/null)" == true ]] ||
            return 1
        in_client "$IMAGE" python3 -I -c \
            'import sys, urllib.request; urllib.request.urlopen(sys.argv[1], timeout=2)' \
            "http://$SERVER_CONTAINER:8989/health" >/dev/null 2>&1 && return 0
        sleep 1
    done
    return 1
}

# Removes the password and anything long enough to be a key in hex or Base64.
redacted() {
    sed -E -e "s/$PASSWORD/<password>/g" -e 's#[A-Za-z0-9+/]{40,}={0,2}#<redacted>#g'
}

server_log() {
    echo "lcpserver's log ends with:" >&2
    docker logs --tail 20 "$SERVER_CONTAINER" 2>&1 | redacted >&2 || true
}

# Each step returns on failure: `set -e` does not apply in a function whose
# status is tested.
observed_server() {
    local detail
    STEP="creating the network"
    docker network create "$NETWORK" >/dev/null || return 1
    STEP="writing the server's password"
    (umask 077 && printf '%s' "$PASSWORD" >"$WORK/server/access-password.txt") || return 1
    STEP="starting lcpserver"
    KEY_FORM="PKCS#8"
    if ! start_server provider-key.pem; then
        server_log
        echo "lcpserver did not start with the PKCS#8 key; retrying with PKCS#1." >&2
        KEY_FORM="PKCS#1"
        start_server provider-key-pkcs1.pem || {
            server_log
            return 1
        }
    fi
    STEP="registering the publication with lcpencrypt"
    # The log holds the Content Key: it is never shown whole.
    in_client -v "$WORK/bin":/app:ro -v "$WORK/input":/input:ro -v "$WORK/storage":/storage \
        "$IMAGE" /app/lcpencrypt -input /input/sample.epub -storage /storage \
        -url "http://$SERVER_CONTAINER:8989/files" \
        -lcpsv "http://interop:$PASSWORD@$SERVER_CONTAINER:8989" -verbose \
        >"$WORK/lcpencrypt.log" 2>&1 || {
        echo "lcpencrypt failed; its log ends with:" >&2
        grep -vi encryption_key "$WORK/lcpencrypt.log" | redacted | tail -n 15 >&2 || true
        return 1
    }
    STEP="asking lcpserver for licences"
    in_client -v "$WORK":/work -v "$SCRIPT_DIR/interop":/scripts:ro \
        "$IMAGE" python3 -I /scripts/observed_licences.py /work "http://$SERVER_CONTAINER:8989" \
        2>"$WORK/observed.log" || {
        redacted <"$WORK/observed.log" >&2
        detail="$(sed -n 's/^observed server: //p' "$WORK/observed.log" | redacted | tail -n 1)"
        STEP="$STEP${detail:+ ($detail)}"
        server_log
        return 1
    }
}

check_with_lcpserver() {
    echo "Making licences with lcpserver."
    observed_server || echo "lcpserver's licences were not all made" >&2
    docker rm -f "$SERVER_CONTAINER" >/dev/null 2>&1 || true
    docker network rm "$NETWORK" >/dev/null 2>&1 || true
    if [[ -f "$WORK/observed/expected.json" ]]; then
        STEP="checking the licences with verify_license"
        cargo_test verify_observed_licences || true
        cat "$WORK/rust-observed.txt" 2>/dev/null || true
    fi
}
[[ -n "$GO_NOT_RUN" ]] || check_with_lcpserver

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
# go_verdict <command>: the same for a check that needs the Go tools.
go_verdict() {
    if [[ -n "$GO_NOT_RUN" ]]; then
        VERDICT="NOT RUN"
    else
        verdict "$@"
    fi
}
OPENSSL_LINES="$WORK/openssl-licences.txt"
CHECKER_LINES="$WORK/lcpchecker/lcpchecker.txt"
OBSERVED_LINES="$WORK/rust-observed.txt"
# reported <report> <check> <count>: <count> lines `PASS <check> ...` and no
# `FAIL <check> ...`.
reported() {
    [[ -f "$1" ]] && ! grep -q "^FAIL $2 " "$1" && [[ "$(grep -c "^PASS $2 " "$1")" == "$3" ]]
}
openssl_signatures() {
    grep -qxF "PASS licences" "$OPENSSL_LINES" 2>/dev/null &&
        reported "$OPENSSL_LINES" signature 3 && reported "$OPENSSL_LINES" signature-control 3
}
checker_passed() {
    [[ -f "$CHECKER_LINES" ]] && ! grep -q "^FAIL " "$CHECKER_LINES" &&
        [[ "$(grep -c "^PASS " "$CHECKER_LINES")" == 3 ]]
}
# refused <control> <what lcpchecker must log>
refused() {
    grep -qF "$2" "$WORK/controls-logs/$1.log"
}
observed_passed() {
    [[ -f "$OBSERVED_LINES" ]] && ! grep -q "^FAIL " "$OBSERVED_LINES" &&
        [[ "$(grep -c "^PASS .*: licence is valid$" "$OBSERVED_LINES")" == 3 ]] &&
        [[ "$(grep -c "^PASS .*: signed in the [A-Za-z]* form$" "$OBSERVED_LINES")" == 3 ]] &&
        grep -q "^PASS control: " "$OBSERVED_LINES" &&
        grep -q "test result: ok. 1 passed" "$WORK/verify_observed_licences.log"
}

verdict openssl_signatures
SIGNATURE=$VERDICT
verdict reported "$OPENSSL_LINES" chain 3
CHAIN=$VERDICT
verdict reported "$OPENSSL_LINES" values 3
VALUES=$VERDICT
verdict reported "$OPENSSL_LINES" crl 2
CRL=$VERDICT
go_verdict checker_passed
CHECKER=$VERDICT
go_verdict refused signature "failed to verify the rsa signature"
CONTROL_SIGNATURE=$VERDICT
go_verdict refused passphrase "key check failed"
CONTROL_PASSPHRASE=$VERDICT
go_verdict refused stock "certificate signed by unknown authority"
CONTROL_STOCK=$VERDICT
go_verdict observed_passed
OBSERVED=$VERDICT
FAILED_AT=""
[[ "$OBSERVED" != FAIL ]] || FAILED_AT=", failed at: $STEP"

CONTROLS=PASS
[[ "$CONTROL_SIGNATURE $CONTROL_PASSPHRASE $CONTROL_STOCK" == "PASS PASS PASS" ]] || CONTROLS=FAIL
NOT_RUN="$(sed -n 's/^NOT RUN [^:]*: /- lcpchecker, not run: /p' "$CHECKER_LINES" 2>/dev/null | sort -u || true)"
if [[ -n "$GO_NOT_RUN" ]]; then
    CONTROLS="NOT RUN"
    NOT_RUN="- lcpchecker and lcpserver, not run: $GO_NOT_RUN"
fi
FORMS="$(sed -n 's/^PASS \([a-z]*\)\.lcpl: signature, \([A-Za-z]*\) form$/\1 \2/p' "$OBSERVED_LINES" 2>/dev/null |
    paste -s -d , - | sed 's/,/, /g' || true)"
DATE="$(date -u +%Y-%m-%d)"

tee "$WORK/result.md" <<RESULT

- ours to OpenSSL, signature, with a changed byte refused: $SIGNATURE
- ours to OpenSSL, certificate chain: $CHAIN
- ours to OpenSSL, encrypted values: $VALUES
- CRL verdicts, OpenSSL's and ours: $CRL
- ours to lcpchecker, level 1: $CHECKER
- lcpchecker refuses a changed signature: $CONTROL_SIGNATURE
- lcpchecker refuses a wrong passphrase: $CONTROL_PASSPHRASE
- the unmodified lcpchecker refuses our chain: $CONTROL_STOCK
$NOT_RUN
- lcpserver to our verifier, with a changed signature refused: $OBSERVED$FAILED_AT
- canonical form of each lcpserver signature: ${FORMS:-none verified}
- private key given to lcpserver: $KEY_FORM
- lcp-server: $TAG ($COMMIT)
- Go that built the tools: $GO_VERSION
- OpenSSL in the container: $OPENSSL_VERSION
- date: $DATE
RESULT

# Adds a row after the last table row of the section `## Licences`; the end of
# the document belongs to interop-lcpencrypt.sh.
record_row() {
    awk -v row="$1" '
        /^## / { section = $0 }
        { line[NR] = $0 }
        section == "## Licences" && /^\|/ { last = NR }
        END {
            if (!last) exit 1
            for (i = 1; i <= NR; i++) {
                print line[i]
                if (i == last) print row
            }
        }' "$DOC" >"$WORK/interoperability.md" && cat "$WORK/interoperability.md" >"$DOC"
}

if [[ "$RECORD" == true ]]; then
    read -r _ VERSION _ <<<"$OPENSSL_VERSION"
    record_row "| $DATE | $TAG \`${COMMIT:0:7}\` | ${GO_VERSION#go} | $VERSION | $SIGNATURE | $CHAIN | $VALUES | $CRL | $CHECKER | $CONTROLS | $OBSERVED |" || {
        echo "not recorded: no results table under ## Licences in $DOC" >&2
        exit 1
    }
    echo "Recorded in $DOC."
fi

[[ "$FAILED" == false ]]

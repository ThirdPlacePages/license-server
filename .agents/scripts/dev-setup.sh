#!/usr/bin/env bash
# Set up a local server in .dev/: throwaway keys, an admin token, a
# configuration and an empty database, as docs/operations/local-setup.md says.
# .dev/ holds private keys and passwords: git ignores it, and nothing in it is
# for use beyond this machine.
#
#   --postgres  use PostgreSQL in the container tpp-lcp-dev-postgres, bound to
#               127.0.0.1, instead of an SQLite file
#   --down      remove that container, if this checkout started it, and .dev/
set -euo pipefail

CONTAINER=tpp-lcp-dev-postgres
IMAGE=postgres:17-alpine
# Names the checkout that started the container, which is one per machine.
LABEL=tpp-lcp-dev.checkout

fail() {
    echo "dev-setup: $1" >&2
    exit 1
}

# Runs a command, showing what it printed only when it fails.
quiet() {
    local log
    log=$("$@" 2>&1) || {
        echo "$log" >&2
        fail "$1 $2 failed"
    }
}

# The checkout that started the container; empty if it names none.
container_owner() {
    docker container inspect --format "{{index .Config.Labels \"$LABEL\"}}" "$CONTAINER"
}

POSTGRES=false
DOWN=false
for argument in "$@"; do
    case "$argument" in
        --postgres) POSTGRES=true ;;
        --down) DOWN=true ;;
        *)
            echo "Usage: $0 [--postgres] [--down]" >&2
            exit 2
            ;;
    esac
done

cd "$(dirname "${BASH_SOURCE[0]}")/../.."
ROOT="$(pwd -P)"

if [[ "$DOWN" == true ]]; then
    if command -v docker >/dev/null && docker container inspect "$CONTAINER" >/dev/null 2>&1; then
        owner="$(container_owner)"
        if [[ "$owner" == "$ROOT" ]]; then
            docker rm --force --volumes "$CONTAINER" >/dev/null
            echo "Removed the container $CONTAINER."
        else
            echo "Left the container $CONTAINER: ${owner:-no checkout it names} started it, not this one."
            echo "If nothing uses it: docker rm --force --volumes $CONTAINER"
        fi
    elif [[ -e .dev/database-url ]] && ! docker info >/dev/null 2>&1; then
        fail "Docker is not reachable, so $CONTAINER is not removed and .dev/ is kept"
    fi
    rm -rf .dev
    echo "Removed .dev/."
    exit 0
fi

[[ ! -e .dev ]] || fail ".dev/ exists; run $0 --down first"
command -v openssl >/dev/null || fail "openssl not found"
command -v cargo >/dev/null || fail "cargo not found"
# They would override .dev/lcp.toml, the database among other settings.
variables="$(compgen -e | grep '^LCP_' | grep -v '^LCP_CONFIG$' || true)"
[[ -z "$variables" ]] || fail "unset these variables first: ${variables//$'\n'/ }"
# The SQLite URL holds the path, in a TOML string: ? starts its query, % an
# escape, and " \ and control characters do not go into the string as they are.
if [[ "$POSTGRES" == false ]]; then
    case "$ROOT" in
        *[?%\"\\]* | *[[:cntrl:]]*)
            fail "the checkout's path holds ?, %, \", a backslash or a control character, which the SQLite URL cannot hold; use --postgres or move the checkout"
            ;;
    esac
fi
if [[ "$POSTGRES" == true ]]; then
    command -v docker >/dev/null && docker info >/dev/null 2>&1 ||
        fail "--postgres needs Docker, which is not reachable"
    if docker container inspect "$CONTAINER" >/dev/null 2>&1; then
        owner="$(container_owner)"
        [[ "$owner" != "$ROOT" ]] || fail "the container $CONTAINER exists; run $0 --down first"
        fail "the container $CONTAINER exists, started by ${owner:-no checkout it names}; run --down there, or if nothing uses it: docker rm --force --volumes $CONTAINER"
    fi
fi

# Built before the umask below, which would otherwise apply to target/.
cargo build -q -p lcp-cli

umask 077
mkdir .dev
trap '[[ $? -eq 0 ]] || echo "dev-setup: run $0 --down before trying again" >&2' EXIT
mkdir .dev/keys .dev/storage

# A throwaway root and a provider certificate it signs.
quiet openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj "/CN=tpp-lcp dev root" \
    -addext basicConstraints=critical,CA:TRUE \
    -addext keyUsage=critical,keyCertSign,cRLSign \
    -keyout .dev/keys/root-key.pem -out .dev/keys/root.pem
quiet openssl req -newkey rsa:2048 -nodes -subj "/CN=tpp-lcp dev provider" \
    -keyout .dev/keys/provider-key.pem -out .dev/keys/provider.csr
printf 'basicConstraints=CA:FALSE\nkeyUsage=critical,digitalSignature\n' >.dev/keys/provider.ext
# The serial file is named, as LibreSSL would otherwise cut the CA's path at its
# first dot and write .srl in the repository.
quiet openssl x509 -req -days 30 -in .dev/keys/provider.csr \
    -CA .dev/keys/root.pem -CAkey .dev/keys/root-key.pem \
    -CAcreateserial -CAserial .dev/keys/root.srl \
    -extfile .dev/keys/provider.ext -out .dev/keys/provider.pem
rm -f .dev/keys/provider.csr .dev/keys/provider.ext .dev/keys/root.srl
openssl rand -hex 32 >.dev/keys/kek-1.hex
chmod 600 .dev/keys/root-key.pem .dev/keys/provider-key.pem .dev/keys/kek-1.hex

# The token goes to its file, only its hash into the configuration.
output="$(cargo run -q -p lcp-cli -- token new)"
printf '%s\n' "$output" | sed -n 's/^token: //p' >.dev/admin-token
token_sha256="$(printf '%s\n' "$output" | sed -n 's/^sha256: //p')"
unset output
[[ -s .dev/admin-token && ${#token_sha256} -eq 64 ]] ||
    fail "lcp token new did not print a token and its hash"

if [[ "$POSTGRES" == true ]]; then
    password="$(openssl rand -hex 24)"
    # The password goes through the environment, not the arguments.
    POSTGRES_PASSWORD="$password" docker run --detach --name "$CONTAINER" \
        --label "$LABEL=$ROOT" \
        --env POSTGRES_USER=lcp --env POSTGRES_DB=lcp --env POSTGRES_PASSWORD \
        --publish 127.0.0.1::5432 "$IMAGE" >/dev/null
    port="$(docker port "$CONTAINER" 5432/tcp)"
    ready=false
    for ((attempt = 0; attempt < 60; attempt++)); do
        # Over TCP: the server that initialises the database does not listen on it.
        if docker exec "$CONTAINER" pg_isready --quiet -h 127.0.0.1 -U lcp -d lcp; then
            ready=true
            break
        fi
        sleep 1
    done
    [[ "$ready" == true ]] || fail "PostgreSQL is not ready; see: docker logs $CONTAINER"
    printf 'postgres://lcp:%s@127.0.0.1:%s/lcp\n' "$password" "${port##*:}" >.dev/database-url
    unset password
    database='url_file = "database-url"'
else
    database="url = \"sqlite://$ROOT/.dev/lcp.sqlite\""
fi

cat >.dev/lcp.toml <<EOF
# Written by .agents/scripts/dev-setup.sh, for this machine only. Relative
# paths are relative to this file's directory.

[service]
public_base_url = "http://127.0.0.1:8080"
provider = "https://provider.example"
allow_test_profile = true

[database]
$database

[storage]
directory = "storage"

[keys]
current_kek = "kek-1"

[[keys.kek]]
id = "kek-1"
path = "keys/kek-1.hex"

[[keys.signing]]
certificate = "keys/provider.pem"
private_key = "keys/provider-key.pem"

[server]
reader_address = "127.0.0.1:8080"
admin_address = "127.0.0.1:8081"
admin_token_sha256 = ["$token_sha256"]
EOF

cargo run -q -p lcp-cli -- --config .dev/lcp.toml db migrate

cat <<EOF

Set up in .dev/. Go on with docs/operations/local-setup.md: copy a DRM-free
EPUB to .dev/book.epub, then start the server in a second terminal:

  cargo run -p lcp-api -- --config .dev/lcp.toml

Remove everything again with: .agents/scripts/dev-setup.sh --down
EOF

# Local setup

This page runs the server on your machine, on SQLite or PostgreSQL, and walks from a publication to a licence and its status, over HTTP and with the `lcp` command.

The keys are throwaway and the encryption profile is the basic one, which is for testing only. **No reading app opens these licences**: an app checks the provider certificate against the root it embeds (LCP §5.5.1), and yours is not it. To try a licence in a reading app by hand, sign with EDRLab's published test certificate and key, kept outside the repository ([record 0016](../decisions/0016-clean-room-and-test-material.md)).

## Prerequisites

- Rust with `rustup`, which installs the toolchain of `rust-toolchain.toml`.
- The `openssl` command (OpenSSL or LibreSSL) and `curl`.
- Docker, for PostgreSQL only.
- For SQLite, a checkout whose path has no `?`, `%`, `"`, backslash or control character, as the database URL cannot hold them; `dev-setup.sh` refuses such a path.
- Ports 8080 and 8081 free on `127.0.0.1`. If another program holds one, change `public_base_url`, `reader_address` or `admin_address` in `.dev/lcp.toml` after the set-up, and the URLs below.
- No `LCP_` environment variable set, as they [override the configuration file](configuration.md#the-file-and-the-variables).
- A DRM-free EPUB.

Run every command from the root of the repository, in bash or zsh.

## Set up

With SQLite:

```sh
.agents/scripts/dev-setup.sh
```

or with PostgreSQL 17 in the container `tpp-lcp-dev-postgres`, on a free port of `127.0.0.1`:

```sh
.agents/scripts/dev-setup.sh --postgres
```

The script ends with `database: at the current schema` and the next steps. It writes `.dev/`, which git ignores and which only you can read:

| Path | Holds |
|---|---|
| `lcp.toml` | the [configuration](configuration.md) |
| `keys/` | a root (`root.pem`), a provider certificate it signs, their private keys and a key-encryption key; the certificates last 30 days |
| `admin-token` | the token of the admin API; the configuration holds its hash only |
| `lcp.sqlite` or `database-url` | the database, or the URL of the PostgreSQL one with its password |
| `storage/` | the protected publications |

Copy your book there:

```sh
cp /path/to/your-book.epub .dev/book.epub
```

## Start the server

In a second terminal:

```sh
cargo run -p lcp-api -- --config .dev/lcp.toml
```

It logs `listening` with both addresses, and warns that `service.public_base_url` is an `http` URL, which is expected here. The reader routes are on port 8080, the admin API on port 8081.

Back in the first terminal, define `lcp` as the command line with this configuration, and check the server:

```sh
lcp() { cargo run -q -p lcp-cli -- --config .dev/lcp.toml "$@"; }
curl --fail-with-body -w '\n' http://127.0.0.1:8081/ready
```

The answer has `"status":"ready"`, `"database":"ok"`, `"files":"ok"` and the certificate with its `days_left`.

## Add a publication

Over HTTP, with the admin token. It is throwaway: in a command like this one, other users of the machine could read it in the process list, which a platform calling the API must avoid.

```sh
curl -sS --fail-with-body -o .dev/publication.json -w '%{http_code}\n' \
  -H "Authorization: Bearer $(cat .dev/admin-token)" \
  --data-binary @.dev/book.epub \
  "http://127.0.0.1:8081/admin/v1/publications?reference=walk-http"
publication=$(sed -n 's/.*"id":"\([^"]*\)".*/\1/p' .dev/publication.json)
```

It prints `201`, and `.dev/publication.json` holds the publication. After another status, that file holds the [problem](../crates/lcp-api.md#admin-api).

The command line does the same without the server, here as a second publication:

```sh
lcp publication add .dev/book.epub --reference walk-cli
lcp publication list
```

The first prints the publication and what was encrypted; the second, one `publication:` line for each of the two.

## Issue a loan

A licence opens with the User Key, which in the basic profile is the SHA-256 of the user's passphrase. The loan below ends in 7 days, may be renewed by 7 days at a time, and never past 21 days from now. The `date` of macOS and that of Linux take different options, hence `in_days`.

```sh
printf %s 'correct horse battery staple' | openssl dgst -sha256 | awk '{print $NF}' > .dev/user-key.hex
chmod 600 .dev/user-key.hex
in_days() { date -u -v+"$1"d +%FT%TZ 2>/dev/null || date -u -d "+$1 days" +%FT%TZ; }
cat > .dev/request.json <<JSON
{"publication_id": "$publication", "kind": "loan",
 "user_key": "$(cat .dev/user-key.hex)",
 "text_hint": "Four words", "hint_url": "https://provider.example/hint/{license_id}",
 "user": {"id": "reader-17", "email": "reader@example.org"},
 "rights": {"print": 10, "copy": 2000, "end": "$(in_days 7)"},
 "renewal": {"max_end": "$(in_days 21)", "period_days": 7},
 "reference": "walk-order-1"}
JSON
curl -sS --fail-with-body -o .dev/licence.lcpl -w '%{http_code}\n' \
  -H "Authorization: Bearer $(cat .dev/admin-token)" \
  -H "Content-Type: application/json" --data @.dev/request.json \
  http://127.0.0.1:8081/admin/v1/licenses
license=$(lcp inspect .dev/licence.lcpl | sed -n 's/^id: //p')
```

It prints `201`, and `.dev/licence.lcpl` is the License Document. Verify it against your root, and look at the stored licence:

```sh
lcp verify .dev/licence.lcpl --root .dev/keys/root.pem --user-key-file .dev/user-key.hex
lcp license show "$license"
```

The verification shows `signature: valid, over the canonical form of the specification`, `certificate path: valid`, `rights: within`, `key check: valid` and ends with `valid`; revocation is `not checked`, as no list is given. The licence has `status: ready`.

## As a reading app

These are the routes a licence links to. They take no token.

```sh
curl --fail-with-body -w '\n' "http://127.0.0.1:8080/lsd/$license"
curl --fail-with-body -w '\n' -X POST "http://127.0.0.1:8080/lsd/$license/register?id=dev-1&name=Dev%20reader"
curl --fail-with-body -w '\n' -X PUT "http://127.0.0.1:8080/lsd/$license/renew?id=dev-1&name=Dev%20reader"
```

Each prints a Status Document. Its `status` is `ready`, then `active` once the device is registered; the renewal keeps it `active` and moves `updated.license`, as the end of the loan is now in 14 days.

Fetch the licence again, as an app does when `updated.license` moves, and check its new end:

```sh
curl -sS --fail-with-body -o .dev/licence.lcpl -w '%{http_code}\n' "http://127.0.0.1:8080/licenses/$license"
lcp verify .dev/licence.lcpl --root .dev/keys/root.pem --user-key-file .dev/user-key.hex
lcp inspect .dev/licence.lcpl | grep '^rights.end:'
```

It prints `200`, `valid`, and an end 7 days after the first one.

Return the loan, then look at it from the operator's side:

```sh
curl --fail-with-body -w '\n' -X PUT "http://127.0.0.1:8080/lsd/$license/return?id=dev-1&name=Dev%20reader"
lcp license show "$license"
lcp license status "$license"
```

The Status Document and the licence now say `returned`. `license status` prints the Status Document, with its `register`, `renew` and `return` events, then a `device:` line.

## Stop and remove

Stop the server with Ctrl-C, then:

```sh
.agents/scripts/dev-setup.sh --down
```

It removes `.dev/`, keys and database included, and the container `tpp-lcp-dev-postgres` if this checkout started it. There is one such container per machine, labelled `tpp-lcp-dev.checkout` with the path of the checkout that started it: elsewhere, `--down` says so and leaves it, and `--postgres` refuses to start another. When that checkout is gone or has moved, remove the container with `docker rm --force --volumes tpp-lcp-dev-postgres`.

To set up again, or after a set-up that failed, run `--down` first. A PostgreSQL container that was stopped, by a restart of Docker for example, comes back on another port: run `--down` and set up again.

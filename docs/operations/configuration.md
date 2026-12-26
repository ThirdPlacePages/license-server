# Configuration

The server and the `lcp` command take their settings from one TOML file and from environment variables, loaded by `lcp_service::config` ([record 0024](../decisions/0024-service-configuration.md)). To try the server on your own machine, follow [local setup](local-setup.md).

## The file and the variables

- The path of the file is given to the app, else read from `LCP_CONFIG`. The file holds at most 1 MiB.
- Every setting below that lists a variable is overridden by that environment variable. The `[[keys.kek]]` and `[[keys.signing]]` entries have none.
- A boolean variable is `true` or `false`. A list variable is comma-separated; an empty one is an empty list.
- A relative path, from the file or from a variable, is relative to the file's directory. A relative path inside a `sqlite:` URL is not: it is relative to the working directory of the process.
- An unknown key, and an environment variable starting with `LCP_` that names no setting, refuse the start. Some systems set such variables of their own: Kubernetes does for a Service named `lcp` unless `enableServiceLinks` is off, and the [interoperability scripts](../testing.md#interoperability) read `LCP_SERVER_SRC` and `LCP_INTEROP_DIR`.

## Settings

### `[service]`

| Key | Type | Default | Variable | Meaning |
| --- | --- | --- | --- | --- |
| `public_base_url` | string | required | `LCP_SERVICE_PUBLIC_BASE_URL` | The URL under which reading apps reach the server; licences link to it. `http` or `https`, with a host, without query, fragment, brace or user information. A trailing `/` is dropped. |
| `provider` | string | required | `LCP_SERVICE_PROVIDER` | The URI that identifies the provider, written in each licence. |
| `default_profile` | string | `http://readium.org/lcp/basic-profile` | `LCP_SERVICE_DEFAULT_PROFILE` | The encryption profile a licence's first values are made for. |
| `allow_test_profile` | boolean | `false` | `LCP_SERVICE_ALLOW_TEST_PROFILE` | Whether the basic profile, for test only, may be issued. |
| `max_devices` | integer, 1 to 4294967295 | 10 | `LCP_SERVICE_MAX_DEVICES` | The most devices a licence can have registered. |
| `device_retention_days` | integer, 1 to 36500 | 30 | `LCP_SERVICE_DEVICE_RETENTION_DAYS` | How long device data is kept after a licence ended. |
| `max_concurrent_publications` | integer, at least 1 | 2 | `LCP_SERVICE_MAX_CONCURRENT_PUBLICATIONS` | The most publications processed at once. |
| `rendered_cache_entries` | integer, 1 to 1000000 | 1000 | `LCP_SERVICE_RENDERED_CACHE_ENTRIES` | The most signed licences kept in memory. |
| `publication_redirect_base` | string | none | `LCP_SERVICE_PUBLICATION_REDIRECT_BASE` | An `https` URL of the operator's storage to which publication downloads are redirected. |

### `[publication_limits]`

The limits a publication is read within. Each is an integer of at least 1.

| Key | Default | Variable | Meaning |
| --- | --- | --- | --- |
| `max_input_bytes` | 1073741824 | `LCP_PUBLICATION_LIMITS_MAX_INPUT_BYTES` | The size of a publication file. |
| `max_entries` | 10000 | `LCP_PUBLICATION_LIMITS_MAX_ENTRIES` | The entries of the archive. |
| `max_entry_bytes` | 1073741824 | `LCP_PUBLICATION_LIMITS_MAX_ENTRY_BYTES` | The inflated size of one entry. |
| `max_total_bytes` | 4294967296 | `LCP_PUBLICATION_LIMITS_MAX_TOTAL_BYTES` | The size of all the content. |
| `max_ratio` | 200 | `LCP_PUBLICATION_LIMITS_MAX_RATIO` | The inflated bytes per compressed byte. |
| `max_document_bytes` | 16777216 | `LCP_PUBLICATION_LIMITS_MAX_DOCUMENT_BYTES` | The size of an XML or JSON document. |
| `max_xml_depth` | 32, at most 256 | `LCP_PUBLICATION_LIMITS_MAX_XML_DEPTH` | The nesting of an XML document. |
| `max_xml_attributes` | 64 | `LCP_PUBLICATION_LIMITS_MAX_XML_ATTRIBUTES` | The attributes of an XML element. |
| `max_xml_nodes` | 100000 | `LCP_PUBLICATION_LIMITS_MAX_XML_NODES` | The nodes of an XML document. |

### `[database]`

Exactly one of `url` and `url_file` is set.

| Key | Type | Default | Variable | Meaning |
| --- | --- | --- | --- | --- |
| `url` | string | - | `LCP_DATABASE_URL` | `postgres://…`, `postgresql://…` or `sqlite:…`, without a password. |
| `url_file` | path | - | `LCP_DATABASE_URL_FILE` | A [secret file](#secret-files) holding the URL, which may carry a password. Whitespace around it is ignored. |
| `max_connections` | integer, 1 to 10000 | 10 | `LCP_DATABASE_MAX_CONNECTIONS` | The connections of the pool. |
| `lock_timeout_seconds` | integer, 1 to 2147483 | 5 | `LCP_DATABASE_LOCK_TIMEOUT_SECONDS` | How long a statement waits for a lock. |

PostgreSQL connections are not encrypted: run the database on the same host or on a private network. `sslmode=require` and stronger fail to connect.

### `[storage]`

| Key | Type | Default | Variable | Meaning |
| --- | --- | --- | --- | --- |
| `directory` | path | required | `LCP_STORAGE_DIRECTORY` | An existing directory, where the protected publication files are kept. |

### `[keys]`

| Key | Type | Default | Variable | Meaning |
| --- | --- | --- | --- | --- |
| `current_kek` | string | required | `LCP_KEYS_CURRENT_KEK` | The `id` of the key-encryption key that seals new values. |

`[[keys.kek]]`, one or more key-encryption keys ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)):

| Key | Type | Meaning |
| --- | --- | --- |
| `id` | string | 1 to 64 characters of `A-Z a-z 0-9 . _ -`, unique. It is stored beside what the key sealed. |
| `path` | path | A [secret file](#secret-files) holding the key as 64 hex digits; whitespace around them is ignored. |

`[[keys.signing]]`, one or more provider certificates with their private keys ([record 0010](../decisions/0010-canonical-form-and-signing.md)):

| Key | Type | Default | Meaning |
| --- | --- | --- | --- |
| `certificate` | path | required | The certificate, PEM or DER, X.509 v3. |
| `private_key` | path | required | A [secret file](#secret-files) holding its RSA key of 2048 to 8192 bits, unencrypted PKCS#8 or PKCS#1, PEM or DER. |
| `retired` | boolean | `false` | Keeps a credential, expired or not, only for the licences whose signing time its certificate covers and no other credential does ([record 0025](../decisions/0025-retired-signing-credentials.md)). At least one credential is not retired. |

Remove a revoked or compromised certificate; do not retire it.

### `[server]`

Read by the HTTP API only, which requires the table. The `lcp` command does not need it, but a `[server]` table that is present is checked. An `LCP_SERVER_` variable creates the table when the file has none, so the `lcp` command then requires `reader_address` and `admin_token_sha256` too: leave those variables out of the environment of `lcp`.

| Key | Type | Default | Variable | Meaning |
| --- | --- | --- | --- | --- |
| `reader_address` | IP address and port | required | `LCP_SERVER_READER_ADDRESS` | Where the reader-facing routes listen. |
| `admin_address` | IP address and port | `127.0.0.1:8081` | `LCP_SERVER_ADMIN_ADDRESS` | Where the admin API listens. It may not overlap the reader address: not the same address and port, nor the same port other than 0 where either address is unspecified (`0.0.0.0` or `::`). |
| `admin_token_sha256` | list of strings | required | `LCP_SERVER_ADMIN_TOKEN_SHA256` | The SHA-256 of each admin token, 64 hex digits. Never the token itself. |
| `trusted_proxies` | list of IP addresses | empty | `LCP_SERVER_TRUSTED_PROXIES` | The proxies whose forwarding header is believed. |
| `request_timeout_seconds` | integer, 1 to 3600 | 30 | `LCP_SERVER_REQUEST_TIMEOUT_SECONDS` | How long a reader request may take; how long an upload may send nothing and wait for a permit to process a publication; how long the shutdown waits for the requests in flight. |

### `[server.rate_limit]`

| Key | Type | Default | Variable | Meaning |
| --- | --- | --- | --- | --- |
| `per_minute` | integer, 1 to 4294967295 | 120 | `LCP_SERVER_RATE_LIMIT_PER_MINUTE` | Requests a minute from one client address. |
| `burst` | integer, 1 to 4294967295 | 60 | `LCP_SERVER_RATE_LIMIT_BURST` | Requests one client address may make at once. |

### `[log]`

| Key | Type | Default | Variable | Meaning |
| --- | --- | --- | --- | --- |
| `level` | string | `info` | `LCP_LOG_LEVEL` | `error`, `warn`, `info` or `debug`. |
| `format` | string | `text` | `LCP_LOG_FORMAT` | `text` or `json`. |

## Secret files

The private keys, the key-encryption key files and `database.url_file` must be regular files of at most 1 MiB. On Unix, neither group nor others may read, write or execute them: mode `600` or `400`. A symbolic link is followed, and the file it names is checked. On other systems the mode is not checked. The configuration file and the certificates must be regular files of at most 1 MiB too, with no rule on their mode.

A new key-encryption key:

```bash
(umask 077 && openssl rand -hex 32 > kek-1.hex)
```

Keep a copy of every key-encryption key apart from the database backups: without it, nothing it sealed can be read.

## Examples

Both use the basic profile, which is for testing only.

SQLite:

```toml
[service]
public_base_url = "https://lcp.example.org"
provider = "https://www.example.org"
allow_test_profile = true

[database]
url = "sqlite:///var/lib/lcp/lcp.sqlite"

[storage]
directory = "/var/lib/lcp/publications"

[keys]
current_kek = "kek-1"

[[keys.kek]]
id = "kek-1"
path = "/etc/lcp/kek-1.hex"

[[keys.signing]]
certificate = "/etc/lcp/provider.pem"
private_key = "/etc/lcp/provider-key.pem"

[server]
reader_address = "0.0.0.0:8080"
admin_token_sha256 = ["<SHA-256 of the token, 64 hex digits>"]
```

PostgreSQL, with a second key-encryption key, a retired credential and a proxy on the same host. `database-url` holds `postgres://lcp:<password>@127.0.0.1:5432/lcp`:

```toml
[service]
public_base_url = "https://lcp.example.org"
provider = "https://www.example.org"
allow_test_profile = true

[database]
url_file = "database-url"

[storage]
directory = "/var/lib/lcp/publications"

[keys]
current_kek = "kek-2"

[[keys.kek]]
id = "kek-2"
path = "kek-2.hex"

[[keys.kek]]
id = "kek-1"
path = "kek-1.hex"

[[keys.signing]]
certificate = "provider-2.pem"
private_key = "provider-2-key.pem"

[[keys.signing]]
certificate = "provider-1.pem"
private_key = "provider-1-key.pem"
retired = true

[server]
reader_address = "127.0.0.1:8080"
admin_address = "127.0.0.1:8081"
admin_token_sha256 = ["<SHA-256 of the token, 64 hex digits>"]
trusted_proxies = ["127.0.0.1"]
```

## What refuses the start

The message names the setting, the variable or the line of the file, never a value. For a file of a `[[keys.kek]]` or `[[keys.signing]]` entry it also names the entry, from 0: `keys.signing[1]: keys.signing.private_key is unsafe: ...`.

- No configuration file, or one that cannot be read, is over 1 MiB or is not TOML.
- An unknown key or `LCP_` variable, or a value of the wrong type.
- A missing required setting, or a number outside its range.
- `public_base_url` or `publication_redirect_base` that is not an acceptable URL, or `provider` that is not an absolute URI.
- Both or neither of `database.url` and `database.url_file`, a password in `database.url`, or a URL that is neither PostgreSQL nor SQLite.
- A [secret file](#secret-files) that is missing, breaks the rule above, or does not hold what it should.
- Key-encryption key IDs that are not unique, or a `current_kek` naming none of them.
- No signing credential that is not retired; a certificate that is not X.509 v3 or whose key is not RSA of 2048 to 8192 bits; a private key that is not its certificate's; a certificate not yet valid or expired, unless it is retired.
- Overlapping `reader_address` and `admin_address`, an admin token hash that is not 64 hex digits, or a `[server]` table without `reader_address` and a token hash.
- When the service opens: a `default_profile` that names no registered profile, or one that is not legacy or is experimental; the basic profile without `allow_test_profile` ([record 0014](../decisions/0014-status-lifecycle.md)); a storage directory that does not exist or cannot be used; a database that cannot be opened or is not at the current schema, which `lcp db migrate` brings it to.
- For the HTTP API, no `[server]` table, or an address that cannot be listened on.

## Warnings

- `public_base_url` is an `http` URL: the Status Document should not be served over an insecure connection (LSD-2.1-5).
- `admin_address` is not a loopback address: put a firewall and TLS in front of it.

## Admin tokens

The admin API takes `Authorization: Bearer <token>` ([record 0015](../decisions/0015-api-access-and-privacy.md)); the settings hold only the token's SHA-256.

1. `lcp token new` prints a token, 32 random bytes as 64 hex digits, once, and its SHA-256.
2. Put the SHA-256 in `server.admin_token_sha256` and give the token to the platform that calls the API, kept in a file of mode `600`, never on a command line.
3. To rotate, list the hashes of the old and the new token, restart, move the platform to the new token, then remove the old hash and restart again. Every listed token opens the whole API.

Requests carry the token in clear: reach the admin listener only over TLS, from a proxy in front of it or on loopback.

## Supervision and PDF uploads

A crafted PDF can overflow the stack inside the PDF parser and abort the whole process ([record 0018](../decisions/0018-publication-processing-details.md), [record 0027](../decisions/0027-admin-api-contract.md)). Until the parser runs apart from the server:

- Run `lcp-api` under a supervisor that restarts it, such as systemd with `Restart=always` or a container restart policy.
- Add PDFs from providers you do not trust with `lcp publication add`, in a process of its own, rather than through `POST /admin/v1/publications`.
- An upload interrupted by an abort leaves a file in the storage directory's `incoming/`; the start removes those older than a day.

## Behind a reverse proxy

`lcp-api` speaks plain HTTP/1.1 ([record 0026](../decisions/0026-reader-facing-http.md)). In front of it:

- Terminate TLS before both listeners. Reading apps reach the reader listener at `public_base_url`; the admin listener is for the operator's platform only.
- List the proxy's address in `server.trusted_proxies`. From a listed address, the client is the right-most `X-Forwarded-For` address that is not itself listed; from any other address the header is ignored. Without the proxy in the list, every reader shares the proxy's rate-limit bucket. The proxy must append the address it saw to `X-Forwarded-For`, not pass the client's header through alone.
- Keep the paths and query strings of `/lsd/` and `/licenses/` requests out of the proxy's logs: the licence id is a capability and the query holds device data ([record 0015](../decisions/0015-api-access-and-privacy.md)). Log the route, not the URL.
- Cut slow and idle clients, and bound connections per client: the server sets no header-read timeout, and its rate limit counts requests, not connections.
- Rate limits are per instance: with several instances behind one proxy, a client may make the limit's requests at each.

## Logs

- `lcp-api` writes to standard error, without ANSI escapes. `log.format = "text"` gives a line for a person; `"json"` one JSON object a line, with `timestamp`, `level`, `target` and `fields`.
- `log.level` sets what `lcp-api` logs: `error`, `warn`, `info` (each request and the start) or `debug`. Other crates log warnings and errors only; the database driver logs nothing.
- A request line holds the method, the route template (`/lsd/{license_id}`, or `unmatched`), the status and the duration in milliseconds.
- At the start: the reader and admin addresses, each [warning](#warnings), the key-encryption key IDs, and each active signing credential's certificate fingerprint, end of validity and days left.
- A warning names the record version and certificate fingerprint of a licence signed by a credential valid only at its `updated` time; an information line those of one signed by a retired credential.
- No line holds a licence id, a path, a query string, a header, a body, a key, a token, the database URL or a reader's data.

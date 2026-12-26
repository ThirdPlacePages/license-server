# 0024: Service configuration

- Status: Accepted
- Date: 2026-12-26

## Context

The HTTP API and the CLI need the same settings, the same key files and the same start-up checks. Records [0010](0010-canonical-form-and-signing.md), [0012](0012-cryptography-and-keys-at-rest.md), [0014](0014-status-lifecycle.md) and [0015](0015-api-access-and-privacy.md) fix what some settings mean and require, not the file, the variables, the KEK file's format or the defaults. [Record 0009](0009-crate-set-and-production-profile-plugin.md) has the apps parse the configuration and `lcp-service` parse no file or variable. Decided during an unsupervised run in which the product owner role was delegated to the agent; no decision here was taken by the product owner.

Every key, type, default and variable is listed in [configuration](../operations/configuration.md).

## Decision

### The file and the variables

- Settings are one TOML file. The apps take its path as an argument, else from `LCP_CONFIG`.
- Every scalar setting is overridable by an environment variable named `LCP_`, the table path and the key, in upper case and joined by `_` (`[server.rate_limit] per_minute` is `LCP_SERVER_RATE_LIMIT_PER_MINUTE`). `server.admin_token_sha256` and `server.trusted_proxies` take a comma-separated list. The `[[keys.kek]]` and `[[keys.signing]]` entries have no variable.
- An unknown key in the file and an `LCP_` variable that names no setting refuse the start: a mistyped setting must not be ignored.
- Relative paths, from the file or from a variable, are resolved against the file's directory.
- No error quotes a value of the file, of a variable or of a file the settings name, nor a path. It names the setting, or the line of the file.

### Secrets

- A secret is never a value of the settings that names it: the settings hold the path of its file. Admin tokens are not stored at all, only their SHA-256 (record 0015).
- A database URL with a password goes in the file named by `database.url_file`. `database.url` with a password, in the URL's user information or in its `password` parameter, is refused.
- A key-encryption key file holds the key as 64 hex digits, of either case; ASCII whitespace around them is ignored. Text is easy to write, to copy to a safe place and to check by eye, and a truncated file is refused.
- A private key, a key-encryption key file and the `database.url_file` file must be regular files of at most 1 MiB that, on Unix, neither group nor others can read, write or execute (record 0010's rule, for every secret file). On other systems the mode is not checked.

### Where the loader lives (amends record 0009)

The loader is in `lcp_service::config`, and both apps call it. The CLI may not depend on the API, which alone depends on the HTTP framework, and a crate of its own would change the crate set for one module. `Service::open` still reads no file and no variable: it takes typed values, so an embedding application can build them itself. The command-line arguments remain the apps'.

### What refuses the start

- Unreadable, oversized or malformed configuration, an unknown key or variable, a value of the wrong type.
- A missing required setting: `service.public_base_url`, `service.provider`, a database, `storage.directory`, `keys.current_kek`, a key-encryption key, a signing credential that is not retired.
- A base URL that is not an `http` or `https` URL with a host and without a query, a fragment or a brace, or that holds user information; a redirect base that is not `https`; a provider that is not an absolute URI. User information in a base URL would be published in every licence; RFC 9110 §4.2.4 deprecates `user:password` in `http` and `https` URIs and forbids generating user information in a field value, which the redirect's `Location` is.
- A number below 1 or above its ceiling.
- A database URL of no supported engine, a password in `database.url`, or both or neither of `url` and `url_file`.
- A secret file that breaks the file rule, a key-encryption key file that does not hold a key, key IDs that are not unique, or a `current_kek` naming none.
- A signing credential that fails a check of record 0010, Private key loading; for a retired one, the check of its validity is that of record 0025.
- Equal reader and admin addresses, an admin token hash that is not 64 hex digits, or a `[server]` table without a reader address and a token.
- When the service opens: a set of encryption profiles that issuing would refuse, the basic profile without `allow_test_profile` among them (record 0014), and a storage directory that cannot be used.
- When the HTTP API starts: no `[server]` table.

### Warnings

Two settings are accepted and reported:

- an `http` public base URL: the Status Document should not be served over an insecure connection (LSD-2.1-5), but test and interoperability set-ups do;
- an admin address that is not loopback: record 0015 defaults to loopback, and an operator may have a reason to do otherwise.

### Defaults

| Setting | Default | Reason |
| --- | --- | --- |
| Devices per licence | 10 | More than one reader's phone, tablet and computer with reinstalls. A registration over the cap only fails to register, which a reading system must not let block reading (LSD-3.3-2). |
| Days of device data | 30 | Record 0015. |
| Requests a minute, and burst, per address | 120, 60 | A guess at what one address with several reading apps needs; the operator tunes it. |
| Rendered licences cached | 1000 | Bounds the memory; a licence not cached costs one signature. |
| Publications processed at once | 2 | Protection is bounded in memory by its limits, and two keep a small server responsive. |
| Reader request timeout | 30 s | Far above what a reader route takes. |
| Admin address | `127.0.0.1:8081` | Record 0015. |
| Basic profile | refused | It is for test only (LCP §6.1); record 0014. |

The publication limits default to those of the publication library (record 0018), the database pool to 10 connections and the lock timeout to 5 seconds.

Ceilings stop a mistyped number from crashing the process when it allocates: 1,000,000 cached licences, 10,000 database connections, the permit limit of the semaphore for publications processed at once. The others are 36,500 days of device data, the deepest XML the publication library accepts and the longest lock timeout the store accepts.

### PostgreSQL connections

PostgreSQL connections are not encrypted in this version: the database driver is built without TLS. `sslmode=require` and stronger fail to connect. The operator runs the database on the same host or on a private network. Listed in the [risk register](../implementation/risk-register.md).

## Consequences

- The CLI and the API refuse the same settings in the same words.
- Any other environment variable whose name starts with `LCP_` refuses the start, whoever set it.
- A secret cannot be given in the environment; only the path of its file can.
- An operator of a remote database needs a private network or a tunnel until TLS is built.

## Sources

All read on 2026-12-26: the records and documents linked above, the [LSD analysis](../specifications/lsd-analysis.md) and the [feature matrix](../implementation/feature-matrix.md) (this repository, MIT), for LSD-2.1-5 and LSD-3.3-2 of [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md), lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause; [RFC 9110](https://www.rfc-editor.org/rfc/rfc9110) §4.2.4, IETF Trust; the sources of `toml` 1.2.3 and of `sqlx` 0.9.1 (URL parsing and TLS), MIT OR Apache-2.0.

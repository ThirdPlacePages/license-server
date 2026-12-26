# lcp-service

The use cases of the server, between the libraries and the two apps.

## Purpose and boundary

- `lcp-service` holds every use case. The HTTP API and the CLI parse their input, call one method and format the result; neither holds a rule of its own.
- It takes no HTTP framework and sees no SQL: it joins `lcp-store`, `lcp-publication` and `lcp-license`.
- It reads the operator's configuration and key files only in `config`, which both apps call ([record 0024](../decisions/0024-service-configuration.md)). Everything else takes typed values, so an application that embeds the service can build them itself.
- It emits no logs ([conventions](../conventions.md#logging)): what an operator must see is part of the value a call returns.
- It is asynchronous, on Tokio, as the store is. Publication processing, which blocks, runs off the async threads, a bounded number at a time ([record 0013](../decisions/0013-publication-protection.md)).

## Settings and configuration

- `settings` holds the typed values and their defaults: `ServiceSettings`, `ApiSettings`, `LogSettings` and `Credentials`, the loaded signing credentials.
- `config::config_path` and `config::load` read the file and the `LCP_` variables into a `Config`: the settings, the `StoreOptions`, the storage directory and `KeyFiles`, the paths of the key files. `ApiSettings` is there when the file or a variable gives a `[server]` table. `load_from_str` does the same from a text. The variables are an argument, never read from the process.
- `config::load_sealing_keys` and `config::load_credentials` read the key files. `config::read_secret_file` is the permission check they use.
- A `ConfigError` names a setting, a variable, a line or a position, never a value or a path. `ConfigError::Credential` has the reason in its source.

Every setting and check is in [configuration](../operations/configuration.md).

## Admin tokens

`auth::AdminTokens` holds the SHA-256 of each token the settings list ([record 0015](../decisions/0015-api-access-and-privacy.md)). `verify` hashes what a client presents and compares it with every hash in constant time. `auth::new_token` makes a token of 32 random bytes, written as 64 hex digits, with its hash. Neither type shows a token or a hash in `Debug`.

## Publications

Filled when built.

## Licences

Filled when built.

## Lifecycle and maintenance

Filled when built.

# lcp-cli

The `lcp` command: the operator's command line, beside the HTTP API.

## Purpose and boundary

- It parses the arguments, calls `lcp-service` and the libraries, and formats what they return. It holds no rule of its own and takes no HTTP framework.
- `encrypt`, `inspect`, `verify`, `key check` and `token new` need no database. `encrypt`, `inspect`, `verify` and `token new` need no configuration either.
- `lcp_cli::run(profiles)` runs the command with the encryption profiles the binary registers ([record 0009](../decisions/0009-crate-set-and-production-profile-plugin.md)). The `lcp` binary of this repository registers the basic profile, which is for testing only. `lcp_cli::command()` is the command tree.

## Commands

```text
lcp encrypt <INPUT> <OUTPUT> --key-out <FILE> [--title <T>] [--cover <FILE> --cover-type jpeg|png|webp|avif]
lcp inspect <FILE>
lcp verify <LICENCE> --root <FILE>... [--intermediate <FILE>]... [--crl <FILE>]... [--at <RFC3339>] [--user-key-file <FILE>]
lcp key check
lcp token new
lcp db migrate
lcp kek rotate
lcp publication add <FILE> [--reference <R>] [--title <T>] [--cover <FILE> --cover-type jpeg|png|webp|avif]
lcp publication show (<ID> | --reference <R>)
lcp publication list [--after <ID>] [--limit <N>]
lcp publication withdraw <ID>
lcp license create --publication <ID> --kind purchase|loan --user-key-file <FILE> --text-hint <T> --hint-url <URL>
                   [--user-id <ID>] [--user-name <NAME>] [--user-email <EMAIL>] [--clear name|email]...
                   [--print <N>] [--copy <N>] [--start <RFC3339>] [--end <RFC3339>]
                   [--max-end <RFC3339>] [--renew-period-days <N>] [--reference <R>] [--out <FILE>]
lcp license show (<ID> | --reference <R>)
lcp license list [--user <ID>] [--publication <ID>] [--status ready|active|revoked|returned|cancelled|expired]
                 [--after <ID>] [--limit <N>]
lcp license document <ID> [--out <FILE>]
lcp license status <ID>
lcp license renew <ID> [--end <RFC3339>] [--beyond-maximum]
lcp license return <ID>
lcp license revoke <ID>
lcp license cancel <ID>
lcp user erase <USER_ID>
lcp purge
```

`--limit` is 100 unless given. Every command takes `--config <FILE>`, the [configuration file](../operations/configuration.md), else `LCP_CONFIG` names it; only the commands that read the configuration use it.

## Secrets

- No argument takes a secret: other users can read the arguments of a process. A secret is read from a file whose path is given.
- The User Key file of `--user-key-file` must be a regular file that neither group nor others can read, write or execute (`0600` or `0400`).
- `encrypt` creates the Content Key file of `--key-out` with mode `0600`. The Content Key never goes to the terminal or into an error.
- `--user-name` and `--user-email` are personal data and are visible in the process list while the command runs. A platform that issues licences in bulk should use the admin API.
- `token new` prints an admin token, which is the purpose of the command, once.

On systems other than Unix, file modes are neither set nor checked.

## Output and exit codes

Results go to standard output, mostly as `label: value` lines. Control characters and bidirectional controls in anything read from a file are written escaped, as `\u{1b}`.

| Exit code | Meaning |
| --- | --- |
| 0 | Success; for `verify`, the licence is valid. |
| 1 | The operation failed, or the licence did not verify. |
| 2 | Usage error: an unknown or missing argument, `--cover` on an EPUB given to `encrypt`, a date that is not RFC 3339, loan options that do not fit `--kind`. |

A failure is one line on standard error, `lcp: <message>`; it names the argument or setting at fault and holds no secret. Errors in the arguments are explained with the usage.

## encrypt

Protects an EPUB or a PDF offline ([record 0013](../decisions/0013-publication-protection.md)), with the [default publication limits](../operations/configuration.md#publication_limits). The format comes from the first bytes of the input.

- Reads `<INPUT>` and, for a PDF, the image of `--cover`, of the format `--cover-type` names. An EPUB takes no cover.
- Writes the protected publication to `<OUTPUT>`, and the Content Key, 64 lower-case hex digits and a newline, to the `--key-out` file. Neither file may exist; on a failure neither is left.
- Prints the format, the pages of a PDF, the number of encrypted resources, of clear ones and of those clear only because no manifest lists them, and the size and SHA-256 of the output.
- `--title` is the title of a PDF, else the PDF's own, else the file name. An EPUB keeps its own.

The Content Key file is the only copy of the key. Nothing is stored in a database: `publication add` does that.

## inspect

Shows what a file holds, without a key: nothing is decrypted, nothing is fetched, and no signature is checked.

| File | Shows |
| --- | --- |
| License Document | id, provider, dates, profile, rights, user id, which user fields are encrypted, each link's relation, type, length and hash, signature algorithm, certificate fingerprint and dates, the schema warnings ([record 0017](../decisions/0017-reading-and-canonicalising-documents.md)) |
| Status Document | id, status, message, both timestamps, links, `potential_rights.end`, the number and types of events, the schema warnings |
| EPUB | title, renditions, whether it holds a licence, each entry's path, ZIP method, sizes and encryption |
| LCP for PDF package | title, pages, cover, whether it holds a licence, each document |

User names and e-mail addresses, and the devices of a Status Document, are not printed. A JSON file may hold at most 1 MiB, a publication what `max_input_bytes` allows by default. A bare PDF, or anything else, is refused.

## verify

Verifies a License Document from any server and prints the result of each check, then `valid` or `not valid`; the checks and what passes are in [verifying licences](lcp-license-verification.md).

- `--root`, at least one, and `--intermediate` are certificates, PEM or DER; `--crl` are revocation lists. Without a list, revocation is not checked.
- `--at` is the time the rights and the lists are judged at, else now.
- `--user-key-file` holds the User Key as 64 hex digits or in Base64 ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)), and adds the key check.

## key check

Loads the configuration, the key-encryption keys and the signing credentials as the server does at its start, and opens no database.

Prints the id of the current key-encryption key and of the retired ones; for each signing credential whether it is active or retired ([record 0025](../decisions/0025-retired-signing-credentials.md)), the SHA-256 of its certificate, its dates, the whole days left and the size of its key; and the warnings of the configuration.

## token new

Prints a new admin token and its SHA-256 ([record 0015](../decisions/0015-api-access-and-privacy.md)). Only the hash goes into `server.admin_token_sha256`; the token is not stored and is not shown again.

## Commands with a database

Each of these reads the configuration, starts the service as the server does, with the same keys, credentials, storage directory and database, makes one [`lcp-service`](lcp-service.md) call, the one the admin API makes where it has the same operation, and prints what it returns. Run `lcp db migrate` first: every other command refuses a database that is not at the current schema, and says so.

| Command | `Service` method | Prints |
| --- | --- | --- |
| `db migrate` | none: `lcp_store::schema::migrate` | that the database is at the current schema. It creates a missing SQLite file, reads no key file and can be run again. |
| `kek rotate` | `rotate_keys` | what it sealed again and what each key ID seals |
| `publication add` | `add_publication` | the publication, its encrypted and clear resources and the pages of a PDF |
| `publication show` | `publication`, `publication_by_reference` | the publication |
| `publication list` | `list_publications` | one `publication:` line each |
| `publication withdraw` | `withdraw_publication` | the publication |
| `license create` | `issue_license` | the License Document |
| `license show` | `license`, `license_by_reference` | the licence |
| `license list` | `list_licenses` | one `licence:` line each |
| `license document` | `license_document` | the License Document |
| `license status` | `license_status` | the Status Document, then one `device:` line each, by first registration |
| `license renew`, `return`, `revoke`, `cancel` | `admin_renew`, `admin_return`, `revoke`, `cancel` | the licence |
| `user erase` | `erase_user` | the licences, devices and events it changed or deleted ([record 0023](../decisions/0023-purge-and-erasure.md)) |
| `purge` | `purge` | the licences, devices and events it changed or deleted |

A publication is shown as `id`, `reference`, `kind`, `title`, `media type`, `size`, `sha256`, `created` and `withdrawn`. A licence is shown as `id`, `publication`, `reference`, `kind`, `status` (`expired` once its end has passed), `issued`, `updated`, `status updated`, `rights.print`, `rights.copy`, `rights.start`, `rights.end`, for a loan `renewal.max_end` and `renewal.period_days`, then `user id`, `encrypted user fields`, `devices` (their number), `certificate sha256` and `version`. A value that is not set is `-`. A full page of a list ends with `next after: <ID>`, the `--after` of the next one.

A refusal of the service, such as an unknown ID or a transition the licence does not allow, exits with 1.

### Creating licences

- `--kind loan` needs `--end`, `--max-end` and `--renew-period-days`; `purchase` takes none of them. That, or a date that is not RFC 3339, is a usage error (exit 2).
- `--user-name` and `--user-email` are encrypted unless `--clear` names them.
- `created: <ID>` or, for a repeated `--reference`, `existing: <ID>` goes to standard error.
- The `--out` file must not exist. It is created before the licence is issued, so no licence is issued that cannot be written there, and removed when the command fails.

`license create` and `license document` write the signed bytes, to `--out` or to standard output. They warn on standard error when the signing certificate was not valid at the licence's `issued` time (step 2 of [record 0010](../decisions/0010-canonical-form-and-signing.md)). When standard output is a terminal, characters the terminal would act on, such as bidirectional controls, are written as JSON `\u` escapes; a pipe or a file gets the exact bytes. The Status Document of `license status` is always written that way.

`license renew` without `--end` adds the renewal period. `--beyond-maximum` allows an end after the maximum of the loan, which then rises to it.

### Rotating a key-encryption key

Configure the new key as `keys.current_kek`, keep the old one in `[[keys.kek]]`, restart every server with those settings, then run `lcp kek rotate`. It prints a `removable kek:` line for each configured key that is no longer current and seals nothing; only such a key may be removed from the settings ([record 0012](../decisions/0012-cryptography-and-keys-at-rest.md)).

### Scheduling the purge

`lcp purge` deletes the device data of licences that ended at least `service.device_retention_days` ago. Nothing runs it on its own ([record 0009](../decisions/0009-crate-set-and-production-profile-plugin.md)): schedule it with cron or a systemd timer, for example daily:

```text
0 3 * * * lcp --config /etc/lcp/lcp.toml purge
```

`wal pending: yes` after `purge` or `user erase` means the deleted values may still be in the SQLite write-ahead log; the next purge or erasure removes them.


# 11: Local development setup and closing the docs

After: 07, 09

## Goal

Give a developer or operator a local setup that runs from a clean checkout: a script that makes throwaway keys, an admin token and a configuration, for SQLite or for PostgreSQL in a container; a page that walks from there to a licence and its status over HTTP and with the CLI; and the README and crate pages reconciled with what was built. Run the walk-through from a clean checkout on both engines.

## Acceptance criteria

- AC9: "The local setup in the docs runs from a clean checkout."
- Proposal, Scope: "Local development setup: PostgreSQL in a container or SQLite, throwaway keys made by a script."
- `AGENTS.md`, Definition of done: docs describe the system as built; the CLI and API are usable where the change reaches them.

## Specification

- Record 0016: throwaway keys, made at run time, never committed; EDRLab's test certificate only for hand-run reading-app checks, from outside the repository.
- Record 0014 (OD-71) and record 0024: the basic profile needs `allow_test_profile = true`; key files at mode `0o600`; the KEK file is 64 hex digits.
- LCP §5.2.1 (LCP-5.2.1-1) and record 0010: the provider certificate is X.509 v3 with an RSA key of 2048 to 8192 bits, signed by a root the operator trusts.

## Files

Owns:
- `.agents/scripts/dev-setup.sh` (mode 755): create
- `.gitignore`: modify, add `/.dev/`
- `docs/operations/local-setup.md`: create
- `README.md`: modify, State, the crate list (`lcp-service`, `lcp-api`, `lcp-cli`), how to run
- `docs/crates/lcp-service.md`, `docs/crates/lcp-api.md`, `docs/crates/lcp-cli.md`, `docs/operations/configuration.md`: modify, only to reconcile them with the code (names, signatures, defaults, answers)

Must not touch:
- Code, `Cargo.toml` files, `Cargo.lock`. A defect found while walking through the setup is reported with the command and its output.

## Steps

1. Read `docs/operations/configuration.md`, `docs/crates/lcp-api.md`, `docs/crates/lcp-cli.md`, `.agents/scripts/new-worktree.sh` (header style) and the 06 to 09 tests' configuration helpers.
2. `.agents/scripts/dev-setup.sh [--postgres] [--down]` (`set -euo pipefail`; works from the repository root; needs `openssl` and `cargo`, and `docker` for `--postgres`):
   - Refuses to overwrite an existing `.dev/` unless `--down` was run first.
   - `.dev/keys/`: a throwaway root (`openssl req -x509 -newkey rsa:2048 -nodes -days 30 -subj "/CN=tpp-lcp dev root" -addext basicConstraints=critical,CA:TRUE -addext keyUsage=critical,keyCertSign,cRLSign`) and a provider certificate signed by it (`openssl req -newkey rsa:2048 -nodes` then `openssl x509 -req -days 30 -extfile` with `basicConstraints=CA:FALSE` and `keyUsage=critical,digitalSignature`; the version is 3 because extensions are set); `openssl rand -hex 32 > kek-1.hex`; every private file `chmod 600`, the directory `700`.
   - The admin token from `cargo run -q -p lcp-cli -- token new`, the token written to `.dev/admin-token` (`600`), its hash into the configuration.
   - `.dev/lcp.toml`: `public_base_url = "http://127.0.0.1:8080"`, `provider = "https://provider.example"`, `allow_test_profile = true`, storage `.dev/storage`, the KEK and credential, `[server]` with `reader_address = "127.0.0.1:8080"` and `admin_address = "127.0.0.1:8081"`. SQLite by default: `database.url = "sqlite://<absolute path>/.dev/lcp.sqlite"`. With `--postgres`: start `tpp-lcp-dev-postgres` (`postgres:17-alpine`, `-p 127.0.0.1:<free port>:5432`, a random password), wait until it accepts connections, write the URL with the password into `.dev/database-url` (`600`) and set `database.url_file` to it (record 0024: no password in `database.url`).
   - `cargo run -q -p lcp-cli -- --config .dev/lcp.toml db migrate`.
   - Prints the next commands of the page.
   - `--down`: `docker rm -f tpp-lcp-dev-postgres` if it exists (by that exact name only) and remove `.dev/`.
3. `docs/operations/local-setup.md`: prerequisites (Rust from `rust-toolchain.toml`, OpenSSL, Docker for PostgreSQL); `.agents/scripts/dev-setup.sh` or `--postgres`; start the server (`cargo run -p lcp-api -- --config .dev/lcp.toml`); add a publication with `curl` and the token read from the file (`-H "Authorization: Bearer $(cat .dev/admin-token)"`, `--data-binary @book.epub`) and with `lcp publication add`; issue a loan (`request.json` with the User Key as hex: `printf %s 'passphrase' | openssl dgst -sha256`); fetch the licence, the Status Document, register, renew and return with `curl`; `lcp license show` and `lcp verify --root .dev/keys/root.pem`; stop and `--down`. That the keys are throwaway and the profile is the test one, so no reading app opens these licences without EDRLab's test certificate (record 0016).
4. Walk through `docs/operations/local-setup.md` exactly as written, from a clean checkout: from the main checkout run `.agents/scripts/new-worktree.sh --detach local-setup-check <integration tip>`. The page and the script are this section's uncommitted work, so they are not on the tip: copy `.agents/scripts/dev-setup.sh` (keeping mode 755) and `docs/operations/local-setup.md` from this section's worktree into the check worktree, and nothing else (the `.gitignore` line only matters for `git status`; check that `.dev/` shows up there as untracked, which is expected without it). Then in that worktree run every command of the page, with SQLite, then `--down`, then with `--postgres`, then `--down`; each step's output as the page says. Fix the page or the script where they differ from what happens; report a code defect. Remove the worktree with `.agents/scripts/rm-worktree.sh local-setup-check`.
5. Reconcile `docs/crates/lcp-service.md`, `docs/crates/lcp-api.md`, `docs/crates/lcp-cli.md` and `docs/operations/configuration.md` with the code (every public item, setting, default, route and answer named exists as written); `README.md`: State (Phase 5 built), the three crates, links to `docs/operations/local-setup.md` and `configuration.md`. No link into `.tasks/`. `cargo doc -p lcp-service -p lcp-api -p lcp-cli --no-deps` builds without warnings.

## Tests

New: none (the script is exercised by step 4).

Run (affected only):
- `.agents/scripts/dev-setup.sh` and `.agents/scripts/dev-setup.sh --postgres`, each followed by the page's walk-through and `--down` (step 4)
- `cargo doc -p lcp-service -p lcp-api -p lcp-cli --no-deps`

## Docs

- `docs/operations/local-setup.md`: created.
- `README.md` and the crate and configuration pages: reconciled.

## Flags

Starts a container `tpp-lcp-dev-postgres`, bound to `127.0.0.1`, removed by `--down`. Human step: none required.

## Manual checks

- (human: PO) Follow `docs/operations/local-setup.md` once on a machine that has never built the repository; expected: every command answers as the page says.

## Notes

- `.dev/` holds private keys, the KEK, the admin token and a database password: never commit, print or copy them into a report.

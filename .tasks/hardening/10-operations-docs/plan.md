# 10: Operations documentation

After: 06-concurrency-load, 07-backup-restore, 08-key-rotation

## Goal

Complete the operator's guide: deployment, monitoring and upgrades, an index of every operations page, and the configuration reference reconciled with the code. Walk through the deployment page with release binaries on this machine and fix the page where it differs from what happens.

## Acceptance criteria

- AC7: "The documented procedures and the files listed under Scope exist and describe the system as built." Here: "Operations documentation: configuration, deployment, monitoring, backup, restore, rotation, upgrades" (backup and restore from 07, rotation from 08, performance from 06).
- Proposal, Goal: "an operator can deploy it, back it up, restore it and rotate its keys by following the documentation."
- Proposal, Out: TLS termination, packaging and hosting are the operator's: the pages say what the operator must provide, and ship no unit file, image or proxy configuration as a supported artefact.

## Specification

- LSD §2.1 (LSD-2.1-5: the Status Document should not be served over an insecure connection) and record 0026 (TLS in front of both listeners, the reverse proxy): what deployment must put in front of the server.
- Records 0009 (no background tasks: the operator schedules `lcp purge`), 0015 (privacy: retention, logs without licence ids), 0024 (configuration and start-up refusals), 0025, 0029.

## Files

Owns:
- `docs/operations/README.md`: create (index: every page under `docs/operations/` with one line each, in the order an operator needs them)
- `docs/operations/deployment.md`: create
- `docs/operations/monitoring.md`: create
- `docs/operations/upgrades.md`: create
- `docs/operations/configuration.md`: modify, reconcile with the code (names, defaults, variables, refusals, warnings); no new setting
- `docs/operations/local-setup.md`, `backup-restore.md`, `key-rotation.md`, `performance.md`: modify, only links and facts found wrong while walking through (say which in the report)

Must not touch:
- Code, `Cargo.toml` files, scripts. A defect found while walking through is reported with the command and its output.
- `README.md` and the root files: 13.

## Steps

1. Read every page under `docs/operations/`, `docs/crates/lcp-api.md`, `docs/crates/lcp-cli.md`, `docs/crates/lcp-service.md`, records 0009, 0015, 0024 to 0027, 0029, the code of `lcp_service::config` (every key and variable, the warnings) and `lcp_api::serve` (listeners, `/health`, `/ready`, logs, signals), and the risk register.
2. `deployment.md`: what to run (`lcp-api`, `lcp`, built with `cargo build --release --locked -p lcp-api -p lcp-cli`; production builds without `experimental-pq`); the system user, directories and modes (configuration, key files `0o600`, database, `storage.directory`, `incoming/`), and that the binary must stay executable at its path for the PDF child (record 0029: `current_exe`); the database (SQLite file on local disk, or PostgreSQL with the URL in a file: record 0024), `lcp db migrate` before the first start; the two listeners (reader public behind TLS, admin on a private address), the reverse proxy's duties (TLS, slow clients, request size, logs without query strings: record 0026); supervision (restart on exit; the server exits on a fatal start error with a message naming the setting; a supervisor that stops the whole process group, such as systemd's default `KillMode=control-group`, also kills a PDF child that is running, so the upload in progress fails and its `.part` file is swept at the next start); resource limits (memory for the server plus `max_concurrent_publications` PDF children of `pdf_isolation.memory_mib`; Linux for production because macOS bounds no child memory: record 0029); scheduled jobs (`lcp purge` daily: record 0015; backups: 07's page); a checklist before going live (production profile and certificate from EDRLab — human steps — `allow_test_profile = false`, tokens, `/ready` green, a backup restored once).
3. `monitoring.md`: `/health` and `/ready` (what each check means: database, files, credentials and their days left: `Readiness`); the log format (record 0026: route template, status, duration; start-up facts; the record 0010 and 0025 warnings) and what never appears in a log; what to alert on (readiness failing, certificate days left under 30, 5xx rate, `422 publication-rejected` spikes from PDF limits, rate-limit `429`s, disk space of the storage and database, `lcp kek rotate` usage after a rotation); key usage with `lcp key check`; what the load run measured (06's page) as a baseline, not a target.
4. `upgrades.md`: before (read the release notes and decision records added since; take a backup as 07's page says); stop; replace both binaries; `lcp db migrate` (the server refuses an unmigrated database: status-lifecycle E8); start; check `/ready`; restart is required after replacing the binary because PDF children are started from the binary's path (record 0029); rollback: there is no down-migration, so roll back by restoring the backup taken before (07's page) with the previous binaries.
5. Reconcile `configuration.md` with the code: every key, default, variable, refusal and warning the loader has, and nothing it does not (read `config.rs` on the tip; add `[pdf_isolation]` if 02's text drifted; experimental settings as post-quantum 05 wrote them).
6. Walk through `deployment.md` on this machine: build the release binaries; in a scratch directory outside the repository (made with `mktemp -d`), create the layout, keys made with `openssl` as `local-setup.md` does (throwaway), a configuration with SQLite and loopback addresses, `lcp db migrate`, start `lcp-api` in the background, check `/health` and `/ready` with `curl`, add a publication with `lcp publication add`, stop it with `SIGTERM` and check it exits cleanly; then follow `upgrades.md` once (stop, rebuild, migrate, start, `/ready`) and `monitoring.md`'s checks. Remove the directory. Fix the pages where they differ; report a code defect.
7. `docs/operations/README.md`: the index.

## Tests

New: none (the walk-through of step 6).

Run (affected only):
- `cargo build --release --locked -p lcp-api -p lcp-cli` and the walk-through of step 6

## Docs

- As in steps 2 to 7.

## Flags

None. The walk-through binds `127.0.0.1` only and uses throwaway keys in a scratch directory that is removed.

## Manual checks

- (human: PO) Follow `deployment.md` once on a Linux host that has never run the server; expected: every step answers as the page says.

## Notes

- The pages describe the system as built: no setting, command or file that the code does not have.
- Keep secrets out of examples: paths to files, never values; `0o600` everywhere a key or token lives.

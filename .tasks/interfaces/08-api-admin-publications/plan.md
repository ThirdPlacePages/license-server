# 08: lcp-api: admin router, bearer tokens, admin problems, publications and OpenAPI

After: 06

## Goal

Build the admin router: bearer-token authentication, the admin Problem Details, the publication operations (upload, get, list, withdraw), and the OpenAPI document generated from the same route declarations, with its committed snapshot, `.agents/scripts/regen-openapi.sh` and the drift test. Write record 0027, the admin API contract. 09 adds the licence operations to the same router and document.

## Acceptance criteria

- AC1: "Every admin operation works over HTTP and from the CLI through the same service method, on both databases." Here: the publication operations over HTTP.
- AC3: "Admin routes refuse a missing or wrong token and do not exist on the reader listener." Here: the first half.
- AC4: "Oversized bodies, queries and publications, hostile publications … are refused with the documented codes." Here: 413 for a publication over the limit, 422 for a hostile or unreadable one, 400 for an admin JSON body or query that is malformed or over 64 KiB.
- AC5: "The committed OpenAPI document matches the server."
- Proposal D1, D4; `AGENTS.md`, Testing: the change that adds the HTTP API adds `.agents/scripts/regen-openapi.sh`, the committed snapshot and its drift test.

## Specification

- Architecture proposal, Admin API (proposal D1): `POST /admin/v1/publications` with the EPUB or PDF as the body and metadata in the query, `201` with id, kind, size, `hash` and the encryption summary; `GET /admin/v1/publications/{id}`, `GET /admin/v1/publications?reference=`; `POST /admin/v1/publications/{id}/withdraw` (`200`, repeating changes nothing); the Error format (`application/problem+json`, RFC 9457, a `type` under one base URI of ours per kind, `title`, `status`, `detail`, and `errors` with field and reason for validation; 400, 401, 403, 404, 409, 413, 422, 503; no secret, stack trace or SQL text in a body).
- Record 0015 and architecture proposal, Authentication: `Authorization: Bearer <token>`; the server hashes the presented token and compares in constant time with each configured hash (`AdminTokens::verify`, 01); one role; several tokens.
- Record 0013: a publication over the input size is `413`, over another limit or hostile `422`.
- RFC 9457 §3.1.1: the `type` URI need not resolve; §3.1 the members; RFC 6750 §3: a `401` carries `WWW-Authenticate: Bearer`.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `utoipa = "6.0.0"`, `utoipa-axum = "0.3.0"`
- `Cargo.lock`: regenerated
- `crates/lcp-api/Cargo.toml`: modify, add `utoipa`, `utoipa-axum`
- `crates/lcp-api/src/admin/mod.rs`: replace 06's stub
- `crates/lcp-api/src/admin/auth.rs`, `admin/dto.rs`, `admin/publications.rs`: create
- `crates/lcp-api/src/admin/licences.rs`: create with `pub(crate) fn routes() -> OpenApiRouter<Service>` returning an empty `OpenApiRouter::new()` (09 replaces it)
- `crates/lcp-api/src/openapi.rs`: replace 06's stub
- `crates/lcp-api/openapi.json`: create, generated
- `.agents/scripts/regen-openapi.sh` (mode 755): create
- `crates/lcp-api/tests/common/mod.rs`: modify, append the admin helpers
- `crates/lcp-api/tests/admin_publications.rs`, `tests/openapi.rs`: create
- `docs/decisions/0027-admin-api-contract.md`: create
- `docs/crates/lcp-api.md`: modify, the line under `## Admin API`
- `docs/operations/configuration.md`: modify, add `## Admin tokens` and `## Supervision and PDF uploads`
- `docs/implementation/risk-register.md`: modify, one row

Must not touch:
- `crates/lcp-api/src/{lib,serve,middleware,problem,reader,health}.rs`: 06's. `serve::admin_router` calls `admin::router(service, settings)`, whose signature stays.
- `crates/lcp-service/**`.

## Steps

1. Read the 06 code, the `lcp-service` publication API (02), `AdminError` and its `Display`, record 0015, and `utoipa-axum`'s `OpenApiRouter` (`routes!`, `nest`, `split_for_parts`, `with_openapi`), as probed (plan Dependencies).
2. `src/admin/dto.rs` (`serde` and `utoipa::ToSchema`; every request struct `#[serde(deny_unknown_fields)]`):
   - `ProblemJson { r#type: String, title: String, status: u16, detail: Option<String>, errors: Vec<FieldError> }` (empty `errors` and absent `detail` are skipped when serialising), `FieldError { field: String, reason: String }`.
   - The problem base is `https://lcp-server.invalid/problems/` (record 0027): kinds `validation` (400), `unauthorized` (401), `body-too-large` (413, a JSON body over 64 KiB), `not-found` (404), `conflict` (409), `publication-too-large` (413), `publication-rejected` (422), `internal` (500), `unavailable` (503). Titles are fixed English sentences, one per kind (record 0014, OD-61: one place per string).
   - `pub(crate) fn admin_problem(error: &AdminError) -> Response` mapping each variant to its kind and status; `detail` is the variant's `Display` (fixed text that names a field, a conflict reason or a limit, never a value; `PublicationRejected`'s reason is `PublicationError`'s `Display`, which holds no input); `Invalid` also fills `errors` with `{ field, reason }`; `Conflict { Status(p) }` names the LSD type of `p` in `detail`. `Content-Type: application/problem+json`, `Cache-Control: no-store`.
   - `PublicationJson { id, reference, kind ("epub" | "pdf"), title, media_type, size, sha256 (lower-case hex), created_at, withdrawn_at, encryption: Option<EncryptionJson> }` with `EncryptionJson { encrypted_resources, clear_resources, unlisted_clear_resources, number_of_pages }` (present only in the answer to an upload); times as RFC 3339 strings from `Timestamp`'s `Display`. `PublicationPage { items: Vec<PublicationJson>, next: Option<String> }` (`next` is the last id when the page is full).
   - `AddPublicationQuery { reference: Option<String>, title: Option<String>, filename: Option<String> }`, `PublicationListQuery { reference: Option<String>, after: Option<String>, limit: Option<u32> }` (default 100).
   - A JSON body over the 64 KiB limit (the extractor's length-limit rejection) is `body-too-large`; any other query or JSON body the extractor refuses is a `validation` problem with the fixed detail "malformed query" or "malformed JSON body" and no part of serde's message (it can quote the input: probed with `toml`, the same serde wording).
3. `src/admin/auth.rs`: `pub(crate) async fn require_token(State(tokens): State<Arc<AdminTokens>>, request, next)`: the `Authorization` header must be `Bearer` (scheme compared case-insensitively), one space, then the token; any other form, a missing header or `verify == false` → 401 `unauthorized` with `WWW-Authenticate: Bearer` and the same body in every case. Nothing about the header is logged. Applied to everything under `/admin/v1`.
4. `src/admin/publications.rs`, with `#[utoipa::path]` on each handler (tag `publications`, `security(("bearer" = []))`, every response with its schema and the problem responses it can give) and `pub(crate) fn routes() -> OpenApiRouter<Service>` built with `routes!`:
   - `POST /publications`: `Query<AddPublicationQuery>`; a `Content-Length` over `settings.publication_limits.max_input_bytes` → 413 before reading; `service.incoming()`, then write the body frame by frame (`http_body_util::BodyExt::frame`) into `tokio::fs::File::from_std` of the incoming file's handle (`try_clone`), counting bytes, 413 as soon as the count passes the limit (the incoming file is dropped, so removed), a body error → `validation` on `body`; `sync_all`; then `add_publication(AddPublication { source: PublicationSource::Incoming(incoming), reference, title, file_name: filename, cover: None })`; `201` with `Location: /admin/v1/publications/{id}` and the `PublicationJson`. The OpenAPI request body is `application/octet-stream` (any content type is accepted: the format is detected, plan E4).
   - `GET /publications/{id}` → `publication`; `GET /publications` → `publication_by_reference` (a page of zero or one) when `reference` is given, else `list_publications`; `POST /publications/{id}/withdraw` → `withdraw_publication`, `200`.
5. `src/admin/mod.rs`: `pub(crate) fn router(service: Service, settings: &ApiSettings) -> Router` = the `Router` half of `parts()` with `require_token` on the `/admin/v1` nest, `DefaultBodyLimit::max(65_536)` (JSON bodies; the upload streams its own body), the state, `/health` and `/ready` from 06's `health` (unauthenticated), the 404 `not-found` fallback, the 405 problem of 06 (`method_not_allowed_fallback`, `Allow` kept), and 06's `log_requests` and `catch_panic`. `pub(crate) fn parts() -> (Router<Service>, utoipa::openapi::OpenApi)`: `OpenApiRouter::with_openapi(crate::openapi::ApiDoc::openapi()).nest("/admin/v1", publications::routes().merge(licences::routes())).split_for_parts()` (probed: `nest` prefixes the paths of the document). `mod auth; mod dto; mod licences; mod publications;`.
6. `src/openapi.rs`: `#[derive(utoipa::OpenApi)] #[openapi(info(title = "LCP server admin API", version = "1", description = …), modifiers(&BearerScheme), tags((name = "publications"), (name = "licences"), (name = "users")))] pub(crate) struct ApiDoc;` with a `Modify` adding the HTTP bearer scheme `bearer` (probed); `pub fn document() -> utoipa::openapi::OpenApi` (`crate::admin::parts().1`); `pub fn json() -> String` (`to_pretty_json` and a final newline; serialising cannot fail for this document, but map an error to `"{}"` rather than panic, and let the drift test catch it). The document covers `/admin/v1` only (the reader routes are the specifications'; plan E13).
7. `.agents/scripts/regen-openapi.sh`: header comment in the style of `.agents/scripts/new-worktree.sh`; `set -euo pipefail`; from the repository root, `cargo run -q -p lcp-api -- openapi > crates/lcp-api/openapi.json.tmp && mv crates/lcp-api/openapi.json.tmp crates/lcp-api/openapi.json`. Run it and commit the file.
8. `docs/decisions/0027-admin-api-contract.md` (Status Accepted; delegated product-owner role; confirms OD-62 for this version): the routes, their requests and answers (this section's and 09's: write 09's from the shapes of 09's plan, which this record fixes), the problem base URI and kinds with their codes and the mapping from `AdminError`; the refusal mapping on admin transitions (a transition the status forbids, or an LSD refusal of the same rule, is `409` naming the LSD type; an `end` the renewal rule refuses is `400` on `end`); a repeated publication `reference` is `409` (not idempotent like licences: a retried upload looks the publication up by reference); the publication's format is detected from its bytes (plan E4); a known limit: a crafted PDF can overflow the stack inside `lopdf` and abort the whole process (record 0018; isolating the parser is the hardening phase's, `.tasks/hardening/`), so the server must run under a supervisor that restarts it, and an operator who takes PDFs from untrusted sources adds them from a separate process with `lcp publication add` rather than through the API; the stale incoming files such an abort leaves are swept at the next start (02); `POST /admin/v1/users/{id}/erase` (09) erases a user's data (record 0023) and answers the counts; the PDF cover is taken by `lcp publication add --cover` only, because the architecture's "query or headers" cannot carry an image and a second body format is not worth it in this version; `revoke` takes no reason (LSD events carry none and nothing stores it); paging by `after` and `limit` (1 to 500, default 100) with `next`; `/health` and `/ready` need no token; the OpenAPI document is generated and committed. Base URI choice: `.invalid` (RFC 6761 §6.4) never resolves and is no one's domain; RFC 9457 §3.1.1 allows a non-resolvable `type`.
9. Docs: `docs/crates/lcp-api.md` `## Admin API`: authentication, problems, the publication operations with the PDF limit of record 0027, the OpenAPI snapshot and how to regenerate it, then `### Licences` reading "Filled when built."; `docs/operations/configuration.md` `## Admin tokens`: `lcp token new`, put the hash in `server.admin_token_sha256`, rotation by listing two hashes, TLS in front; `## Supervision and PDF uploads`: run `lcp-api` under a supervisor that restarts it (systemd `Restart=always`, a container restart policy), because a hostile PDF can abort the process; add PDFs from untrusted providers with `lcp publication add` in a separate process; stale `incoming/` files are swept at start. `docs/implementation/risk-register.md`: one row, a hostile PDF upload aborts the server process (record 0018, record 0027), mitigated by supervision and the CLI path until the hardening phase isolates the parser.

## Tests

New (`tests/common/mod.rs`, appended: `TestApi::admin_call(method, path, token: Option<&str>, body)`, the test token and its hash written into the configuration by 06's helper):
- `crates/lcp-api/tests/admin_publications.rs`, on both engines:
  - `token_is_required` (AC3): no header, `Bearer` with a wrong token, `Basic` with the right one, `Bearer` without a space, the hash instead of the token → 401 `unauthorized` with `WWW-Authenticate: Bearer`, identical bodies; the right token → 200; `/health` and `/ready` on the admin router need none.
  - `upload_get_list_withdraw` (AC1): an EPUB upload → 201, `Location`, `kind` `epub`, `size` and `sha256` of the stored file; a PDF upload with `title`; `GET` by id; list with `limit=1` gives `next`, the next page the other; `?reference=` → one item; withdraw twice → 200 with the same `withdrawn_at`.
  - `publication_refusals` (AC4): an upload over `max_input_bytes = 4096` with `Content-Length` and without it (a chunked body) → 413 `publication-too-large`, nothing left in `incoming/`; `raw_zip` with `../` and with a duplicate entry → 422 `publication-rejected`; a text file → 422; a repeated `reference` → 409 `conflict`; unknown and malformed ids → 404 `not-found`.
  - `malformed_admin_input`: an unknown query parameter, `limit=0`, `limit=501` → 400 `validation` (with `errors[0].field` = `limit` for the limits); a detail never echoes the input (a parameter value `<script>` absent from every body).
- `crates/lcp-api/tests/openapi.rs`: `snapshot_matches_server` (AC5): `lcp_api::openapi::json()` equals `crates/lcp-api/openapi.json` read from `CARGO_MANIFEST_DIR`; on a difference the message says to run `.agents/scripts/regen-openapi.sh`. `document_describes_the_routes`: the JSON parses, `openapi` is `3.1.0`, every path of the admin router is in `paths` with its methods, every operation lists the `bearer` security, and the problem schema is referenced by the 4xx responses.

Run (affected only):
- `cargo fmt -p lcp-api`
- `cargo clippy -p lcp-api --all-targets -- -D warnings`
- `.agents/scripts/regen-openapi.sh`
- `cargo test -p lcp-api`

## Docs

- `docs/decisions/0027-admin-api-contract.md`: created.
- `docs/crates/lcp-api.md`, `docs/operations/configuration.md`: as in step 9.

## Flags

HTTP contract change: regenerate the OpenAPI snapshot. New dependencies `utoipa`, `utoipa-axum` (reasons in the commit message). Public API contract recorded in record 0027 under the delegated product-owner role. PostgreSQL tests need Docker.

## Manual checks

None.

## Notes

- The handlers' state is `Service` (it is `Clone`); `AdminTokens` and the limits travel as layer state, `Arc`-wrapped.
- `utoipa`'s derive may need `#[allow(missing_docs)]` on generated items; put it on the narrowest item and say why in the commit message.

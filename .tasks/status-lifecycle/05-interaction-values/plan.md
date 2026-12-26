# 05: lcp-license: reading interaction values

After: 01

## Goal

Fill `lcp_license::interaction`: read the query string of a register, renew or return request into checked values (`id`, `name`, `end`), refusing hostile or malformed input with the interaction's LSD problem type, as records 0014 and 0021 say. Make `lcp_protocol::timestamp::parse_rfc3339` public so the `end` value is read by the same strict date reader as documents.

## Acceptance criteria

- Proposal, Behaviour: "Interaction values (`id`, `name`, `end`) are checked by the library as record 0014, Requests, says."
- AC9: `InteractionQuery` and `QueryRefusal` show no device value or input in `Debug` or messages.
- `AGENTS.md`, Definition of done: everything that parses outside input has tests with malformed and hostile input; `docs/testing.md`: a property test that no input makes it panic.

## Specification

- LSD 1.0 (`/Users/db/dev/tpp_drm_refs/lcp-specs/releases/lsd/latest.md`) §3.3 (line 254): register takes `id` and `name`, both required (LSD-3.3-12, LSD-3.3-13). §3.4 (line 306): return takes `id` and `name`, optional (LSD-3.4-5, LSD-3.4-6). §3.5 (line 354): renew takes `id`, `name` optional and `end`, ISO 8601, optional (LSD-3.5-7 to LSD-3.5-9). §3.1 (line 231): a failure uses a type listed for the interaction (LSD-3.1-4).
- Record 0014, Requests (OD-69, OD-70) and Status Document content (OD-54): 255 characters once decoded; a parameter given twice, a control character or a line break → 400 of the interaction's type; a query over 8 KiB → 414; an empty value is absent; `end` with `Z` or an offset with or without a colon, a space read as `+`.
- Record 0021, Interaction values: the grammar of the query string and of `end`.
- LSD analysis (`docs/specifications/lsd-analysis.md`), Hostile input: the table of cases and what we do; Reading apps: Kotlin sends `end=` empty, Swift formats `+0000` and leaves `+`, `&` and `=` unencoded.
- Record 0017 and `crates/lcp-protocol/src/timestamp.rs`: `parse_rfc3339` refuses a separator other than `T` or `t` and a second `60`, which `time` would accept.

## Files

Owns:
- `crates/lcp-license/src/interaction.rs`: replace the one-line stub of 01
- `crates/lcp-license/tests/interaction.rs`: create
- `crates/lcp-protocol/src/timestamp.rs`: modify, `pub(crate) fn parse_rfc3339` becomes `pub fn parse_rfc3339` with rustdoc; nothing else
- `docs/crates/lcp-license.md`: modify, the line under `## Interaction values` only
- `docs/crates/lcp-protocol.md`: modify, one sentence where the `timestamp` module is described

Must not touch:
- `crates/lcp-license/src/{lib,lifecycle}.rs`, `tests/lifecycle_common/mod.rs`, record 0021: section 01.
- `src/transition.rs`, `src/status_document.rs` and their tests: sections 04 and 06, in parallel.
- `Cargo.toml` files, `Cargo.lock`.

## Steps

1. Read on the tip: `crates/lcp-license/src/lifecycle.rs` (`ClientValue`, `Client`, `Interaction`), `crates/lcp-protocol/src/timestamp.rs`, `crates/lcp-protocol/src/problem.rs`, `docs/decisions/0021-lifecycle-details.md` (Interaction values), `docs/specifications/lsd-analysis.md` (Hostile input, Reading apps).
2. `crates/lcp-protocol/src/timestamp.rs`: make `parse_rfc3339` public with rustdoc: reads an RFC 3339 date-time with any offset and fraction, refusing a separator other than `T` or `t` and a second `60` (record 0017). Keep its tests.
3. `crates/lcp-license/src/interaction.rs`, `//!` doc citing LSD §3.1, §3.3 to §3.5 and records 0014, 0021:
   - `pub const MAX_QUERY_BYTES: usize = 8192;`
   - `#[derive(Clone, Default, PartialEq, Eq)] pub struct InteractionQuery { pub client: Client, pub end: Option<Timestamp> }`; `Debug` shows the client's presence and `end`.
   - `#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)] #[non_exhaustive] pub enum QueryRefusal { TooLong, Invalid(Interaction) }` with `pub fn http_status(self) -> u16` (414; else the `default_status` of the interaction's problem, 400) and `pub fn problem_details(self) -> ProblemDetails` (`ProblemDetails::about_blank(414)` with the same fallback as `Refusal::problem_details`, else `ProblemDetails::lsd(interaction.problem())`). Messages name the rule ("the query string is longer than 8 KiB", "the request's parameters are not valid"), never the input.
   - `pub fn parse_query(interaction: Interaction, query: Option<&str>) -> Result<InteractionQuery, QueryRefusal>`, the query being the raw text after `?` as received, not decoded:
     1. `None` or `""` → no parameter. Over `MAX_QUERY_BYTES` bytes → `TooLong`, before anything else is read.
     2. Split on `&`; skip empty pieces; split each at its first `=` (no `=`: the value is empty).
     3. Decode name and value with a private `fn decode(raw: &str) -> Option<String>`: `+` → space, then `%` followed by two hex digits → that byte, a `%` without two hex digits → `None`, other bytes as they are; the bytes must be UTF-8 (`String::from_utf8`), else `None`. `None` → `Invalid(interaction)`.
     4. Known names: `id` and `name` on every interaction, `end` on `Renew` only; any other decoded name is ignored. A known name seen twice → `Invalid`, even if a value is empty.
     5. An empty value is absent. `id` and `name` through `ClientValue::new`; any error → `Invalid`.
     6. `end` through a private `fn read_end(value: &str) -> Option<Timestamp>`: replace every space with `+`; when the text ends with `+` or `-` followed by exactly four ASCII digits and has no `:` in those last five characters, insert `:` before the last two digits; then `lcp_protocol::timestamp::parse_rfc3339`, then `Timestamp::from_datetime` (drops the fraction; refuses a UTC year outside 0000 to 9999). `None` → `Invalid`. Use `char_indices`, `strip_suffix`, `split_at` on checked byte positions or `str::get`, never indexing (`clippy::string_slice`, `indexing_slicing`).
     7. `Register` without `id` or without `name` → `Invalid(Register)`.
   - Rustdoc: the 4 KiB body limit, the 405 on a wrong method and the 404 of an unknown licence are the HTTP layer's (Phase 5).
4. `docs/crates/lcp-license.md`, `## Interaction values`: replace "Filled when built." with the grammar, the refusals and their codes, what is ignored, what the HTTP layer still does; records 0014, 0021. `docs/crates/lcp-protocol.md`: `parse_rfc3339` is public, for interaction values.

## Tests

New, `crates/lcp-license/tests/interaction.rs` (header of `docs/testing.md`; `mod common; mod lifecycle_common;` only if helpers are used). Expected values are written from LSD, record 0014 and the Hostile input table, not from running the code:
- `accepts`: `id=a&name=b` for each interaction; `name=My%20Phone`, `name=My+Phone` → `My Phone`; `name=%C3%A9` → `é`; unknown `foo=1` and a lone `bar` ignored; `end` on register ignored; return and renew with no query, `None` and `""`, give an empty client; `&&id=a&` → `id` only.
- `empty_values_are_absent`: Kotlin's `end=&id=a&name=b` on renew → no end; `id=&name=` on return → no id or name; on register → `Invalid(Register)`.
- `end_formats`: `2030-01-02T03:04:05Z`, `…t…z`, `+02:00`, `-0500`, `+0000` written as `%2B0000`, as a raw `+0000` (read as a space, then as `+`), and with `.5` (fraction dropped) each give the instant written by hand; `2030-01-02` (no time), `2030-01-02T03:04Z`, `2030-01-02T24:00:00Z`, `…T03:04:60Z`, `…+24:00`, `…+0060`, `99999-01-01T00:00:00Z`, `0000-01-01T00:00:00+01:00` (UTC year −1), `not-a-date` → `Invalid(Renew)`.
- `hostile` (one row per case of the Hostile input table): `id=a&id=b`, `id=a&id=` → `Invalid`; `%zz`, `%4`, trailing `%`, `%FF` (not UTF-8), `%C3` alone → `Invalid`; `%00`, `%0A`, `%0D`, `%10`, `%E2%80%A8` in `id` or `name` → `Invalid`; 255 decoded characters accepted, 256 refused, also when written as 256 `%C3%A9`; register with `id` only or `name` only → `Invalid(Register)`; a query of 8193 bytes → `TooLong`, of exactly 8192 bytes of valid parameters → accepted; each refusal's `http_status` and `problem_details` type are those of record 0014 (400 `registration`, `return`, `renew`; 414 `about:blank`).
- `no_input_panics`: proptest over strings of up to 300 characters from `[a-z=&%+0-9A-F:.TZ -]` and of arbitrary `\PC{0,300}`, for each interaction: `parse_query` returns, never panics.
- `debug_redacts` (AC9): `Debug` of an `InteractionQuery` from `id=device-123&name=Reader%20Phone` and of each refusal holds neither `device-123` nor `Reader`.

Run (affected only):
- `cargo test -p lcp-license`
- `cargo test -p lcp-protocol`

## Docs

- `docs/crates/lcp-license.md`: `## Interaction values`.
- `docs/crates/lcp-protocol.md`: `parse_rfc3339`.

## Flags

Public crate API change (`lcp_license::interaction`; `lcp_protocol::timestamp::parse_rfc3339` made public). Parses outside input. Protocol behaviour settled by records 0014 and 0021; nothing new.

## Manual checks

None.

## Notes

- Do not use `form_urlencoded` or `percent-encoding` (plan E4): they accept broken escapes.
- Names are compared after decoding, so `%69d=a` is `id`.

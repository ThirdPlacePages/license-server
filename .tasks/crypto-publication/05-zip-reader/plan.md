# 05: The safe ZIP reader

After: 04

## Goal

Fill the crate-private `zip_read` module of `lcp-publication`: open an archive only after it passes every hostile ZIP check of the publication analysis, and read entries by inflating them ourselves within `Limits`, checking real sizes and CRCs.

## Acceptance criteria

- AC5: "Every hostile-input case of the publication analysis is a typed rejection with a test, and no input panics the library." Here: every ZIP row of the Hostile input table, the decompression bomb and false sizes, and a property test over mutated archives.
- Record 0013: our pipeline checks the limits as it reads, counting real bytes.

## Specification

- `docs/specifications/publication-analysis.md`, Hostile input (rows on ZIP names, non-UTF-8 names, duplicates, header disagreement and overlap, data outside entries and second end records, links, ZIP encryption and other methods and versions, decompression bombs, false sizes) and Container (ZIP) rules; sources APPNOTE 6.3.11 (https://pkware.cachefly.net/webdocs/casestudies/APPNOTE.TXT) §4.3.6, §4.3.7, §4.3.9, §4.3.12, §4.3.14 to §4.3.16, §4.4.4, §4.4.17, §4.5, §4.6.8, §4.6.9, Appendix D; OCF 3.2 §3.4, §4.2; EPUB 3.3 §4.2.3 (names unique after canonical normalisation and full case folding: NFD(fold(NFD(x)))).
- Record 0018, decisions 1, 10 and 12 (written by section 04): entry-count check before parsing the directory, no `zip` error text kept, names from the stored bytes, Unicode extra fields refused.

## Files

Owns:
- `Cargo.toml` (workspace): modify, add `unicode-normalization = "0.1.26"`, `unicase = "2.10.0"`, `lcp-test-support = { path = "crates/lcp-test-support" }`
- `Cargo.lock`: modify
- `crates/lcp-publication/Cargo.toml`: modify, add `zip`, `flate2`, `crc32fast`, `unicode-normalization`, `unicase` to `[dependencies]` and `lcp-test-support`, `proptest` to `[dev-dependencies]` (all `.workspace = true`)
- `crates/lcp-publication/src/zip_read/mod.rs` (replaces the stub), `src/zip_read/tests.rs`: create
- `docs/crates/lcp-publication.md`: modify, fill `## ZIP checks`

Must not touch:
- `src/lib.rs`, `src/error.rs`, `src/limits.rs`, `src/protected.rs`: section 04; every error and limit kind exists; if one is missing, stop and report.
- `crates/lcp-test-support/**`, `crates/lcp-crypto/**`. If a builder lacks a knob a test needs, write the bytes in the test with `RawZip` fields, or stop and report.

## Steps

1. Types:
   - `pub(crate) enum EntryMethod { Stored, Deflated }`; `#[derive(Debug, Clone)] pub(crate) struct EntryInfo { pub index: usize, pub name: String, pub method: EntryMethod, pub compressed_size: u64, pub size: u64, pub crc32: u32, pub is_dir: bool, pub last_modified: Option<zip::DateTime> }`. `name` is the UTF-8 of the stored central-directory name bytes (record 0018, decision 12).
   - `pub(crate) fn caseless_key(name: &str) -> String`: `nfd(UniCase::unicode(nfd(name)).to_folded_case())` with `unicode_normalization::UnicodeNormalization::nfd` and `unicase::UniCase::to_folded_case` (both checked to exist in these versions); section 08 reuses it.
   - `pub(crate) struct SafeArchive<R: Read + Seek> { archive: zip::ZipArchive<R>, entries: Vec<EntryInfo>, limits: Limits, total_inflated: u64 }` with `pub fn open(input: R, limits: &Limits) -> Result<Self, PublicationError>`, `entries(&self) -> &[EntryInfo]`, `find(&self, name: &str) -> Option<&EntryInfo>`, `find_caseless(&self, name: &str) -> Option<&EntryInfo>` (by `caseless_key`), `reader(&mut self, index: usize) -> Result<EntryReader<'_, R>, PublicationError>` and `read_document(&mut self, index: usize) -> Result<Vec<u8>, PublicationError>` (whole entry, refused with `LimitExceeded { DocumentBytes }` past `max_document_bytes` by declared size and by bytes read; reader errors mapped with `PublicationError::from_io`).
2. `open`, in this order, each failure the error named; a `zip` error is never kept as a source (record 0018, decision 10):
   1. Length by `seek(End)`; above `max_input_bytes` → `InputTooLarge`; seek back to 0.
   2. Before `zip` sees the input, read the end records ourselves: search back from the end, at most 22 + 65 535 bytes, for `PK\x05\x06` whose comment length makes it end exactly at the end of the file (none → `Unreadable { NotZip }`; another `PK\x05\x06` or `PK\x06\x06` inside that comment, or bytes after it → `DataOutsideEntries`); both disk numbers 0 and entries-on-disk equal to total (`SplitArchive`). When a field is `0xFFFF`/`0xFFFFFFFF`, read the ZIP64 end locator (20 bytes immediately before the end record) and the ZIP64 end record it points to (APPNOTE §4.3.14, §4.3.15), with the same disk checks. Total entries above `max_entries` → `LimitExceeded { Entries }`; directory size above the input length, or above `max_entries × (46 + 3 × 65 535)`, → `DataOutsideEntries`. Contiguity: directory offset + directory size equals the offset of the ZIP64 end record when present, the ZIP64 record is followed directly by the locator, and the locator (or the directory) directly by the end record; otherwise `DataOutsideEntries` (the hostile row "a second end of central directory record outside entry data").
   3. `zip::ZipArchive::with_config(zip::read::Config { archive_offset: zip::read::ArchiveOffset::Known(0) }, input)` (probed: refuses a prefixed archive). On error: `Hostile { DataOutsideEntries }` if the first four bytes are not `PK\x03\x04`; else `Unreadable { NotZip }`.
   4. `archive.has_duplicate_names()` → `DuplicateEntryName`; then `archive.validate_header_consistency()` (local and central headers agree, no overlap, no unlisted local header) → `InconsistentHeaders`.
   5. For each entry, from `by_index_raw` (no decompression) and the raw local header read at `header_start()` (APPNOTE §4.3.7: 30 bytes, then name and extra field), walking extra fields as `(id: u16, len: u16, data)` with bounds checks:
      - an extra field `0x7075` or `0x6375` in the central or local extra data → `AlternateEntryName` (checked first: `zip` would replace the name with it);
      - the central name bytes are UTF-8 whatever bit 11 says (`EntryNameNotUtf8`; `zip` would otherwise decode CP437);
      - no leading `/`, no backslash, no NUL, no drive letter (`X:`), no `.` or `..` segment and no empty segment except a trailing `/` of a directory (`EntryName`);
      - `encrypted()` or flag bit 0 → `ZipEncryption`; method other than stored or deflated → `CompressionMethod`; `version_needed()` not 10, 20 or 45 → `VersionNeeded`;
      - `unix_mode()` file-type bits (`mode & 0o170000`) other than 0, regular file or directory, or an extra field `0x000d` → `LinkEntry`;
      - declared `size()` above `max_entry_bytes` → `LimitExceeded { EntryBytes }`.
   6. Coverage: sort entries by `header_start`; the first starts at 0; each entry occupies its local header, its data (`data_start` + `compressed_size`) and, with flag bit 3, a data descriptor (APPNOTE §4.3.9): 4 bytes more when it starts with `PK\x07\x08`, then CRC-32 and two sizes, 4 bytes each, or 8 bytes each when the local header holds a ZIP64 extra field (`0x0001`). The descriptor's CRC and sizes must equal the central directory's (`InconsistentHeaders`). The next entry starts exactly where the previous ends; the last ends at `central_directory_start()`. Any gap → `DataOutsideEntries`.
   7. `caseless_key` collisions between names → `DuplicateEntryName`.
3. `pub(crate) struct EntryReader<'a, R>` implementing `Read`: over the raw entry from `by_index_raw`, through `flate2::read::DeflateDecoder` for deflated entries; counts inflated bytes; refuses past `max_entry_bytes` (`EntryBytes`), past `max_total_bytes` across the archive (`TotalBytes`, on `SafeArchive::total_inflated`), past `max_ratio × max(compressed_size, 1)` once over `RATIO_FLOOR_BYTES` (`Ratio`), and past the declared size (`SizeMismatch`); at end of stream, fewer bytes than declared → `SizeMismatch`, a CRC-32 (`crc32fast::Hasher`) other than the central directory's → `CrcMismatch`; a corrupt Deflate stream → `Unreadable { NotZip, entry }`. Errors leave as `io::Error::other(PublicationError::..)` with the entry index; an error from the caller's reader passes through as is.
   Every check uses checked arithmetic and `get`; no header value sizes an allocation (`Vec::with_capacity` only from bounded constants).
4. `docs/crates/lcp-publication.md`, `## ZIP checks`: the list of step 2 and the reading limits of step 3, citing the analysis and record 0018.

## Tests

New, `src/zip_read/tests.rs` (unit, `#[cfg(test)] mod tests;` from `mod.rs`), table-driven where it can be; each case asserts the exact error and entry index:
- `opens_sample`: `EpubBuilder::epub3().build()` opens; `entries()` match `EpubBuilder::entries()`; every entry read through `reader` gives its bytes.
- `refuses_unsafe_names`: `RawZip` entries named `../x`, `a/../../x`, `/x`, `C:/x`, `a\b`, `a\0b`, `a//b`, `./a` → `Hostile { EntryName }`; `dir/` as a directory entry is accepted.
- `refuses_non_utf8_names`: name `0xff 0x41` with flag bit 11 set and not set → `EntryNameNotUtf8`.
- `refuses_alternate_names`: a CP437 name with a `0x7075` central extra field whose CRC matches and whose content is UTF-8, and a `0x6375` field → `AlternateEntryName`.
- `refuses_duplicates`: an exact duplicate, `A.xhtml` with `a.xhtml`, `é` as U+00E9 with `e` U+0301, and `ͅ` (U+0345) with `ι` (U+03B9) → `DuplicateEntryName`.
- `refuses_inconsistent_headers`: a `local_name` differing from the central name; a local method differing from the central one; an `extra_central_records` overlap → `InconsistentHeaders` (or `DuplicateEntryName` where the zip crate reports the name first: pin what it does).
- `refuses_data_outside_entries`: `prefix` bytes; bytes in `between_entries_and_directory`; bytes in `between_directory_and_end`; a comment holding `PK\x05\x06`; `suffix` bytes after the comment → `DataOutsideEntries`.
- `refuses_forged_directory`: an end record claiming 20 000 entries, and one claiming a directory larger than the file → `LimitExceeded { Entries }` and `DataOutsideEntries`, before `zip` parses anything (an input of a few hundred bytes).
- `refuses_links`: `external_attributes = unix_mode(0o120777)` with `version_made_by = 0x031E`; a central and a local extra field `0x000d` → `LinkEntry`; `unix_mode(0o100644)` and `unix_mode(0o040755)` accepted.
- `refuses_unsupported_zip`: flag bit 0 → `ZipEncryption`; method 12 → `CompressionMethod`; version needed 63 → `VersionNeeded`; disk number 1 → `SplitArchive`.
- `data_descriptors`: an entry with flag bit 3 and a `descriptor(..)` with and without signature opens and reads; a descriptor whose CRC or size differs from the central directory → `InconsistentHeaders`.
- `enforces_limits`: with small `Limits`: entries over `max_entries`; a 2 MiB deflated run of zeros under `max_ratio: 10` → `Ratio`; the same under `max_entry_bytes: 1000` → `EntryBytes` (by declared size at `open`, and by real bytes when the declared size is falsified smaller); two entries over `max_total_bytes` → `TotalBytes`; an input one byte over `max_input_bytes` → `InputTooLarge`; `read_document` over `max_document_bytes` → `LimitExceeded { DocumentBytes }`.
- `refuses_false_sizes`: declared uncompressed size larger and smaller than the data → `SizeMismatch`; a wrong CRC → `CrcMismatch`; a stored entry whose compressed size is falsified is caught at `open` or read (pin which).
- `refuses_non_zip`: empty input, 100 random bytes, a PDF → `Unreadable { NotZip }`.
- `errors_hold_no_zip_text`: for each refusal above, `std::error::Error::source()` of the error is `None` or an `io::Error` raised by the test's own reader.
- `never_panics` (proptest, 256 cases): a `RawZip` of three entries with 1 to 8 random bytes overwritten only inside its local headers, its central directory or its end record (offsets known from how `RawZip` lays them out), the sample EPUB truncated at each 1/64 of its length, and random byte strings up to 4 KiB: `open` then reading every entry returns `Ok` or `Err`, never panics.

Run (affected only):
- `cargo test -p lcp-publication`

## Docs

- `docs/crates/lcp-publication.md`: `## ZIP checks`.

## Flags

New dependencies: `unicode-normalization` (its Unicode-3.0 notice), `unicase`; `zip`, `flate2`, `crc32fast` and the path dependency `lcp-test-support` from the workspace (reasons and advisories in the plan's Dependencies table; give them in the commit message).

## Manual checks

None.

## Notes

- `zip` is built with `default-features = false` and `deflate-flate2`, which gives it a Deflate reader and writer; we never use its reader for content: never call `by_index`, `by_name` or `extract`. Read with `by_index_raw`.
- Probed on 2026-12-26: `ArchiveOffset::Known(0)` refuses a prefixed archive with "No CDFH found"; `has_duplicate_names()` reports an exact duplicate whose second copy the index map hides (`len()` counts one); `validate_header_consistency()` reports duplicates and overlaps; `zip` applies a `0x7075` field whose CRC matches (`extra_fields/extra_field.rs`) and decodes non-UTF-8 names as CP437 (`types.rs`), hence step 2.5.
- Go's `archive/zip`, used by `lcpencrypt`, writes a signed data descriptor on every entry: section 12 reads such files, so step 2.6 must accept them.

# 11: Decrypting and inspecting an EPUB

After: 10

## Goal

Implement `lcp_publication::epub::decrypt`, which turns a protected EPUB and its Content Key back into an EPUB without LCP whose resources are the original bytes, and `lcp_publication::epub::inspect`, which reports without a key what is encrypted and how; both read protected EPUBs from any producer, ours and `lcpencrypt`'s alike, under the same hostile-input checks.

## Acceptance criteria

- AC3: "... and decrypting yields the original bytes." Here: through our decryption, after our protection and after a protection shaped like the observed server's.
- AC5: here, hostile and inconsistent `encryption.xml` values in a protected EPUB (bad references, wrong lengths, unknown algorithms and compression, truncated ciphertext, an encrypted Deflate bomb), and a property test.
- AC2: here, decryption of EPUB resources whose pad bytes are random, as the observed server writes them (OBS-8, OBS-10).
- "Inspecting a protected publication reports what is encrypted and how, without a key. Decrypting needs the Content Key and yields the original bytes of every resource." (proposal, Behaviour)

## Specification

- `docs/specifications/cryptography-analysis.md`, Decryption by a consumer, step 6: for each resource in `encryption.xml`, split the IV, decrypt, strip, inflate when compressed, compare with `OriginalLength` when given. Signature and key-check steps 1 to 5 belong to licences (Phase 3): this function takes the Content Key.
- `docs/specifications/publication-analysis.md`, How reading apps read protected publications: LCP entries are recognised by the literal `RetrievalMethod` `URI` `license.lcpl#/encryption/content_key` (Kotlin, Swift); `Compression` `Method="8"` means Deflate; `OriginalLength` is the plaintext length; Large files, Reading.
- LCP §2.2 (`releases/lcp/latest.md`, lines 233 to 279) and record 0012 (pad bytes: strip by the last byte only).
- Record 0018, decisions 8 and 10: the decrypted EPUB drops `META-INF/license.lcpl` and the LCP entries of `encryption.xml`, keeping obfuscation entries, and removes the file when nothing is left; errors name no entry.
- OBS-9 to OBS-11: the observed server's EPUB (every element redeclaring its namespace as the default, empty elements with end tags, `encryption.xml` deflated, random pad bytes): what `decrypt` and `inspect` must read.

## Files

Owns:
- `crates/lcp-publication/src/epub/mod.rs`: modify, add `mod decrypt; mod inspect;` and `pub use` of the items below
- `crates/lcp-publication/src/epub/decrypt.rs`, `src/epub/inspect.rs`: create
- `crates/lcp-publication/tests/epub_read.rs`: create
- `docs/crates/lcp-publication.md`: modify, fill `### Decrypting and inspecting`

Must not touch:
- Files of sections 04 to 10 other than `src/epub/mod.rs`; `tests/common/mod.rs` is used as is. If `pipeline::PackageWriter::start_entry` or another item is missing, stop and report.

## Steps

1. Shared reading in `decrypt.rs` (or a small private helper both files use): open `SafeArchive`, `structure::read_structure`; classify each `EncryptedDataEntry`: obfuscation (`media::is_obfuscation`, IDPF or Adobe), LCP (`retrieval_uri == Some(LCP_RETRIEVAL_URI)`), or other; two entries naming the same resolved `cipher_reference` → `Hostile { DuplicateEncryptedData, entry }` (record 0018, decision 3), for `decrypt` and `inspect` alike.
2. `src/epub/decrypt.rs`: `pub fn decrypt<R: Read + Seek, W: Write + Seek>(input: R, key: &ContentKey, output: W, limits: &Limits) -> Result<DecryptedEpub, PublicationError>` with `#[derive(Debug, Clone, PartialEq, Eq)] #[non_exhaustive] pub struct DecryptedEpub { pub decrypted_resources: usize }`:
   1. Every `EncryptedData` that is not an obfuscation must be LCP with algorithm `AES256_CBC_URI` and a `Compression` `Method` absent, `0` or `8`; otherwise `Unreadable { UnsupportedEncryption }`. Its entry must exist (`Decryption { MissingEntry }`).
   2. Write `mimetype` first (stored, `application/epub+zip`); then every entry in order: the input `mimetype` and `META-INF/license.lcpl` skipped; `META-INF/encryption.xml` replaced, at the end, by `encryption_xml::write(obfuscations, &[])` when obfuscations remain, else dropped; a directory with `add_directory`; an LCP entry through `pipeline::decrypt_entry(&mut archive.reader(i)?, key, method == 8, writer.start_entry(name, method == 8, modified)?, limits, &mut total, Some(i))` with one running `total` for the whole publication (`max_total_bytes`), then the length compared with `OriginalLength` when present (`Decryption { LengthMismatch }`); anything else with `copy_entry`.
   3. Return the count of decrypted entries. Rustdoc: verification tool; it does not check a licence or a signature; the output holds the publication in clear and must be handled as such.
3. `src/epub/inspect.rs`: `pub fn inspect<R: Read + Seek>(input: R, limits: &Limits) -> Result<EpubInspection, PublicationError>` with, all `#[non_exhaustive]`:
   - `pub struct EpubInspection { pub title: Option<String>, pub renditions: Vec<String>, pub entries: Vec<EntryInspection>, pub has_license: bool, pub lcp_protected: bool, pub remote_resources: usize }`;
   - `pub struct EntryInspection { pub index: usize, pub path: String, pub zip_method: ZipMethod, pub size: u64, pub compressed_size: u64, pub state: EntryState }`;
   - `pub enum ZipMethod { Stored, Deflated }`; `pub enum EntryState { Clear, Directory, Obfuscated { algorithm: String }, Encrypted(EncryptedResource) }`;
   - `pub struct EncryptedResource { pub algorithm: Option<String>, pub lcp: bool, pub compression_method: Option<String>, pub original_length: Option<u64> }`.
   It decrypts nothing and refuses nothing for being protected: it runs `read_structure` but not `plan_protection`. `lcp_protected` is true when any entry is LCP; `remote_resources` counts `Remote` manifest items.
4. `docs/crates/lcp-publication.md`, `### Decrypting and inspecting`: what each reports and accepts, the output of `decrypt`, the refusals, and that both read the observed server's shape.

## Tests

New, `crates/lcp-publication/tests/epub_read.rs` (header of `docs/testing.md`; `mod common;`):
- `decrypts_our_protection` (AC3): `epub3()` → `protect` → `decrypt`: the decrypted EPUB, read with `common::zip_entries` and raw inflate, holds exactly `EpubBuilder::entries()` (names and bytes) with `mimetype` first and no `encryption.xml`; `decrypted_resources` equals the protected count.
- `decrypt_keeps_obfuscation_and_drops_licence`: an input with an IDPF font entry, protected, with `META-INF/license.lcpl` added afterwards to the protected ZIP (rewritten in the test with the `zip` writer): the decrypted EPUB has no licence and an `encryption.xml` holding only the IDPF entry.
- `decrypts_observed_shape` (AC2): an EPUB built in the test after OBS-9 to OBS-11, written by hand (no Go output, record 0016): `encryption.xml` with a default namespace redeclared on every element and end tags on empty elements, deflated in the ZIP; resources encrypted in the test with raw `cbc` blocks and random pad bytes (N − 1 random bytes, then N), a deflated XHTML and a stored PNG: `decrypt` gives the original bytes.
- `decrypt_refuses`: another key → `Decryption { Padding }` or `Decryption { Inflate }`; `OriginalLength` one more than the real length → `LengthMismatch`; a `CipherReference` to an absent entry → `MissingEntry`; `URI="../x"` → `Hostile { Reference }`; an LCP entry whose algorithm is `aes128-cbc`, and `Method="9"` → `UnsupportedEncryption`; an encrypted entry cut to a length that is not a multiple of 16 → `Decryption { Padding }`; 4 MiB of zeros protected, then decrypted under `max_ratio: 10` → `LimitExceeded { Ratio }`; three 1 MiB resources decrypted under `max_total_bytes` of 2 MiB → `TotalBytes`; an LCP and an IDPF entry naming the same font → `DuplicateEncryptedData`.
- `inspects_protected`: `protect`ed `epub3()`: `lcp_protected`, no licence, title, one rendition; each encrypted entry `Encrypted` with `lcp: true`, `aes256-cbc`, method `8` or `0` and `original_length`; each clear entry `Clear`; `mimetype` index 0.
- `inspects_unprotected_and_foreign`: `epub3()` unprotected: every entry `Clear` or `Directory`, `lcp_protected` false; with an IDPF font entry: `Obfuscated`; with an Adobe font entry: `Obfuscated`; with an unknown algorithm on a chapter: `Encrypted { lcp: false, .. }` (inspection does not refuse it); two entries naming one resource → `DuplicateEncryptedData`; with a remote audio item: `remote_resources == 1`.
- `never_panics` (proptest, 64 cases): a protected sample with 1 to 16 random bytes overwritten, through `inspect` and `decrypt`.

Run (affected only):
- `cargo test -p lcp-publication --test epub_read`
- `cargo test -p lcp-publication --test epub_protect`

## Docs

- `docs/crates/lcp-publication.md`: `### Decrypting and inspecting`.

## Flags

Public crate API change (`lcp_publication::epub::{decrypt, inspect}` and their types).

## Manual checks

None.

## Notes

- `inspect` returns entry paths: they come from the input and are data in the result, not text in an error. Callers that print them must escape them (Phase 5 CLI).
- Do not reuse `plan_protection` in `inspect`: a protected EPUB would be refused as already protected.

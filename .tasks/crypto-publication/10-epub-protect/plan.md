# 10: Protecting an EPUB

After: 07, 08

## Goal

Implement `lcp_publication::epub::protect`: turn a valid EPUB into an LCP-protected EPUB with the plan of section 08, streaming each encrypted resource through Deflate (Non-Codec only) and AES-256-CBC into a stored entry, and writing `META-INF/encryption.xml` with exactly the encrypted resources.

## Acceptance criteria

- AC3: "A valid EPUB is protected: every resource LCP §2.1 excludes stays clear, Non-Codec resources are deflated first, `encryption.xml` lists exactly the encrypted ones, and decrypting yields the original bytes." Decryption here is independent (`cbc` and `flate2` in the test); section 11 adds ours and section 12 OpenSSL's.
- AC5: here, refusals through the public function, and a property test over mutated EPUBs.
- "Protecting a publication takes the input, a Content Key and limits, and writes the protected file, without buffering whole resources larger than a fixed block in memory where the format allows" (proposal, Behaviour).

## Specification

- LCP §2.2 (`releases/lcp/latest.md`, lines 233 to 279): every encrypted resource is identified in `META-INF/encryption.xml` with XML Encryption; compressed streams must carry `Compression` with the original size (LCP-2.2-5), uncompressed ones should (LCP-2.2-6); `ds:KeyInfo` must use `ds:RetrievalMethod` with `URI="license.lcpl#/encryption/content_key"` and `Type="http://readium.org/2014/01/lcp#EncryptedContentKey"` (LCP-2.2-7 to LCP-2.2-9).
- `docs/specifications/publication-analysis.md`, `META-INF/encryption.xml`: the form we write (namespaces and prefixes of the LCP §2.2 example, child order `EncryptionMethod`, `KeyInfo`, `CipherData`, `EncryptionProperties`, no `Id`, `CipherReference/@URI` a percent-encoded path from the root, `Compression` `Method` `8` or `0` and `OriginalLength` for every encrypted resource); Compression before encryption; Embedded License Document (never copy a licence from the input); "Kotlin and Swift fail on an LCP EPUB that has no `META-INF/encryption.xml`. We: always write it."
- Record 0013 (EPUB) and record 0018, decisions 4 and 5: obfuscation entries kept as `Algorithm` and `CipherReference` only, the output layout.
- OBS-9 to OBS-11 (`docs/implementation/observed-lcp-server.md`): the observed server's output for the same kind of EPUB; for comparison only.

## Files

Owns:
- `crates/lcp-publication/src/epub/mod.rs`: modify, add `mod encryption_xml; mod protect;` and `pub use protect::protect;`
- `crates/lcp-publication/src/epub/protect.rs`, `src/epub/encryption_xml.rs`: create
- `crates/lcp-publication/tests/epub_protect.rs`: create
- `docs/crates/lcp-publication.md`: modify, fill `### Protecting`

Must not touch:
- `src/epub/structure/**`, `src/epub/classify/**`, `src/epub/media.rs`: section 08. Files of sections 04 to 07, `tests/common/mod.rs` (use it as is).
- `crates/lcp-crypto/**`: section 09 runs in parallel.

## Steps

1. `src/epub/encryption_xml.rs`: `pub(crate) struct LcpEntry { pub path: String, pub deflated: bool, pub original_length: u64 }`; `pub(crate) fn write(obfuscations: &[EncryptedDataEntry], lcp: &[LcpEntry]) -> String`: the XML declaration, the root `encryption` with `xmlns="urn:oasis:names:tc:opendocument:xmlns:container"`, `xmlns:enc` and `xmlns:ds`; each kept obfuscation as `enc:EncryptedData` holding `enc:EncryptionMethod Algorithm=` its own algorithm (IDPF or Adobe) and `enc:CipherData/enc:CipherReference URI="{path::encode(&entry.cipher_reference)}"` (the model holds the decoded path, so it is encoded again); each LCP entry exactly in the analysis's form with `Algorithm` `lcp_crypto::profile::AES256_CBC_URI`, the literal `RetrievalMethod`, `CipherReference URI="{path::encode(path)}"` and `comp:Compression Method="8|0" OriginalLength="n"` inside `enc:EncryptionProperty xmlns:comp="http://www.idpf.org/2016/encryption#compression"`. Attribute values are XML-escaped (`&`, `<`, `>`, `"`, `'`; `quick_xml::escape::escape` or a helper of your own).
2. `src/epub/protect.rs`: `pub fn protect<R: Read + Seek, W: Write + Seek>(input: R, output: W, key: &ContentKey, limits: &Limits) -> Result<ProtectedPublication, PublicationError>`:
   1. `zip_read::SafeArchive::open(input, limits)`, `structure::read_structure`, `classify::plan_protection`.
   2. `pipeline::PackageWriter::new(output)`; `write_stored("mimetype", b"application/epub+zip", ..)` first, with the input entry's modification time when present.
   3. Every entry in central-directory order: `Rewrite` skipped; `Directory` → `add_directory`; `Clear` → `copy_entry`; `Encrypt { deflate }` → `encrypt_entry(name, &mut archive.reader(index)?, key, deflate, modified)`, collecting an `LcpEntry` with the returned length.
   4. `write_deflated("META-INF/encryption.xml", encryption_xml::write(..))` last; `finish`.
   5. Return `ProtectedPublication { format: Epub, title: plan.title, number_of_pages: None, encrypted_resources, clear_resources, unlisted_clear_resources: plan.unlisted_clear }` (`clear_resources` counts files kept clear, directories and the rewritten files excluded).
   Rustdoc: what is clear and why (link the crate doc), the Content Key comes from the caller and is never stored or logged, the output can be large and is written in one pass, `R` and `W` must not be the same file.
3. `docs/crates/lcp-publication.md`, `### Protecting`: the order of work, the output layout and `encryption.xml` form, `OriginalLength`, records 0013 and 0018.

## Tests

New, `crates/lcp-publication/tests/epub_protect.rs` (header of `docs/testing.md`; `mod common;` for `zip_entries` and `cbc_decrypt`). Read the output with the `zip` crate through `common::zip_entries` and parse `encryption.xml` in the test with `quick_xml::Reader` directly (not our `xml` module), so the checks are independent of the code under test:
- `protects_sample` (AC3): `EpubBuilder::epub3()` with a fresh key: entry 0 is `mimetype`, stored, no extra field, `application/epub+zip`; every input entry is present in input order, `META-INF/encryption.xml` last and deflated; the clear entries of section 08's `sample_sets` are byte-identical (after inflating deflated ones) and keep their method; the encrypted ones are stored; `encryption.xml` has exactly one `EncryptedData` per encrypted resource, no others, each with the `aes256-cbc` algorithm, the literal `RetrievalMethod` `URI` and `Type`, its percent-encoded `CipherReference` (`OEBPS/text/chapitre%203%20%C3%A9.xhtml` for the non-ASCII one), `Method="8"` for Non-Codec and `"0"` for `figure.png` and `clip.mp3`, `OriginalLength` equal to the input length; each entry decrypts with `common::cbc_decrypt` (PKCS#7 checked) and, for `Method="8"`, inflates with raw Deflate to the original bytes; the two identical chapters have different ciphertexts.
- `protected_zip_is_clean`: the output passes `zip::ZipArchive::with_config(.. Known(0) ..)` and `validate_header_consistency()`; no entry has flag bit 3 (sizes in the local headers); non-ASCII names have bit 11.
- `keeps_obfuscated_font`: an input whose `encryption.xml` holds an IDPF entry for `OEBPS/fonts/font.otf`, and one with an Adobe entry for a font named `OEBPS/fonts/my font.otf`: the output's `encryption.xml` keeps one `EncryptedData` with the input's algorithm and the `CipherReference` `OEBPS/fonts/font.otf` (and `OEBPS/fonts/my%20font.otf`), the font is byte-identical and has no LCP entry.
- `counts_unlisted`: `epub3()` with an extra unlisted `OEBPS/extra.txt` → `unlisted_clear_resources == 1`, and the file is byte-identical.
- `epub2_cover_clear`: `EpubBuilder::epub2()`: `images/cover.jpg` is byte-identical and absent from `encryption.xml`.
- `refuses_through_protect`: `license(..)` → `AlreadyProtected { License }`; a `RawZip` with `../evil` → `Hostile { EntryName }`; an EPUB whose only items are nav and cover → `NothingToEncrypt`; an input over `max_input_bytes` → `InputTooLarge`. Nothing is required of the output after an error; the rustdoc says the caller discards it.
- `streams_large_resource`: `clip.mp3` replaced by 24 MiB of pseudo-random bytes (a seeded generator in the test): protection succeeds, `OriginalLength` is exact, the entry decrypts to the bytes.
- `never_panics` (proptest, 64 cases): the sample with 1 to 16 random bytes overwritten through `protect`: `Ok` or `Err`, never a panic.

Run (affected only):
- `cargo test -p lcp-publication --test epub_protect`
- `cargo test -p lcp-publication -- epub::` (section 08's unit tests)

## Docs

- `docs/crates/lcp-publication.md`: `### Protecting`.

## Flags

Public crate API change (`lcp_publication::epub::protect`).

## Manual checks

None. Opening a protected EPUB in a reading app needs a licence (Phase 3) and a person.

## Notes

- `encrypt_entry` takes the reader of the input entry; the archive and the writer are separate values, so borrow `archive` mutably only inside the loop body.
- Keep the `encryption.xml` writer deterministic: same plan, same bytes.

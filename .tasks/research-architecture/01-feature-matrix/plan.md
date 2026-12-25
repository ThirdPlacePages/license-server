# 01: Feature matrix

After: -

## Goal
One inventory of every requirement of LCP, LSD and LCP for PDF, with stable IDs that every later document cites.

## Acceptance criteria
- AC1: `docs/implementation/feature-matrix.md` lists every requirement of LCP 1.0 and LSD 1.0 with its specification section, each marked required, optional, existing-server behaviour, proposed extension or out of scope.
- Every line of the three specifications that carries a `class="rfc"` keyword, in a normative section, is covered by a row.
- Requirements stated without a tagged keyword are listed too.

## Specification
- LCP 1.0 Rev 5, all sections; LSD 1.0 Rev 5, all sections; LCP for PDF 1.0 Rev 2 (files in `../doc-rules.md`).
- LCP §1.4 and LSD §1.4: every section is normative unless labelled informative; examples are informative; keywords follow RFC 2119.
- `schema/license.schema.json`, `link.schema.json`, `status.schema.json`, `lcpdf.schema.json`: referenced by the specifications' appendices.

## Files
Owns:
- `docs/implementation/feature-matrix.md`: create

Must not touch:
- every other file under `docs/`

## Steps
1. Start the document with what it is, the specification versions and commit it was read from, and the class rules of step 3.
2. Write one table with exactly these columns, in this order: `| ID | Source | Lines | Applies to | Level | Requirement | Class | Notes |`. No cell contains `|`.
   - `ID`, written bare: `LCP-<section>-<n>` or `LSD-<section>-<n>`, numbered in order within a section; `LCP-schema-<n>` or `LSD-schema-<n>` for a requirement that only a schema states (`link.schema.json` counts as LCP); `PDF-<n>` for LCP for PDF and `lcpdf.schema.json`.
   - `Source`: `LCP §3.4`, `LSD §3.5`, `LCP-PDF`, `Key Retrieval note`, `Profile Upgrade note`, or the schema file name.
   - `Lines`: line numbers in the pinned source file, as `312`, `312-316` or `312, 318`. `-` for schema and note rows.
   - `Applies to`: `Provider` (our server or encryption tool), `Client` (a reading system) or `Document` (a file or JSON document).
   - `Level`: `MUST`, `MUST NOT`, `SHOULD`, `SHOULD NOT`, `MAY`, or `Stated` for a requirement without a keyword.
   - `Requirement`: your own words, at most 30 words.
3. `Class` follows these rules, in this order:
   - `out of scope`: it binds only a `Client` (we build no reading app), or concerns a format the proposal excludes. Say which in `Notes`. Also write `validation` in `Notes` when a tool of ours could run the same check on a licence: schema, signature, certificate path, revocation, dates.
   - `required`: it binds `Provider` or `Document` with `MUST`, `MUST NOT` or `Stated`.
   - `optional`: it binds `Provider` or `Document` with `SHOULD`, `SHOULD NOT` or `MAY`.
4. One row per obligation. A line with two obligations gives two rows; one obligation over several lines gives one row with a range. An obligation on both a provider and a client gives two rows.
5. Add the requirements without a tagged keyword. Read every "Required?" column of the tables, the prose prohibitions (LCP §2.1 files that may not be encrypted), the Basic Encryption Profile algorithm table (LCP §6.3), the failure type tables (LSD §3.3 to §3.5) and the schema constraints that add to or contradict the prose. Then check every hit of this command in the three specification files, for example the Problem Details rule of LSD §3.1:

   `grep -niwE 'must|should|may|shall|required|cannot' <file> | grep -v 'class="rfc"'`

6. Add `NOTE-KR-1` for Automatic Key Retrieval and `NOTE-PU-1` for Profile Upgrade, level `MAY`, class `optional`. More rows only where a note describes separate server features.
7. Put a count of rows per class above the table.
8. Where the text contradicts itself or a schema, say so in `Notes`.

## Tests
New:
- None: documentation.

Run (affected only):
- Save this script as `REFS/work/01-feature-matrix/coverage.py`:

```python
import pathlib
import re
import sys

spec_path, matrix_path, prefix = sys.argv[1:]
tagged, skipped, current = set(), None, 1
for number, line in enumerate(pathlib.Path(spec_path).read_text().splitlines(), 1):
    heading = re.match(r"^(#{1,4}) ", line)
    if heading:
        current = len(heading.group(1))
        if skipped is not None and current <= skipped:
            skipped = None
        if skipped is None and "Conformance Statements" in line:
            skipped = current
    elif line.strip().startswith("*This section is informative") and skipped is None:
        skipped = current
    if skipped is None and 'class="rfc"' in line:
        tagged.add(number)
covered = set()
for row in pathlib.Path(matrix_path).read_text().splitlines():
    cells = [cell.strip() for cell in row.split("|")]
    if len(cells) > 4 and cells[1].startswith(prefix + "-"):
        for first, last in re.findall(r"(\d+)(?:-(\d+))?", cells[3]):
            covered.update(range(int(first), int(last or first) + 1))
print(prefix, "tagged lines:", len(tagged), "uncovered:", sorted(tagged - covered))
```

- Run it three times. In `.test-logs/01-feature-matrix-coverage.log` each line must end `uncovered: []`, with 88, 34 and 10 tagged lines:

```bash
S=/Users/db/dev/tpp_drm_refs/lcp-specs
C=/Users/db/dev/tpp_drm_refs/work/01-feature-matrix/coverage.py
M=docs/implementation/feature-matrix.md
mkdir -p .test-logs
{ python3 -I $C $S/releases/lcp/latest.md $M LCP
  python3 -I $C $S/releases/lsd/latest.md $M LSD
  python3 -I $C $S/notes/lcp-for-pdf.md $M PDF
  echo "exit $?"; } > .test-logs/01-feature-matrix-coverage.log 2>&1
```

- The check in `../doc-rules.md`.

## Docs
- `docs/implementation/feature-matrix.md`: new.

## Flags
None.

## Manual checks
None.

## Notes
- The coverage script proves no keyword line was skipped. It does not prove a row says what the line says: read each line.

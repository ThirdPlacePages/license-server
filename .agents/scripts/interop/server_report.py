"""Reads what EDRLab's lcpchecker logged at level 4 against our server.

Run by .agents/scripts/interop-server.sh, with the folder of the logs, one per
licence (<name>.lcpl.log), as the argument. Standard library only.
lcpchecker exits 0 whatever it finds, so the results are read from its log,
whose section headings and messages were read from its output, not from its
source. Each check it logs goes under the part of level 4 it belongs to:
licence (level 1), Status Document (2), fresh licence (3), register, renew and
return (4). A line is PASS for a message of a check that passed, FAIL for each
error, WARN for each warning, SKIP for a check lcpchecker says it leaves out,
and INFO for any other information line, which may report a fault that
lcpchecker does not call one. A log that stops before lcpchecker's last
heading, or lacks a part, is a FAIL. Writes lcpchecker-server.txt (every
result), summary.txt (one line per part and licence) and rows.txt (one table
row fragment per licence) in the folder, without licence ids or long tokens.
Exits 0: what lcpchecker reports is a result to record.
"""

import pathlib
import re
import sys

PARTS = ("licence", "Status Document", "fresh licence", "register", "renew", "return")
HEADINGS = {
    "-- Check the license --": "licence",
    "-- Check the status document --": "Status Document",
    "-- Check the fresh license --": "fresh licence",
    "Checking license registration ...": "register",
    "Checking license extension (renewal) ...": "renew",
    "Checking license return ...": "return",
}
END = "-- The End --"
# Information lines that state a check passed.
PASSED = (
    re.compile(r"^The license is valid vs the json schema$"),
    re.compile(r"^The signature is valid$"),
    re.compile(r"^The passphrase passed as parameter is correct \(key check passed\)$"),
    re.compile(r"^The status doc is valid vs the json schema$"),
    re.compile(r"^A new event was created, of type (register|renew|return)$"),
    re.compile(r"^License registration successful$"),
    re.compile(r"^License extension was successful$"),
    re.compile(r"^License return was successful$"),
)
SKIPPED = re.compile(r"won't check")
LEVEL = re.compile(r"\blevel=(\w+)")
MESSAGE = re.compile(r'\bmsg=("(?:[^"\\]|\\.)*"|\S+)')
UUID = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
# Anything long enough to be a key or a hash in Base64 or hex.
TOKEN = re.compile(r"[A-Za-z0-9+/]{40,}={0,2}|[0-9a-fA-F]{32,}")


def clean(text):
    return TOKEN.sub("<redacted>", UUID.sub("<id>", text))


def entries(log):
    """(level, message) for each line of the log, the message without ids."""
    for line in log.splitlines():
        level = LEVEL.search(line)
        if level is None:
            continue
        match = MESSAGE.search(line)
        text = match.group(1).strip('"').replace('\\"', '"') if match else line
        yield level.group(1), clean(text)


def read(name, log):
    """The results of one licence: (part, verdict, message)."""
    results = []
    seen = set()
    part = None
    ended = False
    for level, text in entries(log):
        if text in HEADINGS:
            part = HEADINGS[text]
            seen.add(part)
            continue
        if text == END:
            ended = True
            continue
        where = part or "licence"
        if level in ("error", "fatal", "panic"):
            results.append((where, "FAIL", text))
        elif level == "warning":
            results.append((where, "WARN", text))
        elif SKIPPED.search(text):
            results.append((where, "SKIP", text))
        elif any(pattern.match(text) for pattern in PASSED):
            results.append((where, "PASS", text))
        elif level == "info":
            results.append((where, "INFO", text))
    if not ended:
        results.append((part or "licence", "FAIL", "lcpchecker stopped before its last check"))
    for missing in PARTS:
        if missing not in seen:
            results.append((missing, "FAIL", "lcpchecker logged nothing for this part"))
    return results


def cell(verdicts):
    counts = {verdict: verdicts.count(verdict) for verdict in ("FAIL", "WARN", "INFO", "PASS", "SKIP")}
    return ", ".join(f"{verdict} {count}" for verdict, count in counts.items() if count) or "none"


def main():
    folder = pathlib.Path(sys.argv[1])
    lines, summary, rows = [], [], []
    logs = sorted(folder.glob("*.lcpl.log"))
    for path in logs:
        name = path.name.removesuffix(".lcpl.log")
        results = read(name, path.read_text(errors="replace"))
        lines += [f"{verdict} {name}, {part}: {text}" for part, verdict, text in results]
        cells = []
        for part in PARTS:
            mine = [(verdict, text) for where, verdict, text in results if where == part]
            verdicts = [verdict for verdict, _ in mine]
            cells.append(cell(verdicts))
            notes = sorted({f"{verdict}: {text}" for verdict, text in mine if verdict != "PASS"})
            summary.append(
                f"- {name}, {part}: {cell(verdicts)}" + (f" ({'; '.join(notes)})" if notes else "")
            )
        rows.append(" | ".join([name, *cells]))
    if not logs:
        lines.append("FAIL no log of lcpchecker")
        summary.append("- FAIL: no log of lcpchecker")
    (folder / "lcpchecker-server.txt").write_text("\n".join(lines) + "\n")
    (folder / "summary.txt").write_text("\n".join(summary) + "\n")
    (folder / "rows.txt").write_text("\n".join(rows) + "\n")
    print("\n".join(lines))


if __name__ == "__main__":
    main()

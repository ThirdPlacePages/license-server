"""Reads what EDRLab's lcpchecker logged, one file per licence.

Run by .agents/scripts/interop-licensing.sh, with the folder of the logs as the
argument. Standard library only. lcpchecker exits 0 whatever it logs, so the
verdict is read from the log: a licence passes when it holds the three lines of
level 1 below and no error. An error about an unreachable URL is a check not
run, since the containers have no network, and so are levels 2 to 4; any other
error is a failure. Writes lcpchecker.txt in the folder, without licence ids,
and exits 1 on a FAIL.
"""

import pathlib
import re
import sys

PASS_LINES = (
    "The license is valid vs the json schema",
    "The signature is valid",
    "key check passed",
)
LATER_LEVELS = (
    "levels 2 to 4 (Status Document, fresh licence, register, renew, return): "
    "they need our Status Document server (Phase 5)"
)
UUID = re.compile(r"[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}")
MESSAGE = re.compile(r'\bmsg=("(?:[^"\\]|\\.)*"|\S+)')
# Anything long enough to be a key or a hash in Base64 or hex.
TOKEN = re.compile(r"[A-Za-z0-9+/]{40,}={0,2}|[0-9a-fA-F]{32,}")


def message(line):
    """The message of a log line, or the whole line, without licence ids or
    long tokens."""
    match = MESSAGE.search(line)
    text = match.group(1).strip('"').replace('\\"', '"') if match else line
    return TOKEN.sub("<redacted>", UUID.sub("<id>", text))


def read(name, log):
    errors = [line for line in log.splitlines() if "level=error" in line]
    failures = [message(line) for line in errors if "unreachable" not in line]
    failures += [f'no "{wanted}"' for wanted in PASS_LINES if wanted not in log]
    lines = [f"FAIL {name}: {failure}" for failure in failures]
    if not failures:
        lines.append(f"PASS {name}")
    lines += [
        f"NOT RUN {name}: {message(line)}" for line in errors if "unreachable" in line
    ]
    lines.append(f"NOT RUN {name}: {LATER_LEVELS}")
    return lines


def main():
    folder = pathlib.Path(sys.argv[1])
    lines = []
    for path in sorted(folder.glob("*.log")):
        lines += read(path.stem, path.read_text(errors="replace"))
    if not lines:
        lines.append("FAIL no log of lcpchecker")
    (folder / "lcpchecker.txt").write_text("\n".join(lines) + "\n")
    print("\n".join(lines))
    sys.exit(1 if any(line.startswith("FAIL ") for line in lines) else 0)


if __name__ == "__main__":
    main()

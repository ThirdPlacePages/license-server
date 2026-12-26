"""Makes licences with the observed lcpserver.

Run by .agents/scripts/interop-licensing.sh in a container on its network, with
the work directory and the server's URL as arguments. Standard library only.
The publication was registered by lcpencrypt, whose notification holds its id
and Content Key. Writes the licences as received to observed/, with what was
asked for in observed/expected.json, which holds the Content Key. Never prints
the API password, the Content Key or the User Key.
"""

import base64
import datetime
import json
import os
import pathlib
import re
import sys
import urllib.error
import urllib.request

USERNAME = "interop"
DEVICE = "id=interop-device&name=interop"


def notified(log, member):
    """A string member of the notification that lcpencrypt printed."""
    match = re.search(rf'"{member}"\s*:\s*("(?:[^"\\]|\\.)*")', log)
    if match is None:
        sys.exit(f"observed server: lcpencrypt printed no {member}")
    return json.loads(match.group(1))


class Server:
    def __init__(self, url, password):
        self.url = url
        credentials = base64.b64encode(f"{USERNAME}:{password}".encode()).decode()
        self.headers = {
            "Authorization": f"Basic {credentials}",
            "Content-Type": "application/json",
        }

    def call(self, step, method, path, body=None):
        request = urllib.request.Request(
            self.url + path,
            data=None if body is None else json.dumps(body).encode(),
            headers=self.headers,
            method=method,
        )
        try:
            with urllib.request.urlopen(request, timeout=30) as response:
                status, payload = response.status, response.read()
        except urllib.error.HTTPError as error:
            sys.exit(f"observed server: {step}: HTTP {error.code}")
        except OSError as error:
            sys.exit(f"observed server: {step}: {type(error).__name__}")
        if status not in (200, 201):
            sys.exit(f"observed server: {step}: HTTP {status}")
        return payload


def write_secret(path, data):
    descriptor = os.open(path, os.O_WRONLY | os.O_CREAT | os.O_EXCL, 0o600)
    with os.fdopen(descriptor, "wb") as file:
        file.write(data)


def stamp(delta):
    moment = datetime.datetime.now(datetime.timezone.utc) + delta
    return moment.strftime("%Y-%m-%dT%H:%M:%SZ")


def field(value, encrypted):
    return {"value": value, "encrypted": encrypted}


def main():
    work, url = pathlib.Path(sys.argv[1]), sys.argv[2]
    password = (work / "server/access-password.txt").read_text().strip()
    log = (work / "lcpencrypt.log").read_text(errors="replace")
    publication, content_key = notified(log, "uuid"), notified(log, "encryption_key")
    server = Server(url, password)
    observed = work / "observed"
    observed.mkdir(exist_ok=True)

    common = {
        "publication_id": publication,
        "user_id": "observed-user",
        "pass_hash": (work / "user-key.hex").read_text().strip(),
        "text_hint": "The throwaway passphrase",
    }
    email = "observed@example.org"
    # A clear name with a tab and a line break: the server signs them with the
    # short escapes of its own canonical form (OBS-14).
    loan = common | {
        "user_name": "Tab\tand\nline",
        "user_email": email,
        "user_encrypted": ["email"],
        "print": 10,
        "copy": 5000,
        "start": stamp(datetime.timedelta(days=-1)),
        "end": stamp(datetime.timedelta(days=14)),
    }
    nodates = common | {
        "user_name": "Observed Reader",
        "user_email": email,
        "user_encrypted": ["email", "name"],
    }

    expected = {}

    def keep(name, licence, asked):
        (observed / name).write_bytes(licence)
        encrypted = asked["user_encrypted"]
        expected[name] = {
            "content_key": content_key,
            "user": {
                "id": field(asked["user_id"], False),
                "email": field(asked["user_email"], "email" in encrypted),
                "name": field(asked["user_name"], "name" in encrypted),
            },
        }
        return json.loads(licence)["id"]

    def create(name, asked):
        licence = server.call(f"creating {name}", "POST", "/licenses/", asked)
        return keep(name, licence, asked)

    identifier = create("loan.lcpl", loan)
    create("nodates.lcpl", nodates)

    # A fresh licence of the loan after a register and a renew, which holds
    # `updated` (OBS-29).
    server.call("registering", "POST", f"/register/{identifier}?{DEVICE}")
    server.call("renewing", "PUT", f"/renew/{identifier}?{DEVICE}")
    fresh = server.call(
        "fetching the fresh licence", "POST", f"/licenses/{identifier}", loan
    )
    keep("fresh.lcpl", fresh, loan)
    expected["fresh.lcpl"]["id"] = identifier

    write_secret(observed / "expected.json", json.dumps(expected).encode())
    print(f"observed server: {len(expected)} licences made")


if __name__ == "__main__":
    main()

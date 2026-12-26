"""Issues licences through our admin API, for lcpchecker to check.

Run by .agents/scripts/interop-server.sh in a container on its network, with
the work directory, the reader URL and the admin URL as arguments. Standard
library only. Waits for /health on both listeners, uploads input/sample.epub,
and issues a loan and a purchase of it. Writes each License Document as
received to ours/, and the ids to ours/ids.json. Never prints the admin token,
the User Key or a licence id.
"""

import datetime
import json
import pathlib
import sys
import time
import urllib.error
import urllib.request

HINT_URL = "http://tpp-interop-srv-server:8080/health"


def fail(step, detail):
    sys.exit(f"server flow: {step}: {detail}")


def call(step, url, method="GET", body=None, headers=None, expect=201):
    request = urllib.request.Request(url, data=body, headers=headers or {}, method=method)
    try:
        with urllib.request.urlopen(request, timeout=30) as response:
            status, payload = response.status, response.read()
    except urllib.error.HTTPError as error:
        problem = error.read()[:300].decode(errors="replace")
        fail(step, f"HTTP {error.code} {problem}")
    except OSError as error:
        fail(step, type(error).__name__)
    if status != expect:
        fail(step, f"HTTP {status}")
    return payload


def wait_for(url):
    deadline = time.monotonic() + 30
    while time.monotonic() < deadline:
        try:
            with urllib.request.urlopen(url, timeout=2) as response:
                if response.status == 200:
                    return
        except OSError:
            pass
        time.sleep(0.5)
    fail("waiting for the server", f"no answer from {url}")


def rfc3339(moment):
    return moment.replace(microsecond=0).strftime("%Y-%m-%dT%H:%M:%SZ")


def main():
    work = pathlib.Path(sys.argv[1])
    reader, admin = sys.argv[2].rstrip("/"), sys.argv[3].rstrip("/")
    token = (work / "token.txt").read_text().strip()
    user_key = (work / "user-key.hex").read_text().strip()
    authorization = {"Authorization": f"Bearer {token}"}

    wait_for(f"{reader}/health")
    wait_for(f"{admin}/health")

    publication = json.loads(
        call(
            "uploading the publication",
            f"{admin}/admin/v1/publications?reference=interop-epub",
            "POST",
            (work / "input/sample.epub").read_bytes(),
            {**authorization, "Content-Type": "application/epub+zip"},
        )
    )
    publication_id = publication["id"]

    now = datetime.datetime.now(datetime.timezone.utc)
    common = {
        "publication_id": publication_id,
        "user_key": user_key,
        "text_hint": "The interoperability passphrase",
        "hint_url": HINT_URL,
        "user": {
            "id": "interop-reader",
            "name": "Interop Reader",
            "email": "reader@provider.example",
        },
    }
    requests = {
        "loan": {
            **common,
            "kind": "loan",
            "reference": "interop-loan",
            "rights": {
                "print": 10,
                "copy": 5000,
                "start": rfc3339(now - datetime.timedelta(days=1)),
                "end": rfc3339(now + datetime.timedelta(days=14)),
            },
            "renewal": {
                "max_end": rfc3339(now + datetime.timedelta(days=40)),
                "period_days": 7,
            },
        },
        "purchase": {
            **common,
            "kind": "purchase",
            "reference": "interop-purchase",
        },
    }

    ids = {"publication": publication_id}
    for name, request in requests.items():
        document = call(
            f"issuing the {name}",
            f"{admin}/admin/v1/licenses",
            "POST",
            json.dumps(request).encode(),
            {**authorization, "Content-Type": "application/json"},
        )
        (work / "ours" / f"{name}.lcpl").write_bytes(document)
        ids[name] = json.loads(document)["id"]
    (work / "ours" / "ids.json").write_text(json.dumps(ids) + "\n")
    print("server flow: uploaded the publication and issued the loan and the purchase")


if __name__ == "__main__":
    main()

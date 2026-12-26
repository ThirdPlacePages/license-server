"""Checks the licences we issue with OpenSSL.

Run by .agents/scripts/interop-licensing.sh inside its container, with the work
directory as the argument. Standard library only. The canonical form of LCP §5.3
is written with Python's json module, not with our code: the two agree for
strings without U+0000 to U+001F, U+2028 and U+2029, which are refused first
(record 0010). Prints one PASS or FAIL line per check, also to
openssl-licences.txt, and never a key, the passphrase or a plaintext.
"""

import base64
import hashlib
import json
import pathlib
import subprocess
import sys

FORBIDDEN = {chr(code) for code in range(0x20)} | {"\u2028", "\u2029"}
# What `openssl verify -crl_check` must say of the provider under each list.
CRL_STATUS = {"empty": "NotRevoked", "revoking": "Revoked"}


class Failure(Exception):
    """A check that did not hold. Its message holds no key material."""


def require(condition, what):
    if not condition:
        raise Failure(what)


def run(*arguments, data=None):
    return subprocess.run(["openssl", *arguments], input=data, capture_output=True)


def openssl(*arguments, data=None):
    # The arguments can hold a key, so they are never part of a message.
    result = run(*arguments, data=data)
    require(result.returncode == 0, f"openssl {arguments[0]} failed")
    return result.stdout


def strings(value):
    if isinstance(value, dict):
        for name, member in value.items():
            yield name
            yield from strings(member)
    elif isinstance(value, list):
        for item in value:
            yield from strings(item)
    elif isinstance(value, str):
        yield value


def canonical(licence):
    require(
        not any(FORBIDDEN.intersection(text) for text in strings(licence)),
        "a string holds a control character, U+2028 or U+2029",
    )
    unsigned = {name: value for name, value in licence.items() if name != "signature"}
    return json.dumps(
        unsigned, sort_keys=True, separators=(",", ":"), ensure_ascii=False
    ).encode()


def certificate(scratch, licence):
    """The licence's certificate, as PEM, and its public key."""
    der, pem, public = (scratch / name for name in ("cert.der", "cert.pem", "pub.pem"))
    der.write_bytes(
        base64.b64decode(licence["signature"]["certificate"], validate=True)
    )
    openssl("x509", "-inform", "DER", "-in", str(der), "-out", str(pem))
    public.write_bytes(openssl("x509", "-in", str(pem), "-pubkey", "-noout"))
    return pem, public


def signed(scratch, licence):
    """Writes the licence's signature to sig.bin and gives the public key of
    its certificate."""
    _, public = certificate(scratch, licence)
    (scratch / "sig.bin").write_bytes(
        base64.b64decode(licence["signature"]["value"], validate=True)
    )
    return public


def verifies(scratch, public, message):
    """Whether OpenSSL accepts signature.bin over the message. An error of the
    tool is a failure, not a refused signature."""
    path = scratch / "canonical.json"
    path.write_bytes(message)
    result = run(
        *("dgst", "-sha256", "-verify", str(public)),
        *("-signature", str(scratch / "sig.bin"), str(path)),
    )
    if result.returncode == 0 and b"Verified OK" in result.stdout:
        return True
    output = (result.stdout + result.stderr).lower()
    require(b"verification failure" in output, "openssl dgst failed")
    return False


def signature(work, scratch, licence, expected):
    public = signed(scratch, licence)
    require(verifies(scratch, public, canonical(licence)), "not Verified OK")


def signature_control(work, scratch, licence, expected):
    public = signed(scratch, licence)
    changed = bytearray(canonical(licence))
    changed[len(changed) // 2] ^= 0x01
    require(
        not verifies(scratch, public, bytes(changed)),
        "a changed canonical byte still verifies",
    )


def chain(work, scratch, licence, expected):
    pem, _ = certificate(scratch, licence)
    openssl("verify", "-CAfile", str(work / "chain/root.pem"), str(pem))


def values(work, scratch, licence, expected):
    user_key = bytes.fromhex(expected["user_key"])
    passphrase = (work / "passphrase.txt").read_bytes()
    require(
        hashlib.sha256(passphrase).digest() == user_key,
        "the User Key is not the SHA-256 of the passphrase",
    )

    def decrypted(text):
        """AES-256-CBC, the IV first, with OpenSSL's own check of PKCS#7 padding."""
        value = base64.b64decode(text, validate=True)
        require(len(value) >= 32, "a value shorter than an IV and a block")
        iv, ciphertext = value[:16], value[16:]
        return openssl(
            *("enc", "-d", "-aes-256-cbc", "-K", user_key.hex(), "-iv", iv.hex()),
            data=ciphertext,
        )

    encryption = licence["encryption"]
    require(licence["id"] == expected["id"], "the id differs")
    require(
        decrypted(encryption["content_key"]["encrypted_value"])
        == bytes.fromhex(expected["content_key"]),
        "content_key is not the Content Key",
    )
    require(
        decrypted(encryption["user_key"]["key_check"]) == expected["id"].encode(),
        "key_check is not the licence id",
    )
    user = licence["user"]
    fields = expected["user"]
    encrypted = sorted(name for name, field in fields.items() if field["encrypted"])
    require(sorted(user.get("encrypted", [])) == encrypted, "user.encrypted differs")
    require(set(user) - {"encrypted"} == set(fields), "the user fields differ")
    for name, field in fields.items():
        if name in user.get("encrypted", []):
            require(
                decrypted(user[name]) == field["value"].encode(),
                f"user.{name} does not decrypt to its value",
            )
        else:
            require(user[name] == field["value"], f"user.{name} differs")


def crl(work, scratch, name, ours):
    pem = scratch / f"crl-{name}.pem"
    openssl(
        *("crl", "-inform", "DER", "-in", str(work / f"chain/crl-{name}.der")),
        *("-out", str(pem)),
    )
    result = run(
        *("verify", "-crl_check", "-CAfile", str(work / "chain/root.pem")),
        *("-CRLfile", str(pem), str(work / "chain/provider.pem")),
    )
    if result.returncode == 0:
        status = "NotRevoked"
    else:
        require(
            b"certificate revoked" in result.stdout + result.stderr,
            "openssl verify failed for another reason than revocation",
        )
        status = "Revoked"
    require(status == CRL_STATUS[name], f"OpenSSL reports {status}")
    require(ours == status, f"we report {ours}, OpenSSL {status}")


def main():
    work = pathlib.Path(sys.argv[1])
    scratch = work / "openssl"
    scratch.mkdir(exist_ok=True)
    expected = json.loads((work / "ours/expected.json").read_bytes())
    lines = []

    def record(name, check, *arguments):
        try:
            check(*arguments)
            lines.append(f"PASS {name}")
        except Failure as failure:
            lines.append(f"FAIL {name}: {failure}")
        except Exception as error:
            lines.append(f"FAIL {name}: {type(error).__name__}")
        print(lines[-1], flush=True)

    def same_files():
        found = {path.name for path in (work / "ours").glob("*.lcpl")}
        require(found == set(expected["files"]), "the licences are not those expected")

    record("licences", same_files)
    for name, wanted in expected["files"].items():
        licence = json.loads((work / "ours" / name).read_bytes())
        for label, check in (
            ("signature", signature),
            ("signature-control", signature_control),
            ("chain", chain),
            ("values", values),
        ):
            record(f"{label} {name}", check, work, scratch, licence, wanted)
    for name in CRL_STATUS:
        record(f"crl {name}", crl, work, scratch, name, expected["revocation"][name])

    (work / "openssl-licences.txt").write_text("\n".join(lines) + "\n")
    sys.exit(0 if all(line.startswith("PASS ") for line in lines) else 1)


if __name__ == "__main__":
    main()

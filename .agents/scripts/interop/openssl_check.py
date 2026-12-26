"""Checks our protected publications and RSA signatures with OpenSSL, and makes
the OpenSSL material our library is checked against.

Run by .agents/scripts/interop-lcpencrypt.sh inside its container, with the work
directory as the argument. Standard library only. Prints one PASS or FAIL line
per check, also to openssl-checks.txt, and never any key material.
"""

import json
import pathlib
import subprocess
import sys
import xml.etree.ElementTree as ElementTree
import zipfile
import zlib
from urllib.parse import unquote

XMLENC = "{http://www.w3.org/2001/04/xmlenc#}"
COMPRESSION = "{http://www.idpf.org/2016/encryption#compression}"
ENCRYPTION = "META-INF/encryption.xml"
MESSAGE = b"lcp interop message\n"


class Failure(Exception):
    """A check that did not hold. Its message holds no key material."""


def require(condition, what):
    if not condition:
        raise Failure(what)


def openssl(*arguments, data=None):
    # The arguments can hold a key, so they are never part of a message.
    result = subprocess.run(["openssl", *arguments], input=data, capture_output=True)
    require(result.returncode == 0, f"openssl {arguments[0]} failed")
    return result.stdout


def decrypt(key, resource):
    """AES-256-CBC, the IV first, with OpenSSL's own check of PKCS#7 padding."""
    require(len(resource) >= 32, "a resource shorter than an IV and a block")
    iv, ciphertext = resource[:16], resource[16:]
    return openssl(
        "enc", "-d", "-aes-256-cbc", "-K", key.hex(), "-iv", iv.hex(), data=ciphertext
    )


def epub(work):
    key = (work / "ours/sample.epub.key").read_bytes()
    with zipfile.ZipFile(work / "ours/sample.epub") as ours, zipfile.ZipFile(
        work / "input/sample.epub"
    ) as original:
        root = ElementTree.fromstring(ours.read(ENCRYPTION))
        listed = {}
        elements = root.findall(f"{XMLENC}EncryptedData")
        for element in elements:
            reference = element.find(f".//{XMLENC}CipherReference")
            compression = element.find(f".//{COMPRESSION}Compression")
            listed[unquote(reference.get("URI"))] = (
                compression.get("Method"),
                int(compression.get("OriginalLength")),
            )
        names = original.namelist()
        require(listed and len(listed) == len(elements), "no or repeated EncryptedData")
        require(set(listed) <= set(names), "a listed entry is not in the input")
        require(
            sorted(ours.namelist()) == sorted([*names, ENCRYPTION]),
            "the entries differ from the input's",
        )
        for name in names:
            if name not in listed:
                require(ours.read(name) == original.read(name), f"clear {name} differs")
                continue
            method, length = listed[name]
            require(method in ("0", "8"), f"{name}: compression method {method}")
            plain = decrypt(key, ours.read(name))
            if method == "8":
                plain = zlib.decompress(plain, -15)
            require(plain == original.read(name), f"{name} differs once decrypted")
            require(len(plain) == length, f"{name}: OriginalLength differs")


def pdf(work):
    key = (work / "ours/sample.lcpdf.key").read_bytes()
    with zipfile.ZipFile(work / "ours/sample.lcpdf") as package:
        link = json.loads(package.read("manifest.json"))["readingOrder"][0]
        plain = decrypt(key, package.read(unquote(link["href"])))
    require(plain == (work / "input/sample.pdf").read_bytes(), "the PDF differs")
    require(len(plain) == link["size"], "size differs")
    require(
        len(plain) == link["properties"]["encrypted"]["originalLength"],
        "originalLength differs",
    )


def chain(work):
    ours = work / "rsa/ours"
    openssl("verify", "-CAfile", str(ours / "root.pem"), str(ours / "provider.pem"))


def signature_of_ours(work):
    ours = work / "rsa/ours"
    public_key = openssl("x509", "-in", str(ours / "provider.pem"), "-pubkey", "-noout")
    (ours / "provider-public.pem").write_bytes(public_key)
    openssl(
        "dgst",
        "-sha256",
        "-verify",
        str(ours / "provider-public.pem"),
        "-signature",
        str(ours / "signature.bin"),
        str(ours / "message.bin"),
    )


def material_for_ours(work):
    theirs = work / "rsa/openssl"
    theirs.mkdir(parents=True, exist_ok=True)
    pkcs8 = str(theirs / "key-pkcs8.pem")
    openssl(
        *("req", "-x509", "-newkey", "rsa:2048", "-nodes", "-keyout", pkcs8),
        *("-out", str(theirs / "cert.pem"), "-subj", "/CN=lcp-interop-openssl"),
        *("-days", "2"),
    )
    openssl("rsa", "-in", pkcs8, "-traditional", "-out", str(theirs / "key-pkcs1.pem"))
    (theirs / "message.bin").write_bytes(MESSAGE)
    openssl(
        *("dgst", "-sha256", "-sign", pkcs8, "-out", str(theirs / "signature.bin")),
        str(theirs / "message.bin"),
    )


CHECKS = [
    ("ours-openssl-epub", epub),
    ("ours-openssl-pdf", pdf),
    ("chain-openssl-verify", chain),
    ("rsa-ours-openssl", signature_of_ours),
    ("openssl-material", material_for_ours),
]


def main():
    work = pathlib.Path(sys.argv[1])
    lines = []
    for name, check in CHECKS:
        try:
            check(work)
            lines.append(f"PASS {name}")
        except Failure as failure:
            lines.append(f"FAIL {name}: {failure}")
        except Exception as error:
            lines.append(f"FAIL {name}: {type(error).__name__}")
        print(lines[-1], flush=True)
    (work / "openssl-checks.txt").write_text("\n".join(lines) + "\n")
    sys.exit(0 if all(line.startswith("PASS ") for line in lines) else 1)


if __name__ == "__main__":
    main()

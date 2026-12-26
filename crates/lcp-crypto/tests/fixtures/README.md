# Test vectors of `lcp-crypto`

The vectors are hex constants in `tests/vectors.rs`, `tests/resources.rs` and `tests/license_values.rs`, and in the unit tests of `src/value.rs`, `src/resource.rs`, `src/seal.rs` and `src/padding.rs`. The signing vectors are the files under `openssl/` and `readium/`, read by `tests/signing.rs`; they are public material only. The keys are throwaway test constants, not secrets.

## NIST CAVP

Downloaded on 2026-12-26 from the Cryptographic Algorithm Validation Program, and each value checked against the file:

| Archive | File | Vectors |
|---|---|---|
| `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/aes/aesmmt.zip` | `CBCMMT256.rsp` | `[ENCRYPT]`, COUNT 0, 1 and 2 (`src/value.rs`); COUNT 2 (`src/resource.rs`) |
| `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/shs/shabytetestvectors.zip` | `SHA256ShortMsg.rsp` | `Len = 0`, `8`, `16` and `512` (`tests/vectors.rs`) |
| `https://csrc.nist.gov/CSRC/media/Projects/Cryptographic-Algorithm-Validation-Program/documents/mac/gcmtestvectors.zip` | `gcmEncryptExtIV256.rsp` | `[Keylen = 256] [IVlen = 96] [PTlen = 128] [AADlen = 128] [Taglen = 128]`, `Count = 0` (`src/seal.rs`) |

## OpenSSL

Made on 2026-12-26 with `OpenSSL 4.1.1 1 Dec 2026` (`/opt/homebrew/bin/openssl`), with this throwaway key and IV:

```sh
K=000102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f
IV=a0a1a2a3a4a5a6a7a8a9aaabacadaeaf
```

`openssl enc` writes the ciphertext without the IV; the tests prepend `IV` to make a value.

```sh
# (a) a 36-character identifier: 12 PKCS#7 pad bytes
ID=3f2a8c1e-5b7d-4e9a-8c6f-1d2e3b4a5c6d
printf '%s' "$ID" | openssl enc -aes-256-cbc -K $K -iv $IV | xxd -p

# (b) 32 bytes of key-like plaintext: a full pad block
printf '%s' 'k3y-l1ke-plaintext-of-32-bytes!!' | openssl enc -aes-256-cbc -K $K -iv $IV | xxd -p

# (c) random pad bytes: 20 bytes of plaintext, 11 bytes from `openssl rand -hex 11`, then 0c
R=6282426e23ac71f486c2a9
{ printf '%s' 'random-pad-plaintext'; printf '%s0c' "$R" | xxd -r -p; } \
  | openssl enc -aes-256-cbc -K $K -iv $IV -nopad | xxd -p

# (d) one block whose last decrypted byte is 00, and one whose last byte is 11
printf '%s' '0123456789abcde0' | xxd -p | sed 's/30$/00/' | xxd -r -p \
  | openssl enc -aes-256-cbc -K $K -iv $IV -nopad | xxd -p
printf '%s' '0123456789abcde0' | xxd -p | sed 's/30$/11/' | xxd -r -p \
  | openssl enc -aes-256-cbc -K $K -iv $IV -nopad | xxd -p

# (e) the User Key of a passphrase with a non-ASCII character and a trailing space
printf '%s' 'pässphrase ' | openssl dgst -sha256

# (f) a 1000-byte resource of repeated text: 8 PKCS#7 pad bytes (`tests/resources.rs`)
yes 'LCP resource test vector, line of text.' | head -c 1000 > resource.txt
openssl enc -aes-256-cbc -K $K -iv $IV < resource.txt | xxd -p

# (g) the same resource, then 7 bytes from `openssl rand -hex 7`, then 08; only its last block differs from (f)
R=d0046acff086ed
{ cat resource.txt; printf '%s08' "$R" | xxd -r -p; } \
  | openssl enc -aes-256-cbc -K $K -iv $IV -nopad | xxd -p
```

The licence values (`tests/license_values.rs`) are under the User Key of a throwaway passphrase, with the same IV:

```sh
UK=$(printf '%s' 'throwaway test passphrase' | openssl dgst -sha256 -r | cut -d' ' -f1)
# 9e28c15e8221161c08b431a9405d60df8cecb19d953ff4b0130064df8f6e2245

# (h) the key_check of a licence id
printf '%s' 'a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3d' | openssl enc -aes-256-cbc -K $UK -iv $IV | xxd -p

# (i) a throwaway 32-byte Content Key
CK=c0c1c2c3c4c5c6c7c8c9cacbcccdcecfd0d1d2d3d4d5d6d7d8d9dadbdcdddedf
printf '%s' $CK | xxd -r -p | openssl enc -aes-256-cbc -K $UK -iv $IV | xxd -p

# (j) a user field
printf '%s' 'reader@example.org' | openssl enc -aes-256-cbc -K $UK -iv $IV | xxd -p
```

## Signing (`tests/signing.rs`)

Made on 2026-12-26 with `OpenSSL 4.1.1 1 Dec 2026` (`/opt/homebrew/bin/openssl`). Each private key was written outside the repository and deleted once used; only certificates, the message and the signature are committed.

```sh
# openssl/rsa2048-cert.pem: X.509 v3, RSA 2048, valid from 2026-12-26 for 3650 days
openssl req -x509 -newkey rsa:2048 -nodes -keyout "$OUT/key.pem" -out rsa2048-cert.pem \
  -subj "/CN=lcp-crypto openssl vector" -days 3650
openssl x509 -in rsa2048-cert.pem -noout -text   # Version: 3 (0x2), Public-Key: (2048 bit)

# openssl/message.bin and its RSASSA-PKCS1-v1_5 SHA-256 signature openssl/message.sig
printf 'lcp-crypto signing vector\n' > message.bin
openssl dgst -sha256 -sign "$OUT/key.pem" -out message.sig message.bin
rm "$OUT/key.pem"

# openssl/rsa1024-cert.pem: X.509 v3, RSA 1024, for the key-size refusal; OpenSSL 4.1.1 made it with no extra option
openssl req -x509 -newkey rsa:1024 -nodes -keyout "$OUT/k1024.pem" -out rsa1024-cert.pem \
  -subj "/CN=lcp-crypto 1024" -days 3650
rm "$OUT/k1024.pem"
```

`$OUT` is a directory outside the repository. The 2048-bit certificate expires in 2036; the tests only verify with it, which does not check validity.

`readium/lcp-3.8-example-certificate.b64` is the X.509 version 1 certificate of the Readium specification, the refusal case for a certificate that is not version 3; its source is in [`readium/README.md`](readium/README.md).

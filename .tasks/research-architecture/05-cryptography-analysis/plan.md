# 05: Cryptography analysis

After: 01-feature-matrix, 02-observed-server

## Goal
State every algorithm, byte format, signature rule and certificate rule a compatible implementation needs, and what about production profiles is public.

## Acceptance criteria
- AC2: `docs/specifications/` holds the LCP, LSD, cryptography and publication analyses. Every claim cites a specification section, a URL or an observation, and fact, inference and open question are told apart.
- The data flow from passphrase to decrypted resource is specified byte for byte for the basic profile.
- Every `required` and `optional` row of the matrix for LCP §4 to §6 is discussed or cited.

## Specification
- LCP §3.4 (`content_key`, `user_key`, `key_check`), §3.7 (encrypted user fields), §3.8 (`signature`), §4 (user key, hints §4.3, passphrase requirements §4.4), §5 (signature and PKI), §6 (profiles).
- LCP §6.3: resources and keys AES-256-CBC, passphrase hash SHA-256, signature RSA with SHA-256, with the XML-ENC and XML-DSig URIs given there.
- XML Encryption 1.1 §5.2 and §5.2.1: the IV precedes the cipher text; padding is N-1 arbitrary bytes and a final byte N.
- RFC 5280 (certificates and revocation lists), RFC 8785 (JSON canonicalisation, for comparison only). `registries/profiles.md`.
- Reading app sources (`../doc-rules.md`).

## Files
Owns:
- `docs/specifications/cryptography-analysis.md`: create

Must not touch:
- `docs/implementation/`: owned by 01 and 02

## Steps
1. Write the basic profile's algorithms and data flow: passphrase to user key, content key, resources, `key_check`, user fields, with IV, padding and base64 rules. Say what a producer emits and what a consumer must accept.
2. Go through each rule of the canonical form (§5.3) and each point it leaves open, at least: member order in objects inside arrays, the form of non-integer numbers, short or `\u` escapes for control characters, hex case, ordering of characters outside the Basic Multilingual Plane. Compare with RFC 8785 and say where they differ; do not assume they match. Use the probe results (`OBS-` IDs).
3. Check the specification's signing example (§5.3.1, §5.4.1) yourself. Its printed canonical form hashes to the stated SHA-256 value although its link objects are not sorted, contrary to §5.3 rule 2: confirm this by hashing both orders and record an `AMB-CRY`. Try its signature and certificate with `openssl pkeyutl -verifyrecover -pkeyopt rsa_padding_mode:pkcs1` and `openssl x509 -dates`, and record whether it can serve as an RSA-SHA256 test vector.
4. Describe the PKI: provider and root certificates, revocation, and what a reading system checks (§5.5). §5.2.1 requires the certificate to be valid when the licence was issued, §5.5.1 when it was last updated: record an `AMB-CRY` with `PO decision: yes`. Separate what we must do as issuer from what a reading system checks, which our own tooling may repeat (open).
5. Describe test and production certificates from public sources. Test certificate rotation: read only the date and file names of the commit that rotated it, never its diff, which holds a private key:

   `curl -s https://api.github.com/repos/readium/readium-lcp-server/commits/7edf2b86c0873f75579de07148fe50819ade11c8 | jq '{date: .commit.committer.date, files: [.files[].filename]}'`

   Read <https://github.com/edrlab/thorium-reader-doc/issues/314>. Take the test root's validity from the observation document. A link between that rotation and a released reading app rejecting older licences is an inference unless a source says so.
6. Record only public facts about production profiles: their URIs, what EDRLab delivers to a provider (<https://edrlab.org/?p=9165>), what the observation document says about linking the library, and what stays unknown, including the library's interface.
7. List the secrets our server will hold or receive (content keys, user key or passphrase hashes, hints, private key) and what protecting each requires, citing §4.3 and §4.4; mark the choices that are the product owner's.
8. Read the three reading apps' code for how they verify signatures and certificates and what they accept. Say where the work happens inside the private library and so cannot be established.
9. List the primitives an implementation needs. Choosing crates belongs to the architecture proposal.
10. In one short section, say where a future post-quantum profile identifier would fit. No algorithm or library survey.

## Tests
New:
- None: documentation.

Run (affected only):
- The uncited requirements script of `../doc-rules.md`: document `docs/specifications/cryptography-analysis.md`, prefixes `LCP-4 LCP-5 LCP-6`.
- The check in `../doc-rules.md`.

## Docs
- `docs/specifications/cryptography-analysis.md`: new, 300 to 450 lines.

## Flags
Cryptographic design (PO approval): the document proposes; it decides nothing.

## Manual checks
None.

## Notes
- The clean-room rule on production-profile material in `../doc-rules.md` applies most here.

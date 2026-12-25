# Review: Research and architecture (Phase 0)

## 07-architecture

Verdict: request changes. The design is sound and meets AC3, but several facts and rationales the PO will decide from are wrong or incomplete: the at-rest protection claimed for ARCH-3, the streaming and random-source claims under the aws-lc-rs recommendation, and the exposure of the licence id as the only capability on the unauthenticated routes. None of these is a Blocker.

Scope: commit cd78497 at tip 0bc03b5, covering `docs/architecture/architecture-proposal.md` and the feature-matrix diff. I opened no `.go` file and no key file.

What checked out against docs.rs and the sources (no project data sent):
- **aws-lc-rs signing:** `rsa::KeyPair::from_pkcs8` (2048–8192 bits) and `from_der` (PKCS#1 RSAPrivateKey) exist, and `sign` takes `RSA_PKCS1_SHA256`.
- **aws-lc-rs CBC:** unpadded CBC exists only as the one-shot `EncryptingKey::cbc`, with `less_safe_encrypt` for an IV the caller supplies. `StreamingEncryptingKey` and `StreamingDecryptingKey` offer only `cbc_pkcs7` for CBC.
- **AWS-LC blinding:** `crypto/fipsmodule/rsa/rsa_impl.c` blinds the private operation unless `RSA_FLAG_NO_BLINDING` is set, and uses constant-time modexp.
- **sqlx 0.9.1:** `Connection::begin_with(statement)` exists, so `BEGIN IMMEDIATE` on SQLite and `SELECT … FOR UPDATE` on PostgreSQL with runtime queries are feasible. Docs.rs shows `Pool::begin_with` only under the `any` feature, so the design should name `Connection::begin_with` on a pooled connection.
- **Feature matrix:** SRV-1..18 and EXT-1..16 are numbered contiguously and the counts add up to 347.

Findings:

1. **Should fix**, docs/architecture/architecture-proposal.md:379 (and :169, :279). ARCH-3(b) says "a database dump alone then opens nothing". That is false if ARCH-4(a) is chosen as well.
   - Problem: `license_material` stores `content_key_value` and `key_check` encrypted under the User Key. The User Key is an unsalted SHA-256 of a human passphrase, and `text_hint` sits beside it. A dump alone therefore allows an offline dictionary attack on every user's passphrase, and through it every Content Key.
   - Why it matters: two of the PO's cryptographic decisions are presented as independent when they are not, and the stated benefit of ARCH-3(b) is overstated. Each licence file already exposes its own values, but the database concentrates all of them.
   - Fix sketch: state how the two interact. Either encrypt `license_material` under the same key-encryption key, or say plainly that (b) protects the Content Key only against attackers who lack `license_material`.
   - Status: live.

2. **Should fix**, :80, :118, :162, :316, :391. The aws-lc-rs recommendation rests on unchecked claims.
   - (a) "Both offer unpadded CBC", read together with the bounded-memory streaming pipeline (:316): aws-lc-rs streams CBC only with PKCS#7. Unpadded streaming would mean chaining one-shot `cbc` calls with each IV set by hand, which comes close to hand-writing the mode (crypto lens C1). The same applies to inspect/verify decrypting values whose pad bytes are random (AMB-CRY-6, OBS-8).
   - (b) :162 says "No user-space generator is seeded or kept". aws-lc-rs draws IVs from AWS-LC's own DRBG, not from `getrandom`.
   - (c) :118 says blinding "was not checked", although it underpins ARCH-15: AWS-LC does blind (see above).
   - Why it matters: ARCH-15 and AMB-CRY-6 are coupled. Choosing aws-lc-rs effectively settles PKCS#7 for encryption, and the PO is not told.
   - Fix sketch: write down the coupling. aws-lc-rs means streaming `cbc_pkcs7` for encryption, plus unpadded one-shot `cbc` and a last-byte unpad for small values. RustCrypto `cbc` with `NoPadding` streams either way. Restate the random source per backend, and record the blinding fact with its source.
   - Status: live.

3. **Should fix**, :191 and :253 (also :116).
   - Problem: on `/lsd/{id}/…` and `/licenses/{id}` the licence id in the path is the only capability. Anyone holding it can read the licence, register devices up to the cap, and return or renew someone else's loan (AMB-LSD-13). The proposal redacts only query strings. Default HTTP tracing (tower-http `TraceLayer`) and proxy access logs record the full path.
   - Why it matters: the security of every unauthenticated route depends on the id staying secret (crypto lens K1 in spirit; api lens B1).
   - Fix sketch: treat the licence id as a secret in logs. Log a route template or a keyed hash instead, and say this in the Logs bullet and in the threat model of ARCH-6 and AMB-LSD-13.
   - Status: live.

4. **Should fix**, :382 (with :212 and :303). ARCH-6 says "the licence holds nothing its holder lacks".
   - Problem: anyone with the id, not only the user, gets the licence. `user.name` and `user.email` are in clear unless the operator asks for them to be encrypted (LCP-3.7-3, LCP-3.7-4).
   - Why it matters: personal data is served anonymously from a URL that leaks through logs, as in finding 3.
   - Fix sketch: in ARCH-6, propose encrypting `name` and `email` by default, or omitting them from the licence. Record the privacy trade-off.
   - Status: live.

5. **Should fix**, :28 and :203. A single `router(Service)` serves `/admin/v1` and the reader routes on one listener.
   - Problem: the operator API cannot be firewalled apart from the internet-facing LSD routes (api lens A3).
   - Fix sketch: give the admin router and the reader router separate bind addresses in `Config`, with the admin one defaulting to loopback.
   - Status: live.

6. **Should fix**, :212. `POST /admin/v1/licenses` has no idempotency.
   - Problem: a retry by the operator's platform after a lost response creates a second licence and a second sale.
   - Why it matters: this is a public API contract and touches money.
   - Fix sketch: make the external reference unique per publication and user, or add an `Idempotency-Key` header that returns the existing licence. Put it to the PO with ARCH-14.
   - Status: live.

7. **Should fix**, :211 and :289. The withdraw rule "refused with 409 while licences are `ready` or `active`" has a race.
   - Problem: it is a check followed by a write, racing a concurrent Issue (data lens P5/W2). Issue's transaction writes no `publications` row.
   - A further problem: purchases stay `active` indefinitely, so a publication with any sale can never be withdrawn. The meaning of `withdrawn_at` (stop new issues but keep serving the file?) is undefined.
   - Fix sketch: lock the publication row in both Issue and Withdraw. Have Issue refuse when `withdrawn_at` is set. Define withdraw as "no new licences" rather than deletion.
   - Status: live.

8. **Should fix**, :318 and :315. "processed on a blocking thread with a time limit" and a "PDF parse time" limit.
   - Problem: a `spawn_blocking` task cannot be cancelled, and `lopdf` parsing cannot be interrupted. A timeout frees the request but not the thread, so repeated hostile uploads pin the blocking pool.
   - Fix sketch: state that parse time can be bounded only by process isolation. Until then the limits are input size and entry counts, with cooperative deadline checks in our own pipeline loop. Drop "parse time" from `Limits` (EXT-16) or mark it for the hardening phase.
   - Status: live.

9. **Should fix**, :119 and :267.
   - Problem: the argument that the number of signatures an outsider can trigger is bounded rests on a cache that :267 makes "optional". Without it, every anonymous `GET /licenses/{id}` costs one RSA signature, which is a CPU amplification on an unauthenticated route.
   - Fix sketch: make the rendered-licence cache keyed by `version` part of the design, stored in the DB or memory, or drop the inference.
   - Status: live.

10. **Nit**, :212, :241–248 and :197.
    - Problem: the Issue request names no profile, so it is unstated which legacy profile is used (basic vs production) or where the default comes from. No route serves the additional per-profile licence of NOTE-PU-2.
    - Fix sketch: add a configured default legacy profile, and a `/licenses/{id}?profile=` route (or a path segment) to the endpoint table.
    - Status: live.

11. **Nit**, :27.
    - Problem: `Config` lives in `lcp-service`. Principles P4 gives configuration to the apps.
    - Fix sketch: the apps parse TOML and pass typed settings to the service.
    - Status: live.

12. **Nit**, :252 and :285.
    - Problem: the design leaves out operational points that the next tasks will trip over:
      - per-IP rate limits behind a reverse proxy need a trusted-proxy setting;
      - limits held in memory are not shared across instances;
      - on SQLite, `BEGIN IMMEDIATE` serialises every transition, so WAL mode and a busy timeout should be stated.
    - Fix sketch: one bullet each.
    - Status: live.

13. **Nit**, :296.
    - Problem: expiry is computed on read, but nothing says that the transition functions take "now" and act on the derived status. As written, register, renew or return on an expired-but-stored-`active` licence could pass.
    - Fix sketch: state that `lcp-license` transitions take `now` and the derived status.
    - Status: live.


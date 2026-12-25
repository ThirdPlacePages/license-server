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

**Outcomes:** 1 to 13 fixed in `6e27209`.

## 05-cryptography-analysis, 03-lcp-analysis

### Review: sections 05-cryptography-analysis (6205519) and 03-lcp-analysis (a26df30), tip 0bc03b5

**Verdict: request changes.** Every byte-level fact I re-ran held. Two things still need fixing: the duplicated ambiguities disagree on whether the PO must decide, and the consumer steps and the IV rule are stated weakly enough that an implementation built from them could be wrong.

Verified independently (no `.go` file or private key opened):
- §5.4.1 printed form hashes to `23c684…c2ad`, the fully sorted form to `5e9fe4…6cda`.
- The example certificate is v1, signed with SHA-1, valid 2014-01-02 to 2015-01-02.
- `-verifyrecover` on the example signature gives a SHA-1 DigestInfo with digest `7bd1b4…921a`.
- The example `key_check` is 48 bytes, `encrypted_value` is 64 bytes, and the e-mail is 95 characters.
- The §5.4.1 signed licence has no `provider`.
- §5.3 rules 2, 4 and 5, §5.2.1 (`issued`) and §5.5.1 step 4 (last updated) say what the documents say.
- App behaviour matches the cited code for: SHA-256 to lower-case hex in all three apps; last-byte unpadding (Swift, Kotlin, Thorium fallback); the profile list in all three; Thorium's algorithm check; 7-day CRL refresh; KT hash 44/64 characters; TH length and hash refusal; SW negative rights become nil while KT blocks; KT/SW keep the counters of the first licence; SW date formats; TH `rel` compared as one string; detection by the `URI` attribute.

**Outcomes:** 1 to 11 fixed in `db391e6`; the follow-up citations in `3eba945`.

## Findings

1. **03 + 05, Should fix.** At `lcp-analysis.md:333-339` and `cryptography-analysis.md:327-333`, AMB-LCP-9 and AMB-CRY-7 are the same question (how encrypted user fields are encoded). One says `PO decision: yes`, the other `no`. AMB-LCP-10 and AMB-LCP-11 (`lcp-analysis.md:341-355`) repeat `cryptography-analysis.md:137-145`, which section 03's plan step 9 forbids ("name it, do not repeat it"). Why it matters: later tasks and the decision pack will count the same question twice, with flags that contradict each other. Fix: keep AMB-CRY-7 as the only entry and settle one PO flag. I would say yes, because it is a compatibility question. Shrink AMB-LCP-9, -10 and -11 to one-line pointers, or drop them, and update the table at `lcp-analysis.md:142,147,148` and the list at `:390`. Status: live.

2. **05, Should fix (crypto C3).** At `cryptography-analysis.md:58` and `:304`, the only IV requirement stated is "must not repeat under one key". CBC also needs IVs that cannot be predicted (NIST SP 800-38A, Appendix C). A counter or a value derived from the licence `id` would meet the rule as written and be insecure. Fix: say that the IV must be unpredictable and cite SP 800-38A App. C. The CSPRNG requirement then follows from that rule rather than from an inference. Status: live.

3. **05, Should fix (crypto C6).** At `cryptography-analysis.md:97-104`, "Decryption by a consumer" puts signature and certificate validation at step 6, after the `key_check` and the Content Key are decrypted. Yet its text says "before trusting any of it". LCP §7.2 orders "validate the syntax", then "validate the signature". A tool built from this list would decrypt with fields nobody has verified, and it would expose a `key_check` oracle before the signature check. Fix: make the order syntax and profile, then signature and certificate (§5.5), then User Key, `key_check`, Content Key and resources. Citing LCP-7.2-3 and LCP-7.2-4 is enough. Status: live.

4. **05 + 03, Should fix.** At `cryptography-analysis.md:289` and `lcp-analysis.md:173`, the library error list (101, 102, 111, 112, 141) is incomplete. Kotlin `LcpClient.kt:110-122` also maps 11 ("License is out of date (check start and end date)"), 121, 131 (Content Key decrypt) and 151 (content decrypt). Code 11 shows that the private library enforces `rights.start` and `rights.end` itself, not only the toolkits' check before it. That affects the OBS-3 inference "end before start" at `lcp-analysis.md:257`, and every app that does no check of its own. Fix: list all the codes, and add to §7.5 of the LCP analysis that the library also rejects a licence outside its dates (code 11). Status: live.

5. **03 + 05, Should fix.** At `lcp-analysis.md:248` and `:218` against `cryptography-analysis.md:218`, the LCP analysis infers "keep `issued` and move `updated`" and a stable `id`. The cryptography analysis shows that after a certificate rotation, LCP-5.2.1-5 (the certificate was valid at `issued`) cannot hold for any existing licence whose `issued` keeps its value. The LCP analysis states its inference as if it were settled, while that choice is open for the PO under AMB-CRY-5. Fix: cross-reference AMB-CRY-5 at `lcp-analysis.md:248`, and add "licence refresh after a certificate rotation" to the LCP analysis's decision list. Status: live.

6. **05, Nit.** `cryptography-analysis.md:41` and `lcp-analysis.md:166` say the apps "hash … and pass the lowercase hex". Kotlin also tries the typed text unchanged as a User Key when it is 64 hex characters (`PassphrasesService.kt:53-59`). A passphrase that looks like a SHA-256 hex string is therefore accepted on Kotlin in two forms. That matters for any passphrase or User Key format the server generates or documents. Fix: state it as a fact with its citation. Status: live.

7. **05, Nit.** `cryptography-analysis.md:290` labels the Kotlin row "Without the library". The probe (`LicenseValidation.kt:149-157`) always runs. It tells the production library from the test library, and the toolkit cannot run without one of them. `lcp-analysis.md:201` gets this right ("basic only with the test library"). Fix: relabel the row to "with the test library". Status: live.

8. **05, Nit.** `cryptography-analysis.md:57` says a strict PKCS#7 decryptor "rejects" the observed values. That holds only when N > 1 and the random bytes differ from N. An N = 1 value, which is common for resources, passes PKCS#7. A test that asserts rejection on arbitrary values will sometimes fail. Fix: change "rejects them" to "rejects them except when N = 1 or the random bytes happen to equal N". Status: live.

9. **05, Nit.** `cryptography-analysis.md:27` cites RFC 6931 and says its successor, RFC 9231, "was not read". The cited source is out of date. Fix: read RFC 9231 §2.3.2 and cite it instead. Status: live.

10. **05, Nit.** At `cryptography-analysis.md:129`, AMB-CRY-1's inference that apps accept the fully sorted form rests on `lcpchecker`, which is not a reading app. Under AGENTS.md, compatibility counts only with a test. Fix: add "to be proven by an interoperability test with a reading app (basic profile)" so that later tasks plan that test. Status: live.

11. **03, Nit.** At `lcp-analysis.md:258`, OBS-4 says hex `hash` "passed the schema all the same". The reason is that `contentEncoding` in draft-07 (`link.schema.json`) is only an annotation, so schema validation never checks Base64. That limit matters for the claim at `:157` that output "must pass the schema". Fix: add the reason in one line. Status: live.

## 01-feature-matrix, 02-observed-server

### Review: sections 01-feature-matrix (df6b55f) and 02-observed-server (91e535c), tip 0bc03b5

**Verdict: request changes.** Both documents are accurate and well sourced, and the decisive observations reproduce. But the matrix misses one schema rule and misclassifies the optional LSD request parameters, and the observation document turns one reading of §5.3 rule 5 into a fact. Later signing and LSD code would inherit all three.

**Outcomes:** 1 to 11 fixed in `fd0a629` (finding 3 was partly inaccurate); the OBS-25 inference mark in `3eba945`.

## Verified
- Coverage script rerun: LCP 88, LSD 34, PDF 10 tagged lines, `uncovered: []`. The row counts per class match lines 40-47. Every row follows the class rules: Client gives out of scope, MUST/MUST NOT/Stated give required, SHOULD/SHOULD NOT/MAY give optional. Section 07 changed no specification row.
- About 60 rows checked against the specification lines for wording, level and applies-to. Checked: LCP §2.1-§3.8, §4.2-§4.4, §5.2-§5.5, §6.2-§6.3, §7; LSD §2.1-§4.2; LCP-PDF lines 13-25. The schema rows were checked against license, link, status and lcpdf schemas. The hash at LCP line 782 is the SHA-256 of line 776, so the LCP-5.3-3 note holds.
- OBS-13: we serialised `lic-loan`, `lic-nodates`, `lic-pdf` and `chk-loan` ourselves with sorted keys, compact output and `ensure_ascii=False`, without `signature`. `openssl dgst -verify` returned Verified OK for all four. 08-signature.txt shows that the served order fails.
- OBS-8, OBS-10, OBS-12 match 06-wire.txt and 07-openssl.txt. OBS-14 and OBS-16 match 09-escaping.txt. OBS-17 matches 11-certs.txt. The status table and OBS-19 to OBS-29 match 12-lsd*.txt, 14-lsd-more.txt and 15-renew-bodies.txt.

## Findings

1. **01, Should fix**, feature-matrix.md:222-224. `link.schema.json` has an if/then/else rule: a non-templated `href` must be in `uri` format (an absolute URI), and a templated one in `uri-template` format. It also gives `profile` the `uri` format. The matrix has neither rule; LCP-schema-8 and LCP-schema-9 only cover hint and publication. The wording of those two rows is also off. The schema's `contains` asks for at least one link whose `rel` is `hint` (or `publication`) with a `uri` href. It does not constrain every such link. Why it matters: relative hrefs in licence or status links would fail schema validation, and so `lcpchecker`. Fix: add LCP-schema-11 for the href and templated rule, with a note that it applies to Status Document links too. Reword LCP-schema-8 and LCP-schema-9 to "at least one". Live.
2. **01, Should fix**, feature-matrix.md:303-304 and 325-327. LSD-3.4-5, LSD-3.4-6, LSD-3.5-7, LSD-3.5-8 and LSD-3.5-9 are marked Provider/MAY/optional. The specification tables mark these as client parameters with `Required? No`. For the provider, that means it must accept a request without them. As written, the rows suggest the provider may choose whether to support them. OBS-25 shows the observed server refuses a return without `id` and `name`. Fix: add Provider/Stated/required rows ("accepts a return or renew request without `id`, `name` or `end`"), or reword these rows. Never renumber. Live.
3. **02, Should fix**, observed-lcp-server.md:129, 369, 439-445. The document records that a return without `id` and `name` gives `400 about:blank`. It never says that LSD §3.4 makes those parameters optional, and the Decisions section leaves this out. Renew without `id` and `name` was never probed: every renew in 12-lsd.txt sends both. Fix: state the divergence in OBS-25, add it to Decisions, and probe renew without `id` and `name` or list it under "What was not observed". Live.
4. **02, Should fix**, observed-lcp-server.md:270, 277, 283, 285. The "Spec form" column takes §5.3 rule 5 to mean that controls are escaped only as `\u`. Rule 5 (LCP line 684) forbids extra escaping and requires upper-case hex, but never excludes JSON's two-character escapes; matrix LCP-5.3-8 flags this as unclear. 09-escaping.txt shows that for U+000A the forms `short=1 upperhex=1` verify. So "short escapes plus upper-case hex" fits the letter of the rule and matches the server for the five short-escape controls. The inference at line 285 says a verifier "to the letter" rejects licences with `\n`, `\t` and so on; that is one reading, not the letter. Why it matters: this table drives the canonicaliser design (AMB-CRY). Fix: show both readings. The certain conflicts are lower-case hex, for controls whose code has a hex letter (only U+001F was tried), and the escaping of U+2028 and U+2029. Live.
5. **02, Should fix**, observed-lcp-server.md:258. OBS-12 lists the `readingOrder` members but does not say that `size` is absent. LCP-PDF line 22 recommends `size` (PDF-10), and the server writes `properties.encrypted.originalLength` (989) in its place, a member the LCP-PDF note does not name (ana/pdf/manifest.json). Fix: state both facts and cite where `originalLength` is defined, if it is (the RWPM encryption object). Live.
6. **01, Nit**, feature-matrix.md:266. LSD §3.1 imports RFC 7807 Problem Details, which defines `application/problem+json`. No row or note says so, and OBS-18 shows the server sends `application/json`. Fix: add a note to LSD-3.1-1, starting `Inference:` if needed. Live.
7. **01, Nit**, feature-matrix.md:364-365. Profile Upgrade note line 21: servers that support a new profile must keep serving outdated clients during a transition. NOTE-PU-1 does not record this, though it bears on EXT-13 and the AGENTS.md rule for legacy readers. Fix: add it to the NOTE-PU-1 notes. Live.
8. **02, Nit**, observed-lcp-server.md:339. OBS-21 says registration is refused on `revoked`. No probe registered after revoking a used licence (case E in 12-lsd.txt). Only `cancelled` (D) and `returned` (A) were tried. Fix: run the probe, or drop `revoked`. Live.
9. **02, Nit**, observed-lcp-server.md:109. "Every response had `application/json`" is not true: the 401 and 405 responses had no Content-Type (12-lsd.txt:1290, 1292; 14-lsd-more.txt). `ct` is defined, but the table has no column for it. Fix: reword the sentence and drop `ct`. Live.
10. **02, Nit**, observed-lcp-server.md:242. "The padding is never PKCS#7" is too strong: with N=1, or random bytes that happen to match, the padding is valid PKCS#7. Fix: "the padding bytes are random, not PKCS#7; a decryptor must read only the last byte." Live.
11. **02, Nit**, observed-lcp-server.md:268, 457. OBS-14 cites RFC 8259 §7, but the normative JSON reference of LCP is RFC 4627 (LCP line 992), which the matrix cites. Fix: cite RFC 4627 §2.5, and RFC 8259 §7 as well if wanted. Live.

## 04-lsd-analysis, 06-publication-analysis

### Review: 04-lsd-analysis (7d685a7) and 06-publication-analysis (f1c192a), tip 0bc03b5

**Verdict: request changes.** Both documents are accurate in nearly every claim I checked. That covers the transition table against LSD §2.3 and §3.3 to §3.5, the failure table, the clear set against LCP §2.1 and OCF 3.2, the compression order, the encryption.xml form, the LCP for PDF layout, the observed ZIP headers and most claims about reading-app code. Two gaps would still lead to a wrong or incomplete implementation: one AMB-PUB-2 recommendation would refuse common publisher EPUBs that all three apps read, and LSD has no list of hostile inputs.

Verified, no finding: the LSD §3.3, §3.4 and §3.5 rows, status codes and titles; the schema `uniqueItems` and the required `license` link; Thorium blocking on status (openPublication.ts L143-158); Kotlin's `ignoreInternetErrors` applying to writable containers only (LicensesService L333, LicenseValidation L189); Kotlin's license dates taking precedence (L406-447); Kotlin's `end=` expansion and 400/403 mapping (URITemplate.kt, License.kt L196-282); Swift marking a device registered before it checks the response (DeviceService); Swift dropping incomplete events; Swift's `+0000` dates and `urlQueryAllowed` encoding; the OCF 3.2 OriginalLength "positive integer"; "encrypted files SHOULD be stored"; the EPUB 3.3 `EncryptedKey [1 or more]` and the EPUB 3.4 fix of 13 November 2026; RWPM-ENC requiring `profile`; the 1008-byte entry for 989 bytes; the range formula; the observed ZIP flags (data descriptor on every entry, `mimetype` included; `cover.jpg` deflated); Thorium `supports()` (profile check).

**Outcomes:** 1 to 8 fixed in `5fdeb78`.

## Findings

1. **06, Should fix.** docs/specifications/publication-analysis.md:286, also :268 and :339.
   - Problem: AMB-PUB-2 says to "reject any other algorithm" besides `http://www.idpf.org/2008/embedding`. Adobe font obfuscation (`http://ns.adobe.com/pdf/enc#RC`) is common in publisher EPUBs, and all three apps de-obfuscate it: Kotlin EpubDeobfuscator.kt L56/L75, Swift EPUBDeobfuscator.swift L130, Thorium epub.ts `fillEncryptionInfo`, which also exempts it from LCP.
   - Why it matters: following the recommendation refuses readable inputs. The PO's choice at :339 is framed without this fact.
   - Fix sketch: treat both obfuscation algorithms like the IDPF one (kept, not LCP-encrypted), cite the three files, and reword the "another DRM" row at :268 so that obfuscation is not counted as DRM.
   - Status: live.
2. **04, Should fix.** docs/specifications/lsd-analysis.md:124 and :126-130. The document has no hostile-input section.
   - Problem: AGENTS.md requires tests with malformed and hostile input for everything that parses outside input, and the LSD endpoints parse query strings. Only "no maximum length, observed 300 refused" is recorded.
   - Missing cases: duplicate parameters (`id=a&id=b`); invalid UTF-8 or percent-encoding; control characters and newlines in `name` (log injection, and the value is echoed in `events`); extreme `end` values (year 99999, `24:00`, leap second, fractions, offset overflow); unknown or malformed license IDs in the path; a request body or `Content-Type` sent on POST or PUT; a wrong method (GET on `register`, which observed 405 without a body).
   - Why it matters: a later implementation task will have nothing to build these tests from.
   - Fix sketch: add a hostile-input table like the one in publication-analysis, with a "We:" column and a length limit as a PO or engineering choice.
   - Status: live.
3. **04, Nit.** lsd-analysis.md:94 and :106.
   - Problem: the rows "`returned` return: fails, 403 `return/already`; status unchanged" and "`expired` return: fails, 403 `return/expired`" are given as the specification result. LSD §3.4 only lists those failure types and titles. It does not tie them to a prior status, and it says nothing of the status staying unchanged.
   - Fix sketch: prefix them with `Inference:` (from the titles), as AMB-LSD-10 already does for the other cells.
   - Status: live.
4. **04, Nit.** lsd-analysis.md:217.
   - Problem: the "After success" row omits interactive (HTML) renewal. After the web page closes, Kotlin GETs the License Document's `status` link with `Accept: application/vnd.readium.license.status.v1.0+json` (License.kt L214-231). Swift does the same.
   - Why it matters: the server must serve the status document whatever the `Accept` header, and an HTML renewal must be visible when the status is next fetched.
   - Fix sketch: add a row or sentence.
   - Status: live.
5. **04, Nit.** lsd-analysis.md:213.
   - Problem: Thorium compares `renewLink.Type !== ContentType.Lsd` as exact strings (lcp.ts L639), and for `return` it also accepts XHTML (L779).
   - Fix sketch: say "exact `type` string, no parameters", which is a constraint on what we emit. Mention XHTML for return.
   - Status: live.
6. **06, Nit.** publication-analysis.md:252-269.
   - Problem: the hostile-input table misses these cases:
     - a manifest item whose entry is missing from the ZIP;
     - one entry listed by two renditions with different `media-type`s, which gives conflicting Codec classes;
     - non-UTF-8 names without bit 11;
     - data before the first local header, several end-of-central-directory records, or a ZIP comment that hides a second archive;
     - an `href` with a query or fragment.
   - Fix sketch: add the rows, each with "We:".
   - Status: live.
7. **06, Nit.** publication-analysis.md:25 and :63.
   - Problem: step 4 always deflates Non-Codec resources, and unknown types default to Non-Codec. Deflate can grow incompressible data. LCP-2.2-2 is only a should.
   - Fix sketch: state whether we keep the deflated form when it is larger, or store with `Method="0"`.
   - Status: live.
8. **06, Nit.** publication-analysis.md:329-334.
   - Problem: AMB-PUB-8 has one option only. An empty resource could instead be encrypted with `Method="0"` and no `Compression` element, which is allowed because LCP-2.2-6 is a should. Leaving it clear leaks nothing.
   - Fix sketch: name the alternative. Note that "write OriginalLength for every resource" at :100 excludes empty files.
   - Status: live.

## 08-compatibility-provenance, 09-decision-pack

### Review: 08-compatibility-provenance and 09-decision-pack

Worktree reviewed: /Users/db/dev/tpp_drm_worktrees/task-research-architecture-review at f60c383 (records 0009+ and the "decided" section of open-decisions.md excluded, as briefed). No .go or private key file opened.

Verdict: Changes needed. No Blocker. AC4, AC5, AC7, AC8 are substantially met, but provenance and the compatibility matrix have gone stale against the 01-06 review fixes, two documents give conflicting recommendations on the test key, one open decision drops the options its source lists, and the risk register and EDRLab questions miss two risks that the sources they cite support.

Verified and correct (no finding): LCP §5.5.1/§5.5.2/§7.2/§7.5 claims; LSD §3.3 (wiki contradiction), §3.4 ready->cancelled (OD-49), §2.3; §5.4.1 example SHA-1 (backed by cryptography-analysis openssl run); EDRLab provider steps 1-8 and samples b1-e1; FAQ quotes (certification before deployment, compliance tool, Robustness Rules, audits); pricing (EUR 1,200 to 60,000, "tbn", 100 EUR per 10,000 above 1M, 50% rebate, before VAT, annual from signature); dues EUR 500 to 20,000; adopters page does not say "certified"; issue 314 (Thorium 3.4.0, basic profile, replaced test certificate); v1 README ("functionally equivalent", not recommended to move in 2026, profiles "peers, not versions", cert_date "temporary flaw", htpasswd, Readium Mobile and Thorium handle basic); v1 commit 7edf2b8 replaces cert-edrlab-test.pem and privkey; Thorium lcp.ts fallback verifies no signature; lcp-specs licence BSD 3-Clause; estimate totals add up (13-16 tasks, 49-61 sections, 23,500-41,500 lines) and section lists match the counts; every relative link and anchor in the scoped files resolves; every "PO decision: yes" AMB/ARCH item is in open-decisions.md; no private key, PEM, passphrase value, e-mail, personal name or project name in any scoped document; edrlab-questions.md Draft holds nothing that should not go to a third party.

## Findings

1. **Section 08/09, Should fix — conflicting recommendations on EDRLab's test key.** docs/implementation/compatibility-matrix.md:201 recommends (a) "interoperability tests load EDRLab's published test certificate and key from outside the repository" (automated included); docs/implementation/open-decisions.md:36 (OD-11) recommends (b), hand-run checks only, and calls it "the compatibility matrix's recommendation narrowed". The PO gets two answers to one question in two documents. Fix: make the compatibility matrix's entry point to OD-11 and carry the same recommendation (or state in OD-11 why it overrides and update the matrix).

2. **Section 08 (provenance), Should fix — provenance stale after the review fixes; AC5 "each source used" no longer holds.** docs/implementation/provenance.md:5 scopes the record to commit 7710566 and line 135 says "All others returned 200". Review commits fd0a629/5fdeb78/db391e6 added sources not in the register: RFC 3339 and RFC 9110 (docs/specifications/lsd-analysis.md:425-426), RFC 9231 (docs/specifications/cryptography-analysis.md:389). Their URLs were never checked under "Entries that could not be opened". Fix: add the three rows (LSDA, CRY), re-scope line 5 to the tip actually reviewed, re-run the URL check, and have the last fix of Review repeat this diff (`git diff 7710566..HEAD -- docs | grep -oE 'https?://…'`).

3. **Section 08 (compatibility matrix), Should fix — verification table misses `link.schema.json`.** docs/implementation/compatibility-matrix.md:73 promises "One row for each specification section with `required` rows in the feature matrix"; the feature matrix now has required rows LCP-schema-11 and LCP-schema-12 under `link.schema.json` (feature-matrix.md:225-226, added by review 3eba945), and the table (lines 82-115) has no such row. Fix: add a `link.schema.json` row (Spec yes; Read yes; Checker part; App part; Limit: OBS-19 `templated` on the `license` link).

4. **Section 09 (open decisions), Should fix — OD-28 drops the options its source puts to the PO.** docs/specifications/cryptography-analysis.md:229-240 marks AMB-CRY-5 "PO decision: yes, including how to refresh such a licence", with options A to D after a certificate rotation (sign with old cert; new cert + new `issued`; new cert + same `issued`; refuse refresh). docs/implementation/open-decisions.md:58 offers only (a) valid at both / (b) at `updated` only, and its consequence ("cannot be renewed or returned") silently assumes option D. The rotation choice, which decides whether loans survive a certificate renewal (RISK-21), is not put to the PO. Fix: add the refresh options A-D (or a separate OD) with the analysis's recommendation (A while the old certificate lasts) and its consequence.

5. **Section 09 (open decisions), Should fix — one observation-document PO decision missing.** docs/implementation/observed-lcp-server.md "Decisions for the product owner" lists "Whether a return or a renew without `id` and `name`, which LSD §3.4 and §3.5 make optional, is accepted, or refused as this server does (OBS-23, OBS-25)". No OD entry covers it (OD-54 is about query value forms; grep finds no match). Also AMB-LSD-12's "length limits" (lsd-analysis Decisions section) is not in OD-54. Fix: add an OD (recommendation: accept, LSD §3.4/§3.5 mark them "Required? No") and extend OD-54 with the length limits.

6. **Section 09 (risk register + EDRLab questions), Should fix — Robustness Rules and audit are neither a risk nor a question.** compatibility-matrix.md:140 cites the FAQ (verified): the Terms of Use require compliance with Robustness Rules and accepting audits. Those rules may dictate how the provider key and Content Keys are held, which bears on OD-27 (unencrypted key file recommended) and OD-40, and could clash with an MIT, publicly documented server. docs/implementation/risk-register.md has no such risk; docs/implementation/edrlab-questions.md:13-37 asks nothing about it. Fix: add a risk (likelihood unknown, impact high, settled by the Robustness Rules) and a question "What do the Robustness Rules require of a licence server (key storage, Content Key protection, logging), and are they available before signing?", mapped to OD-27, OD-40.

7. **Section 08/09, Should fix — basic-profile licences in production: evidence under-used and risk absent.** Issue 314 (verified) shows licences sold by pocketbook.ua in production use the basic profile under the test certificate. (i) compatibility-matrix.md:55 says no page read suggests any e-reader opens a basic-profile licence; issue 314, already cited, supports the inference that the PocketBook ecosystem accepted them. State that inference and its limits. (ii) The register has no risk that our server issues basic-profile licences in production (they have no secret User Key transform, LCP §6.1 "for test only"), by misconfiguration. Fix: add the risk with mitigation "production configuration refuses the basic profile unless explicitly allowed", likely an OD for the PO (product and security behaviour).

8. **Section 09 (risk register), Should fix — several risks carry no citation.** RISK-5 (risk-register.md:15, "as it did in 2024 after profile 1.0 was reported breached") does not cite its source (cryptography-analysis.md:272 / EDRLab encryption profiles page, which says reported breached 2022, superseded 2024). RISK-16 ("Kotlin's read offset is 32-bit"), RISK-17, RISK-18, RISK-26 and RISK-15 name no document either. Checklist: every claim cites its source. Fix: add the link to the analysis section each comes from.

9. **Section 09 (estimate), Should fix / PO decision — the roadmap's reader acceptance criteria are quietly narrowed.** .tasks/drm/idea.md Phase 2 ("Existing compatible readers can open the publication"), Phase 3 ("Generated licences are accepted by compatible readers") and Phase 4 ("Existing compatible readers can interact") cannot be met for iOS, Android or e-readers before the test-grade library or production access (compatibility-matrix.md Order of proof). docs/implementation/estimate.md:51-58 lists the order changes but not this one; its human steps assume Thorium. Fix: add "Phases 2 to 4 prove reader acceptance with Thorium (basic profile) only; mobile and e-readers move to after OD-39 / Phase 7", and put it to the PO as an OD or an explicit line in the estimate.

10. **Section 09 (estimate), Nit — stale counts.** estimate.md:8 says "176 required and 67 optional requirements"; the feature matrix now has 183 required and 62 optional (review fixes). Fix: update or say "at 1ab5da3".

11. **Section 09 (estimate), Nit — basis names a decision its table omits.** estimate.md:9 says the figures move "most of all for OD-3, OD-24 and OD-25", but the "Decisions that move the estimate" table (lines 62-67) has no OD-3 row (and none for OD-13, which changes the crypto backend). Fix: add OD-3 (option c removes most crate seams; option b adds six crates) or drop it from line 9.

12. **Section 09 (open decisions), Nit — OD-65 recommends where its source deliberately does not.** architecture-proposal.md ARCH-8: "Recommendation: none in this document, as the plan asks; choose with the operator's platform". open-decisions.md:105 recommends (a). Fix: mark it as this document's recommendation and why, or follow ARCH-8.

13. **Section 09 (open decisions), Nit — OD-1 option (a) needs an `AGENTS.md` change it does not name.** AGENTS.md forbids translating or copying Go code, not reading it; OD-1 (a) forbids opening `.go` files. OD-11 names the `AGENTS.md` change it implies; OD-1 does not. Fix: add "A rule in `AGENTS.md`" to OD-1's consequence.

14. **Section 09 (open decisions), Nit — OD-41 option (a) is unclear.** open-decisions.md:76 "(a) only registration; issue `active` without a `register` link" reads as one option with two behaviours. LSD §2.3 makes `active` the default when no registration link exists. Fix: "(a) only a registration ends `ready`; a licence issued without a `register` link starts `active` (LSD §2.3)".

15. **Section 08 (compatibility matrix), Nit — section numbers.** compatibility-matrix.md:11 cites "for testing only (LCP §6.3)"; the "for test only" sentence is in §6.1 (informative), and §6.3 defines the URI and algorithms. Line 17 cites §6.2 as a reading-app check, but §6.2 lays requirements on profiles, not on reading systems. Fix: cite §6.1 and §6.3; mark the §6.2 statement as inference.

16. **Section 08 (compatibility matrix), Nit — v1 Go version.** compatibility-matrix.md:177 says "1.19 or later". The v1 README's Prerequisites say go 1.19 or higher, but its Install section says go 1.16 or higher. Fix: note the inconsistency or cite the Prerequisites section.

17. **Section 08 (provenance), Nit — "not by its own code" is misleading.** provenance.md:106 says the observed output was "checked by OpenSSL and Python and not by its own code". The observation also ran the server's own `lcpchecker` and reports its results (observed-lcp-server.md:156-184), and the matrix relies on them. Fix: "checked by OpenSSL and Python; `lcpchecker` results recorded separately as the server's own view".

18. **Section 09 (EDRLab questions), Nit — gaps and overlap in the draft.** (i) Q8's e-reader half duplicates Q14's second half; merge them. (ii) Nothing asks for a usable test vector (a basic-profile licence with its passphrase and a valid signature), although the specification's examples are unusable (AMB-LCP-10, AMB-LCP-11, AMB-CRY-1), and RISK-13 needs one. (iii) The reading-system page says the test-grade library goes out after direct contact with company details, so Q7 will need the sender's organisation. The draft has no placeholder telling the PO to add it. None of these exposes anything that should not be sent.

19. **Section 09 (decision records), Nit — records lean on a proposal that will be deleted.** Each record's Context says "The Phase 0 proposal (decision Dn)". proposal.md is deleted at the end of Review, so the record must stand alone. 0001 omits D2's reason ("fixes what the architecture puts first"), and no record says the PO made the decision. 0002's consequence "A purchase has no `rights.end` (LCP-3.6-6)" is a modelling inference, not D3: LCP-3.6-6 only says an absent right is unconstrained. Fix: say "Decided by the product owner on 2026-12-25" and give the reason in each; label the 0002 line as inference.

**Outcomes:** 1 to 19 fixed in `ac163b7` (6 narrower than written); OD-71 decided and two defects fixed in `f55c67b`.

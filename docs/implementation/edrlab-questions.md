# Questions for EDRLab

A draft for the product owner to send. It has not been sent. The message is the section [Draft](#draft) alone.

Before sending, add the sender's name, organisation, web site and what the server is for. EDRLab sends the test-grade library of question 7 after a direct contact that gives company details ([reading system provider](https://www.edrlab.org/readium-lcp/how-to-lcp-reading-system-provider/)).

## Draft

Subject: Questions about LCP for an independently written server

Hello,

We are writing an LCP and LSD server in Rust from the published Readium specifications, to be released under the MIT licence, and we intend to apply to run it in production. Some parts depend on material only you can describe.

### The server library

1. What interface does the library delivered to licence providers have, and can a server that is not written in Go use it?
2. For which operating systems and processor architectures is it available?
3. Does it only derive a key from the User Key, or does it also encrypt the Content Key, the key check or user fields in its own way?
4. Do its terms allow linking it into a binary built from MIT-licensed code, when the library and the code calling it are kept out of the published source? Do they allow a separate local process that calls it?
5. Your [provider steps](https://edrlab.org/?p=9165) mention a script that patches the server. What does it expect of a server that is not yours?

### Test material

6. May we use your published test certificate and key, kept outside our source code, to check our licences in reading apps? How do we learn that they have been replaced?
7. Can a server developer get the test-grade reading library for iOS and Android that works with the current Readium toolkits, and on what terms?
8. Do published reading apps open basic-profile licences signed with the test certificate?

### Signature and certificates

9. In the canonical form, which string escaping does the reading library expect: that of LCP §5.3, with upper-case hexadecimal and no other escapes, or the short escapes, lower-case hexadecimal and escaped U+2028 and U+2029 that your LCP Server 2.1.0 signs with?
10. How does it sort member names outside ASCII, and how must a non-integer number be written?
11. Which time must the provider certificate cover: `issued`, `updated` or both? After our certificate is renewed, how should we sign updates of licences issued under the previous one?
12. How long is a provider certificate valid, how is it renewed, how often is the revocation list updated, and what happens to issued licences if a provider certificate is revoked?

### Certification

13. Is `lcpchecker` the compliance testing tool your FAQ mentions, and what else does certification test for a server written from the specifications?
14. Which e-reader makers, models and firmware versions open the production profiles you currently give providers, and do any open basic-profile licences signed with the test certificate?
15. Do the Robustness Rules named in your Terms of Use apply to a licence server? If so, what do they require of it, for instance for storing the provider key, protecting Content Keys and logging, and can we read them before signing?

### A test vector

16. Can you give a usable test vector: a basic-profile licence, its passphrase, and a signature that verifies against your test certificate? We could not verify the signature example of LCP §5.4.1 as published.

Thank you.

## What each answer settles

| Question | Settles |
| --- | --- |
| 1, 2 | OD-24, RISK-1 |
| 3 | RISK-3 |
| 4 | OD-24, RISK-2 |
| 5 | OD-24 and the [certification steps](compatibility-matrix.md#steps-for-a-server-provider) |
| 6 | OD-11, RISK-9 |
| 7 | OD-39, RISK-6 |
| 8 | RISK-7 |
| 9, 10 | OD-4, OD-5, RISK-10 |
| 11 | OD-28, RISK-21 |
| 12 | OD-27, RISK-19, RISK-21 |
| 13 | RISK-4 |
| 14 | OD-68, RISK-8 |
| 15 | OD-27, OD-40, RISK-35 |
| 16 | RISK-13 |

The IDs are those of the [open decisions](open-decisions.md) and the [risk register](risk-register.md).

## Sources

All read on 2026-12-25.

| Source | Version | Licence |
| --- | --- | --- |
| [EDRLab, Become an LCP license provider](https://edrlab.org/?p=9165) | Undated page | Not stated |
| [EDRLab, Become an LCP reading system provider](https://www.edrlab.org/readium-lcp/how-to-lcp-reading-system-provider/) | Undated page | Not stated |
| [Compatibility matrix](compatibility-matrix.md), [observation document](observed-lcp-server.md), [open decisions](open-decisions.md), [risk register](risk-register.md), [cryptography analysis](../specifications/cryptography-analysis.md) | This repository | MIT |

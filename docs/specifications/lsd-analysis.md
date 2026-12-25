# LSD analysis

How License Status Document 1.0, Revision 5, works for sales and loans, and what Thorium desktop and the Readium Kotlin and Swift toolkits do with it. Requirements carry their ID from the [feature matrix](../implementation/feature-matrix.md). `OBS-` findings and cases A to F (the table of status responses) are in the [observed server document](../implementation/observed-lcp-server.md). An unmarked statement is a fact with a source; `Inference:` and `Open question:` mark the rest.

## Status Document

### Transport and format

| Rule | Source | Observed server |
| --- | --- | --- |
| A single JSON object in UTF-8 that meets the JSON conformance rules | LSD §2.1: LSD-2.1-1, LSD-2.1-2, LSD-2.1-3 | compact JSON and a newline (OBS-18) |
| Reading it must not require authentication | LSD §2.1: LSD-2.1-4 | none asked (OBS-30) |
| Should not be served over an insecure connection | LSD §2.1: LSD-2.1-5 | an `http` status link in the test setup (`lcpchecker` results) |
| Media type `application/vnd.readium.license.status.v1.0+json`, set in `Content-Type` | LSD §2.1: LSD-2.1-6, LSD-2.1-7 | `application/json` (OBS-18) |
| `message` should follow the request's `Accept-Language` | LSD §2.2: LSD-2.2-4 | English only (OBS-19, OBS-27) |
| Valid against `status.schema.json`, with `date-time` timestamps | LSD-schema-1, LSD-schema-2 | passed `lcpchecker` (`lcpchecker` results) |

### Members

| Member | Content | Presence | Matrix | Observed server |
| --- | --- | --- | --- | --- |
| `id` | identifier of the License Document | must | LSD-2.2-1 | the license UUID |
| `status` | one of six values | must | LSD-2.2-2, LSD-2.3-1 | |
| `message` | text for the User about the status | must | LSD-2.2-3 | "The license is in … state", or an expiry sentence (OBS-19) |
| `updated.license` | last update of the License Document | must | LSD-2.4-1 | changes on renew, return, revoke (OBS-3, OBS-25, OBS-26) |
| `updated.status` | last update of the Status Document | must | LSD-2.4-2 | to the second after an interaction (OBS-21) |
| `links` | array of Link Objects | must | LSD-2.5-1 | four links (OBS-19) |
| `potential_rights.end` | "Time and Date when the license ends", as a potential change | may | LSD-2.6-1, LSD-2.6-2 | loans only (OBS-28) |
| `events` | ordered history of status changes | may | LSD-2.7-1, LSD-2.7-2 | present once there is one (OBS-19) |

The schema requires `id`, `status`, `message`, `updated` with both timestamps, and `links` holding a `license` link; it requires no member of an event ([status schema][schema]). A link needs `href` and `rel`, and `href` must be a URI, or a URI Template when `templated` is true ([link schema][link-schema]). No two links may be identical (LSD-schema-3).

### Statuses

| Status | Meaning (LSD §2.3) | Reached by | Matrix |
| --- | --- | --- | --- |
| `ready` | the License Document is available and the User has not accessed it and/or the Status Document | issue | LSD-2.3-2 |
| `active` | a device is registered; also the default with no registration link or mechanism | registration, or issue | LSD-2.3-3, LSD-2.3-4 |
| `revoked` | invalidated by the Issuer | provider action | LSD-2.3-5 |
| `returned` | invalidated by the User | return | LSD-2.3-6 |
| `cancelled` | cancelled before activation | provider action, or return of a `ready` license | LSD-2.3-7 |
| `expired` | no longer active because it expired | time | LSD-2.3-8 |

### Links

Interactions are offered through `links` (LSD §3: LSD-3-1). The variable names are those of the examples in LSD §3.

| `rel` | Method | Templated | `type` | In the document | Matrix |
| --- | --- | --- | --- | --- | --- |
| `license` | GET | no | License Document type | at least one | LSD-2.5-8, LSD-2.5-9, LSD-2.5-10 |
| `register` | POST | yes, `{?id,name}` | Status Document type | may | LSD-3.3-9, LSD-3.3-10, LSD-3.3-11 |
| `return` | PUT | yes, `{?id,name}` | Status Document type | may | LSD-3.4-2, LSD-3.4-3, LSD-3.4-4 |
| `renew`, programmatic | PUT | yes, `{?end,id,name}` | Status Document type | may | LSD-3.5-1, LSD-3.5-2, LSD-3.5-3 |
| `renew`, interactive | GET | no | `text/html` | may | LSD-3.5-4, LSD-3.5-5 |

A Link Object has `href`, a URI or URI Template (LSD-2.5-2), and `rel`, a well-known relation or a URI (LSD-2.5-3). It may have `title` (LSD-2.5-4), `templated`, default false (LSD-2.5-6), and `profile` (LSD-2.5-7), and should have `type` (LSD-2.5-5).

### Events

| Member | Content | Matrix | Observed server (OBS-20) |
| --- | --- | --- | --- |
| `type` | `register`, `renew`, `return`, `revoke` or `cancel` | LSD-2.7-3, LSD-2.7-7 | `type` |
| `name` | client name given in the interaction | LSD-2.7-4 | written as `device_name` |
| `id` | client identifier given in the interaction | LSD-2.7-5 | written as `device_id` |
| `timestamp` | when the event occurred | LSD-2.7-6 | UTC to the second |

LSD §2.7 has no event type for expiry. The observed server records `system` and `admin` as the client of a revoke or cancel (OBS-20).

## Transitions

Register, return and renew are LSD interactions. Revoke and cancel are provider actions: LSD §2.3 and §2.7 name their statuses and events and define no request. Expiry is the end date passing. Retrieving the document is no trigger in LSD §3; the observed server keeps `ready` on retrieval (case A).

| From | Trigger | Specification result | Source | Observed server |
| --- | --- | --- | --- | --- |
| `ready` | register | `active`; `updated.status` changes; event optional | LSD §3.3 | `active`, `register` event (OBS-21) |
| `ready` | return | `cancelled`; end set to now; both timestamps change | LSD §3.4 | refused, 400 `return` (OBS-25) |
| `ready` | renew | Open question: not stated whether it is allowed or what the status becomes | LSD §3.5 | not observed |
| `ready` | revoke | Open question: `revoked` or `cancelled`, AMB-LSD-9 | LSD §2.3 | `cancelled`, `cancel` event (OBS-26) |
| `ready` | cancel | `cancelled` | LSD §2.3 | `cancelled`, through the revoke route (OBS-26) |
| `ready` | expiry | Inference: `expired`, though the license was never active | LSD §2.3 | `expired` before any registration listed (case F) |
| `active` | register | stays `active`; `updated.status` changes; event optional | LSD §3.3 | event for a new device, none for the same one (OBS-21) |
| `active` | return | `returned`; end set to now; both timestamps change | LSD §3.4 | `returned`, `return` event (OBS-25) |
| `active` | renew | end updated; both timestamps change. Inference: stays `active` | LSD §3.5 | end updated, `renew` event (OBS-22, OBS-23) |
| `active` | revoke | `revoked` | LSD §2.3 | `revoked`, `revoke` event, end = now (OBS-26) |
| `active` | cancel | not applicable: cancellation is prior to activation. Open question: the answer | LSD §2.3 | no separate cancel; becomes `revoked` (OBS-26) |
| `active` | expiry | `expired` | LSD §2.3 | `expired` (OBS-19, OBS-28) |
| `revoked` | register | Open question: not stated | LSD §3.3 | refused, 400 `registration` (OBS-21) |
| `revoked` | return | Open question: no listed failure names this status | LSD §3.4 | 400 `return` (case E) |
| `revoked` | renew | Open question: not stated | LSD §3.5 | 400 `renew` (case E) |
| `revoked` | revoke | Open question: not stated | LSD §2.3 | 200, no new event (OBS-26) |
| `revoked` | cancel | Open question: not stated | LSD §2.3 | same route as revoke (OBS-26) |
| `revoked` | expiry | Open question: not stated | LSD §2.3 | not observed |
| `returned` | register | Open question: not stated | LSD §3.3 | 400 `registration` (OBS-21) |
| `returned` | return | Inference: fails, 403 `return/already` by its title; status unchanged | LSD §3.4 | 400 `return` (OBS-25) |
| `returned` | renew | Open question: not stated | LSD §3.5 | 400 `renew` (case A) |
| `returned` | revoke | Open question: not stated | LSD §2.3 | not observed |
| `returned` | cancel | Open question: not stated | LSD §2.3 | not observed |
| `returned` | expiry | Open question: not stated | LSD §2.3 | not observed |
| `cancelled` | register | Open question: not stated | LSD §3.3 | 400 `registration` (case D, OBS-21) |
| `cancelled` | return | Open question: whether this counts as already returned | LSD §3.4 | not observed |
| `cancelled` | renew | Open question: not stated | LSD §3.5 | not observed |
| `cancelled` | revoke | Open question: not stated | LSD §2.3 | not observed |
| `cancelled` | cancel | Open question: not stated | LSD §2.3 | not observed |
| `cancelled` | expiry | Open question: not stated | LSD §2.3 | not observed |
| `expired` | register | Open question: not stated | LSD §3.3 | 200, event added, stays `expired` (OBS-21) |
| `expired` | return | Inference: fails, 403 `return/expired` by its title | LSD §3.4 | not observed |
| `expired` | renew | Open question: not stated, AMB-LSD-7 | LSD §3.5 | 200, back to `active` (OBS-24) |
| `expired` | revoke | Open question: not stated | LSD §2.3 | not observed |
| `expired` | cancel | Open question: not stated | LSD §2.3 | not observed |
| `expired` | expiry | Inference: stays `expired` | LSD §2.3 | `expired` (case F) |

Any interaction may fail with a `server` error (LSD §3.3 to §3.5).

## Interactions

### Retrieving the Status Document and the License Document

- A client gets the Status Document from the `status` link of the License Document, and that resource must be a valid Status Document (LSD §4.2: LSD-4.2-1, LSD-4.2-4).
- LSD §3.1 and §3.2 list no failure type for this request. The observed server answers an unknown license with 404 `about:blank` (status responses table).
- The `license` link is fetched with GET (LSD-2.5-10).

### Requests

A templated link is a URI Template (LSD §2.5), for which LSD cites RFC 6570: the parameters become a query string, and an undefined variable is left out ([RFC 6570][rfc6570] §3.2.1, §3.2.8). LSD gives no maximum length for `id` or `name`; the observed server refuses 300 characters (OBS-21). Limits are under Hostile input.

| Interaction | `id` | `name` | `end` |
| --- | --- | --- | --- |
| register, POST | required: LSD-3.3-12 | required: LSD-3.3-13 | none |
| return, PUT | optional: LSD-3.4-5 | optional: LSD-3.4-6 | none |
| renew, PUT | optional: LSD-3.5-7 | optional: LSD-3.5-8 | optional, ISO 8601: LSD-3.5-9 |

### Success responses

| Interaction | What the server does | Matrix |
| --- | --- | --- |
| register | registers `id`, answers 200 with the updated Status Document, updates `updated.status`, moves `ready` to `active`, may add an event | LSD-3.3-16, LSD-3.3-17, LSD-3.3-18, LSD-3.3-19 |
| return | sets the license `end` to now, answers 200 with the updated Status Document, sets `returned` or `cancelled`, updates both timestamps, may add an event | LSD-3.4-7, LSD-3.4-8, LSD-3.4-9, LSD-3.4-10, LSD-3.4-11, LSD-3.4-12 |
| renew, programmatic | updates `end` to the requested date or by a period the server controls, answers 200 with the updated Status Document, updates both timestamps, may add an event | LSD-3.5-10, LSD-3.5-11, LSD-3.5-12, LSD-3.5-13, LSD-3.5-14 |
| renew, interactive | serves an HTML page whose interactions should end by extending the term | LSD-3.5-6 |

### Failures

- Errors are Problem Details objects with `title` and `type` (LSD §3.1: LSD-3.1-1, LSD-3.1-2), should localise `title` and `detail` by `Accept-Language` (LSD-3.1-3), and use a type listed for the interaction (LSD-3.1-4).
- LSD cites RFC 7807, whose media type is `application/problem+json`; `status` is an optional, advisory member ([RFC 7807][rfc7807] §3, §3.1). RFC 9457 replaces it and keeps the media type ([RFC 9457][rfc9457]).

Types start with `http://readium.org/license-status-document/error/`.

| Type | HTTP | Title | Matrix |
| --- | --- | --- | --- |
| `registration` | 400 | Your device could not be registered properly. | LSD-3.3-21 |
| `return` | 400 | Your publication could not be returned properly. | LSD-3.4-17 |
| `return/already` | 403 | Your publication has already been returned before. | LSD-3.4-18 |
| `return/expired` | 403 | Your publication has already expired. | LSD-3.4-19 |
| `renew` | 4xx | Your publication could not be renewed properly. | LSD-3.5-18 |
| `renew/date` | 403 | Incorrect renewal period, your publication could not be renewed. | LSD-3.5-19 |
| `server` | 5xx | An unexpected error has occurred. | LSD-3.3-22, LSD-3.4-20, LSD-3.5-20 |

### Registration and abuse

Registration gives the server a hint of how many clients used a license (LSD §3.3). A provider that uses it to monitor abuse should guard against forged registrations (LSD-3.3-8). Reading systems must not block the publication when registration fails, and must try again later (LSD §3.3: LSD-3.3-2, LSD-3.3-3).

### Hostile input

Anyone can send these requests (AMB-LSD-13). The dangers, and `We` (what our software should do), are inferences and proposals, settled with AMB-LSD-12. We: a refused request changes nothing and echoes none of its input, logs escape it, and every row has a test. "400" is the interaction's own type: `registration`, `return` or `renew` (LSD-3.1-4).

| Case | Danger | We | Source |
| --- | --- | --- | --- |
| A parameter given twice (`id=a&id=b`) | parsers differ on which value counts | 400 | Inference |
| Broken percent-encoding, or a decoded value that is not UTF-8 | parsers differ; corrupt stored text | 400 | Inference |
| Control characters or line breaks in `id` or `name` | forged log lines; both return in `events` (LSD-2.7-4, LSD-2.7-5) | 400 | Inference |
| `id` or `name` over 255 characters once decoded | storage and `events` growth | 400 | OBS-21: 300 refused |
| Register with `id` or `name` missing or empty | registration of no device | 400 `registration` | LSD-3.3-12, LSD-3.3-13; observed `about:blank` (OBS-21) |
| Unknown parameter, such as one split off a `name` holding `&` | refusing it breaks a client | ignore it | [templates][s-uri] |
| `end` not a date-time with offset (AMB-LSD-12): no time or offset, `24:00`, offset out of range, a year such as 99999, or a UTC value outside years 0000 to 9999 | arithmetic overflow, wrong loan length | 400 `renew` | RFC 3339 §5.6 ([RFC 3339][rfc3339]) |
| `end` with second `60` | date libraries differ | 400 `renew`; Inference: no app produces it | RFC 3339 §5.6 allows leap seconds |
| `end` with a fraction of a second, or valid but far ahead | none once bounded | drop the fraction (AMB-LSD-3); cap at the maximum (AMB-LSD-6) | observed keeps fractions (OBS-23) |
| License id unknown or malformed (wrong form, `..`, `%2F`, overlong) | injection, traversal, probing | as an unknown license: retrieval 404 `about:blank`, interaction 400; no lookup for a wrong form | AMB-LSD-10 |
| Body or `Content-Type` on POST or PUT | memory exhaustion; refusing the header could break a client | never parse either; a body over 4 KiB gets 413 | apps send no body ([device][k-dev], [license][k-lic], [device][s-dev], [license][s-lic], [lsd][t-lsd]); [RFC 9110][rfc9110] §15.5.14 |
| Query over 8 KiB | memory and log flooding | 414 | RFC 9110 §15.5.15 |
| Wrong method, such as GET on `register` | a crawler or link preview changes state | 405 with `Allow`, no change | RFC 9110 §15.5.6; observed 405, empty body (status responses table) |

## Purchases and loans

A license without `rights.end` has no date limit (LCP-3.6-6); this document calls it a permanent purchase. LSD §1.1 names library lending as a primary objective, and LSD §3.4 and §3.5 call return and renew "primarily" for libraries. In the table, `yes` means that LSD §2.3 and §3 do not restrict the item to one kind.

| Item | Permanent purchase | Loan |
| --- | --- | --- |
| `ready`, `active` | yes | yes |
| `revoked`, `cancelled` | yes, by the provider | yes, by the provider |
| `returned` | only if return is offered, AMB-LSD-8 | yes |
| `expired` | Inference: no, there is no end to pass | yes |
| register | yes | yes |
| return | allowed by the text, refused by the observed server (OBS-25) | yes |
| renew | Inference: nothing to extend; the observed server refuses (case C) | yes |
| `potential_rights.end` | absent (OBS-28) | the observed server's renewal limit (OBS-28) |

## Link with the License Document

- The License Document may link to its Status Document with `rel` `status`; a client that finds the link follows LSD §3 (LSD §4.2: LSD-4.2-1).
- A client downloads the license again when `updated.license` is later than its copy (LSD §3.2). Return and renew therefore change `updated.license` (LSD-3.4-11, LSD-3.5-13).
- The observed fresh license keeps `id`, `issued` and `provider`, gains `updated`, carries the new end, has new IVs and is signed again. Its `license` link points to the provider's gateway, not to the status server (OBS-29).
- Where `status` contradicts the up-to-date License Document, the License Document wins, and an unreachable Status Document must not block the User (LSD §3.2).
- Inference: in a client that follows LSD §3.2, revocation and cancellation take effect only through a new license with a past `rights.end` and a later `updated`. LSD §2.3 does not say a revocation changes the license; the observed server does change it (OBS-26).
- With several `license` links, the client takes the one with the highest `profile` it handles, and none means no update (LSD §3.2). The Profile Upgrade note has the server advertise one link per profile, the legacy one first (NOTE-PU-1), each license at its own URL with the same Content Key (NOTE-PU-2). See AMB-LSD-1.

## Reading apps

### Retrieval and precedence

| Behaviour | Thorium | Kotlin toolkit | Swift toolkit |
| --- | --- | --- | --- |
| Fetches the status | on opening a book, on showing its details, after a file import, before renew or return, and every 15 minutes when expired books are auto-deleted ([open][t-open], [details][t-info], [import][t-import], [cleanup][t-clean]); 6 s timeout ([lsd][t-lsd]) | each time it opens a license; 5 s connect timeout for a local one ([validation][k-val]) | each time it opens a license; 5 s timeout ([validation][s-val]) |
| Status unreachable | opens by the license; forgets the last status ([lsd][t-lsd], [lcp][t-lcp]) | opens a local license; fails a remote, read-only one, against LSD-3.2-7 ([validation][k-val], [service][k-svc]) | opens ([validation][s-val]) |
| Fetches the license again | when local `updated`, else `issued`, is earlier than `updated.license` ([lsd][t-lsd]) | same ([validation][k-val], [license][k-doc]) | same, ignoring fractions of a second ([validation][s-val], [dates][s-date]) |
| Chooses the `license` link | the first one; `profile` unread ([lsd][t-lsd]) | the first with the license type, else untyped; `profile` unread ([validation][k-val], [status][k-status]) | same ([validation][s-val], [status][s-status]) |
| Status against license | `revoked`, `returned`, `cancelled` or `expired` blocks opening, even against the license (LSD-3.2-6); with auto-delete it removes the book ([open][t-open], [cleanup][t-clean]) | license dates decide; the status names the reason, and blocks only if the new license cannot be fetched ([validation][k-val]) | same ([validation][s-val]) |
| Status shown | its own text per status ([details view][t-lcpinfo]) | error per status; `revoked` counts `register` events ([validation][k-val]) | same ([validation][s-val]) |

### Registration

| Behaviour | Thorium | Kotlin toolkit | Swift toolkit |
| --- | --- | --- | --- |
| Registers when | status is `ready`, or `active` with no local record, and no new license was fetched in that pass ([lsd][t-lsd]) | the license is in date, the passphrase works, a `register` link exists and no record; status unchecked ([validation][k-val], [device][k-dev]) | same ([validation][s-val], [device][s-dev]) |
| Stops retrying | once an answer says `active` ([lsd][t-lsd]) | once a request succeeds ([device][k-dev]) | after the first attempt, even a failed one, against LSD-3.3-3 ([device][s-dev]) |
| Device `id` | random UUID per installation ([device][t-dev]) | random UUID per app install, or the app's ([device][k-dev]) | random UUID kept in the Keychain, or the app's; no interaction while unreadable ([device][s-dev]) |
| Device `name` | `ThoriumDesktop` ([setup][t-di]) | manufacturer and model, or the app's ([device][k-dev]) | the app's; the sample app sends the device's name ([sample][s-test]) |

### Renew and return

| Behaviour | Thorium | Kotlin toolkit | Swift toolkit |
| --- | --- | --- | --- |
| Buttons | shown whenever the link exists ([controls][t-ui]) | available whenever the link exists ([license][k-lic]) | same ([license][s-lic]) |
| `renew` link | PUT only if `type` is exactly the status type, no parameters; `text/html` opens a browser; anything else fails ([lcp][t-lcp]) | status type or HTML, as the app prefers, else untyped taken as PUT ([license][k-lic]) | same ([license][s-lic]) |
| `end` | never chosen ([lcp][t-lcp], [lsd][t-lsd]) | asked of the app if the template has `end`; the toolkit's date picker goes up to `potential_rights.end` ([license][k-lic], [picker][k-renew]) | asked of the app if the template has `end`; the standard delegate gives none ([license][s-lic], [delegate][s-renew]) |
| `return` link | the exact status type; `text/html` or `application/xhtml+xml` opens a browser ([lcp][t-lcp]) | the first `return` link ([license][k-lic]) | status type or untyped ([license][s-lic]) |
| Errors | one generic message each for renew and return ([lcp][t-lcp]) | by HTTP status: renew 400 failed, 403 bad period; return 400 failed, 403 already returned or expired; else server error ([license][k-lic]) | same ([license][s-lic]) |
| After success | fetches the status again, then the new license ([lcp][t-lcp]) | processes the returned status and fetches the new license ([license][k-lic]) | same ([license][s-lic]) |
| After a web renewal | opens the browser and fetches nothing then ([lcp][t-lcp]) | when the page closes, GETs the License Document's `status` link with `Accept` set to the status type ([license][k-lic]) | same ([license][s-lic]) |
| `Accept-Language` | interface language ([http][t-http]) | not set by the toolkit ([validation][k-val]) | not set by the toolkit ([validation][s-val]) |

### What these apps need beyond the specification

- `renew` and `return` links typed exactly `application/vnd.readium.license.status.v1.0+json`, with no parameters: Thorium compares the whole string ([lcp][t-lcp]), though `type` is only a should (LSD-2.5-5).
- The `license` link typed as License Document or untyped, and the first such link usable by every app. The License Document's `status` link typed as Status Document or untyped ([validation][k-val], [validation][s-val]).
- `rel` as one string on those links: Thorium compares strings ([lsd][t-lsd]).
- The HTTP status codes of the failure table: the toolkits read the code, not `type` or `title` ([license][k-lic], [license][s-lic]). Thorium reads a problem body only as `application/problem+json` or `application/api-problem+json` ([content types][t-types]).
- Events with all of `type`, `name`, `id` and `timestamp`: Swift drops any other ([event][s-event]).
- A status URL that serves the Status Document whatever the `Accept` header: the toolkits ask for the status type ([license][k-lic], [license][s-lic]), and Thorium sets no `Accept` ([http][t-http]). Inference: a web renewal must be committed, with both `updated` timestamps, before the page closes, since the next fetch is how the app sees it.
- `message`, `updated.license` and `updated.status` always present: both toolkits reject a document without them ([status][k-status], [status][s-status]).
- Lenient query parsing. Kotlin fills every template variable, so a renewal for which the app gives no date arrives with `end=` ([templates][k-uri]). Swift formats dates with `+0000` ([dates][s-date]) and encodes values with Foundation's query set ([templates][s-uri]). Inference: `+`, `&` and `=` reach the server unencoded, as a local run of Foundation showed.
- Fresh licenses that keep the publication link's `hash` and `length`: Thorium downloads the publication again when either changes ([lcp][t-lcp]).

## Design inputs for later tasks

### Concurrency

- Register. Inference: the same `id` arriving twice at once should give one registration and one event, through a uniqueness rule on license and device `id`.
- Renew, return and revoke. Inference: each should check the status and write end, status, timestamps and event as one atomic step, or a late renew could revive a returned or revoked license.
- Return retries: a client should retry a failed return (LSD §3.4: LSD-3.4-1). Inference: a retry after a lost response meets `returned` and gets `return/already`.
- Renew without `end`: if the period is added to the current end (AMB-LSD-5), retries and several devices each add one. Inference: the maximum end is then the only bound.

### Clock and timestamps

- Inference: the server clock decides `expired`. The toolkits decide access by the reading device's clock, from `rights.start` and `rights.end` ([validation][k-val], [validation][s-val]).
- Open question: whether passing the end date changes `updated.status`. LSD §2.4 defines it as the last update of the document; §2.3 does not say expiry is stored.
- The observed server's second precision can leave `updated.status` looking unchanged after a registration (OBS-21).
- Inference: `updated.license` and the license's own timestamp should compare equal (AMB-LSD-3).

### Personal data

- `id` and `name` identify a device. Inference: `name` can hold a person's name, as the Swift sample app sends the device's own ([sample][s-test]). LSD §3.3 asks clients to consider privacy when making `id` (LSD-3.3-6), which may differ per provider (LSD-3.3-7).
- They travel in the query string (LSD §3.3 to §3.5). Inference: web server and proxy logs record them unless configured not to.
- `events` publish them in a document read without authentication (LSD-2.1-4, LSD-2.7-4, LSD-2.7-5). Inference: the status URL is in every copy of the license (LSD-4.2-1), including one embedded in a shared publication (LCP-3.2-5).
- `events` is optional (LSD-2.7-1). Inference: without it, the toolkits' revoked message counts zero devices.
- The observed server stores `id`, `name`, event times and a device count (OBS-31).

## Observed server divergences

| Specification | Observed server | Effect on reading apps |
| --- | --- | --- |
| Status media type (LSD-2.1-7) | `application/json` (OBS-18) | none seen in code: Thorium logs it and reads on ([lsd][t-lsd]); the toolkits do not check ([validation][k-val], [validation][s-val]) |
| Problem Details (LSD-3.1-1) | errors typed `application/json` (OBS-18); 405 without a body (OBS-27) | Thorium does not read them ([content types][t-types]) |
| `license` link not templated (LSD-2.5-9) | `templated: true` (OBS-19) | Inference: none, the URL has no variable |
| Event `name` and `id` (LSD-2.7-4, LSD-2.7-5) | `device_name`, `device_id` (OBS-20) | Swift drops every event ([event][s-event]) |
| Return of `ready` gives `cancelled` (LSD-3.4-10) | refused (OBS-25) | return fails |
| Inference: a second return is 403 `return/already` (LSD-3.4-18) | 400 `return` (OBS-25) | toolkits show a generic failure ([license][k-lic], [license][s-lic]) |
| `id` and `name` optional on return (LSD-3.4-5, LSD-3.4-6) | 400 without them (OBS-25) | none: all three send both ([lsd][t-lsd], [license][k-lic], [license][s-lic]) |
| Listed titles (LSD-3.3-21, LSD-3.4-17, LSD-3.5-18) | other titles (OBS-27) | none: apps do not show them ([lcp][t-lcp], [license][k-lic], [license][s-lic]) |
| A listed failure type (LSD-3.1-4) | `about:blank` for parameter errors (OBS-27) | the status code still drives the toolkits |
| Localisation (LSD-2.2-4, LSD-3.1-3) | English only (OBS-27) | none seen in code |
| `renew/date` for a wrong period (LSD-3.5-19) | never used (OBS-23) | toolkits never report a bad period |
| Renewal extends into the future (LSD §3.5) | may shorten (OBS-22) | the User loses loan time |

## Ambiguities

### AMB-LSD-1: Order of several `license` links

- Specification: choose by highest `profile`, order being of no importance (LSD-3.2-3, LSD-3.2-4). The note says order matters to legacy clients (NOTE-PU-1). No ranking of profile URIs is defined.
- Observed: one `license` link (OBS-19). Reading apps: all three take the first and ignore `profile` ([lsd][t-lsd], [validation][k-val], [validation][s-val]).
- Recommendation: the legacy-profile link first, and `profile` on every link.
- PO decision: yes.

### AMB-LSD-2: First status and what ends `ready`

- Specification: `ready` means not accessed "and/or" (LSD-2.3-2); registration moves it to `active` (LSD-3.3-18); `active` is the default without a registration link "in the License Document" (LSD-2.3-4), though LSD §3.3 puts that link in the Status Document.
- Observed: retrieval keeps `ready`; registration gives `active` (case A, OBS-21). Reading apps: Thorium registers on `ready` ([lsd][t-lsd]); the toolkits register whenever offered ([validation][k-val], [validation][s-val]).
- Recommendation: issue `ready` and leave it only on registration; issue `active` if no `register` link is offered.
- PO decision: yes.

### AMB-LSD-3: Value of `updated.license`

- Specification: compared with "the timestamp contained in the local copy", which is not named (LSD §3.2); ISO 8601 (LSD-2.4-1).
- Observed: the issue time before any change, later the time of the change (case A, OBS-3). Reading apps: `updated`, else `issued`, strictly earlier ([lsd][t-lsd], [validation][k-val]); Swift ignores fractions of a second ([dates][s-date]).
- Recommendation: the license's `updated`, or `issued` before any change, written identically and to the second.
- PO decision: yes.

### AMB-LSD-4: Meaning of `potential_rights.end`

- Specification: among "potential changes allowed", `end` is "when the license ends" (LSD §2.6, LSD-2.6-2).
- Observed: first end plus the maximum renewal, fixed across renewals (OBS-28). Reading apps: the toolkits treat it as the latest date to offer ([license][k-lic], [license][s-lic]); Thorium does not use it.
- Recommendation: the latest end a renewal can grant; omit it when none is possible.
- PO decision: yes.

### AMB-LSD-5: Renewal without `end`

- Specification: renewal extends "into the future" (LSD-3.5-1); the end may come from a server period (LSD-3.5-11), counted from an unstated point.
- Observed: now plus the default period, which can shorten a loan (OBS-22). Reading apps: Thorium never sends `end` ([lsd][t-lsd]); Swift's standard delegate sends none ([delegate][s-renew]); Kotlin's date picker sends one ([picker][k-renew]).
- Recommendation: add the period to the current end, up to the maximum, never moving it earlier.
- PO decision: yes.

### AMB-LSD-6: An `end` that cannot be granted

- Specification: the new end may be server-controlled (LSD-3.5-11); `renew` (LSD-3.5-18) and `renew/date` (LSD-3.5-19) exist, with no rule between them.
- Observed: beyond the maximum is capped; earlier or past gets 400 `renew` (OBS-23). Reading apps: the toolkits report a bad period only on 403 ([license][k-lic], [license][s-lic]).
- Recommendation: 403 `renew/date` for an end in the past or not after the current one; cap one beyond the maximum.
- PO decision: yes.

### AMB-LSD-7: Renewal of an expired license

- Specification: silent. `expired` means no longer active (LSD-2.3-8).
- Observed: accepted and `active` again, although its documentation says refused by default (OBS-24). Reading apps: show renew whenever linked ([controls][t-ui], [license][k-lic], [license][s-lic]).
- Recommendation: refuse with 400 `renew` and offer no `renew` link; the User borrows again.
- PO decision: yes.

### AMB-LSD-8: Return and renewal without an end date

- Specification: return sets `end` to now (LSD-3.4-7); renewal updates it (LSD-3.5-10); nothing restricts either to loans.
- Observed: both refused (OBS-25, case C). Reading apps: offer them whenever linked ([controls][t-ui], [license][k-lic], [license][s-lic]).
- Recommendation: offer neither link on a permanent purchase.
- PO decision: yes.

### AMB-LSD-9: Revocation of a `ready` license

- Specification: `revoked` is invalidated by the Issuer (LSD-2.3-5); `cancelled` is before activation (LSD-2.3-7).
- Observed: `cancelled` with a `cancel` event (OBS-26). Reading apps: show different reasons for the two ([validation][k-val], [validation][s-val], [details view][t-lcpinfo]).
- Recommendation: `cancelled` from `ready`, `revoked` from `active`.
- PO decision: yes.

### AMB-LSD-10: Failures the specification does not assign

- Specification: a failure uses a listed type (LSD-3.1-4), but none names `revoked` or `cancelled`, registration does not say which statuses it refuses, and retrieval lists none.
- Observed: registration refused except on `expired` (OBS-21); 400 for return or renew when not active (cases A, E); repeated revoke succeeds (OBS-26).
- Reading apps: the toolkits read 403 on return as already returned or expired ([license][k-lic], [license][s-lic]); Swift never repeats a registration ([device][s-dev]).
- Recommendation: register outside `ready` and `active`: 400 `registration`. Return: `returned` or `cancelled` give 403 `return/already`, `expired` 403 `return/expired`, `revoked` 400 `return`. Renew when `revoked`, `returned` or `cancelled`: 400 `renew`. Retrieving an unknown license: 404 `about:blank`; an interaction on one: that interaction's type. A repeated revoke succeeds without change.
- PO decision: yes.

### AMB-LSD-11: Links offered in each status

- Specification: `register`, `return` and `renew` are optional (LSD-3.3-9, LSD-3.4-2, LSD-3.5-1), with no rule on withdrawing them.
- Observed: all four in every status (OBS-19). Reading apps: a link enables the button or the registration ([controls][t-ui], [validation][k-val], [validation][s-val]).
- Recommendation: offer an interaction only while it can succeed; always offer `license` (LSD-2.5-8).
- PO decision: yes.

### AMB-LSD-12: Form of query values

- Specification: `end` is ISO 8601 (LSD-3.5-9); nothing covers empty values.
- Observed: a date without time is refused; offsets and fractions are kept (OBS-23). Reading apps: `end=` and `+0000` can arrive ([templates][k-uri], [dates][s-date]).
- Recommendation: accept a date-time with `Z` or an offset with or without colon, read a space in it as `+`, and treat an empty value as absent. The limits and refusals, such as 255 characters for `id` and `name`, are under Hostile input.
- PO decision: yes.

### AMB-LSD-13: Authentication of interactions

- Specification: forbidden for reading the Status Document (LSD-2.1-4); not stated for register, return and renew.
- Observed: none (OBS-30). Reading apps: their code adds no credential to register, renew or return ([lsd][t-lsd], [license][k-lic], [license][s-lic]).
- Recommendation: none; make license identifiers unguessable, limit request rates and registrations per license (LSD-3.3-8). Inference: anyone holding the license file can then return or renew the loan.
- PO decision: yes.

### AMB-LSD-14: Order of events

- Specification: an "ordered list", the order unnamed (LSD-2.7-2).
- Observed: oldest first (OBS-20). Reading apps: the toolkits only count `register` events ([validation][k-val], [validation][s-val]).
- Recommendation: oldest first.
- PO decision: no.

## Decisions for the product owner

- AMB-LSD-1: order of license links by profile.
- AMB-LSD-2: first status, which follows from offering registration.
- AMB-LSD-3: the value and precision of `updated.license`.
- AMB-LSD-4: what `potential_rights.end` promises, so the longest loan.
- AMB-LSD-5: how far a renewal without a date goes.
- AMB-LSD-6: cap or refuse a date that cannot be granted.
- AMB-LSD-7: whether an expired loan can be renewed.
- AMB-LSD-8: whether a purchase can be returned or renewed.
- AMB-LSD-9: status of a license revoked before activation.
- AMB-LSD-10: status codes and failure types in unassigned cases.
- AMB-LSD-11: whether links are withdrawn by status.
- AMB-LSD-12: how lenient the HTTP contract is with query values, and its length limits.
- AMB-LSD-13: whether return and renew are open to anyone who holds the license.
- Personal data: whether to offer registration, what to store of `id` and `name`, for how long, whether `events` publishes them, and whether they are kept out of logs.
- Languages for `message`, `title` and `detail`.

## Sources

All read on 2026-12-25.

| Source | URL | Version or commit | Licence |
| --- | --- | --- | --- |
| LSD 1.0 | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md | Revision 5, commit `812dd91` | BSD-3-Clause |
| Status and link schemas | https://github.com/readium/lcp-specs/tree/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema | commit `812dd91` | BSD-3-Clause |
| Profile Upgrade note | https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/notes/lcp-profile-upgrade.md | Revision 1, commit `812dd91` | BSD-3-Clause |
| RFC 7807, Problem Details | https://www.rfc-editor.org/rfc/rfc7807 | March 2016 | IETF Trust, BCP 78 |
| RFC 9457, Problem Details | https://www.rfc-editor.org/rfc/rfc9457 | July 2023 | IETF Trust, BCP 78 |
| RFC 6570, URI Template | https://www.rfc-editor.org/rfc/rfc6570 | March 2012 | IETF Trust, BCP 78 |
| RFC 3339, Date and Time on the Internet | https://www.rfc-editor.org/rfc/rfc3339 | July 2002 | The Internet Society, copying permitted |
| RFC 9110, HTTP Semantics | https://www.rfc-editor.org/rfc/rfc9110 | June 2022 | IETF Trust, BCP 78 |
| Thorium desktop | https://github.com/edrlab/thorium-reader | commit `d0cf2ac629d39dba23594579eeac6b1a736c9469` | BSD-3-Clause |
| Readium Kotlin toolkit | https://github.com/readium/kotlin-toolkit | commit `89b96c20c447d0aec17db57a06456b7decffde4c` | BSD-3-Clause |
| Readium Swift toolkit | https://github.com/readium/swift-toolkit | commit `56821b0e0454a9213635c789a1242953633e2559` | BSD-3-Clause |
| Observed server document | [observed-lcp-server.md](../implementation/observed-lcp-server.md) | in this repository | this project |

[schema]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/status.schema.json
[link-schema]: https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/schema/link.schema.json
[rfc6570]: https://www.rfc-editor.org/rfc/rfc6570
[rfc3339]: https://www.rfc-editor.org/rfc/rfc3339
[rfc7807]: https://www.rfc-editor.org/rfc/rfc7807
[rfc9110]: https://www.rfc-editor.org/rfc/rfc9110
[rfc9457]: https://www.rfc-editor.org/rfc/rfc9457
[t-lsd]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/services/lsd.ts
[t-lcp]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/services/lcp.ts
[t-dev]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/services/device.ts
[t-di]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/di.ts#L344
[t-open]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/redux/sagas/publication/openPublication.ts#L117-L162
[t-clean]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/redux/sagas/publication/lcpSharedWorkstationCleanup.ts
[t-http]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/network/http.ts#L260-L261
[t-types]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/utils/contentType.ts
[t-info]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/renderer/common/redux/sagas/dialog/publicationInfoReaderAndLib.ts
[t-import]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/main/redux/sagas/api/publication/import/importPublicationFromFs.ts
[t-ui]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/renderer/library/components/dialog/publicationInfos/catalogLcpControls.tsx
[t-lcpinfo]: https://github.com/edrlab/thorium-reader/blob/d0cf2ac629d39dba23594579eeac6b1a736c9469/src/renderer/common/components/dialog/publicationInfos/LcpInfo.tsx
[k-val]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/LicenseValidation.kt
[k-lic]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/License.kt
[k-status]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/model/StatusDocument.kt
[k-doc]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/license/model/LicenseDocument.kt
[k-dev]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/DeviceService.kt
[k-svc]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/service/LicensesService.kt#L333
[k-renew]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/lcp/src/main/java/org/readium/r2/lcp/MaterialRenewListener.kt
[k-uri]: https://github.com/readium/kotlin-toolkit/blob/89b96c20c447d0aec17db57a06456b7decffde4c/readium/shared/src/main/java/org/readium/r2/shared/util/URITemplate.kt
[s-val]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/LicenseValidation.swift
[s-lic]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/License.swift
[s-status]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/Model/StatusDocument.swift
[s-event]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/License/Model/Components/LSD/Event.swift
[s-dev]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/Services/DeviceService.swift
[s-renew]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/LCP/LCPRenewDelegate.swift
[s-date]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Shared/Toolkit/Extensions/Date+ISO8601.swift
[s-uri]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/Sources/Shared/Toolkit/URL/URITemplate.swift
[s-test]: https://github.com/readium/swift-toolkit/blob/56821b0e0454a9213635c789a1242953633e2559/TestApp/Sources/App/Readium.swift#L46

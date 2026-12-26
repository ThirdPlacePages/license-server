# 0021: Lifecycle details

- Status: Accepted
- Date: 2026-12-26

## Context

Record [0014](0014-status-lifecycle.md) fixes the statuses, the transitions and what the Status Document holds, and record [0015](0015-api-access-and-privacy.md) the device cap, the repeated `reference` and the retention of device data. Turning them into code leaves open from which instant a licence is expired, what a known device's registration changes, how renewal behaves at the maximum end, in what order refusals are judged, what revoking and cancelling do to the end, how a query string is read, how the Status Document links are written and what a server clock set back does. Decided during an unsupervised run in which the product owner role was delegated.

Documents that bear on it:

- [Record 0011](0011-license-wire-format.md): dates to the second.
- [LSD analysis](../specifications/lsd-analysis.md#transitions): Transitions, [Hostile input](../specifications/lsd-analysis.md#hostile-input), [Link with the License Document](../specifications/lsd-analysis.md#link-with-the-license-document) and [What these apps need](../specifications/lsd-analysis.md#what-these-apps-need-beyond-the-specification).
- [Observation document](../implementation/observed-lcp-server.md#responses-observed-for-the-status-interactions): the observed status responses, OBS-16, OBS-19, OBS-21 and OBS-26.
- [Architecture proposal, Reader-facing side](../architecture/architecture-proposal.md#reader-facing-side): the routes.

## Decision

### Time

- A `ready` or `active` licence is `expired` from its `rights.end` on (`end <= now`): the end is when the licence ends (LSD §2.6, LCP §3.6).
- `updated.status` of an expired licence is the later of its `rights.end` and the stored time of its last change. It is the `rights.end`, as record 0014 (OD-52) says, unless the stored time is later, as after a purge: reporting the end then would move the timestamp back or hide the change.
- A licence ended when it became `returned`, `revoked` or `cancelled`, or at its `rights.end` when it expired (record 0015).
- Timestamps never move back, and every change moves forward the one it affects. A transition that moves `updated` sets it to the later of now and one second after `updated` else `issued`, and one that moves `updated.status` sets it to the later of now and one second after its stored value, so a client that compares timestamps sees every change (LSD §3.2 compares `updated.license` with the local copy), also one made within a second of the last one or while the server clock is behind. `rights.end`, where an action sets it to the current time (LSD-3.4-7), and the time the licence ended are now.

### Register

- Allowed in `ready` and `active`, as derived.
- A new device over the cap is refused with 400 `registration`. The cap counts distinct registered devices, so a known device registers at the cap.
- A new device: status `active`, `updated.status` moves, one `register` event with `id` and `name`, one device row.
- A known device: status `active` and `updated.status` moves, with no event and no device row. LSD-3.3-17 requires the timestamp to move and record 0014 writes no event. The observed server changes nothing (OBS-21).
- `updated.license` never moves on a registration.

### Renew

- The checks run in this order:
  1. a purchase: 400 `renew`, as the link is absent (record 0014, OD-47);
  2. a derived status other than `ready` or `active`: 400 `renew`;
  3. a loan whose end is not before its maximum, which is offered no `renew` link (record 0014): 400 `renew`, as for a purchase;
  4. with `end`: 403 `renew/date` when it is not after the current end, which is after now, or when it is less than one hour after the current end and before the maximum; else the new end is the earlier of it and the maximum;
  5. without `end`: the new end is the current end plus the period, capped at the maximum. An addition that leaves the years 0000 to 9999 is capped at the maximum.
- The hour of check 4 is there because every renewal is stored and served as an event, so a client could otherwise grow a licence's Status Document one second at a time. It does not apply to the provider's renewal past the maximum, nor to a renewal without `end`.
- Effects: `rights.end` is the new end, `updated` and `updated.status` move (LSD-3.5-13), the status is unchanged, and one `renew` event holds what the client sent.
- The provider's renewal past the maximum (record 0014) skips check 3 and the cap, refuses an end outside the years 0000 to 9999 with 400 `renew`, and raises the loan's maximum to a new end that is later, so that `potential_rights.end` is never before `rights.end`.

### Return

- A purchase is refused with 400 `return` (record 0014, OD-47) before its status is looked at; a loan follows the table of record 0014.
- Effects: `rights.end` and the time the licence ended are now, and `updated` and `updated.status` move (LSD-3.4-7, LSD-3.4-11). `active` becomes `returned` and `ready` becomes `cancelled` (LSD-3.4-9, LSD-3.4-10), with one `return` event in both cases, holding what the client sent.

### Revoke and cancel

- The effects on the end and the timestamps are those of return, on a purchase too, which then carries an end: in a client that follows LSD §3.2 a revocation takes effect only through a licence with a past end and a later `updated` ([LSD analysis](../specifications/lsd-analysis.md#link-with-the-license-document); OBS-26).
- Revoke of `ready` gives `cancelled` with a `cancel` event, the status reached (LSD §2.7); of `active`, `revoked` with a `revoke` event; of `revoked`, success with no change and no event; of any other status, 409.
- Cancel of `ready` gives `cancelled` with a `cancel` event; of any other status, 409.
- Events of the provider's actions carry no `id` or `name`, as an event carries only what was sent (record 0014).

### Start in the future

An action that sets the end to now leaves `rights.start` as it is, even when that start is later. The licence then opens at no time.

### Interaction values

- They are read from the query string only, where the link templates of LSD §3.3 to §3.5 put them.
- The query is split on `&`, and each piece at its first `=`; a piece without one has an empty value. In a name or value, `+` is read as a space, then `%HH` is decoded strictly (a `%` not followed by two hexadecimal digits refuses the request) and the bytes are read as UTF-8. Names are compared once decoded.
- `id` and `name` are read on every interaction and `end` on renew only; other names are ignored.
- A name that is read, given twice, refuses the request, even when one value is empty.
- An empty value is an absent one (record 0014, OD-54).
- `id` and `name` are not empty, at most 255 characters and hold no control character, U+2028 or U+2029 (record 0014).
- `end` is an RFC 3339 date-time (`T` or `t`; `Z`, `z` or an offset `±HH:MM`) or the same with an offset `±HHMM`, which the Swift toolkit writes. Every space in it is read as `+`, a second of `60` is refused, a fraction is dropped (record 0011) and a year in UTC outside 0000 to 9999 is refused.
- A query over 8 KiB is refused with 414 `about:blank` before it is read (record 0014, OD-70). Any other refusal is 400 with the interaction's type (LSD-3.1-4). A registration without `id` or `name` is 400 `registration` (LSD-3.3-12, LSD-3.3-13).

### Status Document

- The reader-facing URLs come from one base, `{base}`, the public base URL of those routes, a setting. The Status Document is served at `{base}/lsd/{license_id}`, which a licence's `status` link holds.
- Links, in this order, each only when offered (record 0014). The order is the observed server's (OBS-19); LSD sets none.

| `rel` | `href` | `type` | `templated` |
| --- | --- | --- | --- |
| `license` | `{base}/licenses/{license_id}` | License Document | no (LSD-2.5-8, LSD-2.5-9) |
| `register` | `{base}/lsd/{license_id}/register{?id,name}` | Status Document | yes |
| `renew` | `{base}/lsd/{license_id}/renew{?end,id,name}` | Status Document | yes |
| `return` | `{base}/lsd/{license_id}/return{?id,name}` | Status Document | yes |

- The template variables are those of the examples of LSD §3, and Thorium needs the exact type on `renew` and `return` ([LSD analysis](../specifications/lsd-analysis.md#what-these-apps-need-beyond-the-specification)).
- `events` are the licence's stored events, oldest first.
- `message` is one English sentence for each status, kept in one function (record 0014, OD-61).

### Repeated reference

An Issue repeating a `reference` is for the existing licence when the publication id and `user.id` of both are equal, two absent `user.id`s included (record 0015).

## Consequences

- A known device's repeated registration is visible only in `updated.status`.
- A revoked purchase carries an end.
- An operator who extends a loan past its maximum leaves readers nothing to renew.
- A renewal asked when less than a period is left before the maximum gets the rest.
- A registration with a control character in `id` or `name` is refused. The observed server refused no character in the strings of an Issue request (OBS-16); what it does with one at registration was not observed.
- Timestamps are to the second and each change moves them by at least one second, so a licence changed twice within a second, or by a server whose clock is behind, carries a timestamp slightly ahead of that clock.
- After a user is erased the licence has no `user.id`, so an Issue repeating its `reference` gets the licence back when it names no user and is a conflict when it names the old one.
- An `&` that is not percent-encoded ends the value it is in: the rest is read as another piece.

## Sources

All read on 2026-12-26: the documents linked above (this repository, MIT); [Readium LSD 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lsd/latest.md) §2, §3, Revision 5, and [Readium LCP 1.0](https://github.com/readium/lcp-specs/blob/812dd91d6b90087e657a5c94d04e6f16abd8873b/releases/lcp/latest.md) §3.6, Revision 5, lcp-specs `812dd91d6b90087e657a5c94d04e6f16abd8873b`, BSD 3-Clause.

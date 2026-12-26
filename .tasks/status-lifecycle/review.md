# Review: Status lifecycle and storage

Tip reviewed: b9533b8.

## 04-lifecycle-transitions

Verdict: approve with minor suggestions; no path extends a loan past its maximum, revives an ended licence, passes the device cap or moves a timestamp back.

| # | Severity | Finding | Outcome |
|---|---|---|---|
| 04.1 | Nit | `beyond_maximum` is a public bool on the `RenewRequest` that reader routes build (`transition.rs:22-30`): make the provider's renewal past the maximum its own function. | |
| 04.2 | Nit | No transition is tested at the instant `rights.end == now` (`tests/transition.rs`): add a boundary test. | |
| 04.3 | Nit | `debug_redacts` does not check the sample user's id, email and name. | |
| 04.4 | Nit | Unneeded `//` comments at `transition.rs:223, 231`. | |
| 04.5 | Note for 10 | Erasing a user resets the device count of a running loan (record 0023): settle there. | |

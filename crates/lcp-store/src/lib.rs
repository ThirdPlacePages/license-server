//! Storage of LCP publications, licences, their material, devices and events.
//!
//! One [`Store`](store::Store) type works over PostgreSQL and over SQLite, chosen
//! by the URL of its [`StoreOptions`](options::StoreOptions). It runs on `sqlx`
//! and needs a Tokio runtime.
//!
//! The store takes no decision of its own: it loads, locks, calls the pure
//! function of `lcp-license` and writes. Content Keys and licence material are
//! sealed at rest under the [`SealingKeys`](keys::SealingKeys) it is opened
//! with (record 0012), and every change of a licence is one transaction
//! (record 0014).
//!
//! The crate emits no logs, `sqlx`'s statement logging included. Modules are
//! the API; nothing is re-exported at the root. No key, licence id, user value
//! or device value appears in `Debug` output or in an error.

#![deny(clippy::print_stdout, clippy::print_stderr)]
#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]

pub mod admin;
#[allow(
    dead_code,
    reason = "the helpers serve the store modules, each of which uses some"
)]
mod engine;
pub mod error;
pub mod keys;
pub mod license;
pub mod options;
pub mod privacy;
pub mod publication;
pub mod schema;
pub mod store;
pub mod transition;

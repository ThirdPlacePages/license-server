//! Readium LCP licensing: the licence record that storage keeps, issuing a
//! licence, rendering and signing its License Document, and verifying licences
//! from any server. It also holds a licence's lifecycle, the transitions of
//! License Status Document 1.0 and the Status Document.
//!
//! The crate takes no HTTP framework, database or async runtime, does no I/O
//! and emits no logs. The current time is an argument of whatever needs it.
//! Its modules are its API.
//!
//! No key, licence id or personal data appears in `Debug` output or in errors.

#![deny(clippy::print_stdout, clippy::print_stderr)]
#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]

pub mod interaction;
pub mod issue;
pub mod lifecycle;
pub mod record;
pub mod render;
pub mod status_document;
pub mod transition;
pub mod verify;

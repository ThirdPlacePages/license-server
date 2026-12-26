//! Readium LCP publication protection: EPUB and LCP for PDF packages,
//! protected, inspected and decrypted, with checks against hostile input
//! (architecture proposal, Publication processing).
//!
//! The crate is synchronous: it reads `Read + Seek` and writes `Write + Seek`,
//! so it works on files, in the CLI and in the API alike. It takes no HTTP
//! framework, database or async runtime, and it emits no logs. It never
//! extracts an entry to disk and never fetches a URL. Its modules are its API.

#![deny(clippy::print_stdout, clippy::print_stderr)]
#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]

pub mod epub;
pub mod error;
pub mod inspect;
pub mod limits;
pub mod pdf;
pub mod protected;

#[allow(
    dead_code,
    reason = "crate-private layer whose callers land in later sections of the task; the last section removes this"
)]
mod path;
#[allow(
    dead_code,
    reason = "crate-private layer whose callers land in later sections of the task; the last section removes this"
)]
mod pipeline;
#[allow(
    dead_code,
    reason = "crate-private layer whose callers land in later sections of the task; the last section removes this"
)]
mod xml;
#[allow(
    dead_code,
    reason = "crate-private layer whose callers land in later sections of the task; the last section removes this"
)]
mod zip_read;

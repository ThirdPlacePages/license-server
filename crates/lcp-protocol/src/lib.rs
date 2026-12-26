//! Readium LCP License Documents, LSD Status Documents and Problem Details:
//! strict parsing, validation, serialisation and the LCP canonical form.
//!
//! The crate takes no HTTP framework, database or async runtime, and it emits
//! no logs. Its modules are its API.

#![deny(clippy::print_stdout, clippy::print_stderr)]
#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]

pub mod build_error;
pub mod canonical;
pub mod json;
pub mod license;
pub mod link;
pub mod problem;
pub mod status;
pub mod timestamp;
pub mod violation;

mod encoding;
mod extract;
mod text;

//! The use cases of the LCP server, between the libraries and the apps: the
//! HTTP API and the CLI parse their input, call one method here and format the
//! result, and hold no rule of their own.
//!
//! [`config`] reads the configuration file, the `LCP_` environment variables
//! and the key files, and builds the typed [`settings`] (record 0024). Nothing
//! else in the crate reads the configuration or a key file, so an application
//! that embeds the service can build the values itself.
//!
//! The crate emits no logs: what an operator must see is part of the value a
//! call returns. No key, token or secret file content appears in `Debug` output
//! or in an error.

#![deny(clippy::print_stdout, clippy::print_stderr)]
#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]

pub mod auth;
pub mod config;
pub mod error;
pub mod licences;
pub mod lifecycle;
pub mod publications;
pub mod service;
pub mod settings;

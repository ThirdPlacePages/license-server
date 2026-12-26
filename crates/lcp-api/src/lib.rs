//! The LCP server's HTTP API: the reader-facing routes of LCP and LSD and the
//! admin API, each on its own listener (records 0015 and 0026).
//!
//! A thin app: each handler parses the request, calls one method of
//! [`lcp_service`] and formats what it returns; the rules are the service's.
//! A binary registers the encryption profiles it issues and calls
//! [`serve::run`] (record 0009).
//!
//! `docs/crates/lcp-api.md` lists every route and its answers.

#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]

pub mod openapi;
pub mod serve;

mod admin;
mod health;
mod middleware;
mod problem;
mod reader;

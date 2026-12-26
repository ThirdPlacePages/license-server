//! Readium LCP cryptography: the secret key types, random bytes, SHA-256, the
//! AES-256-CBC value format of the basic encryption profile with XML
//! Encryption padding, and AES-256-GCM sealing of data at rest.
//!
//! The crate takes no HTTP framework, database or async runtime, and it emits
//! no logs. Its modules are its API.
//!
//! Secrets (Content Keys, User Keys, licence keys, key-encryption keys) live in
//! types that zeroise on drop and redact `Debug`; they never appear in errors.

#![deny(clippy::print_stdout, clippy::print_stderr)]
#![cfg_attr(test, allow(clippy::string_slice, clippy::unreachable))]

pub mod error;
pub mod hash;
pub mod random;
pub mod seal;
pub mod secret;
pub mod value;

mod padding;

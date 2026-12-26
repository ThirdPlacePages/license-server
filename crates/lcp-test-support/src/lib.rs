//! Test helpers for the LCP workspace: throwaway certificate chains and
//! publications built in code.
//!
//! A `dev-dependency` of tests only, never a dependency of production code.
//! Keys and certificates are generated at test time and are never written to
//! the repository (decision record 0016). Nothing here is read from disk.
//! With the `postgres` feature, [`postgres`] also starts a throwaway database
//! server in a container, which needs Docker.
//!
//! A fixture that cannot be built panics, which fails the test that asked for
//! it.
#![allow(
    clippy::expect_used,
    reason = "a fixture that cannot be built is a failed test"
)]

pub mod certs;
pub mod epub;
pub mod pdf;
pub mod png;
#[cfg(feature = "postgres")]
pub mod postgres;
pub mod raw_zip;

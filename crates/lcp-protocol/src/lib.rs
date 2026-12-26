//! Readium LCP License Documents, LSD Status Documents and Problem Details:
//! strict parsing, validation, serialisation and the LCP canonical form.
//!
//! The crate takes no HTTP framework, database or async runtime, and it emits
//! no logs. Its modules are its API.

#![deny(clippy::print_stdout, clippy::print_stderr)]

pub mod canonical;
pub mod json;
pub mod link;
pub mod violation;

#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the Status Document reader of the next section"
    )
)]
mod encoding;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the Status Document reader of the next section"
    )
)]
mod extract;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the Status Document reader of the next section"
    )
)]
mod text;
#[cfg_attr(
    not(test),
    expect(
        dead_code,
        reason = "used by the Status Document reader of the next section"
    )
)]
mod timestamp;

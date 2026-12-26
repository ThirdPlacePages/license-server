//! EPUB publications.

#[allow(
    dead_code,
    reason = "used by protect, decrypt and inspect; the last section of the task removes this"
)]
mod classify;
mod encryption_xml;
#[allow(
    dead_code,
    reason = "used by protect, decrypt and inspect; the last section of the task removes this"
)]
mod media;
mod protect;
#[allow(
    dead_code,
    reason = "used by protect, decrypt and inspect; the last section of the task removes this"
)]
mod structure;

pub use protect::protect;

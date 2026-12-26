//! EPUB publications.

#[allow(
    dead_code,
    reason = "used by protect, decrypt and inspect; the last section of the task removes this"
)]
mod classify;
mod decrypt;
mod encryption_xml;
mod inspect;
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

pub use decrypt::{DecryptedEpub, decrypt};
pub use inspect::{
    EncryptedResource, EntryInspection, EntryState, EpubInspection, ZipMethod, inspect,
};
pub use protect::protect;

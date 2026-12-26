//! EPUB publications.

mod classify;
mod decrypt;
mod encryption_xml;
mod inspect;
mod media;
mod protect;
mod structure;

pub use decrypt::{DecryptedEpub, decrypt};
pub use inspect::{
    EncryptedResource, EntryInspection, EntryState, EpubInspection, ZipMethod, inspect,
};
pub use protect::protect;

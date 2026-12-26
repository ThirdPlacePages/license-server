//! The key-encryption keys the store seals with (record 0012, Keys at rest).
//!
//! New values are sealed under the current key; a value sealed under a
//! retired key still opens with it, until it is re-sealed.

use std::fmt;

use lcp_crypto::error::CryptoError;
use lcp_crypto::seal::{KeyEncryptionKey, KeyId, SealedValue};
use zeroize::Zeroizing;

use crate::error::StoreError;

/// The current key-encryption key and the retired ones.
///
/// `Debug` shows the key IDs only.
pub struct SealingKeys {
    current: KeyEncryptionKey,
    retired: Vec<KeyEncryptionKey>,
}

impl SealingKeys {
    /// The keys: `current` seals, every key opens what it sealed.
    ///
    /// # Errors
    ///
    /// [`StoreError::DuplicateKeyId`] when two keys share an ID.
    pub fn new(
        current: KeyEncryptionKey,
        retired: Vec<KeyEncryptionKey>,
    ) -> Result<Self, StoreError> {
        let mut ids: Vec<&KeyId> = Vec::with_capacity(retired.len() + 1);
        for key in std::iter::once(&current).chain(&retired) {
            if ids.contains(&key.id()) {
                return Err(StoreError::DuplicateKeyId);
            }
            ids.push(key.id());
        }
        Ok(Self { current, retired })
    }

    /// The ID of the key new values are sealed under.
    pub fn current_id(&self) -> &KeyId {
        self.current.id()
    }

    /// The IDs of every key, the current one first.
    pub fn ids(&self) -> impl Iterator<Item = &KeyId> {
        std::iter::once(&self.current)
            .chain(&self.retired)
            .map(KeyEncryptionKey::id)
    }

    #[allow(dead_code, reason = "sealing is used by the store modules")]
    pub(crate) fn seal(
        &self,
        plaintext: &[u8],
        associated_data: &[u8],
    ) -> Result<SealedValue, StoreError> {
        Ok(self.current.seal(plaintext, associated_data)?)
    }

    #[allow(dead_code, reason = "opening is used by the store modules")]
    pub(crate) fn open(
        &self,
        sealed: &SealedValue,
        associated_data: &[u8],
    ) -> Result<Zeroizing<Vec<u8>>, StoreError> {
        let key = std::iter::once(&self.current)
            .chain(&self.retired)
            .find(|key| key.id() == &sealed.key_id)
            .ok_or(StoreError::UnknownKeyId)?;
        key.open(sealed, associated_data).map_err(|e| match e {
            CryptoError::Open => StoreError::SealedValueDoesNotOpen,
            other => StoreError::Crypto(other),
        })
    }
}

impl fmt::Debug for SealingKeys {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SealingKeys")
            .field("current", &self.current.id().as_str())
            .field(
                "retired",
                &self
                    .retired
                    .iter()
                    .map(|k| k.id().as_str())
                    .collect::<Vec<_>>(),
            )
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn kek(id: &str, byte: u8) -> KeyEncryptionKey {
        KeyEncryptionKey::new(KeyId::new(id).unwrap(), [byte; 32]).unwrap()
    }

    #[test]
    fn seals_under_the_current_key_and_opens_under_a_retired_one() {
        let old = SealingKeys::new(kek("old", 1), vec![]).unwrap();
        let sealed = old.seal(b"secret", b"row").unwrap();
        assert_eq!(sealed.key_id.as_str(), "old");

        let rotated = SealingKeys::new(kek("new", 2), vec![kek("old", 1)]).unwrap();
        assert_eq!(rotated.current_id().as_str(), "new");
        assert_eq!(
            rotated.ids().map(KeyId::as_str).collect::<Vec<_>>(),
            ["new", "old"]
        );
        assert_eq!(rotated.open(&sealed, b"row").unwrap().as_slice(), b"secret");
        assert_eq!(rotated.seal(b"x", b"row").unwrap().key_id.as_str(), "new");

        assert!(matches!(
            rotated.open(&sealed, b"other row"),
            Err(StoreError::SealedValueDoesNotOpen)
        ));
        let unknown = SealingKeys::new(kek("new", 2), vec![]).unwrap();
        assert!(matches!(
            unknown.open(&sealed, b"row"),
            Err(StoreError::UnknownKeyId)
        ));
    }

    #[test]
    fn duplicate_ids_are_refused() {
        assert!(matches!(
            SealingKeys::new(kek("a", 1), vec![kek("b", 2), kek("a", 3)]),
            Err(StoreError::DuplicateKeyId)
        ));
        assert!(matches!(
            SealingKeys::new(kek("a", 1), vec![kek("b", 2), kek("b", 3)]),
            Err(StoreError::DuplicateKeyId)
        ));
    }
}

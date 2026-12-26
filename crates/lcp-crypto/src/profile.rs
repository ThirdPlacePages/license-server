//! Encryption profiles (LCP §6.2, §6.3) and the registry of the profiles a
//! server can issue.
//!
//! A profile names one algorithm for each of four targets, resources, the
//! Content Key, the User Key and the signature, and is identified by a URI
//! (LCP-6.2-1, LCP-6.2-3). Only the basic profile is in this repository
//! (record 0009). A profile kept outside it implements
//! [`UserKeyDerivation`]: per the Profile Upgrade note (NOTE-PU-2), a new
//! profile may change how the key of a licence's values comes from the User
//! Key, while publications and Content Keys stay the same.

use crate::secret::{LicenseKey, UserKey};

/// The URI of the basic encryption profile (LCP-6.3-1).
pub const BASIC_PROFILE_URI: &str = "http://readium.org/lcp/basic-profile";
/// AES-256-CBC, the algorithm of resources and of the Content Key in the
/// basic profile (LCP-6.3-2, LCP-6.3-3).
pub const AES256_CBC_URI: &str = "http://www.w3.org/2001/04/xmlenc#aes256-cbc";
/// SHA-256, the User Key algorithm of the basic profile (LCP-6.3-4).
pub const SHA256_URI: &str = "http://www.w3.org/2001/04/xmlenc#sha256";
/// RSA with SHA-256, the signature algorithm of the basic profile
/// (LCP-6.3-5).
pub const RSA_SHA256_URI: &str = "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256";

/// What an encryption profile is: its URI, the algorithm URI of each of its
/// four targets, and whether legacy readers support it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileSpec {
    /// The profile URI, written in a licence's `encryption/profile`.
    pub uri: &'static str,
    /// The algorithm that encrypts publication resources.
    pub resource_algorithm: &'static str,
    /// The algorithm that encrypts the Content Key and the other values of a
    /// licence.
    pub content_key_algorithm: &'static str,
    /// The algorithm that makes the User Key from the passphrase.
    pub user_key_algorithm: &'static str,
    /// The algorithm of the licence signature.
    pub signature_algorithm: &'static str,
    /// Whether existing LCP readers support the profile.
    pub legacy: bool,
    /// Whether the profile is experimental: never issued to a legacy reader
    /// and disabled by default.
    pub experimental: bool,
}

impl ProfileSpec {
    /// The basic encryption profile (LCP §6.3, LCP-6.3-1 to LCP-6.3-5):
    /// legacy, not experimental.
    pub const BASIC: ProfileSpec = ProfileSpec {
        uri: BASIC_PROFILE_URI,
        resource_algorithm: AES256_CBC_URI,
        content_key_algorithm: AES256_CBC_URI,
        user_key_algorithm: SHA256_URI,
        signature_algorithm: RSA_SHA256_URI,
        legacy: true,
        experimental: false,
    };
}

/// A profile's routine from the User Key to the key of a licence's values.
///
/// A profile kept outside this repository implements it (record 0009): `spec`
/// describes the profile, and `derive` turns the User Key into the
/// [`LicenseKey`] that encrypts the licence's `content_key`, `key_check` and
/// user fields. The resource and content key algorithms stay AES-256-CBC, so
/// the profile reuses the publications and Content Keys of the basic profile.
pub trait UserKeyDerivation: Send + Sync {
    /// The profile this routine belongs to.
    fn spec(&self) -> &ProfileSpec;

    /// The key of a licence's values for this User Key.
    ///
    /// # Errors
    ///
    /// [`ProfileError::Derivation`] if the routine fails.
    fn derive(&self, user_key: &UserKey) -> Result<LicenseKey, ProfileError>;
}

/// The basic encryption profile: the key of a licence's values is the User
/// Key itself, the SHA-256 of the passphrase (LCP-4.2-3).
#[derive(Debug, Default, Clone, Copy)]
pub struct BasicProfile;

impl UserKeyDerivation for BasicProfile {
    fn spec(&self) -> &ProfileSpec {
        &ProfileSpec::BASIC
    }

    fn derive(&self, user_key: &UserKey) -> Result<LicenseKey, ProfileError> {
        LicenseKey::from_slice(user_key.expose_secret()).map_err(|_| ProfileError::Derivation {
            reason: "the user key is not 32 bytes",
        })
    }
}

/// A profile that could not be registered or used.
///
/// The URIs it names are those of profiles the server was built or
/// configured with, not outside input.
#[derive(Debug, thiserror::Error)]
#[non_exhaustive]
pub enum ProfileError {
    /// A profile with this URI is already registered.
    #[error("the profile {uri} is already registered")]
    Duplicate {
        /// The profile URI.
        uri: &'static str,
    },
    /// A profile was marked both legacy and experimental: an experimental
    /// profile is never issued to a legacy reader.
    #[error("the profile {uri} is marked both legacy and experimental")]
    LegacyAndExperimental {
        /// The profile URI.
        uri: &'static str,
    },
    /// A profile names an algorithm this crate does not implement.
    #[error("the profile {uri} names an unsupported {target} algorithm")]
    UnsupportedAlgorithm {
        /// The profile URI.
        uri: &'static str,
        /// The target of the algorithm: `resource`, `content key` or
        /// `signature`.
        target: &'static str,
    },
    /// A profile's routine from the User Key failed.
    #[error("the user key derivation failed: {reason}")]
    Derivation {
        /// Why, with no key material.
        reason: &'static str,
    },
}

/// The profiles a server can issue, each found by its URI.
///
/// It starts empty. Which profile is the default, and whether a test profile
/// may be issued, belong to the service.
#[derive(Default)]
pub struct Profiles(Vec<Registered>);

struct Registered {
    spec: ProfileSpec,
    derivation: Box<dyn UserKeyDerivation>,
}

impl Profiles {
    /// A registry with no profile.
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds `profile`.
    ///
    /// # Errors
    ///
    /// [`ProfileError::Duplicate`] if its URI is already registered,
    /// [`ProfileError::LegacyAndExperimental`] if it is marked both, and
    /// [`ProfileError::UnsupportedAlgorithm`] unless its resource and content
    /// key algorithms are [`AES256_CBC_URI`] and its signature algorithm
    /// [`RSA_SHA256_URI`], the only ones implemented.
    pub fn register(&mut self, profile: Box<dyn UserKeyDerivation>) -> Result<(), ProfileError> {
        let spec = profile.spec().clone();
        let uri = spec.uri;
        if self.get(uri).is_some() {
            return Err(ProfileError::Duplicate { uri });
        }
        if spec.legacy && spec.experimental {
            return Err(ProfileError::LegacyAndExperimental { uri });
        }
        for (target, algorithm, supported) in [
            ("resource", spec.resource_algorithm, AES256_CBC_URI),
            ("content key", spec.content_key_algorithm, AES256_CBC_URI),
            ("signature", spec.signature_algorithm, RSA_SHA256_URI),
        ] {
            if algorithm != supported {
                return Err(ProfileError::UnsupportedAlgorithm { uri, target });
            }
        }
        self.0.push(Registered {
            spec,
            derivation: profile,
        });
        Ok(())
    }

    /// The profile with this URI, compared exactly.
    pub fn get(&self, uri: &str) -> Option<&dyn UserKeyDerivation> {
        self.0
            .iter()
            .find(|registered| registered.spec.uri == uri)
            .map(|registered| registered.derivation.as_ref())
    }

    /// The URIs of the registered profiles, in the order they were added.
    pub fn uris(&self) -> impl Iterator<Item = &'static str> + '_ {
        self.0.iter().map(|registered| registered.spec.uri)
    }

    /// The number of registered profiles.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    /// Whether no profile is registered.
    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}

impl std::fmt::Debug for Profiles {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Profiles")
            .field(&self.uris().collect::<Vec<_>>())
            .finish()
    }
}

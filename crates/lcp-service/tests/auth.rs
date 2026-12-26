//! Tests of the admin tokens (record 0015, Admin access).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use lcp_service::auth::{AdminTokens, AuthError, new_token};
use sha2::{Digest, Sha256};

/// SHA-256 of `abc` (FIPS 180-2, appendix B.1).
const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
/// SHA-256 of the empty string.
const EMPTY: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

fn tokens(hashes: &[&str]) -> Result<AdminTokens, AuthError> {
    let hashes: Vec<String> = hashes.iter().map(|hash| (*hash).to_owned()).collect();
    AdminTokens::from_hex_hashes(&hashes)
}

fn hash_of(token: &str) -> String {
    hex::encode(Sha256::digest(token.as_bytes()))
}

#[test]
fn verifies_each_configured_token_only() {
    let second = hash_of("second-token");
    let admin = tokens(&[ABC, &second]).unwrap();
    assert_eq!(admin.len(), 2);
    assert!(!admin.is_empty());
    assert!(admin.verify("abc"));
    assert!(admin.verify("second-token"));
    assert!(!admin.verify("third-token"));
    assert!(!admin.verify("abc "));
    assert!(!admin.verify("ab"));
    assert!(!admin.verify(""));
    assert!(!admin.verify(&"a".repeat(1 << 20)));
    assert!(!admin.verify(ABC));
    assert!(!admin.verify(&second));
}

#[test]
fn hashes_may_be_upper_case() {
    assert!(tokens(&[&ABC.to_uppercase()]).unwrap().verify("abc"));
}

#[test]
fn an_empty_token_is_never_accepted() {
    assert!(!tokens(&[EMPTY]).unwrap().verify(""));
}

#[test]
fn refuses_an_empty_list_and_bad_hashes() {
    assert_eq!(tokens(&[]).unwrap_err(), AuthError::NoToken);
    let long = format!("{ABC}00");
    let odd = format!("{ABC}0");
    let not_hex = ABC.replace('a', "g");
    let spaced = format!(" {ABC}");
    for bad in [
        "",
        &ABC[..62],
        &ABC[..63],
        &long,
        &odd,
        &not_hex,
        &spaced,
        "é",
    ] {
        assert_eq!(
            tokens(&[ABC, bad]).unwrap_err(),
            AuthError::InvalidHash { index: 1 },
            "{}",
            bad.len()
        );
    }
}

#[test]
fn new_token_is_random_hex_that_its_hash_accepts() {
    let first = new_token().unwrap();
    let second = new_token().unwrap();
    assert_ne!(*first.token, *second.token);
    assert_eq!(first.token.len(), 64);
    assert!(
        first
            .token
            .bytes()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
    );
    assert_eq!(first.sha256_hex, hash_of(&first.token));
    let admin = tokens(&[&first.sha256_hex]).unwrap();
    assert!(admin.verify(&first.token));
    assert!(!admin.verify(&second.token));
}

#[test]
fn debug_shows_no_token_or_hash() {
    let new = new_token().unwrap();
    let debug = format!("{new:?}");
    assert!(!debug.contains(new.token.as_str()));
    assert!(!debug.contains(&new.sha256_hex));
    let admin = tokens(&[&new.sha256_hex, ABC]).unwrap();
    assert_eq!(format!("{admin:?}"), "AdminTokens { tokens: 2 }");
}

//! RSA signatures against OpenSSL, both ways: the material
//! `.agents/scripts/interop-lcpencrypt.sh` exchanges with it in the directory
//! `LCP_INTEROP_DIR` names.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::fs;
use std::path::PathBuf;

use lcp_crypto::signing::{SigningCredential, certificate_der, verify_signature};
use lcp_test_support::certs;
use time::OffsetDateTime;

const MESSAGE: &[u8] = b"lcp interop message\n";

fn exchange(name: &str) -> PathBuf {
    let directory =
        std::env::var_os("LCP_INTEROP_DIR").expect("LCP_INTEROP_DIR names the work directory");
    PathBuf::from(directory).join("rsa").join(name)
}

#[test]
#[ignore = "run by .agents/scripts/interop-lcpencrypt.sh"]
fn write_signature() {
    let chain = certs::chain();
    let credential = SigningCredential::from_pem_or_der(
        chain.provider.certificate_pem.as_bytes(),
        chain.provider.private_key_pkcs8_pem.as_bytes(),
        OffsetDateTime::now_utc(),
    )
    .unwrap();
    let ours = exchange("ours");
    fs::create_dir_all(&ours).unwrap();
    fs::write(ours.join("root.pem"), &chain.root.certificate_pem).unwrap();
    fs::write(ours.join("provider.pem"), &chain.provider.certificate_pem).unwrap();
    fs::write(ours.join("message.bin"), MESSAGE).unwrap();
    fs::write(
        ours.join("signature.bin"),
        credential.sign(MESSAGE).unwrap(),
    )
    .unwrap();
}

#[test]
#[ignore = "run by .agents/scripts/interop-lcpencrypt.sh"]
fn verify_openssl_material() {
    let read = |name: &str| fs::read(exchange("openssl").join(name)).unwrap();
    let certificate = read("cert.pem");
    let message = read("message.bin");
    let signature = read("signature.bin");
    assert_eq!(message, MESSAGE);

    let der = certificate_der(&certificate).unwrap();
    verify_signature(&der, &message, &signature).unwrap();

    for key in ["key-pkcs8.pem", "key-pkcs1.pem"] {
        let credential =
            SigningCredential::from_pem_or_der(&certificate, &read(key), OffsetDateTime::now_utc())
                .unwrap();
        assert_eq!(credential.sign(&message).unwrap(), signature);
    }
}

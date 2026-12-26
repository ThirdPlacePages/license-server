//! Certificate checks: validity, path to the roots given, revocation against the
//! CRLs given, the inputs refused, and parsers fed hostile bytes.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use lcp_crypto::pki::{
    CertificateCheck, PathError, PkiError, RevocationStatus, Validity, certificate_validity,
};
use lcp_test_support::certs::{
    self, ChainOptions, CrlOptions, ExtendedChain, ExtendedChainOptions, TestCertificate,
};
use proptest::prelude::*;
use time::{Duration, OffsetDateTime};

const LCP_EXAMPLE_CERT_B64: &str = include_str!("fixtures/readium/lcp-3.8-example-certificate.b64");

const JAN_2030: i64 = 1_893_456_000;
const JAN_2031: i64 = 1_924_992_000;
const JUN_2030: i64 = 1_906_502_400;

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn at(seconds: i64) -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(seconds).unwrap()
}

fn whole_second(time: OffsetDateTime) -> OffsetDateTime {
    at(time.unix_timestamp())
}

fn check(roots: &[&[u8]], intermediates: &[&[u8]], crls: &[&[u8]]) -> CertificateCheck {
    CertificateCheck::new(roots, intermediates, crls).unwrap()
}

fn intermediate_chain() -> ExtendedChain {
    certs::extended_chain(&ExtendedChainOptions {
        intermediate: true,
        ..ExtendedChainOptions::default()
    })
}

fn empty_crl(issuer: &TestCertificate) -> Vec<u8> {
    certs::crl(issuer, &[], &CrlOptions::default())
}

#[test]
fn path_to_the_root() {
    let chain = certs::shared_chain();
    let provider = &chain.provider.certificate_der;

    let der = check(&[&chain.root.certificate_der], &[], &[]);
    assert_eq!(der.verify_path(provider, now()), Ok(()));
    let pem = check(&[chain.root.certificate_pem.as_bytes()], &[], &[]);
    assert_eq!(pem.verify_path(provider, now()), Ok(()));

    let extended = certs::extended_chain(&ExtendedChainOptions {
        intermediate: true,
        server_auth: true,
        ..ExtendedChainOptions::default()
    });
    let intermediate = extended.intermediate.as_ref().unwrap();
    let with = check(
        &[&extended.root.certificate_der],
        &[&intermediate.certificate_der],
        &[],
    );
    assert_eq!(
        with.verify_path(&extended.provider.certificate_der, now()),
        Ok(())
    );
    let without = check(&[&extended.root.certificate_der], &[], &[]);
    assert_eq!(
        without.verify_path(&extended.provider.certificate_der, now()),
        Err(PathError::UnknownIssuer)
    );
}

#[test]
fn path_refusals() {
    let chain = certs::shared_chain();
    let other = certs::chain();

    let other_root = check(&[&other.root.certificate_der], &[], &[]);
    assert_eq!(
        other_root.verify_path(&chain.provider.certificate_der, now()),
        Err(PathError::BadSignature)
    );

    let ec_root = certs::ec_certificate_der();
    let unrelated = check(&[&ec_root], &[], &[]);
    assert_eq!(
        unrelated.verify_path(&chain.provider.certificate_der, now()),
        Err(PathError::UnknownIssuer)
    );

    let own_root = check(&[&chain.root.certificate_der], &[], &[]);
    assert_eq!(
        own_root.verify_path(&chain.root.certificate_der, now()),
        Err(PathError::CaAsEndEntity)
    );

    let example = STANDARD.decode(LCP_EXAMPLE_CERT_B64.trim()).unwrap();
    assert_eq!(
        own_root.verify_path(&example, now()),
        Err(PathError::NotVersion3)
    );

    assert_eq!(
        own_root.verify_path(b"not a certificate", now()),
        Err(PathError::Unreadable)
    );

    assert_eq!(
        own_root.verify_path(&chain.provider.certificate_der, at(-1)),
        Err(PathError::TimeOutOfRange)
    );
}

#[test]
fn path_at_chosen_times() {
    let chain = certs::chain_with(&ChainOptions {
        provider_not_before: at(JAN_2030),
        provider_not_after: at(JAN_2031),
    });
    let provider = &chain.provider.certificate_der;
    let check = check(&[&chain.root.certificate_der], &[], &[]);

    assert_eq!(check.verify_path(provider, at(JUN_2030)), Ok(()));
    assert_eq!(
        check.verify_path(provider, at(JAN_2030 - 1)),
        Err(PathError::NotYetValid)
    );
    assert_eq!(
        check.verify_path(provider, at(JAN_2031 + 1)),
        Err(PathError::Expired)
    );
    assert_eq!(check.verify_path(provider, at(JAN_2030)), Ok(()));
    assert_eq!(check.verify_path(provider, at(JAN_2031)), Ok(()));
}

#[test]
fn validity() {
    let chain = certs::chain_with(&ChainOptions {
        provider_not_before: at(JAN_2030),
        provider_not_after: at(JAN_2031),
    });
    let validity = certificate_validity(&chain.provider.certificate_der).unwrap();
    assert_eq!(
        validity,
        Validity {
            not_before: at(JAN_2030),
            not_after: at(JAN_2031),
        }
    );

    assert!(validity.contains(at(JAN_2030)));
    assert!(validity.contains(at(JUN_2030)));
    assert!(validity.contains(at(JAN_2031)));
    assert!(!validity.contains(at(JAN_2030 - 1)));
    assert!(!validity.contains(at(JAN_2031 + 1)));

    assert_eq!(validity.clamp(at(JAN_2030 - 86_400)), at(JAN_2030));
    assert_eq!(validity.clamp(at(JUN_2030)), at(JUN_2030));
    assert_eq!(validity.clamp(at(JAN_2031 + 86_400)), at(JAN_2031));

    let backwards = Validity {
        not_before: at(JAN_2031),
        not_after: at(JAN_2030),
    };
    for time in [JAN_2030 - 1, JAN_2030, JUN_2030, JAN_2031, JAN_2031 + 1] {
        assert!(!backwards.contains(at(time)));
        assert_eq!(backwards.clamp(at(time)), at(JAN_2030));
    }

    assert_eq!(
        certificate_validity(b"not a certificate"),
        Err(PkiError::CertificateUnreadable)
    );

    let inverted = certs::chain_with(&ChainOptions {
        provider_not_before: at(JAN_2031),
        provider_not_after: at(JAN_2030),
    });
    assert_eq!(
        certificate_validity(&inverted.provider.certificate_der),
        Err(PkiError::InvertedValidity)
    );
    let check = check(&[&inverted.root.certificate_der], &[], &[]);
    assert!(
        check
            .verify_path(&inverted.provider.certificate_der, at(JUN_2030))
            .is_err()
    );
}

#[test]
fn revocation() {
    let chain = certs::chain();
    let root = &chain.root;
    let provider = &chain.provider.certificate_der;
    let time = now();

    let revoked = certs::crl(root, &[&chain.provider], &CrlOptions::default());
    assert_eq!(
        check(&[&root.certificate_der], &[], &[&revoked]).check_revocation(provider, time, time),
        Ok(RevocationStatus::Revoked)
    );

    let empty = empty_crl(root);
    assert_eq!(
        check(&[&root.certificate_der], &[], &[&empty]).check_revocation(provider, time, time),
        Ok(RevocationStatus::NotRevoked)
    );

    let checked_at = whole_second(time);
    let stale = CrlOptions {
        this_update: checked_at - Duration::days(2),
        next_update: checked_at - Duration::days(1),
    };
    let stale_empty = certs::crl(root, &[], &stale);
    assert_eq!(
        check(&[&root.certificate_der], &[], &[&stale_empty])
            .check_revocation(provider, checked_at, checked_at),
        Ok(RevocationStatus::ListExpired)
    );
    let due_now = certs::crl(
        root,
        &[],
        &CrlOptions {
            this_update: checked_at - Duration::days(1),
            next_update: checked_at,
        },
    );
    assert_eq!(
        check(&[&root.certificate_der], &[], &[&due_now])
            .check_revocation(provider, checked_at, checked_at),
        Ok(RevocationStatus::ListExpired)
    );
    let stale_revoked = certs::crl(root, &[&chain.provider], &stale);
    assert_eq!(
        check(&[&root.certificate_der], &[], &[&stale_revoked])
            .check_revocation(provider, checked_at, checked_at),
        Ok(RevocationStatus::Revoked)
    );

    let other = certs::chain();
    let forged = empty_crl(&other.root);
    assert_eq!(
        check(&[&root.certificate_der], &[], &[&forged]).check_revocation(provider, time, time),
        Ok(RevocationStatus::ListUnusable)
    );

    let unrelated = intermediate_chain();
    let unrelated_list = empty_crl(unrelated.intermediate.as_ref().unwrap());
    assert_eq!(
        check(&[&root.certificate_der], &[], &[&unrelated_list])
            .check_revocation(provider, time, time),
        Ok(RevocationStatus::NotCovered)
    );

    assert_eq!(
        check(&[&root.certificate_der], &[], &[]).check_revocation(provider, time, time),
        Ok(RevocationStatus::NotCovered)
    );

    assert_eq!(
        check(&[&other.root.certificate_der], &[], &[&empty])
            .check_revocation(provider, time, time),
        Err(PathError::BadSignature)
    );
    assert_eq!(
        check(&[&other.root.certificate_der], &[], &[]).check_revocation(provider, time, time),
        Err(PathError::BadSignature)
    );
}

#[test]
fn revocation_at_two_times() {
    let time = whole_second(now());
    let signed = time - Duration::days(20);
    let chain = certs::chain_with(&ChainOptions {
        provider_not_before: signed - Duration::days(10),
        provider_not_after: signed + Duration::days(10),
    });
    let root = &chain.root;
    let provider = &chain.provider.certificate_der;
    let against = |list: &[u8]| check(&[&root.certificate_der], &[], &[list]);

    let fresh = against(&empty_crl(root));
    assert_eq!(
        fresh.check_revocation(provider, signed, time),
        Ok(RevocationStatus::NotRevoked)
    );
    assert_eq!(
        fresh.check_revocation(provider, time, time),
        Err(PathError::Expired)
    );

    let since_signing = CrlOptions {
        this_update: signed - Duration::days(1),
        next_update: signed + Duration::days(1),
    };
    let stale = against(&certs::crl(root, &[], &since_signing));
    assert_eq!(
        stale.check_revocation(provider, signed, signed),
        Ok(RevocationStatus::NotRevoked)
    );
    assert_eq!(
        stale.check_revocation(provider, signed, time),
        Ok(RevocationStatus::ListExpired)
    );
    let stale_revoked = against(&certs::crl(root, &[&chain.provider], &since_signing));
    assert_eq!(
        stale_revoked.check_revocation(provider, signed, time),
        Ok(RevocationStatus::Revoked)
    );
}

#[test]
fn revocation_through_an_intermediate() {
    let chain = intermediate_chain();
    let root = &chain.root;
    let intermediate = chain.intermediate.as_ref().unwrap();
    let provider = &chain.provider.certificate_der;
    let time = now();
    let roots: &[&[u8]] = &[&root.certificate_der];
    let intermediates: &[&[u8]] = &[&intermediate.certificate_der];

    let root_revokes_intermediate = certs::crl(root, &[intermediate], &CrlOptions::default());
    let intermediate_empty = empty_crl(intermediate);
    assert_eq!(
        check(
            roots,
            intermediates,
            &[&root_revokes_intermediate, &intermediate_empty]
        )
        .check_revocation(provider, time, time),
        Ok(RevocationStatus::IssuerRevoked)
    );

    assert_eq!(
        check(roots, intermediates, &[&intermediate_empty]).check_revocation(provider, time, time),
        Ok(RevocationStatus::NotRevoked)
    );

    let intermediate_revokes_provider =
        certs::crl(intermediate, &[&chain.provider], &CrlOptions::default());
    assert_eq!(
        check(roots, intermediates, &[&intermediate_revokes_provider])
            .check_revocation(provider, time, time),
        Ok(RevocationStatus::Revoked)
    );

    assert_eq!(
        check(roots, intermediates, &[&root_revokes_intermediate])
            .check_revocation(provider, time, time),
        Ok(RevocationStatus::NotCovered)
    );

    let forged_root_list = empty_crl(&certs::chain().root);
    assert_eq!(
        check(
            roots,
            intermediates,
            &[&forged_root_list, &intermediate_empty]
        )
        .check_revocation(provider, time, time),
        Ok(RevocationStatus::ListUnusable)
    );
}

#[test]
fn revocation_list_of_an_issuer_that_may_not_sign_lists() {
    let chain = certs::extended_chain(&ExtendedChainOptions {
        intermediate: true,
        intermediate_without_crl_sign: true,
        ..ExtendedChainOptions::default()
    });
    let intermediate = chain.intermediate.as_ref().unwrap();
    let provider = &chain.provider.certificate_der;
    let time = now();
    let list = empty_crl(intermediate);
    let check = check(
        &[&chain.root.certificate_der],
        &[&intermediate.certificate_der],
        &[&list],
    );

    assert_eq!(check.verify_path(provider, time), Ok(()));
    assert_eq!(
        check.check_revocation(provider, time, time),
        Ok(RevocationStatus::ListUnusable)
    );
}

#[test]
fn inputs() {
    let chain = certs::shared_chain();
    let root = chain.root.certificate_der.as_slice();
    let garbage: &[u8] = b"garbage";

    assert_eq!(
        CertificateCheck::new(&[], &[], &[]).unwrap_err(),
        PkiError::NoRoot
    );
    assert_eq!(
        CertificateCheck::new(&[root, garbage], &[], &[]).unwrap_err(),
        PkiError::RootUnreadable { index: 1 }
    );
    assert_eq!(
        CertificateCheck::new(&[root], &[root, garbage], &[]).unwrap_err(),
        PkiError::IntermediateUnreadable { index: 1 }
    );
    let empty = empty_crl(&chain.root);
    assert_eq!(
        CertificateCheck::new(&[root], &[], &[&empty, garbage]).unwrap_err(),
        PkiError::CrlUnreadable { index: 1 }
    );

    let checked_at = whole_second(now());
    let stale_empty = certs::crl(
        &chain.root,
        &[],
        &CrlOptions {
            this_update: checked_at - Duration::days(2),
            next_update: checked_at - Duration::days(1),
        },
    );
    let fresh_revoked = certs::crl(&chain.root, &[&chain.provider], &CrlOptions::default());
    assert_eq!(
        CertificateCheck::new(&[root], &[], &[&stale_empty, &fresh_revoked]).unwrap_err(),
        PkiError::DuplicateCrlIssuer { index: 1 }
    );

    let pem = x509_pem("X509 CRL", &empty);
    let from_pem = check(&[root], &[], &[pem.as_bytes()]);
    let from_der = check(&[root], &[], &[&empty]);
    assert!(from_pem.has_crls());
    assert!(from_der.has_crls());
    assert!(!check(&[root], &[], &[]).has_crls());
    assert_eq!(
        from_pem.check_revocation(&chain.provider.certificate_der, now(), now()),
        Ok(RevocationStatus::NotRevoked)
    );
    let mislabelled = x509_pem("CERTIFICATE", &empty);
    assert_eq!(
        CertificateCheck::new(&[root], &[], &[mislabelled.as_bytes()]).unwrap_err(),
        PkiError::CrlUnreadable { index: 0 }
    );

    let debug = format!("{from_der:?}");
    assert!(!debug.contains(&hex::encode(&root[..16])));
    assert!(!debug.contains(&hex::encode_upper(&root[..16])));
    assert!(!debug.contains(&format!("{:?}", &root[..16])));
    assert!(debug.contains("roots: 1"));
    let error = PkiError::CrlUnreadable { index: 3 };
    assert_eq!(format!("{error:?}"), "CrlUnreadable { index: 3 }");
}

fn x509_pem(label: &str, der: &[u8]) -> String {
    let body = STANDARD.encode(der);
    let lines: Vec<&str> = body
        .as_bytes()
        .chunks(64)
        .map(|chunk| std::str::from_utf8(chunk).unwrap())
        .collect();
    format!(
        "-----BEGIN {label}-----\n{}\n-----END {label}-----\n",
        lines.join("\n")
    )
}

fn hostile_pem(label: &str, bytes: &[u8], cut: usize) -> [Vec<u8>; 4] {
    let begin = format!("-----BEGIN {label}-----\n").into_bytes();
    let end = format!("\n-----END {label}-----\n").into_bytes();
    let encoded = x509_pem(label, bytes).into_bytes();
    let truncated = encoded[..cut % encoded.len()].to_vec();
    [
        [&begin[..], bytes, &end[..]].concat(),
        [&begin[..], bytes].concat(),
        truncated,
        encoded,
    ]
}

fn overwrite(bytes: &[u8], overwrites: &[(usize, u8)]) -> Vec<u8> {
    let mut bytes = bytes.to_vec();
    for &(position, value) in overwrites {
        let index = position % bytes.len();
        bytes[index] = value;
    }
    bytes
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn parsers_never_panic(
        bytes in proptest::collection::vec(any::<u8>(), 0..2048),
        overwrites in proptest::collection::vec((any::<usize>(), any::<u8>()), 1..16),
        cut in any::<usize>(),
    ) {
        static CRL: std::sync::OnceLock<Vec<u8>> = std::sync::OnceLock::new();
        let chain = certs::shared_chain();
        let root = chain.root.certificate_der.as_slice();
        let crl = CRL.get_or_init(|| empty_crl(&chain.root));
        let check = check(&[root], &[], &[crl]);

        let _ = certificate_validity(&bytes);
        let _ = CertificateCheck::new(&[&bytes], &[], &[]);
        let _ = CertificateCheck::new(&[root], &[&bytes], &[]);
        let _ = CertificateCheck::new(&[root], &[], &[&bytes]);
        let _ = check.verify_path(&bytes, now());
        let _ = check.check_revocation(&bytes, now(), now());

        for label in ["CERTIFICATE", "X509 CRL"] {
            for pem in hostile_pem(label, &bytes, cut) {
                let _ = CertificateCheck::new(&[&pem], &[], &[]);
                let _ = CertificateCheck::new(&[root], &[&pem], &[]);
                let _ = CertificateCheck::new(&[root], &[], &[&pem]);
            }
        }

        let provider = overwrite(&chain.provider.certificate_der, &overwrites);
        let _ = certificate_validity(&provider);
        let _ = check.verify_path(&provider, now());
        let _ = check.check_revocation(&provider, now(), now());
        let _ = CertificateCheck::new(&[&provider], &[&provider], &[]);

        let damaged = overwrite(crl, &overwrites);
        if let Ok(damaged_check) = CertificateCheck::new(&[root], &[], &[&damaged]) {
            let _ = damaged_check.check_revocation(&chain.provider.certificate_der, now(), now());
        }
    }
}

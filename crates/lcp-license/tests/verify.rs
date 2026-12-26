//! Tests of `lcp_license::verify`: each check of a licence reported apart, the pass and fail table
//! of `is_valid`, licences signed in either canonical form, outside their certificate's path, dates
//! or revocation, missing members, wrong User Keys, hostile input, and what `Debug` shows.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::*;
use lcp_crypto::pki::{CertificateCheck, PathError, RevocationStatus};
use lcp_crypto::profile::{Profiles, RSA_SHA256_URI};
use lcp_crypto::secret::UserKey;
use lcp_crypto::signing::SigningCredential;
use lcp_license::record::LicenseRecord;
use lcp_license::verify::{
    CertificateProblem, DateCheck, DocumentCheck, KeyCheck, PathCheck, RevocationCheck,
    RightsCheck, SignatureCheck, VerificationReport, VerifyOptions, verify_license,
};
use lcp_protocol::canonical::CanonicalForm;
use lcp_protocol::json::{JsonError, Limits};
use lcp_protocol::license::parse_license;
use lcp_protocol::timestamp::Timestamp;
use lcp_protocol::violation::{ProtocolError, Violations};
use lcp_test_support::certs::{
    self, ChainOptions, CrlOptions, ExtendedChainOptions, TestChain, shared_chain,
};
use proptest::prelude::*;
use serde_json::{Value, json};
use time::{Date, Duration, Month, OffsetDateTime, Time};

type Edit = fn(&mut Value);

/// A signed licence, its record and the time it was issued.
type Sample = (Vec<u8>, LicenseRecord, OffsetDateTime);

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc().replace_nanosecond(0).unwrap()
}

fn date(year: i32, month: Month, day: u8) -> OffsetDateTime {
    Date::from_calendar_date(year, month, day)
        .unwrap()
        .with_time(Time::MIDNIGHT)
        .assume_utc()
}

fn options<'a>(
    at: OffsetDateTime,
    certificates: Option<&'a CertificateCheck>,
    user_key: Option<&'a UserKey>,
    profiles: &'a Profiles,
) -> VerifyOptions<'a> {
    VerifyOptions {
        at,
        certificates,
        user_key,
        profiles,
        limits: Limits::DEFAULT,
    }
}

fn roots(chain: &TestChain, crls: &[&[u8]]) -> CertificateCheck {
    CertificateCheck::new(&[&chain.root.certificate_der], &[], crls).unwrap()
}

/// The sample licence signed by the shared chain's provider, its record and the time it was issued.
fn sample() -> Sample {
    let now = now();
    let record = issue_sample(now);
    let licence = sign_record(&record, &credential(&shared_chain().provider, now));
    (licence, record, now)
}

/// The members of the record's licence in its default profile, without a signature.
fn unsigned_tree(record: &LicenseRecord) -> Value {
    unsigned_json(&record.unsigned(record.default_profile().unwrap()).unwrap())
}

/// Signs a licence tree that has no `signature`, over the canonical form given, with our parser
/// and canonicaliser but without the builder, so the tree may hold what the builder refuses.
fn sign_tree(tree: &Value, credential: &SigningCredential, form: CanonicalForm) -> Vec<u8> {
    let bytes = serde_json::to_vec(tree).unwrap();
    let value = lcp_protocol::json::parse(&bytes, Limits::DEFAULT).unwrap();
    let signed = lcp_protocol::canonical::canonical_bytes(&value, form).unwrap();
    let signature = credential.sign(&signed).unwrap();
    let mut tree = tree.clone();
    tree["signature"] = json!({
        "algorithm": RSA_SHA256_URI,
        "certificate": base64_encode(credential.certificate_der()),
        "value": base64_encode(&signature),
    });
    serde_json::to_vec(&tree).unwrap()
}

fn edit(licence: &[u8], change: impl FnOnce(&mut Value)) -> Vec<u8> {
    let mut tree: Value = serde_json::from_slice(licence).unwrap();
    change(&mut tree);
    serde_json::to_vec(&tree).unwrap()
}

fn requirements(report: &VerificationReport) -> Vec<&'static str> {
    match &report.document {
        DocumentCheck::Refused(ProtocolError::Invalid(violations)) => violations
            .iter()
            .map(|violation| violation.requirement)
            .collect(),
        other => panic!("expected a refused document, got {other:?}"),
    }
}

fn assert_not_run(report: &VerificationReport) {
    assert_eq!(report.signature, SignatureCheck::NotRun);
    assert_eq!(report.certificate_path, PathCheck::NotRun);
    assert_eq!(report.certificate_at_signing, DateCheck::NotRun);
    assert_eq!(report.certificate_at_issue, DateCheck::NotRun);
    assert_eq!(report.revocation, RevocationCheck::NotRun);
    assert_eq!(report.rights, RightsCheck::NotRun);
    assert_eq!(report.key_check, KeyCheck::NotRun);
    assert!(!report.is_valid());
}

#[test]
fn valid_licence() {
    let (licence, _, now) = sample();
    let chain = shared_chain();
    let empty_crl = certs::crl(&chain.root, &[], &CrlOptions::default());
    let check = roots(chain, &[&empty_crl]);
    let user_key = user_key();
    let profiles = basic_profiles();

    let report = verify_license(
        &licence,
        &options(now, Some(&check), Some(&user_key), &profiles),
    );
    assert_eq!(
        report,
        VerificationReport {
            document: DocumentCheck::Read {
                warnings: Violations::default()
            },
            signature: SignatureCheck::Valid(CanonicalForm::Specification),
            certificate_path: PathCheck::Valid,
            certificate_at_signing: DateCheck::Valid,
            certificate_at_issue: DateCheck::Valid,
            revocation: RevocationCheck::Checked(RevocationStatus::NotRevoked),
            rights: RightsCheck::Within,
            key_check: KeyCheck::Valid,
        }
    );
    assert!(report.is_valid());

    let check = roots(chain, &[]);
    let report = verify_license(&licence, &options(now, Some(&check), None, &profiles));
    assert_eq!(report.revocation, RevocationCheck::NotChecked);
    assert_eq!(report.key_check, KeyCheck::NotChecked);
    assert!(report.is_valid());
}

#[test]
fn no_root_is_never_valid() {
    let now = now();
    let record = issue_sample(now);
    let licence = sign_record(&record, &credential(&shared_chain().root, now));
    let profiles = basic_profiles();
    let user_key = user_key();

    let report = verify_license(&licence, &options(now, None, Some(&user_key), &profiles));
    assert!(matches!(report.signature, SignatureCheck::Valid(_)));
    assert_eq!(report.certificate_path, PathCheck::NotChecked);
    assert_eq!(report.revocation, RevocationCheck::NotChecked);
    assert_eq!(report.certificate_at_signing, DateCheck::Valid);
    assert_eq!(report.key_check, KeyCheck::Valid);
    assert!(!report.is_valid());
}

fn passing_report() -> VerificationReport {
    VerificationReport {
        document: DocumentCheck::Read {
            warnings: Violations::default(),
        },
        signature: SignatureCheck::Valid(CanonicalForm::Specification),
        certificate_path: PathCheck::Valid,
        certificate_at_signing: DateCheck::Valid,
        certificate_at_issue: DateCheck::Valid,
        revocation: RevocationCheck::Checked(RevocationStatus::NotRevoked),
        rights: RightsCheck::Within,
        key_check: KeyCheck::Valid,
    }
}

#[test]
fn pass_fail_table() {
    let refused = parse_license(b"[]", Limits::DEFAULT).unwrap_err();
    type Change = Box<dyn Fn(&mut VerificationReport)>;
    let passing: Vec<Change> = vec![
        Box::new(|r| r.signature = SignatureCheck::Valid(CanonicalForm::ObservedServer)),
        Box::new(|r| r.revocation = RevocationCheck::NotChecked),
        Box::new(|r| r.rights = RightsCheck::Unconstrained),
        Box::new(|r| r.key_check = KeyCheck::NotChecked),
    ];
    let mut failing: Vec<Change> = vec![
        Box::new(move |r| r.document = DocumentCheck::Refused(refused.clone())),
        Box::new(|r| r.signature = SignatureCheck::Invalid),
        Box::new(|r| r.signature = SignatureCheck::UnsupportedAlgorithm),
        Box::new(|r| {
            r.signature = SignatureCheck::CertificateUnusable(CertificateProblem::Unreadable);
        }),
        Box::new(|r| r.signature = SignatureCheck::CertificateUnusable(CertificateProblem::Other)),
        Box::new(|r| r.signature = SignatureCheck::NoCanonicalForm),
        Box::new(|r| r.signature = SignatureCheck::NotRun),
        Box::new(|r| r.certificate_path = PathCheck::Invalid(PathError::UnknownIssuer)),
        Box::new(|r| r.certificate_path = PathCheck::NotChecked),
        Box::new(|r| r.certificate_path = PathCheck::NotRun),
        Box::new(|r| r.rights = RightsCheck::NotStarted),
        Box::new(|r| r.rights = RightsCheck::Ended),
        Box::new(|r| r.rights = RightsCheck::NotRun),
        Box::new(|r| r.key_check = KeyCheck::Invalid),
        Box::new(|r| r.key_check = KeyCheck::UnknownProfile),
        Box::new(|r| r.key_check = KeyCheck::NotRun),
        Box::new(|r| r.revocation = RevocationCheck::NotRun),
    ];
    for status in [
        RevocationStatus::Revoked,
        RevocationStatus::IssuerRevoked,
        RevocationStatus::NotCovered,
        RevocationStatus::ListExpired,
        RevocationStatus::ListUnusable,
    ] {
        failing.push(Box::new(move |r| {
            r.revocation = RevocationCheck::Checked(status);
        }));
    }
    for check in [
        DateCheck::NotYetValid,
        DateCheck::Expired,
        DateCheck::CertificateUnreadable,
        DateCheck::InvertedValidity,
        DateCheck::NotRun,
    ] {
        let at_issue = check.clone();
        failing.push(Box::new(move |r| r.certificate_at_signing = check.clone()));
        failing.push(Box::new(move |r| r.certificate_at_issue = at_issue.clone()));
    }

    assert!(passing_report().is_valid());
    for change in &passing {
        let mut report = passing_report();
        change(&mut report);
        assert!(report.is_valid(), "{report:?}");
    }
    for change in &failing {
        let mut report = passing_report();
        change(&mut report);
        assert!(!report.is_valid(), "{report:?}");
    }
}

fn assert_others_run(report: &VerificationReport) {
    assert!(matches!(report.document, DocumentCheck::Read { .. }));
    assert_eq!(report.rights, RightsCheck::Within);
    assert_eq!(report.key_check, KeyCheck::Valid);
    assert!(!report.is_valid());
}

#[test]
fn wrong_signature() {
    let (licence, _, now) = sample();
    let check = roots(shared_chain(), &[]);
    let user_key = user_key();
    let profiles = basic_profiles();
    let verify = |licence: &[u8]| {
        verify_license(
            licence,
            &options(now, Some(&check), Some(&user_key), &profiles),
        )
    };

    let flipped = edit(&licence, |tree| {
        let mut value = base64_decode(tree["signature"]["value"].as_str().unwrap());
        value[10] ^= 0x01;
        tree["signature"]["value"] = json!(base64_encode(&value));
    });
    let report = verify(&flipped);
    assert_eq!(report.signature, SignatureCheck::Invalid);
    assert_eq!(report.certificate_path, PathCheck::Valid);
    assert_eq!(report.certificate_at_signing, DateCheck::Valid);
    assert_others_run(&report);

    let changed = edit(&licence, |tree| {
        tree["provider"] = json!("https://other.example");
    });
    let report = verify(&changed);
    assert_eq!(report.signature, SignatureCheck::Invalid);
    assert_others_run(&report);

    let added = edit(&licence, |tree| {
        tree["unknown"] = json!("added after signing");
    });
    let report = verify(&added);
    assert_eq!(report.signature, SignatureCheck::Invalid);
    assert_others_run(&report);

    let algorithm = edit(&licence, |tree| {
        tree["signature"]["algorithm"] = json!("http://www.w3.org/2001/04/xmldsig-more#rsa-sha512");
    });
    let report = verify(&algorithm);
    assert_eq!(report.signature, SignatureCheck::UnsupportedAlgorithm);
    assert_eq!(report.certificate_path, PathCheck::Valid);
    assert_others_run(&report);

    let ec = edit(&licence, |tree| {
        tree["signature"]["certificate"] = json!(base64_encode(&certs::ec_certificate_der()));
    });
    let report = verify(&ec);
    assert_eq!(
        report.signature,
        SignatureCheck::CertificateUnusable(CertificateProblem::NotRsa)
    );
    assert!(matches!(report.certificate_path, PathCheck::Invalid(_)));
    assert_others_run(&report);
}

#[test]
fn duplicate_member() {
    let (licence, _, now) = sample();
    let check = roots(shared_chain(), &[]);
    let profiles = basic_profiles();
    let licence = String::from_utf8(licence).unwrap();

    for name in ["provider", r"\u0070rovider"] {
        let member = format!(r#"{{"{name}":"https://provider.example","#);
        let repeated = licence.replacen('{', &member, 1);
        let report = verify_license(
            repeated.as_bytes(),
            &options(now, Some(&check), None, &profiles),
        );
        assert!(
            matches!(
                report.document,
                DocumentCheck::Refused(ProtocolError::Json(JsonError::DuplicateMember { .. }))
            ),
            "{name}: {report:?}"
        );
        assert_not_run(&report);
    }
}

#[test]
fn nested_signature_member_is_signed() {
    let now = now();
    let mut tree = unsigned_tree(&issue_sample(now));
    tree["extension"] = json!({ "signature": "signed" });
    let licence = sign_tree(
        &tree,
        &credential(&shared_chain().provider, now),
        CanonicalForm::Specification,
    );
    let check = roots(shared_chain(), &[]);
    let profiles = basic_profiles();
    let verify =
        |licence: &[u8]| verify_license(licence, &options(now, Some(&check), None, &profiles));

    let report = verify(&licence);
    assert_eq!(
        report.signature,
        SignatureCheck::Valid(CanonicalForm::Specification)
    );
    assert!(report.is_valid(), "{report:?}");

    let changed = edit(&licence, |tree| {
        tree["extension"]["signature"] = json!("changed");
    });
    let report = verify(&changed);
    assert_eq!(report.signature, SignatureCheck::Invalid);
    assert!(!report.is_valid());
}

#[test]
fn observed_server_form() {
    let now = now();
    let record = issue_sample(now);
    let credential = credential(&shared_chain().provider, now);
    let mut tree = unsigned_tree(&record);
    tree["user"]["name"] = json!("Tab\tand\nline");
    tree["user"]["encrypted"]
        .as_array_mut()
        .unwrap()
        .retain(|field| field != "name");
    let check = roots(shared_chain(), &[]);
    let profiles = basic_profiles();
    let user_key = user_key();
    let verify = |licence: &[u8]| {
        verify_license(
            licence,
            &options(now, Some(&check), Some(&user_key), &profiles),
        )
    };

    let observed = verify(&sign_tree(
        &tree,
        &credential,
        CanonicalForm::ObservedServer,
    ));
    assert_eq!(
        observed.signature,
        SignatureCheck::Valid(CanonicalForm::ObservedServer)
    );
    assert!(observed.is_valid(), "{observed:?}");

    let specification = verify(&sign_tree(&tree, &credential, CanonicalForm::Specification));
    assert_eq!(
        specification.signature,
        SignatureCheck::Valid(CanonicalForm::Specification)
    );
    assert!(specification.is_valid());
}

#[test]
fn outside_the_path() {
    let (licence, _, now) = sample();
    let profiles = basic_profiles();

    let other = certs::chain();
    let check = roots(&other, &[]);
    let report = verify_license(&licence, &options(now, Some(&check), None, &profiles));
    assert_eq!(
        report.certificate_path,
        PathCheck::Invalid(PathError::BadSignature)
    );
    assert!(!report.is_valid());

    let extended = certs::extended_chain(&ExtendedChainOptions {
        intermediate: true,
        ..ExtendedChainOptions::default()
    });
    let intermediate = extended.intermediate.as_ref().unwrap();
    let record = issue_sample(now);
    let licence = sign_record(&record, &credential(&extended.provider, now));

    let without = CertificateCheck::new(&[&extended.root.certificate_der], &[], &[]).unwrap();
    let report = verify_license(&licence, &options(now, Some(&without), None, &profiles));
    assert_eq!(
        report.certificate_path,
        PathCheck::Invalid(PathError::UnknownIssuer)
    );
    assert!(!report.is_valid());

    let with = CertificateCheck::new(
        &[&extended.root.certificate_der],
        &[&intermediate.certificate_der],
        &[],
    )
    .unwrap();
    let report = verify_license(&licence, &options(now, Some(&with), None, &profiles));
    assert_eq!(report.certificate_path, PathCheck::Valid);
    assert!(report.is_valid());

    let report = verify_license(&licence, &options(now, None, None, &profiles));
    assert_eq!(report.certificate_path, PathCheck::NotChecked);
    assert_eq!(report.revocation, RevocationCheck::NotChecked);
    assert!(!report.is_valid());
}

#[test]
fn outside_its_dates() {
    let chain = certs::chain_with(&ChainOptions {
        provider_not_before: date(2030, Month::January, 1),
        provider_not_after: date(2031, Month::January, 1),
    });
    let credential = credential(&chain.provider, date(2030, Month::June, 1));
    let check = roots(&chain, &[]);
    let profiles = basic_profiles();
    let now = now();
    let licence = |issued: OffsetDateTime, updated: OffsetDateTime| {
        let mut record = issue_sample(now);
        record.issued = Timestamp::from_datetime(issued).unwrap();
        record.updated = Some(Timestamp::from_datetime(updated).unwrap());
        sign_record(&record, &credential)
    };

    let early = licence(date(2029, Month::June, 1), date(2030, Month::June, 1));
    let report = verify_license(&early, &options(now, Some(&check), None, &profiles));
    assert_eq!(report.certificate_at_signing, DateCheck::Valid);
    assert_eq!(report.certificate_at_issue, DateCheck::NotYetValid);
    assert_eq!(report.certificate_path, PathCheck::Valid);
    assert!(!report.is_valid());

    let late = licence(date(2030, Month::June, 1), date(2031, Month::June, 1));
    let report = verify_license(&late, &options(now, Some(&check), None, &profiles));
    assert_eq!(report.certificate_at_signing, DateCheck::Expired);
    assert_eq!(report.certificate_at_issue, DateCheck::Valid);
    assert_eq!(report.certificate_path, PathCheck::Valid);
    assert!(!report.is_valid());
}

#[test]
fn revoked() {
    let now = now();
    let profiles = basic_profiles();
    let record = issue_sample(now);
    let chain = certs::chain();
    let licence = sign_record(&record, &credential(&chain.provider, now));
    let verify = |check: &CertificateCheck| {
        verify_license(&licence, &options(now, Some(check), None, &profiles))
    };

    let revoking = certs::crl(&chain.root, &[&chain.provider], &CrlOptions::default());
    let report = verify(&roots(&chain, &[&revoking]));
    assert_eq!(
        report.revocation,
        RevocationCheck::Checked(RevocationStatus::Revoked)
    );
    assert!(!report.is_valid());

    let stale = certs::crl(
        &chain.root,
        &[],
        &CrlOptions {
            this_update: now - Duration::days(10),
            next_update: now - Duration::days(1),
        },
    );
    let report = verify(&roots(&chain, &[&stale]));
    assert_eq!(
        report.revocation,
        RevocationCheck::Checked(RevocationStatus::ListExpired)
    );
    assert!(!report.is_valid());

    let impostor = certs::chain();
    let foreign = certs::crl(&impostor.root, &[], &CrlOptions::default());
    let report = verify(&roots(&chain, &[&foreign]));
    assert_eq!(
        report.revocation,
        RevocationCheck::Checked(RevocationStatus::ListUnusable)
    );
    assert!(!report.is_valid());

    let impostor_crl = certs::crl(&impostor.root, &[], &CrlOptions::default());
    let report = verify(&roots(&impostor, &[&impostor_crl]));
    assert!(matches!(report.certificate_path, PathCheck::Invalid(_)));
    assert_eq!(report.revocation, RevocationCheck::NotRun);
    assert!(!report.is_valid());

    let extended = certs::extended_chain(&ExtendedChainOptions {
        intermediate: true,
        ..ExtendedChainOptions::default()
    });
    let intermediate = extended.intermediate.as_ref().unwrap();
    let licence = sign_record(&record, &credential(&extended.provider, now));
    let root_crl = certs::crl(&extended.root, &[intermediate], &CrlOptions::default());
    let intermediate_crl = certs::crl(intermediate, &[], &CrlOptions::default());
    let check = CertificateCheck::new(
        &[&extended.root.certificate_der],
        &[&intermediate.certificate_der],
        &[&root_crl, &intermediate_crl],
    )
    .unwrap();
    let report = verify_license(&licence, &options(now, Some(&check), None, &profiles));
    assert_eq!(
        report.revocation,
        RevocationCheck::Checked(RevocationStatus::IssuerRevoked)
    );
    assert!(!report.is_valid());
}

#[test]
fn missing_member() {
    let (licence, _, now) = sample();
    let check = roots(shared_chain(), &[]);
    let user_key = user_key();
    let profiles = basic_profiles();
    let verify = |licence: &[u8]| {
        verify_license(
            licence,
            &options(now, Some(&check), Some(&user_key), &profiles),
        )
    };

    let cases: [(Edit, &str); 3] = [
        (
            |tree| {
                tree.as_object_mut().unwrap().remove("provider");
            },
            "LCP-3.3-3",
        ),
        (
            |tree| {
                tree["encryption"]["user_key"]
                    .as_object_mut()
                    .unwrap()
                    .remove("key_check");
            },
            "LCP-3.4-11",
        ),
        (
            |tree| {
                tree.as_object_mut().unwrap().remove("signature");
            },
            "LCP-3.8-1",
        ),
    ];
    for (change, requirement) in cases {
        let report = verify(&edit(&licence, change));
        assert!(
            requirements(&report).contains(&requirement),
            "{requirement}: {report:?}"
        );
        assert_not_run(&report);
    }

    let extra = edit(&licence, |tree| {
        tree["signature"]["comment"] = json!("extra");
    });
    let report = verify(&extra);
    match &report.document {
        DocumentCheck::Read { warnings } => assert!(!warnings.is_empty()),
        other => panic!("expected a document read with a warning, got {other:?}"),
    }
    assert!(matches!(report.signature, SignatureCheck::Valid(_)));
}

#[test]
fn wrong_user_key() {
    let (licence, record, now) = sample();
    let check = roots(shared_chain(), &[]);
    let profiles = basic_profiles();

    let another = UserKey::from_passphrase("another");
    let report = verify_license(
        &licence,
        &options(now, Some(&check), Some(&another), &profiles),
    );
    assert_eq!(report.key_check, KeyCheck::Invalid);
    assert_eq!(
        report.signature,
        SignatureCheck::Valid(CanonicalForm::Specification)
    );
    assert!(!report.is_valid());

    let mut tree = unsigned_tree(&record);
    tree["encryption"]["profile"] = json!("https://provider.example/profiles/unregistered");
    let unknown = sign_tree(
        &tree,
        &credential(&shared_chain().provider, now),
        CanonicalForm::Specification,
    );
    let user_key = user_key();
    let report = verify_license(
        &unknown,
        &options(now, Some(&check), Some(&user_key), &profiles),
    );
    assert_eq!(report.key_check, KeyCheck::UnknownProfile);
    assert!(!report.is_valid());

    let report = verify_license(&unknown, &options(now, Some(&check), None, &profiles));
    assert_eq!(report.key_check, KeyCheck::NotChecked);
    assert!(report.is_valid());
}

#[test]
fn rights_dates() {
    let (licence, record, now) = sample();
    let profiles = basic_profiles();
    let rights = parse_license(&licence, Limits::DEFAULT)
        .unwrap()
        .rights()
        .cloned()
        .unwrap();
    let start = rights.start().unwrap();
    let end = rights.end().unwrap();
    let at =
        |at: OffsetDateTime| verify_license(&licence, &options(at, None, None, &profiles)).rights;

    assert_eq!(at(start - Duration::seconds(1)), RightsCheck::NotStarted);
    assert_eq!(at(start), RightsCheck::Within);
    assert_eq!(at(now), RightsCheck::Within);
    assert_eq!(at(end), RightsCheck::Within);
    assert_eq!(at(end + Duration::seconds(1)), RightsCheck::Ended);

    let mut tree = unsigned_tree(&record);
    tree.as_object_mut().unwrap().remove("rights");
    let unconstrained = sign_tree(
        &tree,
        &credential(&shared_chain().provider, now),
        CanonicalForm::Specification,
    );
    let report = verify_license(&unconstrained, &options(now, None, None, &profiles));
    assert_eq!(report.rights, RightsCheck::Unconstrained);
    assert!(matches!(report.signature, SignatureCheck::Valid(_)));
}

#[test]
fn hostile_input() {
    let (licence, _, now) = sample();
    let check = roots(shared_chain(), &[]);
    let user_key = user_key();
    let profiles = basic_profiles();
    let verify = |input: &[u8], limits: Limits| {
        let mut options = options(now, Some(&check), Some(&user_key), &profiles);
        options.limits = limits;
        verify_license(input, &options)
    };

    let decimal = edit(&licence, |tree| {
        tree["extension"] = json!(1.5);
    });
    let report = verify(&decimal, Limits::DEFAULT);
    assert_eq!(report.signature, SignatureCheck::NoCanonicalForm);
    assert!(!report.is_valid());

    let inverted = certs::chain_with(&ChainOptions {
        provider_not_before: date(2031, Month::January, 1),
        provider_not_after: date(2030, Month::January, 1),
    });
    let swapped = edit(&licence, |tree| {
        tree["signature"]["certificate"] = json!(base64_encode(&inverted.provider.certificate_der));
    });
    let report = verify(&swapped, Limits::DEFAULT);
    assert_eq!(report.certificate_at_signing, DateCheck::InvertedValidity);
    assert_eq!(report.certificate_at_issue, DateCheck::InvertedValidity);
    assert_eq!(
        report.certificate_path,
        PathCheck::Invalid(PathError::Unreadable)
    );
    assert!(!report.is_valid());

    let garbage = edit(&licence, |tree| {
        tree["signature"]["certificate"] = json!(base64_encode(b"not a certificate"));
    });
    let report = verify(&garbage, Limits::DEFAULT);
    assert_eq!(
        report.signature,
        SignatureCheck::CertificateUnusable(CertificateProblem::Unreadable)
    );
    assert_eq!(
        report.certificate_at_signing,
        DateCheck::CertificateUnreadable
    );
    assert_eq!(
        report.certificate_path,
        PathCheck::Invalid(PathError::Unreadable)
    );
    assert!(!report.is_valid());

    let deep = format!("{}{}", "[".repeat(40), "]".repeat(40));
    let report = verify(deep.as_bytes(), Limits::DEFAULT);
    assert!(matches!(report.document, DocumentCheck::Refused(_)));
    assert_not_run(&report);

    let small = Limits {
        max_bytes: licence.len() - 1,
        ..Limits::DEFAULT
    };
    let report = verify(&licence, small);
    assert!(matches!(report.document, DocumentCheck::Refused(_)));
    assert_not_run(&report);

    for input in [&b""[..], b"null", b"{}", b"\xff\xfe", b"{\"id\":"] {
        assert_not_run(&verify(input, Limits::DEFAULT));
    }
}

proptest! {
    #![proptest_config(ProptestConfig::with_cases(128))]

    #[test]
    fn arbitrary_bytes_give_a_report(input in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let profiles = basic_profiles();
        let report = verify_license(&input, &options(now(), None, None, &profiles));
        prop_assert!(!report.is_valid());
    }

    #[test]
    fn overwritten_licences_give_a_report(
        edits in proptest::collection::vec((any::<prop::sample::Index>(), any::<u8>()), 1..8),
    ) {
        let (original, _, now) = sample_once();
        let mut licence = original.clone();
        for (index, byte) in edits {
            let at = index.index(licence.len());
            licence[at] = byte;
        }
        let profiles = basic_profiles();
        let user_key = user_key();
        let check = roots(shared_chain(), &[]);
        let options = options(now, Some(&check), Some(&user_key), &profiles);
        prop_assert!(verify_license(&original, &options).is_valid());
        let report = verify_license(&licence, &options);
        prop_assert!(licence == original || !report.is_valid(), "{report:?}");
    }
}

fn sample_once() -> Sample {
    static SAMPLE: std::sync::OnceLock<Sample> = std::sync::OnceLock::new();
    SAMPLE.get_or_init(sample).clone()
}

#[test]
fn debug_redacts() {
    let (licence, record, now) = sample();
    let tree: Value = serde_json::from_slice(&licence).unwrap();
    let user_key = user_key();
    let check = roots(shared_chain(), &[]);
    let profiles = basic_profiles();
    let options = options(now, Some(&check), Some(&user_key), &profiles);

    let wrong = edit(&licence, |tree| {
        tree["provider"] = json!("https://other.example");
    });
    let missing = edit(&licence, |tree| {
        tree.as_object_mut().unwrap().remove("provider");
    });
    let mut shown = vec![format!("{options:?}")];
    for input in [&licence, &wrong, &missing] {
        shown.push(format!("{:?}", verify_license(input, &options)));
    }

    let mut secrets = vec![
        record.id.as_str().to_owned(),
        "user-1".to_owned(),
        "reader@example.org".to_owned(),
        "Throwaway Reader".to_owned(),
        PASSPHRASE.to_owned(),
        hex::encode(user_key.expose_secret()),
        format!("{:?}", user_key.expose_secret()),
    ];
    for pointer in [
        "/signature/value",
        "/signature/certificate",
        "/encryption/content_key/encrypted_value",
        "/encryption/user_key/key_check",
        "/user/email",
        "/user/name",
    ] {
        let text = tree.pointer(pointer).unwrap().as_str().unwrap();
        secrets.push(text[..16].to_owned());
    }
    for text in &shown {
        for secret in &secrets {
            assert!(!text.contains(secret.as_str()), "{text} shows {secret}");
        }
    }
}

//! Licences exchanged with OpenSSL and EDRLab's `lcpchecker` and `lcpserver` through the directory
//! `LCP_INTEROP_DIR` names, run by `.agents/scripts/interop-licensing.sh`: the licences we issue
//! and render under a throwaway chain, and our verifier on the licences `lcpserver` signs with that
//! chain. The directory holds throwaway keys and is the script's to remove.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use std::collections::BTreeSet;
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

use common::*;
use lcp_crypto::license_values::{decrypt_content_key, decrypt_user_field};
use lcp_crypto::pki::CertificateCheck;
use lcp_crypto::profile::{BasicProfile, UserKeyDerivation};
use lcp_crypto::secret::{LicenseKey, UserKey};
use lcp_license::issue::{IssueRequest, UserField, issue};
use lcp_license::record::{LicenseKind, LicenseRecord, Rights};
use lcp_license::render::render_license;
use lcp_license::verify::{
    DateCheck, DocumentCheck, KeyCheck, PathCheck, RightsCheck, SignatureCheck, VerifyOptions,
    verify_license,
};
use lcp_protocol::canonical::CanonicalForm;
use lcp_protocol::json::Limits;
use lcp_protocol::license::{LicenseDocument, parse_license};
use lcp_protocol::timestamp::Timestamp;
use lcp_test_support::certs::{self, CrlOptions};
use lcp_test_support::epub::EpubBuilder;
use serde_json::{Map, Value, json};
use time::{Duration, OffsetDateTime};

fn work_directory() -> PathBuf {
    std::env::var_os("LCP_INTEROP_DIR")
        .expect("LCP_INTEROP_DIR names the work directory")
        .into()
}

fn write(path: &Path, bytes: &[u8]) {
    fs::write(path, bytes).unwrap();
}

/// Writes a new file that holds a key, readable by its owner only.
fn write_secret(path: &Path, bytes: &[u8]) {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    options.open(path).unwrap().write_all(bytes).unwrap();
}

fn render(record: &LicenseRecord, certificate: &certs::TestCertificate) -> Vec<u8> {
    render_license(
        record,
        record.default_profile().unwrap(),
        &[credential(certificate, OffsetDateTime::now_utc())],
    )
    .unwrap()
    .bytes
}

/// The licence with one byte of its decoded `signature/value` changed.
fn with_changed_signature(licence: &[u8]) -> Vec<u8> {
    let mut tree: Value = serde_json::from_slice(licence).unwrap();
    let mut value = base64_decode(tree["signature"]["value"].as_str().unwrap());
    value[0] ^= 1;
    tree["signature"]["value"] = Value::String(base64_encode(&value));
    serde_json::to_vec(&tree).unwrap()
}

/// The user fields a request puts in its licence, and whether each is encrypted.
fn requested_user(request: &IssueRequest) -> Value {
    let mut fields = Map::new();
    if let Some(id) = &request.user.id {
        fields.insert("id".to_owned(), json!({"value": id, "encrypted": false}));
    }
    for (name, field) in [("email", &request.user.email), ("name", &request.user.name)] {
        if let Some(field) = field {
            fields.insert(
                name.to_owned(),
                json!({"value": field.value, "encrypted": !field.clear}),
            );
        }
    }
    Value::Object(fields)
}

#[test]
#[ignore = "run by .agents/scripts/interop-licensing.sh"]
fn write_licences() {
    let work = work_directory();
    for directory in ["chain", "input", "ours", "controls"] {
        fs::create_dir_all(work.join(directory)).unwrap();
    }
    let chain = certs::chain();
    let now = OffsetDateTime::now_utc();

    write(
        &work.join("chain/root.pem"),
        chain.root.certificate_pem.as_bytes(),
    );
    write(
        &work.join("chain/provider.pem"),
        chain.provider.certificate_pem.as_bytes(),
    );
    write_secret(
        &work.join("chain/provider-key.pem"),
        chain.provider.private_key_pkcs8_pem.as_bytes(),
    );
    write_secret(
        &work.join("chain/provider-key-pkcs1.pem"),
        chain.provider.private_key_pkcs1_pem.as_bytes(),
    );

    let mut revocation = Map::new();
    for (name, revoked) in [("empty", vec![]), ("revoking", vec![&chain.provider])] {
        let crl = certs::crl(&chain.root, &revoked, &CrlOptions::default());
        write(&work.join(format!("chain/crl-{name}.der")), &crl);
        let status = CertificateCheck::new(&[&chain.root.certificate_der], &[], &[&crl])
            .unwrap()
            .check_revocation(&chain.provider.certificate_der, now, now)
            .unwrap();
        revocation.insert(name.to_owned(), json!(format!("{status:?}")));
    }

    write(
        &work.join("input/sample.epub"),
        &EpubBuilder::epub3().build(),
    );
    write_secret(&work.join("passphrase.txt"), PASSPHRASE.as_bytes());
    write_secret(
        &work.join("user-key.hex"),
        hex::encode(user_key().expose_secret()).as_bytes(),
    );

    let issue_licence = |request: IssueRequest| {
        issue(
            request,
            &content_key(),
            &user_key(),
            &basic_profiles(),
            &settings(),
            now,
        )
        .unwrap()
    };
    let loan_request = sample_request(now);
    let mut purchase_request = sample_request(now);
    purchase_request.kind = LicenseKind::Purchase;
    purchase_request.rights = Rights::default();
    purchase_request.user.email = Some(UserField::clear("reader@example.org"));
    purchase_request.user.name = None;
    let loan_user = requested_user(&loan_request);
    let purchase_user = requested_user(&purchase_request);

    let loan = issue_licence(loan_request);
    let purchase = issue_licence(purchase_request);
    let mut fresh = loan.clone();
    let end = loan.rights.end.unwrap().as_datetime() + Duration::days(7);
    fresh.rights.end = Some(Timestamp::from_datetime(end).unwrap());
    fresh.updated = Some(Timestamp::from_datetime(now + Duration::minutes(1)).unwrap());

    let mut files = Map::new();
    for (file, record, user) in [
        ("loan.lcpl", &loan, &loan_user),
        ("purchase.lcpl", &purchase, &purchase_user),
        ("fresh.lcpl", &fresh, &loan_user),
    ] {
        let licence = render(record, &chain.provider);
        write(&work.join("ours").join(file), &licence);
        files.insert(
            file.to_owned(),
            json!({
                "id": record.id.as_str(),
                "content_key": hex::encode(CONTENT_KEY),
                "user_key": hex::encode(user_key().expose_secret()),
                "user": user,
            }),
        );
        if file == "loan.lcpl" {
            write(
                &work.join("controls/tampered.lcpl"),
                &with_changed_signature(&licence),
            );
        }
    }
    write_secret(
        &work.join("ours/expected.json"),
        &serde_json::to_vec(&json!({"files": files, "revocation": revocation})).unwrap(),
    );
}

/// The lines of `rust-observed.txt`. Neither they nor what they show hold key material.
#[derive(Default)]
struct Report {
    lines: Vec<String>,
    failed: bool,
}

impl Report {
    fn check(&mut self, subject: &str, what: &str, passed: bool) {
        let verdict = if passed { "PASS" } else { "FAIL" };
        self.lines.push(format!("{verdict} {subject}: {what}"));
        self.failed |= !passed;
    }
}

/// The checks of the encrypted values of one observed licence against what was asked of the server.
fn check_values(
    report: &mut Report,
    file: &str,
    document: &LicenseDocument,
    key: &LicenseKey,
    expected: &Value,
) {
    let content_key =
        decrypt_content_key(key, document.encryption().content_key().encrypted_value());
    report.check(
        file,
        "content key is the one lcpencrypt notified",
        content_key.is_ok_and(|content_key| {
            content_key.expose_secret()[..]
                == base64_decode(expected["content_key"].as_str().unwrap())
        }),
    );

    let fields = expected["user"].as_object().unwrap();
    let encrypted: BTreeSet<&str> = fields
        .iter()
        .filter(|(_, field)| field["encrypted"] == true)
        .map(|(name, _)| name.as_str())
        .collect();
    let user = document.user();
    let listed: BTreeSet<&str> = user
        .map(|user| user.encrypted().iter().map(String::as_str).collect())
        .unwrap_or_default();
    report.check(
        file,
        "user.encrypted lists what was asked",
        listed == encrypted,
    );
    for (name, field) in fields {
        let value = user.and_then(|user| match name.as_str() {
            "id" => user.id(),
            "email" => user.email(),
            "name" => user.name(),
            _ => None,
        });
        let wanted = field["value"].as_str().unwrap();
        let (what, passed) = if field["encrypted"] == true {
            let plaintext = value.map(|value| decrypt_user_field(key, &base64_decode(value)));
            (
                format!("user.{name} decrypts to its value"),
                matches!(plaintext, Some(Ok(plaintext)) if plaintext == wanted),
            )
        } else {
            (
                format!("user.{name} is its value in clear"),
                value == Some(wanted),
            )
        };
        report.check(file, &what, passed);
    }
}

#[test]
#[ignore = "run by .agents/scripts/interop-licensing.sh"]
fn verify_observed_licences() {
    let work = work_directory();
    let observed = work.join("observed");
    let root = fs::read(work.join("chain/root.pem")).unwrap();
    let user_key = UserKey::from_hex(
        fs::read_to_string(work.join("user-key.hex"))
            .unwrap()
            .trim(),
    )
    .unwrap();
    let key = BasicProfile.derive(&user_key).unwrap();
    let certificates = CertificateCheck::new(&[&root], &[], &[]).unwrap();
    let profiles = basic_profiles();
    let verify = |licence: &[u8]| {
        verify_license(
            licence,
            &VerifyOptions {
                at: OffsetDateTime::now_utc(),
                certificates: Some(&certificates),
                user_key: Some(&user_key),
                profiles: &profiles,
                limits: Limits::DEFAULT,
            },
        )
    };

    let expected: Value =
        serde_json::from_slice(&fs::read(observed.join("expected.json")).unwrap()).unwrap();
    let expected = expected.as_object().unwrap();
    let files: BTreeSet<String> = fs::read_dir(&observed)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| name.ends_with(".lcpl"))
        .collect();
    assert_eq!(files, expected.keys().cloned().collect());
    assert_eq!(
        files,
        ["fresh.lcpl", "loan.lcpl", "nodates.lcpl"]
            .map(String::from)
            .into()
    );

    let mut report = Report::default();
    for file in &files {
        let licence = fs::read(observed.join(file)).unwrap();
        let verified = verify(&licence);
        report.check(
            file,
            "document read",
            matches!(verified.document, DocumentCheck::Read { .. }),
        );
        let signature = match verified.signature {
            SignatureCheck::Valid(form) => format!("signature, {form:?} form"),
            ref other => format!("signature, {other:?}"),
        };
        report.check(
            file,
            &signature,
            matches!(verified.signature, SignatureCheck::Valid(_)),
        );
        let form = if file == "nodates.lcpl" {
            CanonicalForm::Specification
        } else {
            CanonicalForm::ObservedServer
        };
        report.check(
            file,
            &format!("signed in the {form:?} form"),
            verified.signature == SignatureCheck::Valid(form),
        );
        report.check(
            file,
            &format!("certificate path, {:?}", verified.certificate_path),
            verified.certificate_path == PathCheck::Valid,
        );
        report.check(
            file,
            &format!(
                "certificate dates at signing {:?} and at issue {:?}",
                verified.certificate_at_signing, verified.certificate_at_issue
            ),
            verified.certificate_at_signing == DateCheck::Valid
                && verified.certificate_at_issue == DateCheck::Valid,
        );
        report.check(
            file,
            &format!("rights, {:?}", verified.rights),
            matches!(
                verified.rights,
                RightsCheck::Within | RightsCheck::Unconstrained
            ),
        );
        report.check(
            file,
            &format!("key check, {:?}", verified.key_check),
            verified.key_check == KeyCheck::Valid,
        );
        report.check(file, "licence is valid", verified.is_valid());

        let Ok(document) = parse_license(&licence, Limits::DEFAULT) else {
            continue;
        };
        check_values(&mut report, file, &document, &key, &expected[file]);
        if file == "fresh.lcpl" {
            report.check(file, "holds `updated`", document.updated().is_some());
            report.check(
                file,
                "id is the loan's",
                expected[file]["id"] == document.id(),
            );
        }
    }

    let loan = fs::read(observed.join("loan.lcpl")).unwrap();
    report.check(
        "control",
        "loan.lcpl with a changed signature byte is Invalid",
        verify(&with_changed_signature(&loan)).signature == SignatureCheck::Invalid,
    );

    let text = report.lines.join("\n") + "\n";
    fs::write(work.join("rust-observed.txt"), &text).unwrap();
    assert!(!report.failed, "a check failed:\n{text}");
}

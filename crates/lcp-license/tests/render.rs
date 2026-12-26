//! Tests of `lcp_license::render`: the rendered licence against the Readium schema, its signature
//! and encrypted values checked by code that is not ours, its wire format and determinism, the
//! choice of the signing credential, and what `Debug` and errors show.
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
use lcp_crypto::hash::sha256;
use lcp_crypto::signing::SigningCredential;
use lcp_license::issue::{IssueRequest, IssueSettings, UserField, issue};
use lcp_license::record::{LicenseKind, LicenseRecord, RecordError, Rights};
use lcp_license::render::{
    CredentialChoice, RenderError, RenderedLicense, choose_credential, render_license,
};
use lcp_protocol::build_error::BuildError;
use lcp_protocol::timestamp::Timestamp;
use lcp_test_support::certs::{ChainOptions, TestCertificate, chain_with, shared_chain};
use serde_json::{Map, Value, json};
use time::{Date, Duration, Month, OffsetDateTime};

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn at(time: OffsetDateTime) -> Timestamp {
    Timestamp::from_datetime(time).unwrap()
}

fn provider_credentials(now: OffsetDateTime) -> [SigningCredential; 1] {
    [credential(&shared_chain().provider, now)]
}

fn render(
    record: &LicenseRecord,
    credentials: &[SigningCredential],
) -> Result<RenderedLicense, RenderError> {
    render_license(record, record.default_profile().unwrap(), credentials)
}

fn issue_edited(
    now: OffsetDateTime,
    edit: impl FnOnce(&mut IssueRequest, &mut IssueSettings),
) -> LicenseRecord {
    let mut request = sample_request(now);
    let mut settings = settings();
    edit(&mut request, &mut settings);
    issue(
        request,
        &content_key(),
        &user_key(),
        &basic_profiles(),
        &settings,
        now,
    )
    .unwrap()
}

fn tree(rendered: &RenderedLicense) -> Value {
    serde_json::from_slice(&rendered.bytes).unwrap()
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap()
}

fn link<'a>(licence: &'a Value, rel: &str) -> Option<&'a Value> {
    licence["links"]
        .as_array()
        .unwrap()
        .iter()
        .find(|link| link["rel"] == rel)
}

fn signature_holds(licence: &[u8]) -> bool {
    let json: Value = serde_json::from_slice(licence).unwrap();
    independent_verify(
        &base64_decode(text(&json["signature"]["certificate"])),
        &independent_canonical(licence),
        &base64_decode(text(&json["signature"]["value"])),
    )
}

#[test]
fn valid_against_the_schema() {
    let now = now();
    let schema = license_schema();
    let credentials = provider_credentials(now);
    let purchase = issue_edited(now, |request, _| {
        request.kind = LicenseKind::Purchase;
        request.rights = Rights::default();
    });
    let clear_name_without_status = issue_edited(now, |request, settings| {
        request.user.name = Some(UserField::clear("Throwaway Reader"));
        settings.status_url = None;
    });

    let [loan, purchase, clear] = [issue_sample(now), purchase, clear_name_without_status]
        .map(|record| render(&record, &credentials).unwrap());
    for rendered in [&loan, &purchase, &clear] {
        assert!(schema_valid(&schema, &rendered.bytes));
    }

    assert!(tree(&purchase).get("rights").is_none());
    let clear = tree(&clear);
    assert_eq!(clear["user"]["name"], "Throwaway Reader");
    assert_eq!(clear["user"]["encrypted"], json!(["email"]));
    assert!(link(&clear, "status").is_none());
}

#[test]
fn signature_verifies_independently() {
    let now = now();
    let credentials = provider_credentials(now);
    let rendered = render(&issue_sample(now), &credentials).unwrap();
    let mut licence = tree(&rendered);

    assert!(signature_holds(&rendered.bytes));
    assert_eq!(
        base64_decode(text(&licence["signature"]["certificate"])),
        shared_chain().provider.certificate_der
    );
    assert_eq!(
        licence["signature"]["algorithm"],
        "http://www.w3.org/2001/04/xmldsig-more#rsa-sha256"
    );
    assert_eq!(
        rendered.certificate_sha256,
        credentials[0].certificate_sha256()
    );
    assert_eq!(rendered.credential, CredentialChoice::IssuedAndUpdated);
    assert_eq!(rendered.bytes, rendered.document.to_json_bytes());

    let mut end = text(&licence["rights"]["end"]).to_owned().into_bytes();
    let digit = end.len() - 2;
    end[digit] = if end[digit] == b'0' { b'1' } else { b'0' };
    licence["rights"]["end"] = Value::String(String::from_utf8(end).unwrap());
    assert!(!signature_holds(&serde_json::to_vec(&licence).unwrap()));

    let escaped = issue_edited(now, |request, _| {
        request.user.name = Some(UserField::clear("Zoë \"Z\" \\ / \u{7f} 読者 😀"));
    });
    let rendered = render(&escaped, &credentials).unwrap();
    assert!(signature_holds(&rendered.bytes));
}

#[test]
fn values_decrypt_from_the_document() {
    let now = now();
    let record = issue_sample(now);
    let licence = tree(&render(&record, &provider_credentials(now)).unwrap());
    let decrypt = |value: &Value| {
        independent_decrypt(user_key().expose_secret(), &base64_decode(text(value)))
    };

    let encryption = &licence["encryption"];
    assert_eq!(
        decrypt(&encryption["content_key"]["encrypted_value"]),
        CONTENT_KEY
    );
    assert_eq!(licence["id"], record.id.as_str());
    assert_eq!(
        decrypt(&encryption["user_key"]["key_check"]),
        record.id.as_str().as_bytes()
    );
    assert_eq!(decrypt(&licence["user"]["email"]), b"reader@example.org");
    assert_eq!(decrypt(&licence["user"]["name"]), b"Throwaway Reader");
    assert_eq!(licence["user"]["encrypted"], json!(["email", "name"]));
    assert_eq!(licence["user"]["id"], "user-1");
}

#[test]
fn wire_format() {
    let now = now();
    let mut record = issue_sample(now);
    record.updated = Some(at(now + Duration::minutes(1)));
    let licence = tree(&render(&record, &provider_credentials(now)).unwrap());

    for date in [
        &licence["issued"],
        &licence["updated"],
        &licence["rights"]["start"],
        &licence["rights"]["end"],
    ] {
        let date = text(date);
        let shape = b"0000-00-00T00:00:00Z";
        assert!(
            date.len() == shape.len()
                && date.bytes().zip(shape).all(|(byte, &shape)| {
                    if shape == b'0' {
                        byte.is_ascii_digit()
                    } else {
                        byte == shape
                    }
                }),
            "{date}"
        );
    }

    let publication = link(&licence, "publication").unwrap();
    assert_eq!(publication["type"], "application/epub+zip");
    assert_eq!(publication["title"], "Sample");
    assert_eq!(publication["length"].as_u64(), Some(4096));
    assert_eq!(base64_decode(text(&publication["hash"])), sha256(b"sample"));
    for link in licence["links"].as_array().unwrap() {
        assert!(link.get("templated").is_none());
    }
    assert_eq!(
        link(&licence, "hint").unwrap()["href"],
        format!("https://provider.example/hint/{}", record.id)
    );
}

#[test]
fn deterministic() {
    let now = now();
    let credentials = provider_credentials(now);
    let mut record = issue_sample(now);
    let first = render(&record, &credentials).unwrap();
    assert_eq!(render(&record, &credentials).unwrap(), first);
    assert_eq!(
        render(&record, &provider_credentials(now)).unwrap().bytes,
        first.bytes
    );

    record.rights.end = Some(at(now + Duration::days(21)));
    record.updated = Some(at(now + Duration::hours(1)));
    let renewed = render(&record, &credentials).unwrap();

    let members = |rendered: &RenderedLicense| -> Map<String, Value> {
        tree(rendered).as_object().unwrap().clone()
    };
    let (mut before, mut after) = (members(&first), members(&renewed));
    for changed in ["updated", "rights", "signature"] {
        assert_ne!(before.remove(changed), after.remove(changed), "{changed}");
    }
    assert!(before.contains_key("encryption"));
    assert_eq!(before, after);
}

fn day(year: i32, month: Month) -> OffsetDateTime {
    Date::from_calendar_date(year, month, 1)
        .unwrap()
        .midnight()
        .assume_utc()
}

fn provider_valid(from: OffsetDateTime, to: OffsetDateTime) -> TestCertificate {
    chain_with(&ChainOptions {
        provider_not_before: from,
        provider_not_after: to,
    })
    .provider
}

fn check_choice(
    record: &mut LicenseRecord,
    credentials: &[SigningCredential],
    issued: OffsetDateTime,
    updated: Option<OffsetDateTime>,
    expected: Option<([u8; 32], CredentialChoice)>,
) {
    record.issued = at(issued);
    record.updated = updated.map(at);
    let chosen = choose_credential(credentials, record.issued, record.updated);
    let rendered = render(record, credentials);
    let case = format!("issued {issued}, updated {updated:?}");
    let Some((fingerprint, choice)) = expected else {
        assert!(
            matches!(chosen, Err(RenderError::NoValidCredential)),
            "{case}"
        );
        assert!(
            matches!(rendered, Err(RenderError::NoValidCredential)),
            "{case}"
        );
        return;
    };
    let (credential, step) = chosen.unwrap();
    assert_eq!(
        (credential.certificate_sha256(), step),
        (fingerprint, choice),
        "{case}"
    );
    let rendered = rendered.unwrap();
    assert_eq!(
        (rendered.certificate_sha256, rendered.credential),
        (fingerprint, choice),
        "{case}"
    );
    assert_eq!(
        rendered.document.signature().certificate(),
        credential.certificate_der(),
        "{case}"
    );
    assert!(signature_holds(&rendered.bytes), "{case}");
}

#[test]
fn credential_choice() {
    use CredentialChoice::{IssuedAndUpdated, UpdatedOnly};
    let (a_from, a_to) = (day(2030, Month::January), day(2031, Month::January));
    let (b_from, b_to) = (day(2030, Month::June), day(2032, Month::January));
    let a = provider_valid(a_from, a_to);
    let b = provider_valid(b_from, b_to);
    let a_b = [credential(&a, a_from), credential(&b, b_from)];
    let b_a = [credential(&b, b_from), credential(&a, a_from)];
    let only_a = &a_b[..1];
    let (a_print, b_print) = (a_b[0].certificate_sha256(), a_b[1].certificate_sha256());
    assert_ne!(a_print, b_print);

    let march = day(2030, Month::March);
    let july = day(2030, Month::July);
    let august = day(2030, Month::August);
    let second = Duration::SECOND;
    let mut record = issue_sample(now());
    let mut check = |credentials: &[SigningCredential], issued, updated, expected| {
        check_choice(&mut record, credentials, issued, updated, expected);
    };

    check(&a_b, march, None, Some((a_print, IssuedAndUpdated)));
    check(
        &a_b,
        march,
        Some(day(2031, Month::June)),
        Some((b_print, UpdatedOnly)),
    );
    check(&a_b, july, Some(august), Some((a_print, IssuedAndUpdated)));
    check(&b_a, july, Some(august), Some((b_print, IssuedAndUpdated)));
    let step_one_over_the_callers_order = Some((a_print, IssuedAndUpdated));
    check(&b_a, march, Some(august), step_one_over_the_callers_order);
    check(&a_b, march, Some(day(2032, Month::June)), None);
    check(&[], march, None, None);

    check(only_a, a_from, None, Some((a_print, IssuedAndUpdated)));
    check(only_a, a_to, None, Some((a_print, IssuedAndUpdated)));
    check(
        only_a,
        a_from,
        Some(a_to),
        Some((a_print, IssuedAndUpdated)),
    );
    check(only_a, a_from - second, None, None);
    check(only_a, a_to + second, None, None);
    check(
        only_a,
        a_from - second,
        Some(a_from),
        Some((a_print, UpdatedOnly)),
    );
    check(only_a, a_to, Some(a_to + second), None);
}

fn broken_records(record: &LicenseRecord) -> [LicenseRecord; 3] {
    let mut no_email = record.clone();
    no_email.materials[0].email = None;
    let mut control_character = record.clone();
    control_character.text_hint = "The throwaway passphrase\u{2028}".to_owned();
    let mut not_a_uri = record.clone();
    not_a_uri.hint_url = "provider.example/hint/user-1".to_owned();
    [no_email, control_character, not_a_uri]
}

#[test]
fn render_errors() {
    let now = now();
    let credentials = provider_credentials(now);
    let record = issue_sample(now);

    assert!(matches!(
        render_license(
            &record,
            "https://provider.example/profiles/unknown",
            &credentials
        ),
        Err(RenderError::Record(RecordError::UnknownProfile))
    ));
    let [no_email, control_character, not_a_uri] =
        broken_records(&record).map(|record| render(&record, &credentials));
    assert!(matches!(
        no_email,
        Err(RenderError::Record(RecordError::MissingEncryptedValue {
            field: "user.email"
        }))
    ));
    assert!(matches!(
        control_character,
        Err(RenderError::Record(RecordError::Build(
            BuildError::ForbiddenCharacter { .. }
        )))
    ));
    assert!(matches!(
        not_a_uri,
        Err(RenderError::Record(RecordError::Build(
            BuildError::NotUri { .. }
        )))
    ));
}

#[test]
fn debug_redacts() {
    let now = now();
    let credentials = provider_credentials(now);
    let record = issue_sample(now);
    let rendered = render(&record, &credentials).unwrap();
    let licence = tree(&rendered);

    let mut shown = vec![format!("{rendered:?}"), format!("{rendered:#?}")];
    let mut errors = vec![
        render(&record, &[]).unwrap_err(),
        render_license(&record, "reader@example.org", &credentials).unwrap_err(),
    ];
    errors.extend(broken_records(&record).map(|record| render(&record, &credentials).unwrap_err()));
    for error in errors {
        shown.push(format!("{error:?} {error}"));
    }

    let licence_in_a_derived_debug = format!("{:?}", rendered.bytes);
    let mut secrets = vec![
        record.id.as_str().to_owned(),
        "user-1".to_owned(),
        "reader@example.org".to_owned(),
        "Throwaway Reader".to_owned(),
        "The throwaway passphrase".to_owned(),
        "provider.example/hint".to_owned(),
        "provider.example/publications".to_owned(),
        licence_in_a_derived_debug,
    ];
    for value in [
        &licence["encryption"]["content_key"]["encrypted_value"],
        &licence["encryption"]["user_key"]["key_check"],
        &licence["user"]["email"],
        &licence["user"]["name"],
        &licence["signature"]["value"],
    ] {
        let bytes = base64_decode(text(value));
        let in_a_derived_debug = format!("{bytes:?}");
        secrets.extend([
            text(value).to_owned(),
            hex::encode(&bytes),
            in_a_derived_debug,
        ]);
    }

    for text in &shown {
        for secret in &secrets {
            assert!(!text.contains(secret.as_str()), "{text}");
        }
    }
}

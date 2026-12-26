//! Tests of `lcp_license::issue` and `lcp_license::record`: the record that issuing gives, its
//! values decrypted by an independent decryptor, the profile and rights checks, refused and hostile
//! values, and what `Debug` and errors show.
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
use lcp_crypto::profile::{
    AES256_CBC_URI, BASIC_PROFILE_URI, BasicProfile, ProfileError, ProfileSpec, Profiles,
    SHA256_URI, UserKeyDerivation,
};
use lcp_crypto::secret::{LicenseKey, UserKey};
use lcp_license::issue::{IssueError, IssueRequest, IssueSettings, UserField, issue};
use lcp_license::record::{
    FieldState, LicenseId, LicenseKind, LicenseRecord, LoanTerms, ProfileMaterial, PublicationLink,
    RecordError, Rights, StoredStatus, UserRecord,
};
use lcp_protocol::build_error::BuildError;
use lcp_protocol::timestamp::Timestamp;
use lcp_test_support::certs::shared_chain;
use proptest::prelude::*;
use serde_json::json;
use time::{Date, Duration, Month, OffsetDateTime};

const EXPERIMENTAL: ProfileSpec = ProfileSpec {
    uri: "https://provider.example/profiles/experimental",
    legacy: false,
    experimental: true,
    ..ProfileSpec::BASIC
};

const LEGACY_TEST: ProfileSpec = ProfileSpec {
    uri: "https://provider.example/profiles/legacy-test",
    ..ProfileSpec::BASIC
};

struct ExperimentalProfile;

impl UserKeyDerivation for ExperimentalProfile {
    fn spec(&self) -> &ProfileSpec {
        &EXPERIMENTAL
    }

    fn derive(&self, user_key: &UserKey) -> Result<LicenseKey, ProfileError> {
        Ok(LicenseKey::from_bytes(sha256(user_key.expose_secret())))
    }
}

struct LegacyTestProfile;

impl LegacyTestProfile {
    fn key(user_key: &UserKey) -> [u8; 32] {
        sha256(
            &[
                b"lcp-license test profile",
                user_key.expose_secret().as_slice(),
            ]
            .concat(),
        )
    }
}

impl UserKeyDerivation for LegacyTestProfile {
    fn spec(&self) -> &ProfileSpec {
        &LEGACY_TEST
    }

    fn derive(&self, user_key: &UserKey) -> Result<LicenseKey, ProfileError> {
        Ok(LicenseKey::from_bytes(Self::key(user_key)))
    }
}

struct FailingProfile;

impl UserKeyDerivation for FailingProfile {
    fn spec(&self) -> &ProfileSpec {
        &ProfileSpec::BASIC
    }

    fn derive(&self, _: &UserKey) -> Result<LicenseKey, ProfileError> {
        Err(ProfileError::Derivation {
            reason: "the test profile always fails",
        })
    }
}

fn profiles(list: Vec<Box<dyn UserKeyDerivation>>) -> Profiles {
    let mut profiles = Profiles::new();
    for profile in list {
        profiles.register(profile).unwrap();
    }
    profiles
}

fn now() -> OffsetDateTime {
    OffsetDateTime::now_utc()
}

fn before_year_zero() -> OffsetDateTime {
    Date::from_calendar_date(-1, Month::January, 1)
        .unwrap()
        .midnight()
        .assume_utc()
}

fn try_issue(
    request: IssueRequest,
    profiles: &Profiles,
    settings: &IssueSettings,
    now: OffsetDateTime,
) -> Result<LicenseRecord, IssueError> {
    issue(
        request,
        &content_key(),
        &user_key(),
        profiles,
        settings,
        now,
    )
}

/// Issues the sample request after `edit`, with the basic profile.
fn issue_edited(edit: impl FnOnce(&mut IssueRequest)) -> Result<LicenseRecord, IssueError> {
    let now = now();
    let mut request = sample_request(now);
    edit(&mut request);
    try_issue(request, &basic_profiles(), &settings(), now)
}

fn default_material(record: &LicenseRecord) -> &ProfileMaterial {
    record.material(record.default_profile().unwrap()).unwrap()
}

fn ciphertext<'a>(material: &'a mut ProfileMaterial, field: &str) -> &'a mut Option<Vec<u8>> {
    match field {
        "user.email" => &mut material.email,
        _ => &mut material.name,
    }
}

fn state_of<'a>(user: &'a mut UserRecord, field: &str) -> &'a mut Option<FieldState> {
    match field {
        "user.email" => &mut user.email,
        _ => &mut user.name,
    }
}

#[test]
fn issues_a_record() {
    let now = now();
    let request = sample_request(now);
    let record = issue_sample(now);

    assert_eq!(record.publication_id, request.publication_id);
    assert_eq!(record.publication, request.publication);
    assert_eq!(record.kind, request.kind);
    assert_eq!(record.rights, request.rights);
    assert_eq!(record.reference, request.reference);
    assert_eq!(record.text_hint, request.text_hint);
    assert_eq!(record.user.id, request.user.id);
    assert_eq!(record.user.email, Some(FieldState::Encrypted));
    assert_eq!(record.user.name, Some(FieldState::Encrypted));
    assert_eq!(record.provider, settings().provider);

    assert_eq!(record.issued, Timestamp::from_datetime(now).unwrap());
    assert_eq!(record.issued.as_datetime().nanosecond(), 0);
    assert_eq!(record.updated, None);
    assert_eq!(record.status, StoredStatus::Ready);
    assert_eq!(record.status_updated, record.issued);
    assert_eq!(record.version, 1);
    assert_eq!(record.ended_at, None);

    let id = record.id.as_str();
    assert_eq!(LicenseId::parse(id).unwrap(), record.id);
    assert_eq!(record.id.to_string(), id);
    assert_eq!(id.chars().nth(14), Some('4'));
    assert!(matches!(id.chars().nth(19), Some('8' | '9' | 'a' | 'b')));
    assert_eq!(
        record.hint_url,
        format!("https://provider.example/hint/{id}")
    );
    assert_eq!(
        record.status_url,
        Some(format!("https://provider.example/lsd/{id}"))
    );

    let second = issue_sample(now);
    assert_ne!(record.id, second.id);
    assert_ne!(
        default_material(&record).content_key,
        default_material(&second).content_key
    );
}

#[test]
fn material_decrypts_independently() {
    let now = now();
    let record = issue_sample(now);
    assert_eq!(record.materials.len(), 1);
    assert_eq!(record.default_profile(), Some(BASIC_PROFILE_URI));
    let material = default_material(&record);
    assert_eq!(material.content_key_algorithm, AES256_CBC_URI);
    assert_eq!(material.user_key_algorithm, SHA256_URI);
    assert_eq!(material.content_key.len(), 64);

    let key = *user_key().expose_secret();
    assert_eq!(
        independent_decrypt(&key, &material.content_key),
        CONTENT_KEY
    );
    assert_eq!(
        independent_decrypt(&key, &material.key_check),
        record.id.as_str().as_bytes()
    );
    assert_eq!(
        independent_decrypt(&key, material.email.as_deref().unwrap()),
        b"reader@example.org"
    );
    assert_eq!(
        independent_decrypt(&key, material.name.as_deref().unwrap()),
        b"Throwaway Reader"
    );

    let record = issue_edited(|request| {
        request.user.name = Some(UserField::clear("Throwaway Reader"));
    })
    .unwrap();
    assert_eq!(
        record.user.name,
        Some(FieldState::Clear("Throwaway Reader".to_owned()))
    );
    assert_eq!(default_material(&record).name, None);
    assert!(default_material(&record).email.is_some());
}

#[test]
fn no_user_key_in_the_record() {
    let record = issue_sample(now());
    let key = *user_key().expose_secret();
    let needles = [
        key.to_vec(),
        hex::encode(key).into_bytes(),
        hex::encode_upper(key).into_bytes(),
        base64_encode(&key).into_bytes(),
    ];

    let LicenseRecord {
        id,
        publication_id,
        reference,
        provider,
        kind: _,
        issued: _,
        updated: _,
        rights: _,
        publication,
        hint_url,
        status_url,
        text_hint,
        user,
        materials,
        status: _,
        status_updated: _,
        version: _,
        ended_at: _,
    } = &record;
    let PublicationLink {
        href,
        media_type,
        title,
        length: _,
        sha256,
    } = publication;
    let UserRecord {
        id: user_id,
        email,
        name,
    } = user;
    let mut held: Vec<&[u8]> = [
        id.as_str(),
        publication_id,
        provider,
        href,
        media_type,
        hint_url,
        text_hint,
    ]
    .into_iter()
    .chain(
        [reference, title, status_url, user_id]
            .into_iter()
            .flatten()
            .map(String::as_str),
    )
    .map(str::as_bytes)
    .collect();
    held.push(sha256);
    for state in [email, name].into_iter().flatten() {
        if let FieldState::Clear(value) = state {
            held.push(value.as_bytes());
        }
    }
    for material in materials {
        let ProfileMaterial {
            profile,
            content_key_algorithm,
            user_key_algorithm,
            content_key,
            key_check,
            email,
            name,
        } = material;
        held.extend([
            profile.as_bytes(),
            content_key_algorithm.as_bytes(),
            user_key_algorithm.as_bytes(),
            content_key.as_slice(),
            key_check.as_slice(),
        ]);
        held.extend([email, name].into_iter().flatten().map(Vec::as_slice));
    }

    for needle in &needles {
        for bytes in &held {
            assert!(!bytes.windows(needle.len()).any(|window| window == needle));
        }
    }
}

#[test]
fn second_profile() {
    let now = now();
    for list in [
        vec![
            Box::new(BasicProfile) as Box<dyn UserKeyDerivation>,
            Box::new(ExperimentalProfile),
        ],
        vec![Box::new(ExperimentalProfile), Box::new(BasicProfile)],
    ] {
        let record = try_issue(sample_request(now), &profiles(list), &settings(), now).unwrap();
        assert_eq!(record.default_profile(), Some(BASIC_PROFILE_URI));
        let uris: Vec<&str> = record
            .materials
            .iter()
            .map(|material| material.profile.as_str())
            .collect();
        assert_eq!(uris, [BASIC_PROFILE_URI, EXPERIMENTAL.uri]);

        let material = record.material(EXPERIMENTAL.uri).unwrap();
        let key = sha256(user_key().expose_secret());
        assert_eq!(
            independent_decrypt(&key, &material.content_key),
            CONTENT_KEY
        );
        assert_eq!(
            independent_decrypt(&key, &material.key_check),
            record.id.as_str().as_bytes()
        );
        assert_eq!(
            independent_decrypt(&key, material.email.as_deref().unwrap()),
            b"reader@example.org"
        );
        assert_eq!(
            independent_decrypt(&key, material.name.as_deref().unwrap()),
            b"Throwaway Reader"
        );
        assert!(record.unsigned(EXPERIMENTAL.uri).is_ok());
    }

    let registry = profiles(vec![Box::new(BasicProfile), Box::new(ExperimentalProfile)]);
    let settings = IssueSettings {
        default_profile: EXPERIMENTAL.uri.to_owned(),
        ..settings()
    };
    assert!(matches!(
        try_issue(sample_request(now), &registry, &settings, now),
        Err(IssueError::DefaultProfileNotLegacy)
    ));
}

#[test]
fn profile_gate() {
    let now = now();
    let allowed = settings();
    let refused = IssueSettings {
        allow_test_profile: false,
        ..settings()
    };
    let legacy_default = IssueSettings {
        default_profile: LEGACY_TEST.uri.to_owned(),
        ..refused.clone()
    };

    assert!(matches!(
        try_issue(sample_request(now), &Profiles::new(), &allowed, now),
        Err(IssueError::NoProfile)
    ));
    assert!(matches!(
        try_issue(
            sample_request(now),
            &profiles(vec![Box::new(LegacyTestProfile)]),
            &allowed,
            now
        ),
        Err(IssueError::UnknownDefaultProfile)
    ));
    assert!(matches!(
        try_issue(sample_request(now), &basic_profiles(), &refused, now),
        Err(IssueError::TestProfileNotAllowed)
    ));
    let both = profiles(vec![Box::new(LegacyTestProfile), Box::new(BasicProfile)]);
    assert!(matches!(
        try_issue(sample_request(now), &both, &legacy_default, now),
        Err(IssueError::TestProfileNotAllowed)
    ));

    let legacy_only = profiles(vec![Box::new(LegacyTestProfile)]);
    let record = try_issue(sample_request(now), &legacy_only, &legacy_default, now).unwrap();
    assert_eq!(record.default_profile(), Some(LEGACY_TEST.uri));
    let key = LegacyTestProfile::key(&user_key());
    assert_eq!(
        independent_decrypt(&key, &default_material(&record).content_key),
        CONTENT_KEY
    );

    assert!(matches!(
        try_issue(
            sample_request(now),
            &profiles(vec![Box::new(FailingProfile)]),
            &allowed,
            now
        ),
        Err(IssueError::Profile(ProfileError::Derivation { .. }))
    ));
}

#[test]
fn kind_and_rights() {
    let now = now();
    let at = |offset: Duration| Timestamp::from_datetime(now + offset).unwrap();
    let loan = |max_end, renew_period| {
        LicenseKind::Loan(LoanTerms {
            max_end,
            renew_period,
        })
    };
    let issue_with = |kind: LicenseKind, rights: Rights| {
        let mut request = sample_request(now);
        request.kind = kind;
        request.rights = rights;
        try_issue(request, &basic_profiles(), &settings(), now)
    };
    let ending = |start, end| Rights {
        start,
        end,
        ..Rights::default()
    };
    let start = Some(at(Duration::days(-1)));
    let last = at(Duration::days(14));
    let end = Some(last);
    let terms = loan(at(Duration::days(40)), Duration::days(7));

    for kind in [terms, LicenseKind::Purchase] {
        assert!(matches!(
            issue_with(kind, ending(end, start)),
            Err(IssueError::EndBeforeStart)
        ));
    }
    assert!(matches!(
        issue_with(terms, ending(start, None)),
        Err(IssueError::LoanWithoutEnd)
    ));
    assert!(matches!(
        issue_with(
            loan(at(Duration::days(13)), Duration::days(7)),
            ending(start, end)
        ),
        Err(IssueError::MaxEndBeforeEnd)
    ));
    for period in [
        Duration::ZERO,
        Duration::days(-1),
        Duration::milliseconds(-500),
    ] {
        assert!(matches!(
            issue_with(loan(at(Duration::days(40)), period), ending(start, end)),
            Err(IssueError::RenewPeriodNotPositive)
        ));
    }
    for period in [
        Duration::NANOSECOND,
        Duration::milliseconds(500),
        Duration::days(7) + Duration::NANOSECOND,
    ] {
        assert!(matches!(
            issue_with(loan(at(Duration::days(40)), period), ending(start, end)),
            Err(IssueError::RenewPeriodNotWholeSeconds)
        ));
    }
    assert!(matches!(
        issue_with(LicenseKind::Purchase, ending(start, end)),
        Err(IssueError::PurchaseWithEnd)
    ));

    let purchase = issue_with(LicenseKind::Purchase, Rights::default()).unwrap();
    assert_eq!(purchase.kind, LicenseKind::Purchase);
    issue_with(terms, ending(end, end)).unwrap();
    issue_with(loan(last, Duration::SECOND), ending(None, end)).unwrap();

    let ended = Some(at(Duration::days(-5)));
    let record = issue_with(terms, ending(Some(at(Duration::days(-10))), ended)).unwrap();
    assert_eq!(record.rights.end, ended);

    let most = i64::MAX.unsigned_abs();
    for over in [most + 1, u64::MAX] {
        for (field, result) in [
            (
                "rights.print",
                issue_edited(|request| request.rights.print = Some(over)),
            ),
            (
                "rights.copy",
                issue_edited(|request| request.rights.copy = Some(over)),
            ),
            (
                "publication.length",
                issue_edited(|request| request.publication.length = over),
            ),
        ] {
            assert!(
                matches!(result, Err(IssueError::ValueOutOfRange { field: named }) if named == field),
                "{field}"
            );
        }
    }
    let record = issue_edited(|request| {
        request.rights.print = Some(most);
        request.rights.copy = Some(most);
        request.publication.length = most;
    })
    .unwrap();
    assert_eq!(record.rights.print, Some(most));
    assert_eq!(record.rights.copy, Some(most));
    assert_eq!(record.publication.length, most);
}

#[test]
fn refused_values() {
    for hostile in [
        "Throwaway\nReader",
        "\0",
        "a\tb",
        "a\u{1f}b",
        "a\u{2028}b",
        "a\u{2029}b",
    ] {
        for clear in [false, true] {
            let field = UserField {
                value: hostile.to_owned(),
                clear,
            };
            let name = issue_edited(|request| request.user.name = Some(field.clone()));
            assert!(matches!(
                name,
                Err(IssueError::ForbiddenCharacter { field: "user.name" })
            ));
            let email = issue_edited(|request| request.user.email = Some(field));
            assert!(matches!(
                email,
                Err(IssueError::ForbiddenCharacter {
                    field: "user.email"
                })
            ));
        }
        let id = issue_edited(|request| request.user.id = Some(hostile.to_owned()));
        assert!(matches!(
            id,
            Err(IssueError::ForbiddenCharacter { field: "user.id" })
        ));
    }

    let build = |result: Result<LicenseRecord, IssueError>| {
        matches!(result, Err(IssueError::Record(RecordError::Build(_))))
    };
    assert!(build(issue_edited(|request| {
        request.text_hint = "a\tb".to_owned();
    })));
    assert!(build(issue_edited(|request| {
        request.publication.href = "relative/path".to_owned();
    })));
    assert!(build(issue_edited(|request| {
        request.publication.media_type = String::new();
    })));
    assert!(build(issue_edited(|request| {
        request.publication.title = Some("a\nb".to_owned());
    })));
    assert!(build(issue_edited(|request| {
        request.hint_url = "not a URI".to_owned();
    })));
    let now = now();
    let bad_provider = IssueSettings {
        provider: "not a URI".to_owned(),
        ..settings()
    };
    assert!(build(try_issue(
        sample_request(now),
        &basic_profiles(),
        &bad_provider,
        now
    )));

    for hint in [
        "https://provider.example/{user}",
        "https://provider.example/{license_id}/{user}",
        "https://provider.example/{license_id",
        "https://provider.example/license_id}",
    ] {
        assert!(matches!(
            issue_edited(|request| request.hint_url = hint.to_owned()),
            Err(IssueError::TemplateNotExpanded { field: "hint_url" })
        ));
        let bad_status = IssueSettings {
            status_url: Some(hint.to_owned()),
            ..settings()
        };
        assert!(matches!(
            try_issue(sample_request(now), &basic_profiles(), &bad_status, now),
            Err(IssueError::TemplateNotExpanded {
                field: "status_url"
            })
        ));
    }

    for shared in [
        "https://provider.example/lsd",
        "https://provider.example/lsd/license_id",
        "https://provider.example/lsd/%7Blicense_id%7D",
    ] {
        let shared_status = IssueSettings {
            status_url: Some(shared.to_owned()),
            ..settings()
        };
        assert!(matches!(
            try_issue(sample_request(now), &basic_profiles(), &shared_status, now),
            Err(IssueError::LicenseIdNotInTemplate {
                field: "status_url"
            })
        ));
    }
    let generic = "https://provider.example/hint";
    let record = issue_edited(|request| request.hint_url = generic.to_owned()).unwrap();
    assert_eq!(record.hint_url, generic);

    let no_status = IssueSettings {
        status_url: None,
        ..settings()
    };
    let record = try_issue(sample_request(now), &basic_profiles(), &no_status, now).unwrap();
    assert_eq!(record.status_url, None);
    let unsigned = unsigned_json(&record.unsigned(BASIC_PROFILE_URI).unwrap());
    let rels: Vec<&str> = unsigned["links"]
        .as_array()
        .unwrap()
        .iter()
        .map(|link| link["rel"].as_str().unwrap())
        .collect();
    assert_eq!(rels, ["publication", "hint"]);

    assert!(matches!(
        try_issue(
            sample_request(now),
            &basic_profiles(),
            &settings(),
            before_year_zero()
        ),
        Err(IssueError::Date(BuildError::DateOutOfRange))
    ));
}

#[test]
fn unsigned_checks_the_record() {
    let record = issue_sample(now());
    assert_eq!(
        record.unsigned(EXPERIMENTAL.uri).unwrap_err(),
        RecordError::UnknownProfile
    );

    for field in ["user.email", "user.name"] {
        let mut missing = record.clone();
        *ciphertext(&mut missing.materials[0], field) = None;
        assert_eq!(
            missing.unsigned(BASIC_PROFILE_URI).unwrap_err(),
            RecordError::MissingEncryptedValue { field }
        );

        for state in [Some(FieldState::Clear("in clear".to_owned())), None] {
            let mut unexpected = record.clone();
            *state_of(&mut unexpected.user, field) = state;
            assert_eq!(
                unexpected.unsigned(BASIC_PROFILE_URI).unwrap_err(),
                RecordError::UnexpectedEncryptedValue { field }
            );
        }
    }

    let mut hostile = record.clone();
    hostile.text_hint = "a\nb".to_owned();
    assert!(matches!(
        hostile.unsigned(BASIC_PROFILE_URI),
        Err(RecordError::Build(BuildError::ForbiddenCharacter { .. }))
    ));
    let mut empty = record.clone();
    empty.materials[0].content_key.clear();
    assert!(matches!(
        empty.unsigned(BASIC_PROFILE_URI),
        Err(RecordError::Build(BuildError::Empty { .. }))
    ));

    let unsigned = unsigned_json(&record.unsigned(BASIC_PROFILE_URI).unwrap());
    let id = record.id.as_str();
    assert_eq!(
        unsigned["links"],
        json!([
            {
                "rel": "publication",
                "href": "https://provider.example/publications/sample.epub",
                "type": "application/epub+zip",
                "title": "Sample",
                "length": 4096,
                // `printf sample | openssl dgst -sha256 -binary | base64`
                "hash": "ryvb4aqbbsHireHWlPQfxxqDHQJo6YkVYhE9imKt0b8=",
            },
            {
                "rel": "status",
                "href": format!("https://provider.example/lsd/{id}"),
                "type": "application/vnd.readium.license.status.v1.0+json",
            },
            {
                "rel": "hint",
                "href": format!("https://provider.example/hint/{id}"),
                "type": "text/html",
            },
        ])
    );
    assert_eq!(unsigned["id"], id);
    assert_eq!(unsigned["encryption"]["profile"], BASIC_PROFILE_URI);
    assert_eq!(unsigned["user"]["encrypted"], json!(["email", "name"]));
}

#[test]
fn a_record_gives_a_valid_license() {
    let now = now();
    let record = issue_sample(now);
    let credential = credential(&shared_chain().provider, now);
    let licence = sign_record(&record, &credential);

    assert!(schema_valid(&license_schema(), &licence));
    let json: serde_json::Value = serde_json::from_slice(&licence).unwrap();
    assert!(independent_verify(
        credential.certificate_der(),
        &independent_canonical(&licence),
        &base64_decode(json["signature"]["value"].as_str().unwrap()),
    ));
}

#[test]
fn license_ids() {
    let id = LicenseId::generate().unwrap();
    assert_eq!(LicenseId::parse(id.as_str()).unwrap(), id);
    let valid = "a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3d";
    assert_eq!(LicenseId::parse(valid).unwrap().as_str(), valid);

    for refused in [
        "",
        "A6A4B6A0-3C5A-4A1F-9D1E-7A3B0B1F2C3D",
        "a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3",
        "a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3d0",
        "a6a4b6a03-c5a-4a1f-9d1e-7a3b0b1f2c3d",
        "a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3g",
        "a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2é3",
        "a6a4b6a0-3c5a-4a1f-9d1e-7a3b0b1f2c3 ",
    ] {
        assert_eq!(
            LicenseId::parse(refused),
            Err(RecordError::InvalidLicenseId),
            "{refused}"
        );
    }
}

proptest! {
    #[test]
    fn no_license_id_text_panics(text in r"\PC{0,48}|[0-9a-f-]{36}") {
        if let Ok(id) = LicenseId::parse(&text) {
            prop_assert_eq!(id.as_str(), text);
        }
    }

    #[test]
    fn no_request_text_panics(
        name in r"\PC{0,40}|(.|\n){0,8}",
        hint in r"\PC{0,40}|https://ex\.org/(\{|\}|%|license_id|é){0,6}",
        url in r"\PC{0,40}|https://ex\.org/(\{|\}|%|license_id|é){0,6}|https://ex\.org/(\{license_id\}|a){0,4}",
        media_type in r"\PC{0,20}",
    ) {
        let result = issue_edited(|request| {
            request.user.name = Some(UserField::encrypted(name.clone()));
            request.text_hint = hint.clone();
            request.hint_url = url.clone();
            request.publication.media_type = media_type.clone();
        });
        if let Ok(record) = result {
            let value = default_material(&record).name.as_deref().unwrap();
            let decrypted = independent_decrypt(user_key().expose_secret(), value);
            prop_assert_eq!(decrypted, name.as_bytes());
            prop_assert!(record.unsigned(BASIC_PROFILE_URI).is_ok());
        }
    }
}

#[test]
fn debug_redacts() {
    let now = now();
    let record = issue_sample(now);
    let clear = issue_edited(|request| {
        request.user.email = Some(UserField::clear("reader@example.org"));
        request.user.name = Some(UserField::clear("Throwaway Reader"));
    })
    .unwrap();
    let material = default_material(&record);
    let request = sample_request(now);

    let mut shown = vec![
        format!("{record:?}"),
        format!("{record:#?}"),
        format!("{clear:#?}"),
        format!("{request:#?}"),
        format!("{material:?}"),
        format!("{material:#?}"),
        format!("{:#?}", request.user),
        format!("{:#?}", request.user.name),
        format!("{:#?}", clear.user),
        format!("{:#?}", clear.user.name),
        format!("{:?}", record.id),
        format!("{:?}", record.publication),
    ];

    let loan = |max_end| {
        LicenseKind::Loan(LoanTerms {
            max_end,
            renew_period: Duration::ZERO,
        })
    };
    let errors = [
        try_issue(sample_request(now), &Profiles::new(), &settings(), now),
        try_issue(
            sample_request(now),
            &profiles(vec![Box::new(LegacyTestProfile)]),
            &settings(),
            now,
        ),
        try_issue(
            sample_request(now),
            &profiles(vec![Box::new(ExperimentalProfile)]),
            &IssueSettings {
                default_profile: EXPERIMENTAL.uri.to_owned(),
                ..settings()
            },
            now,
        ),
        try_issue(
            sample_request(now),
            &basic_profiles(),
            &IssueSettings {
                allow_test_profile: false,
                ..settings()
            },
            now,
        ),
        issue_edited(|request| {
            request.rights.end = Some(Timestamp::from_datetime(now - Duration::days(2)).unwrap())
        }),
        issue_edited(|request| request.rights.end = None),
        issue_edited(|request| request.kind = loan(record.issued)),
        issue_edited(|request| {
            request.kind = loan(Timestamp::from_datetime(now + Duration::days(40)).unwrap())
        }),
        issue_edited(|request| request.kind = LicenseKind::Purchase),
        issue_edited(|request| request.user.name = Some(UserField::clear("Throwaway Reader\n"))),
        issue_edited(|request| {
            request.hint_url = "https://provider.example/hint/{license_id}/{user-1}".to_owned();
        }),
        issue_edited(|request| request.text_hint = "The throwaway passphrase\t".to_owned()),
        try_issue(
            sample_request(now),
            &profiles(vec![Box::new(FailingProfile)]),
            &settings(),
            now,
        ),
        try_issue(
            sample_request(now),
            &basic_profiles(),
            &settings(),
            before_year_zero(),
        ),
        issue_edited(|request| {
            request.kind = LicenseKind::Loan(LoanTerms {
                max_end: Timestamp::from_datetime(now + Duration::days(40)).unwrap(),
                renew_period: Duration::NANOSECOND,
            })
        }),
        issue_edited(|request| request.rights.print = Some(u64::MAX)),
        try_issue(
            sample_request(now),
            &basic_profiles(),
            &IssueSettings {
                status_url: Some("https://provider.example/lsd/user-1".to_owned()),
                ..settings()
            },
            now,
        ),
    ];
    let variants = [
        "NoProfile",
        "UnknownDefaultProfile",
        "DefaultProfileNotLegacy",
        "TestProfileNotAllowed",
        "EndBeforeStart",
        "LoanWithoutEnd",
        "MaxEndBeforeEnd",
        "RenewPeriodNotPositive",
        "PurchaseWithEnd",
        "ForbiddenCharacter",
        "TemplateNotExpanded",
        "Record",
        "Profile",
        "Date",
        "RenewPeriodNotWholeSeconds",
        "ValueOutOfRange",
        "LicenseIdNotInTemplate",
    ];
    assert_eq!(errors.len(), variants.len());
    for (error, variant) in errors.into_iter().zip(variants) {
        let error = error.unwrap_err();
        assert!(format!("{error:?}").starts_with(variant), "{variant}");
        shown.push(format!("{error:?} {error}"));
    }
    let mut broken = record.clone();
    broken.materials[0].name = None;
    for error in [
        LicenseId::parse("user-1").unwrap_err(),
        record.unsigned("reader@example.org").unwrap_err(),
        broken.unsigned(BASIC_PROFILE_URI).unwrap_err(),
    ] {
        shown.push(format!("{error:?} {error}"));
    }

    let id = record.id.as_str().to_owned();
    let mut secrets = vec![
        id,
        clear.id.as_str().to_owned(),
        "user-1".to_owned(),
        "reader@example.org".to_owned(),
        "Throwaway Reader".to_owned(),
        "The throwaway passphrase".to_owned(),
        "provider.example/hint".to_owned(),
        "provider.example/publications".to_owned(),
        "order-1".to_owned(),
    ];
    for bytes in [
        &CONTENT_KEY[..],
        user_key().expose_secret(),
        &material.content_key,
        &material.key_check,
        material.email.as_deref().unwrap(),
        material.name.as_deref().unwrap(),
    ] {
        let list = format!("{bytes:?}");
        secrets.extend([hex::encode(bytes), base64_encode(bytes), list]);
    }

    for text in &shown {
        for secret in &secrets {
            assert!(!text.contains(secret.as_str()), "{text}");
        }
    }
}

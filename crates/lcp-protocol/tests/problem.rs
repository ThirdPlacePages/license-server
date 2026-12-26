//! Problem Details: the LSD failure types, what we write, reading as RFC 9457 §3.1 says and
//! hostile input. Expected JSON is written by hand from LSD §3.3 to §3.5 and RFC 9457.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

mod common;

use common::proper_prefixes;
use lcp_protocol::build_error::{BuildError, Field};
use lcp_protocol::json::{JsonError, JsonPointer, JsonType, Limits, Value};
use lcp_protocol::problem::{
    LsdProblem, PROBLEM_MEDIA_TYPE, ProblemDetails, ProblemType, parse_problem_details,
};
use lcp_protocol::violation::{ProtocolError, ViolationKind, Violations};
use proptest::prelude::*;

const LSD: [(LsdProblem, &str); 7] = [
    (
        LsdProblem::Registration,
        r#"{"type":"http://readium.org/license-status-document/error/registration","title":"Your device could not be registered properly.","status":400}"#,
    ),
    (
        LsdProblem::Return,
        r#"{"type":"http://readium.org/license-status-document/error/return","title":"Your publication could not be returned properly.","status":400}"#,
    ),
    (
        LsdProblem::ReturnAlready,
        r#"{"type":"http://readium.org/license-status-document/error/return/already","title":"Your publication has already been returned before.","status":403}"#,
    ),
    (
        LsdProblem::ReturnExpired,
        r#"{"type":"http://readium.org/license-status-document/error/return/expired","title":"Your publication has already expired.","status":403}"#,
    ),
    (
        LsdProblem::Renew,
        r#"{"type":"http://readium.org/license-status-document/error/renew","title":"Your publication could not be renewed properly.","status":400}"#,
    ),
    (
        LsdProblem::RenewDate,
        r#"{"type":"http://readium.org/license-status-document/error/renew/date","title":"Incorrect renewal period, your publication could not be renewed.","status":403}"#,
    ),
    (
        LsdProblem::Server,
        r#"{"type":"http://readium.org/license-status-document/error/server","title":"An unexpected error has occurred.","status":500}"#,
    ),
];

type Found = (String, &'static str, ViolationKind);

fn at(path: &str, requirement: &'static str, kind: ViolationKind) -> Found {
    (path.to_owned(), requirement, kind)
}

fn wrong(path: &str, requirement: &'static str, expected: JsonType) -> Found {
    at(path, requirement, ViolationKind::WrongType { expected })
}

fn found(violations: &Violations) -> Vec<Found> {
    violations
        .iter()
        .map(|violation| {
            (
                violation.path.to_string(),
                violation.requirement,
                violation.kind.clone(),
            )
        })
        .collect()
}

fn parse(input: &[u8]) -> Result<ProblemDetails, ProtocolError> {
    parse_problem_details(input, Limits::DEFAULT)
}

fn read(input: &str) -> ProblemDetails {
    parse(input.as_bytes()).unwrap()
}

fn written(problem: &ProblemDetails) -> String {
    String::from_utf8(problem.to_json_bytes()).unwrap()
}

#[test]
fn lsd_problems_match_the_specification() {
    for (problem, expected) in LSD {
        let details = ProblemDetails::lsd(problem);
        assert_eq!(written(&details), expected, "{problem:?}");
        assert_eq!(details.problem_type(), &ProblemType::Lsd(problem));
        assert_eq!(details.title(), Some(problem.title()));
        assert_eq!(details.status(), Some(problem.default_status()));
        assert_eq!(details.detail(), None);
        assert!(details.warnings().is_empty());
    }
    assert_eq!(PROBLEM_MEDIA_TYPE, "application/problem+json");
}

#[test]
fn statuses_follow_lsd() {
    let renew = ProblemDetails::lsd(LsdProblem::Renew)
        .with_status(422)
        .unwrap();
    assert_eq!(renew.status(), Some(422));
    assert_eq!(
        written(&renew),
        r#"{"type":"http://readium.org/license-status-document/error/renew","title":"Your publication could not be renewed properly.","status":422}"#
    );
    let server = ProblemDetails::lsd(LsdProblem::Server).with_status(503);
    assert_eq!(server.unwrap().status(), Some(503));

    for (problem, status) in [
        (ProblemDetails::lsd(LsdProblem::Registration), 422),
        (ProblemDetails::lsd(LsdProblem::Server), 404),
        (ProblemDetails::about_blank(404).unwrap(), 500),
        (read(r#"{"type":"https://example.org/p","title":"t"}"#), 400),
    ] {
        assert_eq!(problem.clone().with_status(status), Err(problem));
    }

    for (problem, _) in LSD {
        let allowed: Vec<u16> = (0..=999)
            .filter(|status| problem.allows_status(*status))
            .collect();
        let expected: Vec<u16> = match problem {
            LsdProblem::Registration | LsdProblem::Return => vec![400, 404],
            LsdProblem::ReturnAlready | LsdProblem::ReturnExpired | LsdProblem::RenewDate => {
                vec![403]
            }
            LsdProblem::Renew => (400..=499).collect(),
            LsdProblem::Server => (500..=599).collect(),
        };
        assert_eq!(allowed, expected, "{problem:?}");
    }
}

#[test]
fn with_status_keeps_other_members() {
    let renew = "http://readium.org/license-status-document/error/renew";
    let parsed = read(&format!(
        r#"{{"type":"{renew}","title":"t","status":400,"instance":"/a","balance":{{"left":1}}}}"#
    ));
    let changed = parsed.with_status(403).unwrap();
    assert!(changed.as_json().get("balance").is_some());
    assert_eq!(
        written(&changed),
        format!(
            r#"{{"type":"{renew}","title":"t","status":403,"instance":"/a","balance":{{"left":1}}}}"#
        )
    );

    let parsed = read(&format!(
        r#"{{"type":"{renew}","title":"t","detail":"old","x":1}}"#
    ));
    let changed = parsed
        .with_status(403)
        .unwrap()
        .with_detail("new".to_owned())
        .unwrap();
    assert_eq!(changed.detail(), Some("new"));
    assert_eq!(
        written(&changed),
        format!(r#"{{"type":"{renew}","title":"t","detail":"new","x":1,"status":403}}"#)
    );
}

#[test]
fn a_replaced_member_loses_its_warning() {
    let renew = "http://readium.org/license-status-document/error/renew";
    let parsed = read(&format!(
        r#"{{"type":"{renew}","status":"x","detail":1,"instance":2}}"#
    ));
    let paths = |problem: &ProblemDetails| -> Vec<String> {
        problem
            .warnings()
            .iter()
            .map(|warning| warning.path.to_string())
            .collect()
    };
    assert_eq!(
        paths(&parsed),
        ["/title", "/status", "/detail", "/instance"]
    );

    let refused = parsed.with_status(500).unwrap_err();
    assert_eq!(
        paths(&refused),
        ["/title", "/status", "/detail", "/instance"]
    );
    let changed = refused.with_status(403).unwrap();
    assert_eq!(paths(&changed), ["/title", "/detail", "/instance"]);
    let changed = changed.with_detail("new".to_owned()).unwrap();
    assert_eq!(paths(&changed), ["/title", "/instance"]);
}

#[test]
fn debug_shows_no_text_of_the_body() {
    let details = read(concat!(
        r#"{"type":"about:blank","title":"SECRET-title","detail":"SECRET-device","#,
        r#""instance":"/licenses/SECRET-licence/register","device":"SECRET-device-id"}"#,
    ));
    for shown in [format!("{details:?}"), format!("{details:#?}")] {
        assert!(!shown.contains("SECRET"), "{shown}");
    }
}

#[test]
fn about_blank_uses_reason_phrases() {
    let not_found = ProblemDetails::about_blank(404).unwrap();
    assert_eq!(
        written(&not_found),
        r#"{"type":"about:blank","title":"Not Found","status":404}"#
    );
    assert_eq!(not_found.problem_type(), &ProblemType::AboutBlank);

    for (status, phrase) in [
        (400, "Bad Request"),
        (401, "Unauthorized"),
        (403, "Forbidden"),
        (404, "Not Found"),
        (405, "Method Not Allowed"),
        (409, "Conflict"),
        (413, "Content Too Large"),
        (414, "URI Too Long"),
        (422, "Unprocessable Content"),
        (429, "Too Many Requests"),
        (503, "Service Unavailable"),
    ] {
        let details = ProblemDetails::about_blank(status).unwrap();
        assert_eq!(details.title(), Some(phrase), "{status}");
        assert_eq!(details.status(), Some(status));
    }
    for status in [0, 200, 418, 500, u16::MAX] {
        assert_eq!(ProblemDetails::about_blank(status), None, "{status}");
    }
}

#[test]
fn detail_is_checked() {
    let field = Field {
        name: "detail",
        index: None,
    };
    for forbidden in ['\u{0}', '\u{A}', '\u{1F}', '\u{2028}', '\u{2029}'] {
        let error = ProblemDetails::lsd(LsdProblem::Return)
            .with_detail(format!("SECRET-1234{forbidden}"))
            .unwrap_err();
        assert_eq!(error, BuildError::ForbiddenCharacter { field });
        assert!(!error.to_string().contains("SECRET"), "{error}");
    }

    let details = ProblemDetails::about_blank(400)
        .unwrap()
        .with_detail("The \"end\" é is not a date.".to_owned())
        .unwrap();
    assert_eq!(details.detail(), Some("The \"end\" é is not a date."));
    assert_eq!(
        written(&details),
        r#"{"type":"about:blank","title":"Bad Request","status":400,"detail":"The \"end\" é is not a date."}"#
    );
}

#[test]
fn reads_problem_details() {
    for (problem, expected) in LSD {
        let details = read(expected);
        assert_eq!(details, ProblemDetails::lsd(problem));
    }
    let own = ProblemDetails::about_blank(409)
        .unwrap()
        .with_detail("d".to_owned())
        .unwrap();
    assert_eq!(parse(&own.to_json_bytes()).unwrap(), own);

    let extended = read(r#"{"type":"about:blank","title":"t","errors":[{"field":"a"}]}"#);
    assert!(extended.as_json().get("errors").is_some());
    assert!(extended.warnings().is_empty());

    let unknown = read(r#"{"type":"https://example.org/p","title":"t"}"#);
    let expected = ProblemType::Other("https://example.org/p".to_owned());
    assert_eq!(unknown.problem_type(), &expected);
    assert!(unknown.warnings().is_empty());
}

#[test]
fn warns_on_missing_members() {
    let missing = |path| at(path, "LSD-3.1-2", ViolationKind::MissingMember);

    let details = read(r#"{"type":"about:blank"}"#);
    assert_eq!(details.title(), None);
    assert_eq!(found(details.warnings()), [missing("/title")]);

    let details = read(r#"{"title":"t"}"#);
    assert_eq!(details.problem_type(), &ProblemType::AboutBlank);
    assert_eq!(found(details.warnings()), [missing("/type")]);

    let details = read("{}");
    assert_eq!(
        found(details.warnings()),
        [missing("/type"), missing("/title")]
    );
    assert_eq!(details.status(), None);
    assert_eq!(details.detail(), None);
}

#[test]
fn ignores_members_of_the_wrong_type() {
    for value in ["null", "true", "1", "[]", "{}"] {
        let details = read(&format!(
            r#"{{"type":{value},"title":{value},"detail":{value},"instance":{value}}}"#
        ));
        assert_eq!(details.problem_type(), &ProblemType::AboutBlank, "{value}");
        assert_eq!(details.title(), None, "{value}");
        assert_eq!(details.detail(), None, "{value}");
        assert_eq!(
            found(details.warnings()),
            [
                wrong("/type", "LSD-3.1-2", JsonType::String),
                wrong("/title", "LSD-3.1-2", JsonType::String),
                wrong("/detail", "LSD-3.1-1", JsonType::String),
                wrong("/instance", "LSD-3.1-1", JsonType::String),
            ],
            "{value}"
        );
        assert_eq!(details.as_json().len(), 4);
    }

    let with_status = |status: &str| {
        read(&format!(
            r#"{{"type":"about:blank","title":"t","status":{status}}}"#
        ))
    };
    for value in [r#""400""#, "null", "true", "[]", "{}"] {
        let details = with_status(value);
        assert_eq!(details.status(), None, "{value}");
        let expected = wrong("/status", "LSD-3.1-1", JsonType::Number);
        assert_eq!(found(details.warnings()), [expected], "{value}");
        assert!(details.as_json().get("status").is_some());
    }
    for value in ["1000", "600", "99", "0", "-400", "400.5", "4e2", "65936"] {
        let details = with_status(value);
        assert_eq!(details.status(), None, "{value}");
        let expected = at("/status", "LSD-3.1-1", ViolationKind::OutOfRange);
        assert_eq!(found(details.warnings()), [expected], "{value}");
    }
    for status in [100, 599] {
        let details = with_status(&status.to_string());
        assert_eq!(details.status(), Some(status));
        assert!(details.warnings().is_empty());
    }
}

#[test]
fn reads_the_observed_server_shape() {
    for (body, problem_type) in [
        (
            r#"{"type":"about:blank","title":"Invalid request","detail":"a parameter is missing"}"#,
            ProblemType::AboutBlank,
        ),
        (
            r#"{"type":"http://readium.org/license-status-document/error/registration","title":"Error registering a device","detail":"the licence is returned"}"#,
            ProblemType::Lsd(LsdProblem::Registration),
        ),
    ] {
        let details = read(body);
        assert!(details.warnings().is_empty());
        assert_eq!(details.status(), None);
        assert_eq!(details.problem_type(), &problem_type);
    }
}

#[test]
fn refuses_non_objects() {
    for input in ["[]", "1", r#""SECRET-1234""#, "true", "null"] {
        let error = parse(input.as_bytes()).unwrap_err();
        assert!(!error.to_string().contains("SECRET"), "{error}");
        let ProtocolError::Invalid(errors) = error else {
            panic!("{input}: not refused for its root");
        };
        let expected = wrong("", "LSD-3.1-1", JsonType::Object);
        assert_eq!(found(&errors), [expected], "{input}");
    }
}

#[test]
fn refuses_hostile_input() {
    const VALID: &str = r#"{"type":"about:blank","title":"t","status":404,"detail":"é"}"#;
    let refusal = |input: &[u8]| {
        let Err(ProtocolError::Json(error)) = parse(input) else {
            panic!("not refused as JSON");
        };
        assert!(!error.to_string().contains("SECRET"), "{error}");
        error
    };
    let added = |member: &str| format!("{{{member},{}", &VALID[1..]).into_bytes();
    assert!(parse(VALID.as_bytes()).is_ok());

    let mut large = VALID.as_bytes().to_vec();
    large.resize(1_048_576, b' ');
    assert!(parse(&large).is_ok());
    large.push(b' ');
    assert_eq!(refusal(&large), JsonError::TooLarge { limit: 1_048_576 });

    let nested = |depth: usize| {
        let arrays = "[".repeat(depth) + &"]".repeat(depth);
        added(&format!(r#""x":{arrays}"#))
    };
    assert!(parse(&nested(31)).is_ok());
    assert_eq!(refusal(&nested(32)), JsonError::TooDeep { limit: 32 });

    assert_eq!(
        refusal(&added(r#""title":"SECRET-1234""#)),
        JsonError::DuplicateMember {
            path: JsonPointer::root().member("title")
        }
    );

    let mut not_utf8 = VALID.as_bytes().to_vec();
    let title = VALID.find(r#""t""#).unwrap() + 1;
    not_utf8[title] = 0xFF;
    assert_eq!(refusal(&not_utf8), JsonError::InvalidUtf8 { offset: title });

    let surrogate = added(r#""instance":"SECRET-1234\ud800""#);
    assert!(matches!(refusal(&surrogate), JsonError::Syntax { .. }));

    for prefix in proper_prefixes(VALID.as_bytes()) {
        assert!(
            matches!(parse(prefix), Err(ProtocolError::Json(_))),
            "{}",
            prefix.len()
        );
    }
}

#[test]
fn reads_any_type_and_instance_without_panicking() {
    for uri in ["%€", "https://ex.org/%€{id}", "{%€}", "", "relative", "a b"] {
        let details = read(&format!(
            r#"{{"type":"{uri}","title":"t","instance":"{uri}"}}"#
        ));
        assert_eq!(
            details.problem_type(),
            &ProblemType::Other(uri.to_owned()),
            "{uri}"
        );
        assert!(details.warnings().is_empty(), "{uri}");
        let instance = details.as_json().get("instance").and_then(Value::as_str);
        assert_eq!(instance, Some(uri));
    }
}

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic(input in proptest::collection::vec(any::<u8>(), 0..2048)) {
        let _ = parse(&input);
    }

    #[test]
    fn any_string_members_read(
        text in r"\PC{0,40}|[a-z:/{}%?#é€]{0,40}",
        status in prop_oneof![0..700_i64, any::<i64>()],
    ) {
        let text = serde_json::to_string(&text).unwrap();
        let body = format!(
            r#"{{"type":{text},"title":{text},"status":{status},"detail":{text},"instance":{text}}}"#
        );
        let details = parse(body.as_bytes()).unwrap();
        prop_assert_eq!(details.status().is_some(), (100..=599).contains(&status));
        prop_assert_eq!(parse(&details.to_json_bytes()), Ok(details));
    }
}

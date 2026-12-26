//! The canonical form of LCP §5.3 in both its forms, against vectors written by hand, and the
//! compact writer.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use std::time::{Duration, Instant};

use lcp_protocol::canonical::{CanonicalError, CanonicalForm, canonical_bytes};
use lcp_protocol::json::{JsonPointer, Limits, Value, parse};

const EXAMPLE: &str = include_str!("fixtures/readium/examples/lcp-5.3.1-document.json");
const PRINTED_CANONICAL: &str = include_str!("fixtures/readium/examples/lcp-5.3.1-canonical.json");

fn read(input: &str) -> Value {
    parse(input.as_bytes(), Limits::DEFAULT).unwrap()
}

fn canonical(input: &str, form: CanonicalForm) -> String {
    String::from_utf8(canonical_bytes(&read(input), form).unwrap()).unwrap()
}

fn compact(input: &str) -> String {
    String::from_utf8(read(input).to_json_bytes()).unwrap()
}

fn assert_in_both_forms(input: &str, expected: &str) {
    for form in CanonicalForm::ALL {
        assert_eq!(canonical(input, form), expected, "{form:?}");
    }
}

/// `"` `\` `/` U+0000 U+0001 U+0008 U+0009 U+000A U+000C U+000D U+001F U+007F U+2028 U+2029
/// U+00E9 U+1F600 `<>&`.
const EVERY_KIND_OF_CHARACTER: &str =
    r#""\"\\\/\u0000\u0001\b\t\n\f\r\u001f\u007f\u2028\u2029\u00e9\ud83d\ude00<>&""#;

#[test]
fn sorts_members_at_every_level() {
    assert_in_both_forms(
        r#"{"b":1,"a":{"d":[{"z":1,"y":{"q":0,"p":0}}],"c":true}}"#,
        r#"{"a":{"c":true,"d":[{"y":{"p":0,"q":0},"z":1}]},"b":1}"#,
    );
}

#[test]
fn keeps_array_order() {
    assert_in_both_forms("[3,1,[2,1]]", "[3,1,[2,1]]");
}

#[test]
fn removes_whitespace_and_keeps_it_in_strings() {
    assert_in_both_forms(
        " {\r\n\t\"a\" : \"  x  y \" ,\n \"b\" : [ 1 , 2 , { } , [ ] , null , false ] }\n ",
        r#"{"a":"  x  y ","b":[1,2,{},[],null,false]}"#,
    );
}

#[test]
fn sorts_by_code_point() {
    // UTF-16 code units would put U+1F600 before U+E000.
    assert_in_both_forms(
        r#"{"\u00e9":0,"z":1,"Z":2,"a":3,"\uE000":4,"\uD83D\uDE00":5}"#,
        "{\"Z\":2,\"a\":3,\"z\":1,\"\u{E9}\":0,\"\u{E000}\":4,\"\u{1F600}\":5}",
    );
}

#[test]
fn sorts_by_the_name_and_not_by_its_escaped_text() {
    let input = r#"{"A":1,"\"":2,"\u0001":3,"aa":4,"a":5}"#;
    assert_in_both_forms(input, r#"{"\u0001":3,"\"":2,"A":1,"a":5,"aa":4}"#);
}

#[test]
fn escapes_per_specification_form() {
    let expected = concat!(
        r#""\"\\/\u0000\u0001\u0008\u0009\u000A\u000C\u000D\u001F"#,
        "\u{7F}\u{2028}\u{2029}\u{E9}\u{1F600}<>&\"",
    );
    assert_eq!(
        canonical(EVERY_KIND_OF_CHARACTER, CanonicalForm::Specification),
        expected
    );
}

#[test]
fn escapes_per_observed_server_form() {
    let expected = concat!(
        r#""\"\\/\u0000\u0001\b\t\n\f\r\u001f"#,
        "\u{7F}",
        r"\u2028\u2029",
        "\u{E9}\u{1F600}<>&\"",
    );
    assert_eq!(
        canonical(EVERY_KIND_OF_CHARACTER, CanonicalForm::ObservedServer),
        expected
    );
}

#[test]
fn neither_form_is_the_short_escape_upper_hex_reading() {
    let input = r#""\n\u001f""#;
    let other_reading = r#""\n\u001F""#;
    let specification = canonical(input, CanonicalForm::Specification);
    let observed = canonical(input, CanonicalForm::ObservedServer);
    assert_eq!(specification, r#""\u000A\u001F""#);
    assert_eq!(observed, r#""\n\u001f""#);
    assert_ne!(specification, other_reading);
    assert_ne!(observed, other_reading);
}

#[test]
fn escapes_member_names_too() {
    let input = r#"{"a\"\\\n\u001f\u2028":1}"#;
    assert_eq!(
        canonical(input, CanonicalForm::Specification),
        concat!(r#"{"a\"\\\u000A\u001F"#, "\u{2028}", r#"":1}"#)
    );
    assert_eq!(
        canonical(input, CanonicalForm::ObservedServer),
        r#"{"a\"\\\n\u001f\u2028":1}"#
    );
}

#[test]
fn re_encodes_input_escapes() {
    assert_in_both_forms(r#""\u0041\/""#, r#""A/""#);
}

#[test]
fn writes_integers_verbatim() {
    let integers = "[0,-1,18446744073709551615,-9223372036854775808]";
    assert_in_both_forms(integers, integers);
}

#[test]
fn refuses_unsupported_numbers() {
    let path = JsonPointer::root().member("a").index(1);
    for number in [
        "1.5",
        "1.0",
        "0.0",
        "1e2",
        "1E2",
        "-0",
        "123456789012345678901234567890",
    ] {
        let value = read(&format!(r#"{{"a":[0,{number}]}}"#));
        for form in CanonicalForm::ALL {
            let error = canonical_bytes(&value, form).unwrap_err();
            assert_eq!(
                error,
                CanonicalError::UnsupportedNumber { path: path.clone() },
                "{number} {form:?}"
            );
            assert_eq!(
                error.to_string(),
                r#"number at "/a/1" has no canonical form"#
            );
        }
    }
}

#[test]
fn specification_example_sorted_everywhere() {
    let expected = concat!(
        r#"{"encryption":{"content_key":{"algorithm":"http://www.w3.org/2001/04/xmlenc#aes256-cbc","#,
        r#""encrypted_value":"/k8RpXqf4E2WEunCp76E8PjhS051NXwAXeTD1ioazYxCRGvHLAck/KQ3cCh5JxDmCK0nRLyAxs1X0aA3z55boQ=="},"#,
        r#""profile":"http://readium.org/lcp/basic-profile","#,
        r#""user_key":{"algorithm":"http://www.w3.org/2001/04/xmlenc#sha256","#,
        r#""key_check":"jJEjUDipHK3OjGt6kFq7dcOLZuicQFUYwQ+TYkAIWKm6Xv6kpHFhF7LOkUK/Owww","#,
        r#""text_hint":"Enter your email address"}},"#,
        r#""id":"ef15e740-697f-11e3-949a-0800200c9a66","#,
        r#""issued":"2013-11-04T01:08:15+01:00","#,
        r#""links":[{"href":"https://www.imaginaryebookretailer.com/lcp/hint","rel":"hint","type":"text/html"}],"#,
        r#""provider":"https://www.imaginaryebookretailer.com","#,
        r#""updated":"2014-02-21T09:44:17+01:00","#,
        r#""user":{"id":"d9f298a7-7f34-49e7-8aae-4378ecb1d597"}}"#,
    );
    assert_in_both_forms(EXAMPLE, expected);

    // The specification prints this link object unsorted, against its own rule 2 (AMB-CRY-1).
    let printed = PRINTED_CANONICAL.trim_end_matches('\n');
    let printed_link = r#"{"rel":"hint","href":"https://www.imaginaryebookretailer.com/lcp/hint","type":"text/html"}"#;
    let sorted_link = r#"{"href":"https://www.imaginaryebookretailer.com/lcp/hint","rel":"hint","type":"text/html"}"#;
    assert_eq!(printed.matches(printed_link).count(), 1);
    assert_ne!(printed, expected);
    assert_eq!(printed.replace(printed_link, sorted_link), expected);
}

#[test]
fn same_bytes_without_forbidden_characters() {
    assert_eq!(
        canonical(EXAMPLE, CanonicalForm::Specification),
        canonical(EXAMPLE, CanonicalForm::ObservedServer)
    );
}

#[test]
fn to_json_bytes_keeps_order() {
    let kept = r#"{"b":1,"a":[true,null]}"#;
    assert_eq!(compact(kept), kept);
    assert_eq!(compact(r#" { "x" : 1E2 } "#), r#"{"x":100.0}"#);
}

#[test]
fn to_json_bytes_escapes_as_the_observed_server_does() {
    assert_eq!(
        compact(EVERY_KIND_OF_CHARACTER),
        canonical(EVERY_KIND_OF_CHARACTER, CanonicalForm::ObservedServer)
    );
    assert_eq!(compact(r#"{"\u001f\u2028":0}"#), r#"{"\u001f\u2028":0}"#);
}

#[test]
fn to_json_bytes_keeps_numbers_that_are_not_integers_apart() {
    for (input, expected) in [
        ("-0", "-0.0"),
        ("1.50", "1.5"),
        ("1e-7", "1e-7"),
        ("123456789012345678901234567890", "1.2345678901234568e29"),
    ] {
        assert_eq!(compact(input), expected, "{input}");
        assert_eq!(read(expected), read(input), "{input}");
    }
}

#[test]
fn canonical_is_linear_with_long_names() {
    let mut start = String::new();
    let mut path = JsonPointer::root();
    for level in 0..30 {
        let name = format!("{level:02}{}", "n".repeat(15_998));
        start.push_str(&format!(r#"{{"{name}":"#));
        path = path.member(&name);
    }
    start.push_str("[0");
    start.push_str(&",0".repeat(249_999));
    let end = format!("]{}", "}".repeat(30));

    let accepted = read(&format!("{start}{end}"));
    let refused = read(&format!("{start},1.5{end}"));
    let expected = CanonicalError::UnsupportedNumber {
        path: path.index(250_000),
    };

    // One clock for all four runs: a path built per element costs seconds per run, but not
    // always three of them.
    let clock = Instant::now();
    for form in CanonicalForm::ALL {
        assert!(canonical_bytes(&accepted, form).is_ok());
        assert_eq!(canonical_bytes(&refused, form), Err(expected.clone()));
    }
    assert!(clock.elapsed() < Duration::from_secs(3));
}

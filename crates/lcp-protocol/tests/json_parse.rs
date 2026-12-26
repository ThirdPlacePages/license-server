//! Strict JSON parsing: what is accepted, and the typed error for everything refused.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use std::collections::HashSet;
use std::mem::discriminant;
use std::time::{Duration, Instant};

use lcp_protocol::json::{
    JsonError, JsonPointer, JsonType, Limits, MAX_DEPTH_CEILING, Number, Value, parse,
};

fn read(input: &str) -> Value {
    parse(input.as_bytes(), Limits::DEFAULT).unwrap()
}

fn refusal(input: &[u8]) -> JsonError {
    parse(input, Limits::DEFAULT).unwrap_err()
}

fn assert_syntax(input: &[u8]) {
    let error = refusal(input);
    assert!(
        matches!(error, JsonError::Syntax { line: 1, .. }),
        "{}: {error:?}",
        input.escape_ascii()
    );
}

fn nested_arrays(depth: usize) -> String {
    "[".repeat(depth) + &"]".repeat(depth)
}

fn nested_objects(depth: usize) -> String {
    r#"{"a":"#.repeat(depth) + "0" + &"}".repeat(depth)
}

#[test]
fn parses_every_value_kind() {
    let value = read(r#"{"a":[1,-2,3.5,"x",true,false,null,{}],"b":{}}"#);
    assert_eq!(value.json_type(), JsonType::Object);
    let object = value.as_object().unwrap();
    let names: Vec<&str> = object.iter().map(|(name, _)| name).collect();
    assert_eq!(names, ["a", "b"]);
    assert_eq!(object.len(), 2);
    assert!(!object.is_empty());
    assert_eq!(object.get("c"), None);
    assert!(
        object
            .get("b")
            .and_then(Value::as_object)
            .unwrap()
            .is_empty()
    );

    let Some(Value::Array(array)) = object.get("a") else {
        panic!("a is not an array");
    };
    assert_eq!(array.len(), 8);
    assert!(!array.is_empty());
    let types: Vec<JsonType> = array.iter().map(Value::json_type).collect();
    assert_eq!(
        types,
        [
            JsonType::Number,
            JsonType::Number,
            JsonType::Number,
            JsonType::String,
            JsonType::Bool,
            JsonType::Bool,
            JsonType::Null,
            JsonType::Object,
        ]
    );
    let items = array.as_slice();
    assert_eq!(items[0].as_number().and_then(Number::as_u64), Some(1));
    assert_eq!(items[1].as_number().and_then(Number::as_i64), Some(-2));
    assert!(!items[2].as_number().unwrap().is_integer());
    assert_eq!(items[3].as_str(), Some("x"));
    assert_eq!(items[4].as_bool(), Some(true));
    assert_eq!(items[5].as_bool(), Some(false));
    assert_eq!(items[6], Value::Null);
    assert!(items[7].as_object().unwrap().is_empty());
}

#[test]
fn keeps_members_in_document_order() {
    let value = read(r#" { "z" : 1 , "a" : { "a" : 2 } , "m" : [ ] } "#);
    let names: Vec<&str> = value
        .as_object()
        .unwrap()
        .iter()
        .map(|(name, _)| name)
        .collect();
    assert_eq!(names, ["z", "a", "m"]);
}

#[test]
fn names_json_types() {
    let names = [
        JsonType::Null,
        JsonType::Bool,
        JsonType::Number,
        JsonType::String,
        JsonType::Array,
        JsonType::Object,
    ]
    .map(|json_type| json_type.to_string());
    assert_eq!(
        names,
        ["null", "boolean", "number", "string", "array", "object"]
    );
}

#[test]
fn classifies_numbers() {
    let number = |input: &str| *read(input).as_number().unwrap();
    for (input, unsigned, signed) in [
        ("0", Some(0), Some(0)),
        ("18446744073709551615", Some(u64::MAX), None),
        ("-9223372036854775808", None, Some(i64::MIN)),
    ] {
        let number = number(input);
        assert!(number.is_integer(), "{input}");
        assert_eq!(
            (number.as_u64(), number.as_i64()),
            (unsigned, signed),
            "{input}"
        );
    }
    for input in ["1.0", "1E2", "-0", "123456789012345678901234567890"] {
        let number = number(input);
        assert!(!number.is_integer(), "{input}");
        assert_eq!((number.as_u64(), number.as_i64()), (None, None), "{input}");
    }
}

#[test]
fn decodes_escapes() {
    let value = read(r#""\"\\\/\b\f\n\r\t\u0041\u00e9\ud83d\ude00\u0000""#);
    assert_eq!(
        value.as_str(),
        Some("\"\\/\u{8}\u{C}\n\r\tA\u{E9}\u{1F600}\u{0}")
    );
}

#[test]
fn refuses_oversized_input() {
    let limits = Limits {
        max_bytes: 10,
        ..Limits::DEFAULT
    };
    assert_eq!(
        parse(br#""123456789""#, limits),
        Err(JsonError::TooLarge { limit: 10 })
    );
    assert!(parse(br#""12345678""#, limits).is_ok());
}

#[test]
fn defaults_to_one_mebibyte_and_32_levels() {
    assert_eq!(
        Limits::default(),
        Limits {
            max_bytes: 1_048_576,
            max_depth: 32
        }
    );
    assert_eq!(
        refusal(&vec![b' '; 1_048_577]),
        JsonError::TooLarge { limit: 1_048_576 }
    );
}

#[test]
fn refuses_excessive_nesting() {
    let too_deep = |limit| Err(JsonError::TooDeep { limit });
    assert!(parse(nested_arrays(32).as_bytes(), Limits::DEFAULT).is_ok());
    assert_eq!(
        parse(nested_arrays(33).as_bytes(), Limits::DEFAULT),
        too_deep(32)
    );

    let unlimited = Limits {
        max_depth: usize::MAX,
        ..Limits::DEFAULT
    };
    assert_eq!(MAX_DEPTH_CEILING, 100);
    assert!(parse(nested_arrays(100).as_bytes(), unlimited).is_ok());
    for depth in [101, 10_000] {
        assert_eq!(
            parse(nested_arrays(depth).as_bytes(), unlimited),
            too_deep(100),
            "{depth}"
        );
    }
    assert_eq!(
        parse("[".repeat(100_000).as_bytes(), Limits::DEFAULT),
        too_deep(32)
    );

    assert!(parse(nested_objects(32).as_bytes(), Limits::DEFAULT).is_ok());
    assert_eq!(
        parse(nested_objects(33).as_bytes(), Limits::DEFAULT),
        too_deep(32)
    );
    let mixed = |arrays| format!(r#"{{"a":{}}}"#, nested_arrays(arrays));
    assert!(parse(mixed(31).as_bytes(), Limits::DEFAULT).is_ok());
    assert_eq!(parse(mixed(32).as_bytes(), Limits::DEFAULT), too_deep(32));

    let flat = Limits {
        max_depth: 0,
        ..Limits::DEFAULT
    };
    assert!(parse(b"1", flat).is_ok());
    assert_eq!(parse(b"[]", flat), too_deep(0));
    assert_eq!(parse(b"{}", flat), too_deep(0));
}

#[test]
fn refuses_duplicate_members() {
    let root = JsonPointer::root();
    for (input, path) in [
        (r#"{"a":1,"a":2}"#, root.member("a")),
        (r#"{"a":1,"\u0061":2}"#, root.member("a")),
        (
            r#"{"x":{"y":[{"k":1,"k":2}]}}"#,
            root.member("x").member("y").index(0).member("k"),
        ),
    ] {
        assert_eq!(
            refusal(input.as_bytes()),
            JsonError::DuplicateMember { path },
            "{input}"
        );
    }
    assert_eq!(
        refusal(br#"{"x":{"y":[{"k":1,"k":2}]}}"#).to_string(),
        r#"duplicate member name at "/x/y/0/k""#
    );
    assert!(parse(br#"{"a":{"a":1},"b":{"a":2}}"#, Limits::DEFAULT).is_ok());
}

#[test]
fn refuses_invalid_utf8() {
    for (input, offset) in [
        (&b"\"ab\xFF\""[..], 3),
        (&b"\"\xC0\xAF\""[..], 1),
        (&b"\"\xED\xA0\x80\""[..], 1),
        (&b"\"\xE2\x82"[..], 1),
    ] {
        assert_eq!(
            refusal(input),
            JsonError::InvalidUtf8 { offset },
            "{}",
            input.escape_ascii()
        );
    }
}

#[test]
fn refuses_a_lone_high_surrogate() {
    assert_syntax(br#""\ud800""#);
}

#[test]
fn refuses_a_lone_low_surrogate() {
    assert_syntax(br#""\udc00""#);
}

#[test]
fn refuses_a_high_surrogate_before_another_character_escape() {
    assert_syntax(br#""\ud800\u0041""#);
}

#[test]
fn refuses_a_high_surrogate_before_a_character() {
    assert_syntax(br#""\ud800x""#);
}

#[test]
fn refuses_a_high_surrogate_before_a_short_escape() {
    assert_syntax(br#""\ud800\n""#);
}

#[test]
fn refuses_a_lone_surrogate_in_a_member_name() {
    assert_syntax(br#"{"\ud800":1}"#);
}

#[test]
fn refuses_truncated_input() {
    for input in [
        "", "   ", "{", r#"{"a""#, r#"{"a":"#, "[1,", r#""abc"#, "tru",
    ] {
        assert_eq!(refusal(input.as_bytes()), JsonError::Truncated, "{input:?}");
    }
}

#[test]
fn refuses_trailing_data() {
    for input in ["{} {}", "{}x", "1 2"] {
        let error = refusal(input.as_bytes());
        assert!(
            matches!(error, JsonError::TrailingData { line: 1, .. }),
            "{input}: {error:?}"
        );
    }
}

#[test]
fn refuses_syntax_errors() {
    for input in [
        "\u{FEFF}{}",
        "{'a':1}",
        "[1,]",
        r#"{"a":1,}"#,
        "01",
        "+1",
        ".5",
        "NaN",
        "Infinity",
        "// c",
        "\"\u{1}\"",
        r#""\x""#,
        "[1 2]",
        r#"{"a" 1}"#,
        "1e400",
    ] {
        assert_syntax(input.as_bytes());
    }
}

#[test]
fn pointer_display_follows_rfc_6901() {
    let root = JsonPointer::root();
    assert!(root.is_root());
    assert_eq!(root.to_string(), "");
    assert!(!root.member("").is_root());
    assert_eq!(root.member("").to_string(), "/");
    assert_eq!(
        root.member("links").index(0).member("length").to_string(),
        "/links/0/length"
    );
    assert_eq!(
        root.member(" \u{7F}\u{1F}\u{E9}\u{1F600}").to_string(),
        r"/ \u{7F}\u{1F}\u{E9}\u{1F600}"
    );
    assert_eq!(
        root.member(&"b".repeat(64)).to_string(),
        format!("/{}", "b".repeat(64))
    );
    assert_eq!(
        root.member(&"b".repeat(65)).to_string(),
        format!("/{}...", "b".repeat(64))
    );
}

#[test]
fn pointer_display_escapes_hostile_names() {
    let tail = "a".repeat(96);
    assert_eq!(format!("/~\n\u{202E}{tail}").chars().count(), 100);
    let input = format!(r#"{{"/~\n\u202E{tail}":1,"/~\n\u202E{tail}":2}}"#);

    let JsonError::DuplicateMember { path } = refusal(input.as_bytes()) else {
        panic!("not refused as a duplicate member");
    };
    assert_eq!(
        path.to_string(),
        format!(r"/~1~0\u{{A}}\u{{202E}}{}...", "a".repeat(60))
    );
}

#[test]
fn parsing_is_linear_with_long_names() {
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

    let accepted = format!("{start}{end}");
    let refused = format!(r#"{start},{{"k":1,"k":2}}{end}"#);
    assert!(refused.len() <= Limits::DEFAULT.max_bytes);

    // Linear parsing takes well under a tenth of this; a pointer built per element takes
    // several times it.
    let clock = Instant::now();
    assert!(parse(accepted.as_bytes(), Limits::DEFAULT).is_ok());
    let error = refusal(refused.as_bytes());
    assert!(clock.elapsed() < Duration::from_secs(1));
    assert_eq!(
        error,
        JsonError::DuplicateMember {
            path: path.index(250_000).member("k")
        }
    );
}

#[test]
fn errors_never_echo_values() {
    let small = Limits {
        max_bytes: 5,
        ..Limits::DEFAULT
    };
    let shallow = Limits {
        max_depth: 1,
        ..Limits::DEFAULT
    };
    let cases: [(&[u8], Limits); 7] = [
        (br#"{"a":"SECRET-1234"}"#, small),
        (br#"[["SECRET-1234"]]"#, shallow),
        (b"\"SECRET-1234\xFF\"", Limits::DEFAULT),
        (br#"{"a":"SECRET-1234"#, Limits::DEFAULT),
        (br#"{"a":SECRET-1234}"#, Limits::DEFAULT),
        (br#"{} "SECRET-1234""#, Limits::DEFAULT),
        (br#"{"a":"SECRET-1234","a":"SECRET-1234"}"#, Limits::DEFAULT),
    ];

    let mut variants = HashSet::new();
    for (input, limits) in cases {
        let error = parse(input, limits).unwrap_err();
        assert!(!error.to_string().contains("SECRET"), "{error}");
        assert!(!format!("{error:?}").contains("SECRET"), "{error:?}");
        variants.insert(discriminant(&error));
    }
    assert_eq!(variants.len(), 7);
}

#[test]
fn debug_of_a_pointer_is_escaped_and_truncated() {
    let name = format!("\u{202E}{}", "a".repeat(1_000));
    let input = format!(r#"{{"{name}":1,"{name}":2}}"#);
    let error = refusal(input.as_bytes());
    let JsonError::DuplicateMember { path } = &error else {
        panic!("{error}");
    };
    let shown = format!("\\u{{202E}}{}...", "a".repeat(63));
    assert_eq!(format!("{path:?}"), format!("JsonPointer(\"/{shown}\")"));
    for debug in [format!("{error:?}"), format!("{error:#?}")] {
        assert!(!debug.contains('\u{202E}'), "{debug}");
        assert!(debug.contains(&shown), "{debug}");
        assert!(debug.len() < 200, "{debug}");
    }
}

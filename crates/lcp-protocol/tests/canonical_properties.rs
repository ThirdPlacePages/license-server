//! Property tests of the canonical form and the compact writer over generated documents.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing
)]

use lcp_protocol::canonical::{CanonicalForm, canonical_bytes};
use lcp_protocol::json::{JsonError, Limits, Value, parse};
use proptest::prelude::*;

/// None of them is escaped differently by the two canonical forms.
const NAME_CHARACTERS: [char; 8] = ['a', 'b', 'Z', '"', '\\', '\u{E9}', '\u{E000}', '\u{1F600}'];

fn any_character() -> BoxedStrategy<char> {
    prop_oneof![
        any::<char>(),
        proptest::char::range('\0', '\u{1F}'),
        proptest::sample::select(vec!['"', '\\', '\u{2028}', '\u{2029}']),
    ]
    .boxed()
}

fn character_both_forms_write_alike() -> BoxedStrategy<char> {
    any::<char>()
        .prop_filter("escaped differently", |character| {
            !matches!(character, '\0'..='\u{1F}' | '\u{2028}' | '\u{2029}')
        })
        .boxed()
}

fn integers() -> BoxedStrategy<String> {
    prop_oneof![
        any::<u64>().prop_map(|number| number.to_string()),
        any::<i64>().prop_map(|number| number.to_string()),
    ]
    .boxed()
}

fn numbers() -> BoxedStrategy<String> {
    prop_oneof![
        integers(),
        any::<f64>()
            .prop_filter("not finite", |number| number.is_finite())
            .prop_map(|number| format!("{number:e}")),
        proptest::sample::select(vec![
            "-0",
            "1.0",
            "1E2",
            "1e15",
            "1e-7",
            "123456789012345678901234567890",
        ])
        .prop_map(str::to_owned),
    ]
    .boxed()
}

fn quoted(string: &str) -> String {
    serde_json::to_string(string).unwrap()
}

/// Documents read from JSON text whose members are in no particular order.
fn documents(
    character: BoxedStrategy<char>,
    number: BoxedStrategy<String>,
) -> impl Strategy<Value = Value> {
    let scalar = prop_oneof![
        Just("null".to_owned()),
        any::<bool>().prop_map(|boolean| boolean.to_string()),
        number,
        proptest::collection::vec(character, 0..8)
            .prop_map(|characters| quoted(&String::from_iter(characters))),
    ];
    scalar
        .prop_recursive(5, 256, 6, |inner| {
            let name = proptest::collection::vec(
                proptest::sample::select(NAME_CHARACTERS.to_vec()),
                0..=3,
            )
            .prop_map(String::from_iter);
            prop_oneof![
                proptest::collection::vec(inner.clone(), 0..=6)
                    .prop_map(|items| format!("[{}]", items.join(","))),
                proptest::collection::vec((name, inner), 0..=6).prop_map(|members| {
                    let members: Vec<String> = members
                        .iter()
                        .map(|(name, value)| format!("{}:{value}", quoted(name)))
                        .collect();
                    format!("{{{}}}", members.join(","))
                }),
            ]
        })
        .prop_filter_map("duplicate member name", |text| {
            match parse(text.as_bytes(), Limits::DEFAULT) {
                Ok(value) => Some(value),
                Err(JsonError::DuplicateMember { .. }) => None,
                Err(error) => panic!("{error}: {text}"),
            }
        })
}

fn members_are_sorted(value: &Value) -> bool {
    match value {
        Value::Object(object) => {
            let names: Vec<Vec<u32>> = object
                .iter()
                .map(|(name, _)| name.chars().map(u32::from).collect())
                .collect();
            names.windows(2).all(|pair| pair[0] < pair[1])
                && object.iter().all(|(_, member)| members_are_sorted(member))
        }
        Value::Array(array) => array.iter().all(members_are_sorted),
        _ => true,
    }
}

/// Equal but for the order of members.
fn same_content(left: &Value, right: &Value) -> bool {
    match (left, right) {
        (Value::Object(left), Value::Object(right)) => {
            left.len() == right.len()
                && left.iter().all(|(name, member)| {
                    right
                        .get(name)
                        .is_some_and(|other| same_content(member, other))
                })
        }
        (Value::Array(left), Value::Array(right)) => {
            left.len() == right.len()
                && left
                    .iter()
                    .zip(right.iter())
                    .all(|(item, other)| same_content(item, other))
        }
        _ => left == right,
    }
}

proptest! {
    #[test]
    fn canonical_is_idempotent(value in documents(any_character(), integers())) {
        for form in CanonicalForm::ALL {
            let once = canonical_bytes(&value, form).unwrap();
            let read_back = parse(&once, Limits::DEFAULT).unwrap();
            prop_assert_eq!(canonical_bytes(&read_back, form).unwrap(), once);
        }
    }

    #[test]
    fn canonical_members_are_sorted(value in documents(any_character(), integers())) {
        for form in CanonicalForm::ALL {
            let bytes = canonical_bytes(&value, form).unwrap();
            let read_back = parse(&bytes, Limits::DEFAULT).unwrap();
            prop_assert!(members_are_sorted(&read_back));
            prop_assert!(same_content(&value, &read_back));
        }
    }

    #[test]
    fn writer_round_trips(value in documents(any_character(), numbers())) {
        prop_assert_eq!(parse(&value.to_json_bytes(), Limits::DEFAULT), Ok(value));
    }

    #[test]
    fn forms_agree_without_forbidden_characters(
        value in documents(character_both_forms_write_alike(), integers()),
    ) {
        prop_assert_eq!(
            canonical_bytes(&value, CanonicalForm::Specification),
            canonical_bytes(&value, CanonicalForm::ObservedServer)
        );
    }
}

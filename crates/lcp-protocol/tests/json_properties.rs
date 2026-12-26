//! Property tests: no input makes the JSON parser panic, and nesting is bounded.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    clippy::string_slice,
    clippy::unreachable
)]

use lcp_protocol::json::{JsonError, Limits, parse};
use proptest::prelude::*;

fn json_like_text() -> impl Strategy<Value = String> {
    let alphabet: Vec<char> =
        "{}[]\",:\\u0123456789abcdefABCDEF.eE+- tnrul\u{E9}\u{20AC}\u{1F600}\u{2028}\u{FEFF}"
            .chars()
            .collect();
    proptest::collection::vec(proptest::sample::select(alphabet), 0..=512)
        .prop_map(String::from_iter)
}

proptest! {
    #[test]
    fn arbitrary_bytes_never_panic(input in proptest::collection::vec(any::<u8>(), 0..4096)) {
        let _ = parse(&input, Limits::DEFAULT);
    }

    #[test]
    fn json_like_text_never_panics(input in json_like_text()) {
        let _ = parse(input.as_bytes(), Limits::DEFAULT);
    }

    #[test]
    fn nesting_is_bounded(depth in 1_usize..=300) {
        let input = "[".repeat(depth) + &"]".repeat(depth);
        let result = parse(input.as_bytes(), Limits::DEFAULT);
        if depth <= 32 {
            prop_assert!(result.is_ok());
        } else {
            prop_assert_eq!(result, Err(JsonError::TooDeep { limit: 32 }));
        }
    }
}

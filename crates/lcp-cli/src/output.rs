//! What `lcp` writes to the terminal: nothing from a file or an error reaches
//! it raw.

use std::error::Error;
use std::fmt::Display;
use std::io::{self, Write};

use lcp_protocol::timestamp::Timestamp;
use time::OffsetDateTime;

/// `value` with every control character, line and paragraph separator,
/// bidirectional control and directional mark escaped.
pub(crate) fn text(value: &str) -> String {
    let mut escaped = String::with_capacity(value.len());
    for character in value.chars() {
        if character.is_control()
            || matches!(
                character,
                '\u{061C}'
                    | '\u{200E}'
                    | '\u{200F}'
                    | '\u{2028}'
                    | '\u{2029}'
                    | '\u{202A}'..='\u{202E}'
                    | '\u{2066}'..='\u{2069}'
            )
        {
            escaped.extend(character.escape_unicode());
        } else {
            escaped.push(character);
        }
    }
    escaped
}

/// `at` as documents write dates, when its year is one they can hold.
pub(crate) fn date(at: OffsetDateTime) -> String {
    Timestamp::from_datetime(at).map_or_else(
        |_| "out of range".to_owned(),
        |timestamp| timestamp.to_string(),
    )
}

/// Writes `label: value` to standard output, the value escaped by [`text`].
///
/// # Errors
///
/// What writing to standard output gives, a closed pipe among others.
pub(crate) fn line(label: &str, value: impl Display) -> io::Result<()> {
    writeln!(io::stdout(), "{label}: {}", text(&value.to_string()))
}

/// Writes `error` and its sources on one line to standard error.
pub(crate) fn error(error: &dyn Error) {
    let mut message = error.to_string();
    let mut source = error.source();
    while let Some(cause) = source {
        message.push_str(": ");
        message.push_str(&cause.to_string());
        source = cause.source();
    }
    // Nothing is left to report a failure to write this on.
    let _ = writeln!(io::stderr(), "lcp: {}", text(&message));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_escapes_what_a_terminal_would_act_on() {
        assert_eq!(
            text("a\u{1b}[31m\n\r\t\u{7f}\u{9b}b"),
            r"a\u{1b}[31m\u{a}\u{d}\u{9}\u{7f}\u{9b}b"
        );
        assert_eq!(
            text("\u{2028}\u{2029}\u{202a}\u{202e}\u{2066}\u{2069}"),
            r"\u{2028}\u{2029}\u{202a}\u{202e}\u{2066}\u{2069}"
        );
        assert_eq!(
            text("a\u{200e}b\u{200f}c\u{61c}d"),
            r"a\u{200e}b\u{200f}c\u{61c}d"
        );
        assert_eq!(text("Chapitre 3 é \\ \"x\""), "Chapitre 3 é \\ \"x\"");
    }
}

//! The dates of License and Status Documents.

use time::OffsetDateTime;
use time::format_description::well_known::Rfc3339;

/// Reads an RFC 3339 §5.6 `date-time` with `T` or `t` between date and time and no leap second
/// (decision record 0017).
///
/// Both are checked here: `time` accepts any separator, and reads a second of `60` as the
/// nanosecond before it.
pub(crate) fn parse_rfc3339(text: &str) -> Option<OffsetDateTime> {
    let bytes = text.as_bytes();
    if !matches!(bytes.get(10), Some(b'T' | b't')) || bytes.get(17..19) == Some(b"60".as_slice()) {
        return None;
    }
    OffsetDateTime::parse(text, &Rfc3339).ok()
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    #[test]
    fn accepts_date_times() {
        // 2016-08-05T00:00:00Z, in seconds since 1970-01-01T00:00:00Z.
        const MIDNIGHT: i128 = 1_470_355_200;
        const SECOND: i128 = 1_000_000_000;
        for (text, nanoseconds) in [
            ("2016-08-05T00:00:00Z", MIDNIGHT * SECOND),
            ("2016-08-05t00:00:00z", MIDNIGHT * SECOND),
            (
                "2016-08-05T00:00:00.5+01:00",
                (MIDNIGHT - 3600) * SECOND + SECOND / 2,
            ),
            (
                "2016-08-05T00:00:00.123456789Z",
                MIDNIGHT * SECOND + 123_456_789,
            ),
        ] {
            let read = parse_rfc3339(text).map(OffsetDateTime::unix_timestamp_nanos);
            assert_eq!(read, Some(nanoseconds), "{text}");
        }
    }

    #[test]
    fn refuses_everything_else() {
        for text in [
            "",
            "2016-08-05",
            "2016-08-05 00:00:00Z",
            "2016-08-05_00:00:00Z",
            "2016-08-05T00:00:60Z",
            "2016-12-31T23:59:60Z",
            "2016-08-05T24:00:00Z",
            "2016-08-05T00:00:00",
            "2016-08-05T00:00Z",
            "2016-02-30T00:00:00Z",
            "2016-08-05T00:00:00.Z",
            "2016-08-05T00:00:00+24:00",
            "2016-08-05T00:00:00+00:60",
            "2016-08-05T00:00:00+0100",
            "2016-08-05T00:00:00Z ",
            "+2016-08-05T00:00:00Z",
            "2016-08-05é00:00:00Z",
            "2016-08-05T00:00:é0Z",
        ] {
            assert_eq!(parse_rfc3339(text), None, "{text}");
        }
    }

    proptest! {
        #[test]
        fn no_text_makes_reading_panic(
            text in r"\PC{0,40}|[0-9]{4}-[0-9]{2}-[0-9]{2}.[0-9]{2}:[0-9]{2}:[0-9]{2}(\.[0-9]{0,30})?(Z|[+-][0-9]{2}:[0-9]{2}|.{0,3})",
        ) {
            let _ = parse_rfc3339(&text);
        }
    }
}

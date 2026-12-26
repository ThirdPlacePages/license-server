//! The dates of License and Status Documents.
//!
//! Reading accepts any offset and fraction (decision record 0017). What we write is a
//! [`Timestamp`]: `YYYY-MM-DDTHH:MM:SSZ` (decision record 0011).

use std::fmt;

use time::format_description::well_known::Rfc3339;
use time::{OffsetDateTime, UtcOffset};

use crate::build_error::BuildError;

/// A date and time in UTC, whole seconds, years 0000 to 9999: what record 0011 lets us write.
///
/// It displays as `YYYY-MM-DDTHH:MM:SSZ`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(OffsetDateTime);

impl Timestamp {
    /// Converts `value` to UTC and drops any fraction of a second.
    ///
    /// Fails with [`BuildError::DateOutOfRange`] when the year in UTC is outside 0000 to 9999.
    pub fn from_datetime(value: OffsetDateTime) -> Result<Self, BuildError> {
        value
            .checked_to_offset(UtcOffset::UTC)
            .filter(|utc| (0..=9999).contains(&utc.year()))
            .map(|utc| Self(utc.truncate_to_second()))
            .ok_or(BuildError::DateOutOfRange)
    }

    /// The instant, with the UTC offset.
    pub fn as_datetime(self) -> OffsetDateTime {
        self.0
    }
}

impl fmt::Display for Timestamp {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{:04}-{:02}-{:02}T{:02}:{:02}:{:02}Z",
            self.0.year(),
            u8::from(self.0.month()),
            self.0.day(),
            self.0.hour(),
            self.0.minute(),
            self.0.second()
        )
    }
}

/// Reads an RFC 3339 date-time with any offset and any fraction of a second, or `None` for
/// anything else.
///
/// A separator other than `T` or `t` and a second of `60` are refused (decision record 0017),
/// although `time` would accept any separator and read a `60` as the nanosecond before it.
pub fn parse_rfc3339(text: &str) -> Option<OffsetDateTime> {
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
        const UNIX_2016_08_05: i128 = 1_470_355_200;
        const SECOND: i128 = 1_000_000_000;
        for (text, nanoseconds) in [
            ("2016-08-05T00:00:00Z", UNIX_2016_08_05 * SECOND),
            ("2016-08-05t00:00:00z", UNIX_2016_08_05 * SECOND),
            (
                "2016-08-05T00:00:00.5+01:00",
                (UNIX_2016_08_05 - 3600) * SECOND + SECOND / 2,
            ),
            (
                "2016-08-05T00:00:00.123456789Z",
                UNIX_2016_08_05 * SECOND + 123_456_789,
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

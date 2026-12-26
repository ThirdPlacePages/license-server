//! The query string of a register, renew or return request read into checked
//! values (LSD §3.3 to §3.5).
//!
//! The limits and the grammar are records 0014 and 0021, and a refusal has a
//! type that the interaction lists (LSD §3.1). The 4 KiB limit on the body,
//! the 405 on a wrong method and the 404 of an unknown licence are the HTTP
//! layer's.

use hex::FromHex;
use lcp_protocol::problem::{LsdProblem, ProblemDetails};
use lcp_protocol::timestamp::{Timestamp, parse_rfc3339};

use crate::lifecycle::{Client, ClientValue, Interaction};

/// The longest query string that is read, in bytes (record 0014).
pub const MAX_QUERY_BYTES: usize = 8192;

/// The checked values of the query string of an interaction.
///
/// [`Debug`](std::fmt::Debug) shows only which client values are present, and
/// `end`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct InteractionQuery {
    /// What the client sent about itself: `id` and `name`.
    pub client: Client,
    /// The `end` asked for. Only a renewal has one.
    pub end: Option<Timestamp>,
}

/// Why a query string was refused. Nothing changes.
///
/// No message holds any of the input.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
#[non_exhaustive]
pub enum QueryRefusal {
    /// The query string is longer than [`MAX_QUERY_BYTES`].
    #[error("the query string is longer than 8 KiB")]
    TooLong,
    /// The parameters of this interaction break a rule.
    #[error("the request's parameters are not valid")]
    Invalid(Interaction),
}

impl QueryRefusal {
    /// The HTTP status of the answer.
    pub fn http_status(self) -> u16 {
        match self {
            Self::TooLong => 414,
            Self::Invalid(interaction) => interaction.problem().default_status(),
        }
    }

    /// The body of the answer.
    pub fn problem_details(self) -> ProblemDetails {
        match self {
            // `about_blank` knows 414, so the fallback is never taken.
            Self::TooLong => ProblemDetails::about_blank(414)
                .unwrap_or_else(|| ProblemDetails::lsd(LsdProblem::Server)),
            Self::Invalid(interaction) => ProblemDetails::lsd(interaction.problem()),
        }
    }
}

/// Reads the query string of an `interaction`: the text after `?` as received,
/// not decoded, or `None` when the request has none.
///
/// `id` and `name` are read on every interaction and `end` on
/// [`Renew`](Interaction::Renew) only; other names are ignored. An empty value
/// is an absent one. A registration needs both `id` and `name`.
///
/// # Errors
///
/// [`QueryRefusal::TooLong`] when `query` is longer than [`MAX_QUERY_BYTES`],
/// before any of it is read. [`QueryRefusal::Invalid`] when a name or value is
/// not percent-encoded UTF-8, a name that is read is given twice, a value
/// breaks its rule or a registration lacks `id` or `name`.
pub fn parse_query(
    interaction: Interaction,
    query: Option<&str>,
) -> Result<InteractionQuery, QueryRefusal> {
    let query = query.unwrap_or_default();
    if query.len() > MAX_QUERY_BYTES {
        return Err(QueryRefusal::TooLong);
    }
    let invalid = QueryRefusal::Invalid(interaction);

    let (mut id, mut name, mut end) = (None, None, None);
    for piece in query.split('&').filter(|piece| !piece.is_empty()) {
        let (key, value) = piece.split_once('=').unwrap_or((piece, ""));
        let key = decode(key).ok_or(invalid)?;
        let value = decode(value).ok_or(invalid)?;
        let slot = match key.as_str() {
            "id" => &mut id,
            "name" => &mut name,
            "end" if interaction == Interaction::Renew => &mut end,
            _ => continue,
        };
        if slot.replace(value).is_some() {
            return Err(invalid);
        }
    }

    let present = |value: Option<String>| value.filter(|value| !value.is_empty());
    let client_value = |value| {
        present(value)
            .map(ClientValue::new)
            .transpose()
            .map_err(|_| invalid)
    };
    let client = Client {
        id: client_value(id)?,
        name: client_value(name)?,
    };
    let end = present(end)
        .map(|value| read_end(&value).ok_or(invalid))
        .transpose()?;

    if interaction == Interaction::Register && (client.id.is_none() || client.name.is_none()) {
        return Err(invalid);
    }
    Ok(InteractionQuery { client, end })
}

/// `+` is a space, `%HH` is a byte and the bytes are UTF-8 (record 0021).
fn decode(raw: &str) -> Option<String> {
    let mut bytes = raw.bytes();
    let mut decoded = Vec::with_capacity(raw.len());
    while let Some(byte) = bytes.next() {
        decoded.push(match byte {
            b'+' => b' ',
            b'%' => {
                let [escaped] = <[u8; 1]>::from_hex([bytes.next()?, bytes.next()?]).ok()?;
                escaped
            }
            other => other,
        });
    }
    String::from_utf8(decoded).ok()
}

/// An RFC 3339 date-time, or one whose offset has no colon, as the Swift toolkit
/// writes it. A space is a `+` that was not percent-encoded (record 0021).
fn read_end(value: &str) -> Option<Timestamp> {
    let mut text = value.replace(' ', "+");
    if let Some(sign) = text.len().checked_sub(5)
        && let Some([b'+' | b'-', digits @ ..]) = text.as_bytes().get(sign..)
        && digits.iter().all(u8::is_ascii_digit)
    {
        text.insert(sign + 3, ':');
    }
    parse_rfc3339(&text).and_then(|datetime| Timestamp::from_datetime(datetime).ok())
}

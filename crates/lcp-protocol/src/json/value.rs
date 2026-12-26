use std::fmt;

/// A parsed JSON value.
///
/// Object members keep their document order and integers are exact.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Value {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool(bool),
    /// A number.
    Number(Number),
    /// A string, escapes decoded.
    String(String),
    /// An array.
    Array(Array),
    /// An object.
    Object(Object),
}

impl Value {
    /// The JSON type of the value.
    pub fn json_type(&self) -> JsonType {
        match self {
            Value::Null => JsonType::Null,
            Value::Bool(_) => JsonType::Bool,
            Value::Number(_) => JsonType::Number,
            Value::String(_) => JsonType::String,
            Value::Array(_) => JsonType::Array,
            Value::Object(_) => JsonType::Object,
        }
    }

    /// The object, if the value is one.
    pub fn as_object(&self) -> Option<&Object> {
        match self {
            Value::Object(object) => Some(object),
            _ => None,
        }
    }

    /// The elements, if the value is an array.
    pub fn as_array(&self) -> Option<&[Value]> {
        match self {
            Value::Array(array) => Some(array.as_slice()),
            _ => None,
        }
    }

    /// The string, if the value is one.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Value::String(string) => Some(string),
            _ => None,
        }
    }

    /// The boolean, if the value is one.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Value::Bool(value) => Some(*value),
            _ => None,
        }
    }

    /// The number, if the value is one.
    pub fn as_number(&self) -> Option<&Number> {
        match self {
            Value::Number(number) => Some(number),
            _ => None,
        }
    }
}

/// The six types of JSON values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum JsonType {
    /// `null`.
    Null,
    /// `true` or `false`.
    Bool,
    /// A number.
    Number,
    /// A string.
    String,
    /// An array.
    Array,
    /// An object.
    Object,
}

impl fmt::Display for JsonType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            JsonType::Null => "null",
            JsonType::Bool => "boolean",
            JsonType::Number => "number",
            JsonType::String => "string",
            JsonType::Array => "array",
            JsonType::Object => "object",
        })
    }
}

/// A JSON number: an exact integer, or marked as not an integer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Number(pub(crate) NumberKind);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum NumberKind {
    Unsigned(u64),
    /// Below zero.
    Negative(i64),
    /// Delivered by serde_json as a float: a fraction, an exponent, `-0`, or an integer beyond
    /// the u64 and i64 ranges. Stored as `f64::to_bits` so the tree stays `Eq`.
    NotInteger {
        bits: u64,
    },
}

impl Number {
    /// Whether the number is an integer within the `u64` or `i64` range, written without a
    /// fraction or exponent and not as `-0`.
    pub fn is_integer(&self) -> bool {
        !matches!(self.0, NumberKind::NotInteger { .. })
    }

    /// The value of an integer that is not negative.
    pub fn as_u64(&self) -> Option<u64> {
        match self.0 {
            NumberKind::Unsigned(value) => Some(value),
            NumberKind::Negative(_) | NumberKind::NotInteger { .. } => None,
        }
    }

    /// The value of an integer within the `i64` range.
    pub fn as_i64(&self) -> Option<i64> {
        match self.0 {
            NumberKind::Unsigned(value) => i64::try_from(value).ok(),
            NumberKind::Negative(value) => Some(value),
            NumberKind::NotInteger { .. } => None,
        }
    }
}

/// The elements of a JSON array, in order.
///
/// Only the parser and the crate's builders create one that is not empty, so no caller can nest
/// values deeper than the parser allows.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Array {
    pub(crate) items: Vec<Value>,
}

impl Array {
    /// The elements.
    pub fn as_slice(&self) -> &[Value] {
        &self.items
    }

    /// Iterates over the elements.
    pub fn iter(&self) -> std::slice::Iter<'_, Value> {
        self.items.iter()
    }

    /// The number of elements.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the array has no element.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// The members of a JSON object, in document order, with unique names.
///
/// Only the parser and the crate's builders create one that is not empty: the parser refuses
/// duplicate names and the builders write fixed, distinct ones.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Object {
    pub(crate) members: Vec<(String, Value)>,
}

impl Object {
    /// The value of the member called `name`.
    pub fn get(&self, name: &str) -> Option<&Value> {
        self.members
            .iter()
            .find(|(member, _)| member == name)
            .map(|(_, value)| value)
    }

    /// Iterates over the members in document order.
    pub fn iter(&self) -> impl Iterator<Item = (&str, &Value)> {
        self.members
            .iter()
            .map(|(name, value)| (name.as_str(), value))
    }

    /// The number of members.
    pub fn len(&self) -> usize {
        self.members.len()
    }

    /// Whether the object has no member.
    pub fn is_empty(&self) -> bool {
        self.members.is_empty()
    }
}

use std::cell::RefCell;
use std::collections::HashSet;
use std::fmt;

use serde::de::{DeserializeSeed, Deserializer, Error, MapAccess, SeqAccess, Visitor};
use serde_json::error::Category;

use super::error::JsonError;
use super::pointer::Path;
use super::value::{Array, Number, NumberKind, Object, Value};

/// The bounds on what [`parse`] accepts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// The largest input, in bytes.
    pub max_bytes: usize,
    /// The deepest nesting of arrays and objects; each is one level. A value above
    /// [`MAX_DEPTH_CEILING`] counts as that ceiling.
    pub max_depth: usize,
}

impl Limits {
    /// 1 MiB and 32 levels.
    pub const DEFAULT: Limits = Limits {
        max_bytes: 1_048_576,
        max_depth: 32,
    };
}

impl Default for Limits {
    fn default() -> Self {
        Limits::DEFAULT
    }
}

/// The depth never exceeds this, whatever [`Limits::max_depth`] says.
///
/// It is below serde_json's own recursion limit (128 levels are refused), so the refusal is
/// always [`JsonError::TooDeep`].
pub const MAX_DEPTH_CEILING: usize = 100;

/// Parses one JSON value from `input`.
///
/// The input must be UTF-8 without a byte-order mark, hold exactly one RFC 8259 value, stay
/// within `limits`, and repeat no member name within an object.
pub fn parse(input: &[u8], limits: Limits) -> Result<Value, JsonError> {
    if input.len() > limits.max_bytes {
        return Err(JsonError::TooLarge {
            limit: limits.max_bytes,
        });
    }
    if let Err(error) = std::str::from_utf8(input) {
        return Err(JsonError::InvalidUtf8 {
            offset: error.valid_up_to(),
        });
    }

    let failure = RefCell::new(None);
    let mut deserializer = serde_json::Deserializer::from_slice(input);
    let seed = ValueSeed {
        depth: 0,
        max_depth: limits.max_depth.min(MAX_DEPTH_CEILING),
        path: &Path::Root,
        failure: &failure,
    };
    let value = seed
        .deserialize(&mut deserializer)
        .map_err(|error| failure.take().unwrap_or_else(|| reading_error(&error)))?;
    deserializer
        .end()
        .map_err(|error| JsonError::TrailingData {
            line: error.line(),
            column: error.column(),
        })?;
    Ok(value)
}

fn reading_error(error: &serde_json::Error) -> JsonError {
    match error.classify() {
        Category::Eof => JsonError::Truncated,
        Category::Io | Category::Syntax | Category::Data => JsonError::Syntax {
            line: error.line(),
            column: error.column(),
        },
    }
}

struct ValueSeed<'a> {
    depth: usize,
    max_depth: usize,
    path: &'a Path<'a>,
    failure: &'a RefCell<Option<JsonError>>,
}

impl<'a> ValueSeed<'a> {
    fn child<'b>(&self, depth: usize, path: &'b Path<'b>) -> ValueSeed<'b>
    where
        'a: 'b,
    {
        ValueSeed {
            depth,
            max_depth: self.max_depth,
            path,
            failure: self.failure,
        }
    }

    // serde's error type carries only text, so the typed error leaves through `failure`.
    fn refuse<E: Error>(&self, error: JsonError) -> E {
        self.failure.replace(Some(error));
        E::custom("refused")
    }

    fn nested_depth<E: Error>(&self) -> Result<usize, E> {
        if self.depth < self.max_depth {
            Ok(self.depth + 1)
        } else {
            Err(self.refuse(JsonError::TooDeep {
                limit: self.max_depth,
            }))
        }
    }
}

impl<'de> DeserializeSeed<'de> for ValueSeed<'_> {
    type Value = Value;

    fn deserialize<D: Deserializer<'de>>(self, deserializer: D) -> Result<Value, D::Error> {
        deserializer.deserialize_any(self)
    }
}

impl<'de> Visitor<'de> for ValueSeed<'_> {
    type Value = Value;

    fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("a JSON value")
    }

    fn visit_unit<E: Error>(self) -> Result<Value, E> {
        Ok(Value::Null)
    }

    fn visit_bool<E: Error>(self, value: bool) -> Result<Value, E> {
        Ok(Value::Bool(value))
    }

    fn visit_u64<E: Error>(self, value: u64) -> Result<Value, E> {
        Ok(Value::Number(Number(NumberKind::Unsigned(value))))
    }

    fn visit_i64<E: Error>(self, value: i64) -> Result<Value, E> {
        let kind = match u64::try_from(value) {
            Ok(unsigned) => NumberKind::Unsigned(unsigned),
            Err(_) => NumberKind::Negative(value),
        };
        Ok(Value::Number(Number(kind)))
    }

    fn visit_f64<E: Error>(self, value: f64) -> Result<Value, E> {
        Ok(Value::Number(Number(NumberKind::NotInteger {
            bits: value.to_bits(),
        })))
    }

    fn visit_str<E: Error>(self, value: &str) -> Result<Value, E> {
        Ok(Value::String(value.to_owned()))
    }

    fn visit_string<E: Error>(self, value: String) -> Result<Value, E> {
        Ok(Value::String(value))
    }

    fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Value, A::Error> {
        let depth = self.nested_depth()?;
        let mut items = Vec::new();
        loop {
            let path = Path::Index(self.path, items.len());
            match seq.next_element_seed(self.child(depth, &path))? {
                Some(item) => items.push(item),
                None => return Ok(Value::Array(Array { items })),
            }
        }
    }

    fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Value, A::Error> {
        let depth = self.nested_depth()?;
        let mut members = Vec::new();
        let mut names = HashSet::new();
        while let Some(name) = map.next_key::<String>()? {
            let path = Path::Member(self.path, &name);
            if !names.insert(name.clone()) {
                return Err(self.refuse(JsonError::DuplicateMember {
                    path: path.to_pointer(),
                }));
            }
            let value = map.next_value_seed(self.child(depth, &path))?;
            members.push((name, value));
        }
        Ok(Value::Object(Object { members }))
    }
}

use std::convert::Infallible;

use super::pointer::{JsonPointer, Path};
use super::value::{Number, NumberKind, Value};
use crate::canonical::CanonicalForm;

impl Value {
    /// The value as compact JSON: members in the order of the tree, no whitespace, strings escaped
    /// as in [`CanonicalForm::ObservedServer`].
    ///
    /// This is not the canonical form: a signature covers
    /// [`canonical_bytes`](crate::canonical::canonical_bytes).
    ///
    /// A number that is not an integer is written from its `f64` value (`1E2` as `100.0`), as its
    /// literal is not kept. [`parse`](super::parse) reads the result back to an equal tree, if its
    /// limits allow the size, which can exceed that of the input the tree was read from.
    pub fn to_json_bytes(&self) -> Vec<u8> {
        let options = Options::<Infallible> {
            sort_members: false,
            escapes: CanonicalForm::ObservedServer,
            not_integer: |bits, _| Ok(format!("{:?}", f64::from_bits(bits))),
        };
        let mut output = Vec::new();
        match write(&mut output, self, Path::Root, &options) {
            Ok(()) => output,
            Err(never) => match never {},
        }
    }

    /// The bytes of [`canonical_bytes`](crate::canonical::canonical_bytes), or the place of the
    /// number that has none.
    pub(crate) fn to_canonical_bytes(&self, form: CanonicalForm) -> Result<Vec<u8>, JsonPointer> {
        let options = Options {
            sort_members: true,
            escapes: form,
            not_integer: |_, path| Err(path.to_pointer()),
        };
        let mut output = Vec::new();
        write(&mut output, self, Path::Root, &options)?;
        Ok(output)
    }
}

struct Options<E> {
    sort_members: bool,
    escapes: CanonicalForm,
    /// The text of a number that is not an integer, from its bits and place, or its refusal.
    not_integer: fn(u64, Path<'_>) -> Result<String, E>,
}

/// Recurses once per level of the tree, which no caller can make deeper than the parser allows.
fn write<E>(
    output: &mut Vec<u8>,
    value: &Value,
    path: Path<'_>,
    options: &Options<E>,
) -> Result<(), E> {
    match value {
        Value::Null => output.extend_from_slice(b"null"),
        Value::Bool(true) => output.extend_from_slice(b"true"),
        Value::Bool(false) => output.extend_from_slice(b"false"),
        Value::Number(Number(kind)) => {
            let text = match *kind {
                NumberKind::Unsigned(number) => number.to_string(),
                NumberKind::Negative(number) => number.to_string(),
                NumberKind::NotInteger { bits } => (options.not_integer)(bits, path)?,
            };
            output.extend_from_slice(text.as_bytes());
        }
        Value::String(string) => write_string(output, string, options.escapes),
        Value::Array(array) => {
            output.push(b'[');
            for (index, item) in array.iter().enumerate() {
                if index > 0 {
                    output.push(b',');
                }
                write(output, item, Path::Index(&path, index), options)?;
            }
            output.push(b']');
        }
        Value::Object(object) => {
            let mut members: Vec<(&str, &Value)> = object.iter().collect();
            if options.sort_members {
                // `str` orders by UTF-8 bytes, which is the order of code points.
                members.sort_unstable_by_key(|&(name, _)| name);
            }
            output.push(b'{');
            for (position, (name, member)) in members.into_iter().enumerate() {
                if position > 0 {
                    output.push(b',');
                }
                write_string(output, name, options.escapes);
                output.push(b':');
                write(output, member, Path::Member(&path, name), options)?;
            }
            output.push(b'}');
        }
    }
    Ok(())
}

fn write_string(output: &mut Vec<u8>, string: &str, escapes: CanonicalForm) {
    use CanonicalForm::{ObservedServer, Specification};

    output.push(b'"');
    for character in string.chars() {
        match (character, escapes) {
            ('"', _) => output.extend_from_slice(br#"\""#),
            ('\\', _) => output.extend_from_slice(br"\\"),
            ('\u{8}', ObservedServer) => output.extend_from_slice(br"\b"),
            ('\t', ObservedServer) => output.extend_from_slice(br"\t"),
            ('\n', ObservedServer) => output.extend_from_slice(br"\n"),
            ('\u{C}', ObservedServer) => output.extend_from_slice(br"\f"),
            ('\r', ObservedServer) => output.extend_from_slice(br"\r"),
            ('\u{2028}', ObservedServer) => output.extend_from_slice(br"\u2028"),
            ('\u{2029}', ObservedServer) => output.extend_from_slice(br"\u2029"),
            ('\0'..='\u{1F}', Specification) => {
                output.extend_from_slice(format!("\\u{:04X}", u32::from(character)).as_bytes());
            }
            ('\0'..='\u{1F}', ObservedServer) => {
                output.extend_from_slice(format!("\\u{:04x}", u32::from(character)).as_bytes());
            }
            _ => output.extend_from_slice(character.encode_utf8(&mut [0; 4]).as_bytes()),
        }
    }
    output.push(b'"');
}

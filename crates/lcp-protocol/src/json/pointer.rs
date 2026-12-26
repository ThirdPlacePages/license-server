use std::fmt::{self, Write as _};

const DISPLAYED_CHARACTERS: usize = 64;

/// The place of a value in a document, as an RFC 6901 JSON Pointer.
///
/// Member names come from the input, so [`Display`](fmt::Display) writes every character outside
/// U+0020 to U+007E as `\u{XXXX}` and cuts a name after 64 characters, appending `...`. The text
/// is for people: it is not always a pointer that can be resolved. [`Debug`](fmt::Debug) writes
/// that same text.
#[derive(Clone, PartialEq, Eq, Default)]
pub struct JsonPointer {
    segments: Vec<Segment>,
}

#[derive(Clone, PartialEq, Eq)]
enum Segment {
    Member(String),
    Index(usize),
}

impl JsonPointer {
    /// The pointer to the whole document.
    pub fn root() -> Self {
        Self::default()
    }

    /// The pointer to the member called `name` of the object `self` points to.
    pub fn member(&self, name: &str) -> Self {
        self.join(Segment::Member(name.to_owned()))
    }

    /// The pointer to the element at `index` of the array `self` points to.
    pub fn index(&self, index: usize) -> Self {
        self.join(Segment::Index(index))
    }

    /// Whether the pointer is to the whole document.
    pub fn is_root(&self) -> bool {
        self.segments.is_empty()
    }

    fn join(&self, segment: Segment) -> Self {
        let mut segments = self.segments.clone();
        segments.push(segment);
        Self { segments }
    }
}

impl fmt::Display for JsonPointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for segment in &self.segments {
            f.write_char('/')?;
            match segment {
                Segment::Member(name) => write_name(f, name)?,
                Segment::Index(index) => write!(f, "{index}")?,
            }
        }
        Ok(())
    }
}

impl fmt::Debug for JsonPointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_tuple("JsonPointer")
            .field(&format_args!("\"{self}\""))
            .finish()
    }
}

fn write_name(f: &mut fmt::Formatter<'_>, name: &str) -> fmt::Result {
    let mut characters = name.chars();
    for character in characters.by_ref().take(DISPLAYED_CHARACTERS) {
        match character {
            '~' => f.write_str("~0")?,
            '/' => f.write_str("~1")?,
            ' '..='~' => f.write_char(character)?,
            _ => write!(f, "\\u{{{:X}}}", u32::from(character))?,
        }
    }
    if characters.next().is_some() {
        f.write_str("...")?;
    }
    Ok(())
}

#[derive(Clone, Copy)]
pub(crate) enum Path<'a> {
    Root,
    Member(&'a Path<'a>, &'a str),
    Index(&'a Path<'a>, usize),
}

impl Path<'_> {
    pub(crate) fn to_pointer(self) -> JsonPointer {
        let mut segments = Vec::new();
        let mut path = self;
        loop {
            match path {
                Path::Root => break,
                Path::Member(parent, name) => {
                    segments.push(Segment::Member(name.to_owned()));
                    path = *parent;
                }
                Path::Index(parent, index) => {
                    segments.push(Segment::Index(index));
                    path = *parent;
                }
            }
        }
        segments.reverse();
        JsonPointer { segments }
    }
}

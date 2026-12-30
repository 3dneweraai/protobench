//! The types of the variables, and their values as text.

#[cfg(not(target_arch = "wasm32"))]
use std::collections::HashMap;
use std::fmt::Write as _;

#[cfg(not(target_arch = "wasm32"))]
use super::dwarf::{Dwarf, tag};

/// A type, as far as a value of it is told by it.
#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Kind {
    Int {
        name: String,
        size: u8,
        signed: bool,
    },
    Bool,
    Char,
    Float,
    /// To what: a pointer is told by where it points.
    Pointer(String),
    Enum {
        name: String,
        size: u8,
        values: Vec<(i64, String)>,
    },
    Array(Box<Kind>, u16),
    Struct {
        name: String,
        size: u16,
        fields: Vec<(String, u16, Kind)>,
    },
    /// So many bytes, and nothing is known of what they are.
    Bytes(u16),
}

/// How much of a value is told: more than this is cut.
const ITEMS: usize = 16;
const LETTERS: usize = 60;

impl Kind {
    /// Bytes a value of it takes.
    pub(crate) fn size(&self) -> u16 {
        match self {
            Self::Int { size, .. } | Self::Enum { size, .. } => u16::from(*size),
            Self::Bool | Self::Char => 1,
            Self::Float => 4,
            Self::Pointer(_) => 2,
            Self::Array(of, count) => of.size().saturating_mul(*count),
            Self::Struct { size, .. } | Self::Bytes(size) => *size,
        }
    }

    /// What it is called in C.
    pub(crate) fn name(&self) -> String {
        match self {
            Self::Int { name, .. } | Self::Enum { name, .. } | Self::Struct { name, .. } => {
                name.clone()
            }
            Self::Bool => "bool".into(),
            Self::Char => "char".into(),
            Self::Float => "float".into(),
            Self::Pointer(to) => format!("{to} *"),
            Self::Array(of, count) => {
                // The first of `int a[2][3]` is the outer one.
                let of = of.name();
                match of.split_once('[') {
                    Some((of, rest)) => format!("{of}[{count}][{rest}"),
                    None => format!("{of}[{count}]"),
                }
            }
            Self::Bytes(1) => "1 byte".into(),
            Self::Bytes(size) => format!("{size} bytes"),
        }
    }

    /// The value that is at `at`, as C would write it. `byte` reads the
    /// memory it is in, and `ram` the RAM, which is where a pointer points.
    pub(crate) fn value(
        &self,
        at: u16,
        byte: &dyn Fn(u16) -> Option<u8>,
        ram: &dyn Fn(u16) -> Option<u8>,
    ) -> String {
        let mut text = String::new();
        self.write(&mut text, at, byte, ram, 0);
        text
    }

    fn write(
        &self,
        text: &mut String,
        at: u16,
        byte: &dyn Fn(u16) -> Option<u8>,
        ram: &dyn Fn(u16) -> Option<u8>,
        deep: u8,
    ) {
        let number = |size: u8| {
            let mut bytes = (0..u16::from(size)).rev();
            bytes.try_fold(0_u64, |sum, n| {
                Some(sum << 8 | u64::from(byte(at.checked_add(n)?)?))
            })
        };
        let signed = |size: u8| {
            let left = 64 - 8 * u32::from(size.clamp(1, 8));
            number(size).map(|n| (n << left).cast_signed() >> left)
        };
        let told = match self {
            Self::Int {
                size, signed: true, ..
            } => signed(*size).map(|n| n.to_string()),
            Self::Int { size, .. } => number(*size).map(|n| n.to_string()),
            Self::Bool => number(1).map(|n| match n {
                0 => "false".into(),
                1 => "true".into(),
                n => format!("true ({n})"),
            }),
            Self::Char => number(1).map(|n| {
                // One byte: it fits.
                let letter = u8::try_from(n).unwrap_or(0);
                if letter.is_ascii_graphic() || letter == b' ' {
                    format!("{n} '{}'", char::from(letter))
                } else {
                    n.to_string()
                }
            }),
            Self::Float => number(4).map(|n| {
                let bits = u32::try_from(n).unwrap_or(0);
                format!("{}", f32::from_bits(bits))
            }),
            Self::Pointer(to) => number(2).map(|n| {
                let to_text = to == "char" || to == "const char";
                // Two bytes: they fit.
                let to = u16::try_from(n).unwrap_or(0);
                let text = (to_text && to >= 0x100).then(|| quoted(to, u16::MAX, ram));
                match text.flatten() {
                    Some(text) => format!("{to:#06x} {text}"),
                    None => format!("{to:#06x}"),
                }
            }),
            Self::Enum { size, values, .. } => signed(*size).map(|n| {
                let named = values.iter().find(|(value, _)| *value == n);
                named.map_or_else(|| n.to_string(), |(_, name)| format!("{name} ({n})"))
            }),
            Self::Array(of, count) => {
                if **of == Self::Char
                    && let Some(quoted) = quoted(at, *count, byte)
                {
                    text.push_str(&quoted);
                    return;
                }
                if deep > 3 {
                    text.push_str("{…}");
                    return;
                }
                text.push('{');
                let step = of.size();
                for n in 0..*count {
                    if n > 0 {
                        text.push_str(", ");
                    }
                    if usize::from(n) == ITEMS {
                        text.push('…');
                        break;
                    }
                    let at = at.saturating_add(n.saturating_mul(step));
                    of.write(text, at, byte, ram, deep + 1);
                }
                text.push('}');
                return;
            }
            Self::Struct { name, fields, .. } => {
                // The text of an Arduino String is what it is to a person.
                if name == "String"
                    && let Some((_, far, _)) = fields.iter().find(|(name, ..)| name == "buffer")
                {
                    let half = |n: u16| byte(at.checked_add(far + n)?);
                    let to = half(0)
                        .zip(half(1))
                        .map(|(a, b)| u16::from_le_bytes([a, b]));
                    let said = to.map(|to| match to {
                        0 => "\"\"".into(),
                        to => quoted(to, u16::MAX, ram).unwrap_or_else(|| format!("{to:#06x}")),
                    });
                    text.push_str(&said.unwrap_or_else(|| "?".into()));
                    return;
                }
                if deep > 3 {
                    text.push_str("{…}");
                    return;
                }
                text.push('{');
                for (n, (name, far, of)) in fields.iter().enumerate() {
                    if n > 0 {
                        text.push_str(", ");
                    }
                    if n == ITEMS {
                        text.push('…');
                        break;
                    }
                    let _ = write!(text, "{name} = ");
                    of.write(text, at.saturating_add(*far), byte, ram, deep + 1);
                }
                text.push('}');
                return;
            }
            Self::Bytes(size) => {
                let some = (0..*size).take(ITEMS);
                let bytes = some.map(|n| byte(at.checked_add(n)?));
                let bytes: Option<Vec<String>> =
                    bytes.map(|b| b.map(|b| format!("{b:02x}"))).collect();
                bytes.map(|bytes| {
                    let more = if usize::from(*size) > ITEMS {
                        " …"
                    } else {
                        ""
                    };
                    format!("0x{}{more}", bytes.join(" "))
                })
            }
        };
        text.push_str(told.as_deref().unwrap_or("?"));
    }
}

/// A text of C between quotes: up to its zero, or to where its room ends.
/// Nothing when it is not all letters.
fn quoted(at: u16, room: u16, byte: &dyn Fn(u16) -> Option<u8>) -> Option<String> {
    let mut text = String::from('"');
    for n in 0..room {
        let letter = byte(at.checked_add(n)?)?;
        if letter == 0 {
            break;
        }
        if usize::from(n) == LETTERS {
            text.push('…');
            break;
        }
        match letter {
            b'\n' => text.push_str("\\n"),
            b'\r' => text.push_str("\\r"),
            b'\t' => text.push_str("\\t"),
            b'"' => text.push_str("\\\""),
            b' '..=b'~' => text.push(char::from(letter)),
            _ => return None,
        }
    }
    text.push('"');
    Some(text)
}

/// The types of a program, each made once.
#[cfg(not(target_arch = "wasm32"))]
pub(super) struct Kinds<'d, 'a> {
    dwarf: &'d Dwarf<'a>,
    index: &'d HashMap<usize, usize>,
    made: HashMap<usize, Kind>,
}

#[cfg(not(target_arch = "wasm32"))]
impl<'d, 'a> Kinds<'d, 'a> {
    pub(super) fn new(dwarf: &'d Dwarf<'a>, index: &'d HashMap<usize, usize>) -> Self {
        Self {
            dwarf,
            index,
            made: HashMap::new(),
        }
    }

    /// The type an entry is.
    pub(super) fn of(&mut self, at: usize) -> Kind {
        self.make(at, 0)
    }

    fn make(&mut self, at: usize, deep: u8) -> Kind {
        if let Some(kind) = self.made.get(&at) {
            return kind.clone();
        }
        let Some(&n) = self.index.get(&at) else {
            return Kind::Bytes(1);
        };
        // A type that is made of itself is not one.
        if deep > 12 {
            return Kind::Bytes(1);
        }
        let dwarf = self.dwarf;
        let entry = &dwarf.entries[n];
        let small = |size: u64| {
            u8::try_from(size)
                .ok()
                .filter(|size| (1..=8).contains(size))
        };
        let size = entry.size.unwrap_or(0);
        let bytes = Kind::Bytes(u16::try_from(size).unwrap_or(u16::MAX).max(1));
        let named = |other: &str| entry.name.unwrap_or(other).to_owned();
        let kind = match entry.tag {
            tag::BASE => match (entry.encoding, small(size)) {
                (0x02, _) => Kind::Bool,
                (0x04, Some(4)) => Kind::Float,
                // A `char`, and not the `signed char` that is a small number.
                (0x06, Some(1)) if entry.name == Some("char") => Kind::Char,
                (0x05 | 0x06 | 0x0d, Some(size)) => Kind::Int {
                    name: named("int"),
                    size,
                    signed: true,
                },
                (0x07 | 0x08 | 0x10, Some(size)) => Kind::Int {
                    name: named("unsigned"),
                    size,
                    signed: false,
                },
                _ => bytes,
            },
            tag::TYPEDEF => match entry.kind.map(|at| self.make(at, deep + 1)) {
                // The name the person gave is the one that is told.
                Some(Kind::Int { size, signed, .. }) => Kind::Int {
                    name: named("int"),
                    size,
                    signed,
                },
                Some(Kind::Enum { size, values, .. }) => Kind::Enum {
                    name: named("enum"),
                    size,
                    values,
                },
                Some(Kind::Struct { size, fields, .. }) => Kind::Struct {
                    name: named("struct"),
                    size,
                    fields,
                },
                Some(kind) => kind,
                None => bytes,
            },
            tag::CONST | tag::VOLATILE => match entry.kind {
                Some(at) => self.make(at, deep + 1),
                None => bytes,
            },
            tag::POINTER | tag::REFERENCE => Kind::Pointer(self.pointed(entry.kind)),
            tag::ENUM => Kind::Enum {
                name: named("enum"),
                size: small(size).unwrap_or(1),
                values: self
                    .inside(n)
                    .filter(|entry| entry.tag == tag::ENUMERATOR)
                    .filter_map(|entry| Some((entry.constant?, entry.name?.to_owned())))
                    .collect(),
            },
            tag::ARRAY => {
                let ranges: Vec<u16> = self
                    .inside(n)
                    .filter(|entry| entry.tag == tag::RANGE)
                    .map(|entry| u16::try_from(entry.count.unwrap_or(0)).unwrap_or(0))
                    .collect();
                let of = entry
                    .kind
                    .map_or(Kind::Bytes(1), |at| self.make(at, deep + 1));
                let array = |of, count| Kind::Array(Box::new(of), count);
                ranges.into_iter().rev().fold(of, array)
            }
            tag::STRUCT | tag::CLASS | tag::UNION => {
                let fields: Vec<_> = self
                    .inside(n)
                    .filter(|entry| matches!(entry.tag, tag::MEMBER | tag::INHERITANCE))
                    // What is shared by all of them is a variable by itself.
                    .filter(|entry| entry.member.is_some() || dwarf.entries[n].tag == tag::UNION)
                    .filter_map(|entry| {
                        let far = u16::try_from(entry.member.unwrap_or(0)).ok()?;
                        Some((entry.name.unwrap_or("base").to_owned(), far, entry.kind?))
                    })
                    .collect();
                let fields = fields.into_iter();
                Kind::Struct {
                    name: named("struct"),
                    size: u16::try_from(size).unwrap_or(u16::MAX),
                    fields: fields
                        .map(|(name, far, at)| (name, far, self.make(at, deep + 1)))
                        .collect(),
                }
            }
            _ => bytes,
        };
        self.made.insert(at, kind.clone());
        kind
    }

    /// The entries directly inside another.
    fn inside(&self, n: usize) -> impl Iterator<Item = &'d super::dwarf::Entry<'a>> + use<'d, 'a> {
        let entries = &self.dwarf.entries;
        let depth = entries[n].depth;
        let after = entries[n + 1..].iter();
        after
            .take_while(move |entry| entry.depth > depth)
            .filter(move |entry| entry.depth == depth + 1)
    }

    /// What a pointer points to, by its name alone: it may point to a thing
    /// that has it inside.
    fn pointed(&self, mut at: Option<usize>) -> String {
        let mut before = "";
        for _ in 0..6 {
            let Some(&n) = at.and_then(|at| self.index.get(&at)) else {
                return format!("{before}void");
            };
            let entry = &self.dwarf.entries[n];
            match (entry.tag, entry.name) {
                (_, Some(name)) => return format!("{before}{name}"),
                (tag::CONST, _) => before = "const ",
                (tag::VOLATILE, _) => {}
                (tag::POINTER, _) => return format!("{before}{} *", "void"),
                _ => return format!("{before}struct"),
            }
            at = entry.kind;
        }
        "void".into()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int(size: u8, signed: bool) -> Kind {
        Kind::Int {
            name: "int".into(),
            size,
            signed,
        }
    }

    #[test]
    fn a_value_is_written_as_c_would() {
        let memory = |at: u16| -> Option<u8> {
            let ram = [
                0xfd, 0xff, 7, b'a', b'b', 0, 0, 0, 0xc0, 0x3f, 0x03, 0x01, 5, b'"', 9, 0xff,
            ];
            ram.get(usize::from(at.checked_sub(0x100)?)).copied()
        };
        let told = |kind: &Kind, at| kind.value(at, &memory, &memory);
        assert_eq!(told(&int(2, true), 0x100), "-3");
        assert_eq!(told(&int(2, false), 0x100), "65533");
        assert_eq!(told(&int(1, true), 0x102), "7");
        assert_eq!(told(&Kind::Float, 0x106), "1.5");
        assert_eq!(told(&Kind::Char, 0x103), "97 'a'");
        assert_eq!(told(&Kind::Char, 0x105), "0");
        assert_eq!(told(&Kind::Bool, 0x105), "false");
        assert_eq!(told(&Kind::Bool, 0x10c), "true (5)");
        let text = Kind::Array(Box::new(Kind::Char), 4);
        assert_eq!(told(&text, 0x103), "\"ab\"");
        assert_eq!(told(&text, 0x10d), "{34 '\"', 9, 255, ?}");
        assert_eq!(told(&Kind::Pointer("char".into()), 0x10a), "0x0103 \"ab\"");
        assert_eq!(told(&Kind::Pointer("int".into()), 0x10a), "0x0103");
        let mode = Kind::Enum {
            name: "Mode".into(),
            size: 1,
            values: vec![(0, "IDLE".into()), (5, "BUSY".into())],
        };
        assert_eq!(told(&mode, 0x10c), "BUSY (5)");
        assert_eq!(told(&mode, 0x102), "7");
        let point = Kind::Struct {
            name: "Point".into(),
            size: 7,
            fields: vec![
                ("x".into(), 0, int(2, true)),
                ("tag".into(), 2, int(1, false)),
                ("name".into(), 3, text),
            ],
        };
        assert_eq!(told(&point, 0x100), "{x = -3, tag = 7, name = \"ab\"}");
        let string = Kind::Struct {
            name: "String".into(),
            size: 6,
            fields: vec![("buffer".into(), 0, Kind::Pointer("char".into()))],
        };
        assert_eq!(told(&string, 0x10a), "\"ab\"");
        assert_eq!(told(&Kind::Bytes(3), 0x100), "0xfd ff 07");
        // There is nothing past the end of the RAM.
        assert_eq!(told(&int(2, true), 0x10f), "?");
        let table = Kind::Array(Box::new(Kind::Array(Box::new(int(1, false)), 3)), 2);
        assert_eq!((table.name(), table.size()), ("int[2][3]".into(), 6));
        let long = Kind::Array(Box::new(int(1, false)), 100);
        assert!(told(&long, 0x100).ends_with("…}"));
    }
}

//! A value of the program or of the chip, by the name a person gives it.

use protobench_engine_avr::Model;

use super::{Held, Kind, Map, Space, Variable};

/// The flags of the status register, from bit 7 down.
pub(crate) const FLAGS: &str = "ITHSVNZC";
/// The most bytes of the memory that are read at once.
pub(crate) const BYTES: u16 = 256;

/// Something that was asked for by its name, and read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Reading {
    pub(crate) name: String,
    /// What it is, when that says something: the type of a variable.
    pub(crate) kind: Option<String>,
    pub(crate) value: String,
}

/// Why nothing was read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Unread {
    /// The compiler keeps it in registers, or did without it.
    Gone,
    /// Nothing is called that.
    Unknown,
    /// It has no such part: a field it has not, or past the end of it.
    NoPart,
}

/// What is asked for of the chip itself.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Of {
    /// `r0` to `r31`.
    Register(u16),
    /// Two of them.
    Pair(u16),
    /// A register of the I/O.
    Io(u16),
    /// The two halves of one, the low one first.
    Wide(u16),
    Pc,
    Sp,
    Sreg,
    /// So many bytes from an address on.
    Bytes(Memory, u32, u16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Memory {
    Data,
    Flash,
    Eeprom,
}

/// A number, in the way C writes it: `0x100`, `0b1010` or `256`.
fn number(text: &str) -> Option<u32> {
    let text = text.trim();
    let lower = text.to_ascii_lowercase();
    if let Some(hex) = lower.strip_prefix("0x") {
        u32::from_str_radix(hex, 16).ok()
    } else if let Some(bits) = lower.strip_prefix("0b") {
        u32::from_str_radix(bits, 2).ok()
    } else {
        text.parse().ok()
    }
}

/// What of the chip has this name, if anything.
fn of_chip(model: Model, what: &str) -> Option<Of> {
    let upper = what.trim().to_ascii_uppercase();
    match upper.as_str() {
        "PC" => return Some(Of::Pc),
        "SP" => return Some(Of::Sp),
        "SREG" => return Some(Of::Sreg),
        "X" => return Some(Of::Pair(26)),
        "Y" => return Some(Of::Pair(28)),
        "Z" => return Some(Of::Pair(30)),
        _ => {}
    }
    if let Some(n) = upper.strip_prefix('R').and_then(|n| n.parse().ok())
        && n < 32
    {
        return Some(Of::Register(n));
    }
    let named = |name: &str| model.registers().find(|(_, known)| *known == name);
    if let Some((at, _)) = named(&upper) {
        return Some(Of::Io(at));
    }
    // `ADC` for `ADCL` and `ADCH`, as avr-libc has it.
    if let (Some((low, _)), Some(_)) = (named(&format!("{upper}L")), named(&format!("{upper}H"))) {
        return Some(Of::Wide(low));
    }
    // An address, with how many bytes after it.
    let (memory, rest) = match upper.split_once(':') {
        Some(("FLASH", rest)) => (Memory::Flash, rest),
        Some(("EEPROM", rest)) => (Memory::Eeprom, rest),
        Some(("RAM", rest)) => (Memory::Data, rest),
        _ => (Memory::Data, upper.as_str()),
    };
    let (at, count) = match rest.split_once(':') {
        Some((at, count)) => (number(at)?, number(count)?),
        None => (number(rest)?, 1),
    };
    let count = u16::try_from(count).unwrap_or(BYTES).clamp(1, BYTES);
    Some(Of::Bytes(memory, at, count))
}

/// A byte with its bits, for a register whose bits mean something each.
pub(crate) fn bits(value: u8) -> String {
    format!("{value:#04x} (0b{value:08b})")
}

/// The flags that are set, by their letters, and a point for those that are
/// not.
pub(crate) fn flags(sreg: u8) -> String {
    let letters = FLAGS.chars().enumerate();
    letters
        .map(|(n, letter)| if sreg << n & 0x80 == 0 { '·' } else { letter })
        .collect()
}

/// A byte of one of the memories of the chip.
fn byte(chip: &impl Held, memory: Memory, at: u32) -> Option<u8> {
    let near = u16::try_from(at);
    match memory {
        Memory::Data => chip.data(near.ok()?),
        Memory::Flash => chip.flash(at),
        Memory::Eeprom => chip.eeprom(near.ok()?),
    }
}

/// Bytes as a listing: sixteen to a line, with the address before them and
/// their letters after.
pub(crate) fn listing(bytes: &[(u32, u8)]) -> String {
    let line = |row: &[(u32, u8)]| {
        let numbers: Vec<String> = row.iter().map(|(_, b)| format!("{b:02x}")).collect();
        let letter = |b: u8| {
            if (b' '..=b'~').contains(&b) {
                char::from(b)
            } else {
                '.'
            }
        };
        let letters: String = row.iter().map(|(_, b)| letter(*b)).collect();
        format!("{:#06x}: {:<47}  {letters}", row[0].0, numbers.join(" "))
    };
    let lines: Vec<String> = bytes.chunks(16).map(line).collect();
    lines.join("\n")
}

impl Of {
    fn read(self, chip: &impl Held) -> Option<String> {
        let data = |at| chip.data(at).unwrap_or(0);
        Some(match self {
            Self::Register(n) => format!("{0:#04x} ({0})", data(n)),
            Self::Pair(n) => format!("{0:#06x} ({0})", chip.word(n)),
            Self::Io(at) => bits(data(at)),
            Self::Wide(at) => format!("{0} ({0:#06x})", chip.word(at)),
            Self::Pc => format!("{:#06x}", chip.pc()),
            Self::Sp => format!("{:#06x}", chip.word(0x5d)),
            Self::Sreg => {
                let sreg = data(0x5f);
                format!("{sreg:#04x} {}", flags(sreg))
            }
            Self::Bytes(memory, at, count) => {
                let read = |n| {
                    let at = at.checked_add(n)?;
                    Some((at, byte(chip, memory, at)?))
                };
                let bytes: Vec<(u32, u8)> = (0..count.into()).map_while(read).collect();
                match bytes[..] {
                    [] => return None,
                    [(_, one)] => format!("{one:#04x} ({one})"),
                    _ => listing(&bytes),
                }
            }
        })
    }
}

/// What follows the name of a variable: fields and places in an array.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Part<'a> {
    Field(&'a str),
    Place(u16),
}

/// Cuts `where.name[2]` into its name and what is asked for inside.
fn cut(what: &str) -> Option<(&str, Vec<Part<'_>>)> {
    let end = what.find(['.', '[']).unwrap_or(what.len());
    let (name, mut rest) = what.split_at(end);
    let mut parts = Vec::new();
    while !rest.is_empty() {
        if let Some(after) = rest.strip_prefix('.') {
            let end = after.find(['.', '[']).unwrap_or(after.len());
            let (field, after) = after.split_at(end);
            parts.push(Part::Field(field.trim()));
            rest = after;
        } else {
            let (place, after) = rest.strip_prefix('[')?.split_once(']')?;
            parts.push(Part::Place(u16::try_from(number(place)?).ok()?));
            rest = after;
        }
    }
    Some((name.trim(), parts))
}

impl Variable {
    /// Its value now.
    pub(crate) fn value(&self, chip: &impl Held) -> String {
        Self::value_at(&self.kind, self.space, chip)
    }

    fn value_at(kind: &Kind, space: Space, chip: &impl Held) -> String {
        let ram = |at| chip.data(at);
        let of = |memory: Memory, at: u32| {
            let read = |far: u16| byte(chip, memory, at + u32::from(far));
            kind.value(0, &read, &ram)
        };
        match space {
            Space::Ram(at) => of(Memory::Data, at.into()),
            Space::Flash(at) => of(Memory::Flash, at),
            Space::Eeprom(at) => of(Memory::Eeprom, at.into()),
            Space::Constant(value) => {
                let bytes = value.to_le_bytes();
                let read = |at: u16| bytes.get(usize::from(at)).copied();
                kind.value(0, &read, &ram)
            }
        }
    }

    /// What is inside it, however deep.
    fn inside(&self, parts: &[Part<'_>]) -> Option<(&Kind, Space)> {
        let mut far = 0_u16;
        let mut kind = &self.kind;
        for part in parts {
            match (part, kind) {
                (Part::Field(name), Kind::Struct { fields, .. }) => {
                    let (_, at, of) = fields.iter().find(|(field, ..)| field == name)?;
                    far = far.checked_add(*at)?;
                    kind = of;
                }
                (Part::Place(n), Kind::Array(of, count)) if n < count => {
                    far = far.checked_add(of.size().checked_mul(*n)?)?;
                    kind = of;
                }
                _ => return None,
            }
        }
        let space = match self.space {
            Space::Ram(at) => Space::Ram(at.checked_add(far)?),
            Space::Flash(at) => Space::Flash(at.checked_add(far.into())?),
            Space::Eeprom(at) => Space::Eeprom(at.checked_add(far)?),
            Space::Constant(value) => Space::Constant(value),
        };
        Some((kind, space))
    }
}

/// The variable of a name. Of those with the same one: that of the function
/// asked for, or else of the one the program is in, or of none.
fn named<'m>(map: &'m Map, of: Option<&str>, name: &str, pc: u32) -> Option<&'m Variable> {
    let here = map.place(pc).function;
    let rank = |v: &&Variable| {
        let is_near = v.of.is_some() && v.of == here;
        (!is_near, v.of.is_some(), !v.mine)
    };
    let named = map.variables.iter().filter(|v| v.name == name);
    let named = named.filter(|v| of.is_none() || v.of.as_deref() == of);
    named.min_by_key(rank)
}

/// Where in the data what is asked for by its name is, and how many bytes it
/// has: for what the program can write to.
pub(crate) fn place_of(what: &str, chip: &impl Held, map: Option<&Map>) -> Option<(u16, u16)> {
    let what = what.trim();
    let (of, rest) = match what.split_once("::") {
        Some((of, rest)) => (Some(of.trim()), rest),
        None => (None, what),
    };
    if let Some(map) = map
        && let Some((name, parts)) = cut(rest)
        && let Some(found) = named(map, of, name, chip.pc())
    {
        let (kind, space) = found.inside(&parts)?;
        return match space {
            Space::Ram(at) => Some((at, kind.size().max(1))),
            _ => None,
        };
    }
    match of_chip(chip.model(), what)? {
        Of::Register(at) | Of::Io(at) => Some((at, 1)),
        Of::Pair(at) | Of::Wide(at) => Some((at, 2)),
        Of::Bytes(Memory::Data, at, count) => Some((u16::try_from(at).ok()?, count)),
        Of::Sreg => Some((0x5f, 1)),
        Of::Sp => Some((0x5d, 2)),
        Of::Pc | Of::Bytes(..) => None,
    }
}

impl Reading {
    /// Reads what is asked for by its name: a variable, or a part of one, as
    /// `count`, `where.x`, `hits[2]` or `twice::calls` for the one that is
    /// static in a function; a register of the chip, as `r24`, `PORTB`,
    /// `TCNT1`, `SP` or `PC`; or the memory, as `0x100:16`, `flash:0:32` or
    /// `eeprom:0`.
    pub(crate) fn of(what: &str, chip: &impl Held, map: Option<&Map>) -> Result<Self, Unread> {
        let what = what.trim();
        let mut why = Unread::Unknown;
        if let Some(map) = map {
            let (of, rest) = match what.split_once("::") {
                Some((of, rest)) => (Some(of.trim()), rest),
                None => (None, what),
            };
            if let Some((name, parts)) = cut(rest) {
                if let Some(found) = named(map, of, name, chip.pc()) {
                    let (kind, space) = found.inside(&parts).ok_or(Unread::NoPart)?;
                    return Ok(Self {
                        name: what.to_owned(),
                        kind: Some(kind.name()),
                        value: Variable::value_at(kind, space, chip),
                    });
                }
                if map.gone.iter().any(|gone| gone == name) {
                    why = Unread::Gone;
                }
            }
        }
        let found = of_chip(chip.model(), what).ok_or(why)?;
        let value = found.read(chip).ok_or(Unread::NoPart)?;
        Ok(Self {
            name: what.to_owned(),
            kind: None,
            value,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of_chip(what: &str) -> Option<Of> {
        super::of_chip(Model::Atmega328p, what)
    }

    #[test]
    fn a_name_is_found_among_what_the_chip_has() {
        assert_eq!(of_chip("r24"), Some(Of::Register(24)));
        assert_eq!(of_chip("R32"), None);
        assert_eq!(of_chip("portb"), Some(Of::Io(0x25)));
        assert_eq!(of_chip("TCNT1"), Some(Of::Wide(0x84)));
        assert_eq!(of_chip("ADC"), Some(Of::Wide(0x78)));
        assert_eq!(of_chip("Z"), Some(Of::Pair(30)));
        assert_eq!(
            of_chip("0x100:16"),
            Some(Of::Bytes(Memory::Data, 0x100, 16))
        );
        assert_eq!(
            of_chip("flash:0:9999"),
            Some(Of::Bytes(Memory::Flash, 0, BYTES))
        );
        assert_eq!(of_chip("eeprom:3"), Some(Of::Bytes(Memory::Eeprom, 3, 1)));
        assert_eq!(of_chip("count"), None);
        // The larger chip has more of them, and more flash than 16 bits reach.
        let mega = |what: &str| super::of_chip(Model::Atmega2560, what);
        assert_eq!(
            [of_chip("PORTL"), mega("PORTL")],
            [None, Some(Of::Io(0x10b))]
        );
        assert_eq!(mega("TCNT5"), Some(Of::Wide(0x124)));
        assert_eq!(
            mega("flash:0x20000:2"),
            Some(Of::Bytes(Memory::Flash, 0x2_0000, 2))
        );
    }

    #[test]
    fn what_can_be_written_to_is_somewhere_in_the_data() {
        let sim = crate::sim::Sim::new(crate::Opened::blink().unwrap()).unwrap();
        let place = |what| place_of(what, sim.chip().unwrap(), None);
        assert_eq!(place("r24"), Some((24, 1)));
        assert_eq!(place("PORTB"), Some((0x25, 1)));
        assert_eq!(place("TCNT1"), Some((0x84, 2)));
        assert_eq!(place("SREG"), Some((0x5f, 1)));
        assert_eq!(place("0x100:16"), Some((0x100, 16)));
        for nowhere in ["PC", "flash:0", "eeprom:0", "count"] {
            assert_eq!(place(nowhere), None, "{nowhere}");
        }
    }

    #[test]
    fn a_name_is_cut_into_what_is_inside_what() {
        let (name, parts) = cut("where.name[0x2]").unwrap();
        assert_eq!(name, "where");
        assert_eq!(parts, [Part::Field("name"), Part::Place(2)]);
        assert_eq!(cut("count"), Some(("count", vec![])));
        assert_eq!(cut("a[b]"), None);
        assert_eq!(cut("a[1"), None);
    }

    #[test]
    fn bytes_are_listed_sixteen_to_a_line() {
        let bytes: Vec<(u32, u8)> = (0x100..0x112).zip(b'A'..).collect();
        let told = listing(&bytes);
        let mut lines = told.lines();
        assert_eq!(
            lines.next().unwrap(),
            "0x0100: 41 42 43 44 45 46 47 48 49 4a 4b 4c 4d 4e 4f 50  ABCDEFGHIJKLMNOP"
        );
        assert!(lines.next().unwrap().starts_with("0x0110: 51 52 "));
        assert_eq!(flags(0b1000_0010), "I·····Z·");
    }
}

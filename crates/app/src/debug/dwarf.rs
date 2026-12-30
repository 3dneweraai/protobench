//! What avr-gcc says of a program for a debugger, in DWARF, versions 2 to 5:
//! which line each instruction came from, what was made a part of what, the
//! variables and their types, and where a function keeps the way back.
//!
//! It is read here and not asked of the toolchain, so that it is the same
//! with an avr-gcc of the system, with the one arduino-cli brings and hides,
//! and in a page, where there is none. Any of it may be missing or cut: what
//! cannot be read is left out, and nothing here trusts what the file says.

use std::collections::HashMap;

use super::elf::{Elf, Reader};

/// More entries than any program of 32 KB has.
const MOST: usize = 300_000;

/// What an attribute of an entry holds.
#[derive(Debug, Clone, PartialEq)]
enum Value<'a> {
    Number(u64),
    Signed(i64),
    /// Another entry, by its place in the whole section.
    Entry(usize),
    Block(&'a [u8]),
    Text(&'a str),
    /// A place in a list of ranges, by its number.
    Listed(u64),
    Other,
}

/// An entry of the tree, with only what is asked of one here.
#[derive(Debug, Clone, Default)]
pub(super) struct Entry<'a> {
    /// Its place in the section, which is how others name it.
    pub(super) offset: usize,
    pub(super) tag: u64,
    pub(super) depth: usize,
    /// The unit it is of.
    pub(super) unit: usize,
    pub(super) name: Option<&'a str>,
    pub(super) kind: Option<usize>,
    /// The entry that says the rest of it.
    pub(super) origin: Option<usize>,
    pub(super) location: Option<&'a [u8]>,
    pub(super) constant: Option<i64>,
    pub(super) file: Option<u64>,
    pub(super) line: Option<u32>,
    pub(super) called: Option<u32>,
    pub(super) size: Option<u64>,
    pub(super) encoding: u64,
    /// The last index of an array, or how many there are.
    pub(super) count: Option<u64>,
    pub(super) member: Option<u64>,
    /// Where its instructions are, in bytes.
    pub(super) ranges: Vec<(u32, u32)>,
}

pub(super) mod tag {
    pub(crate) const ARRAY: u64 = 0x01;
    pub(crate) const CLASS: u64 = 0x02;
    pub(crate) const ENUM: u64 = 0x04;
    pub(crate) const PARAMETER: u64 = 0x05;
    pub(crate) const MEMBER: u64 = 0x0d;
    pub(crate) const POINTER: u64 = 0x0f;
    pub(crate) const REFERENCE: u64 = 0x10;
    pub(crate) const UNIT: u64 = 0x11;
    pub(crate) const STRUCT: u64 = 0x13;
    pub(crate) const TYPEDEF: u64 = 0x16;
    pub(crate) const UNION: u64 = 0x17;
    pub(crate) const INHERITANCE: u64 = 0x1c;
    pub(crate) const INLINED: u64 = 0x1d;
    pub(crate) const RANGE: u64 = 0x21;
    pub(crate) const BASE: u64 = 0x24;
    pub(crate) const CONST: u64 = 0x26;
    pub(crate) const ENUMERATOR: u64 = 0x28;
    pub(crate) const FUNCTION: u64 = 0x2e;
    pub(crate) const VARIABLE: u64 = 0x34;
    pub(crate) const VOLATILE: u64 = 0x35;
}

mod name {
    pub(super) const NAME: u64 = 0x03;
    pub(super) const LOCATION: u64 = 0x02;
    pub(super) const BYTE_SIZE: u64 = 0x0b;
    pub(super) const STATEMENTS: u64 = 0x10;
    pub(super) const LOW: u64 = 0x11;
    pub(super) const HIGH: u64 = 0x12;
    pub(super) const CONSTANT: u64 = 0x1c;
    pub(super) const UPPER_BOUND: u64 = 0x2f;
    pub(super) const ORIGIN: u64 = 0x31;
    pub(super) const COUNT: u64 = 0x37;
    pub(super) const MEMBER_LOCATION: u64 = 0x38;
    pub(super) const DECLARED_FILE: u64 = 0x3a;
    pub(super) const DECLARED_LINE: u64 = 0x3b;
    pub(super) const ENCODING: u64 = 0x3e;
    pub(super) const SPECIFICATION: u64 = 0x47;
    pub(super) const TYPE: u64 = 0x49;
    pub(super) const RANGES: u64 = 0x55;
    pub(super) const CALLED_LINE: u64 = 0x59;
    pub(super) const RANGES_BASE: u64 = 0x74;
}

/// How an entry is written: its tag, whether entries are inside it, and each
/// attribute with its form.
#[derive(Debug, Clone, Default)]
struct Shape {
    tag: u64,
    has_inside: bool,
    attributes: Vec<(u64, u64, i64)>,
}

/// A row of the table of lines: from this address on, to the next row.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Row {
    pub(super) at: u32,
    /// The line, when it is one of the file asked about.
    pub(super) line: Option<u32>,
    /// Whether a line begins there, for a debugger to stop.
    pub(super) begins: bool,
    /// Nothing is said from here on.
    pub(super) ends: bool,
}

/// All of it that was read.
#[derive(Debug, Default)]
pub(super) struct Dwarf<'a> {
    pub(super) entries: Vec<Entry<'a>>,
    /// Which files of each unit are the one asked about.
    files: HashMap<usize, Vec<bool>>,
    pub(super) rows: Vec<Row>,
    pub(super) frames: Vec<Frame>,
}

/// Where the way back is, from an address on: at a distance above a pointer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Frame {
    pub(super) at: u32,
    pub(super) end: u32,
    /// The pointer it goes by: Y, or else the stack pointer.
    pub(super) by_y: bool,
    pub(super) above: u16,
    /// How far below that the caller's Y was kept, its two halves, if it was.
    pub(super) kept: Option<(u16, u16)>,
}

impl Dwarf<'_> {
    /// Whether an entry was written in the file asked about.
    pub(super) fn is_mine(&self, entry: &Entry<'_>) -> bool {
        let files = self.files.get(&entry.unit);
        let file = entry.file.and_then(|n| usize::try_from(n).ok());
        files
            .zip(file)
            .is_some_and(|(files, n)| files.get(n) == Some(&true))
    }
}

/// Reads what the file has. `mine` is the name of the source a person wrote.
pub(super) fn read<'a>(elf: &Elf<'a>, mine: &str) -> Dwarf<'a> {
    let mut dwarf = Dwarf::default();
    let info = elf.bytes(".debug_info");
    let mut at = 0;
    while at < info.len() && dwarf.entries.len() < MOST {
        let Some(next) = unit(elf, mine, at, &mut dwarf) else {
            break;
        };
        at = next;
    }
    dwarf.rows.sort_by_key(|row| (row.at, !row.ends));
    dwarf.frames = frames(elf.bytes(".debug_frame"));
    dwarf
}

/// One unit, and answers where the next one is.
fn unit<'a>(elf: &Elf<'a>, mine: &str, start: usize, dwarf: &mut Dwarf<'a>) -> Option<usize> {
    let mut reader = Reader::new(elf.bytes(".debug_info"), start);
    let long = reader.u32()? as usize;
    let mut inside = reader.part(long)?;
    let next = reader.at();
    let version = inside.u16()?;
    if !(2..=5).contains(&version) {
        return Some(next);
    }
    let (shapes, wide) = if version >= 5 {
        let (kind, wide) = (inside.u8()?, inside.u8()?);
        // Of what is in this one alone: no part of it is in another file.
        if kind != 1 && kind != 3 {
            return Some(next);
        }
        (inside.u32()?, wide)
    } else {
        let shapes = inside.u32()?;
        (shapes, inside.u8()?)
    };
    let shapes = shapes_at(elf.bytes(".debug_abbrev"), shapes as usize)?;
    let mut unit = Unit {
        elf,
        start,
        version,
        wide: usize::from(wide),
        base: 0,
        ranges: 0,
    };
    let mut depth = 0_usize;
    while !inside.is_over() && dwarf.entries.len() < MOST {
        let offset = inside.at();
        let code = inside.uleb()?;
        if code == 0 {
            depth = depth.saturating_sub(1);
            continue;
        }
        let shape = shapes.get(&code)?;
        let (entry, statements) = unit.entry(&mut inside, shape, offset, depth)?;
        if let Some(statements) = statements {
            let files = lines(
                elf,
                statements,
                mine,
                usize::from(version >= 5),
                &mut dwarf.rows,
            );
            dwarf.files.insert(start, files.unwrap_or_default());
        }
        dwarf.entries.push(entry);
        depth += usize::from(shape.has_inside);
    }
    Some(next)
}

fn shapes_at(section: &[u8], at: usize) -> Option<HashMap<u64, Shape>> {
    let mut reader = Reader::new(section, at);
    let mut shapes = HashMap::new();
    loop {
        let code = reader.uleb()?;
        if code == 0 {
            return Some(shapes);
        }
        let mut shape = Shape {
            tag: reader.uleb()?,
            has_inside: reader.u8()? != 0,
            attributes: Vec::new(),
        };
        loop {
            let (name, form) = (reader.uleb()?, reader.uleb()?);
            // The value itself, for a form that has it here.
            let value = if form == 0x21 { reader.sleb()? } else { 0 };
            if (name, form) == (0, 0) {
                break;
            }
            shape.attributes.push((name, form, value));
        }
        shapes.insert(code, shape);
    }
}

struct Unit<'e, 'a> {
    elf: &'e Elf<'a>,
    start: usize,
    version: u16,
    /// Bytes of an address.
    wide: usize,
    /// What its ranges count from, and where the table of their lists is.
    base: u32,
    ranges: usize,
}

impl<'a> Unit<'_, 'a> {
    /// An entry; and for the first of a unit, where its lines are.
    fn entry(
        &mut self,
        reader: &mut Reader<'a>,
        shape: &Shape,
        offset: usize,
        depth: usize,
    ) -> Option<(Entry<'a>, Option<usize>)> {
        let mut entry = Entry {
            offset,
            tag: shape.tag,
            depth,
            unit: self.start,
            ..Entry::default()
        };
        let (mut low, mut high, mut ranges) = (None, None, None);
        let mut statements = None;
        for &(name, form, implicit) in &shape.attributes {
            let value = self.value(reader, form, implicit)?;
            let number = match value {
                Value::Number(n) => Some(n),
                Value::Signed(n) => u64::try_from(n).ok(),
                _ => None,
            };
            let small = number.and_then(|n| u32::try_from(n).ok());
            match name {
                name::NAME => {
                    if let Value::Text(text) = value {
                        entry.name = Some(text);
                    }
                }
                name::TYPE | name::ORIGIN | name::SPECIFICATION => {
                    if let Value::Entry(at) = value {
                        let to = if name == name::TYPE {
                            &mut entry.kind
                        } else {
                            &mut entry.origin
                        };
                        *to = Some(at);
                    }
                }
                name::LOCATION => {
                    if let Value::Block(block) = value {
                        entry.location = Some(block);
                    }
                }
                name::CONSTANT => {
                    entry.constant = match value {
                        Value::Signed(n) => Some(n),
                        Value::Number(n) => i64::try_from(n).ok(),
                        _ => None,
                    }
                }
                name::MEMBER_LOCATION => {
                    entry.member = match value {
                        // Written as a sum: `DW_OP_plus_uconst`.
                        Value::Block([0x23, rest @ ..]) => Reader::new(rest, 0).uleb(),
                        _ => number,
                    }
                }
                name::LOW => low = small,
                // An address, or how far from the low one.
                name::HIGH => high = small.map(|high| (high, form == 0x01)),
                name::RANGES => ranges = Some(value),
                name::RANGES_BASE => self.ranges = usize::try_from(number?).ok()?,
                name::DECLARED_FILE => entry.file = number,
                name::DECLARED_LINE => entry.line = small,
                name::CALLED_LINE => entry.called = small,
                name::BYTE_SIZE => entry.size = number,
                name::ENCODING => entry.encoding = number.unwrap_or(0),
                // One less than there are; an array of none has no last.
                name::UPPER_BOUND => {
                    entry.count = number.and_then(|last| last.checked_add(1));
                }
                name::COUNT => entry.count = number,
                name::STATEMENTS => statements = number.and_then(|n| usize::try_from(n).ok()),
                _ => {}
            }
        }
        if shape.tag == tag::UNIT {
            self.base = low.unwrap_or(0);
        }
        if let Some((low, (high, is_address))) = low.zip(high) {
            let end = if is_address {
                high
            } else {
                low.checked_add(high)?
            };
            entry.ranges.push((low, end));
        }
        if let Some(ranges) = ranges {
            entry.ranges = self.ranges(&ranges).unwrap_or_default();
        }
        entry.ranges.retain(|(from, to)| from < to);
        Some((entry, statements))
    }

    fn value(&self, reader: &mut Reader<'a>, form: u64, implicit: i64) -> Option<Value<'a>> {
        let bytes = |reader: &mut Reader<'a>, count: Option<u64>| {
            Some(Value::Block(reader.take(usize::try_from(count?).ok()?)?))
        };
        let of_unit = |at: Option<u64>| {
            let at = usize::try_from(at?).ok()?;
            Some(Value::Entry(self.start.checked_add(at)?))
        };
        let text = |section: &str, at: Option<u32>| {
            let text = Reader::new(self.elf.bytes(section), at? as usize).text();
            Some(text.map_or(Value::Other, Value::Text))
        };
        match form {
            // An address.
            0x01 => reader.number(self.wide).map(Value::Number),
            // Blocks, each with its length before it.
            0x03 => {
                let count = reader.u16().map(u64::from);
                bytes(reader, count)
            }
            0x04 => {
                let count = reader.u32().map(u64::from);
                bytes(reader, count)
            }
            0x0a => {
                let count = reader.u8().map(u64::from);
                bytes(reader, count)
            }
            0x09 | 0x18 => {
                let count = reader.uleb();
                bytes(reader, count)
            }
            // Numbers.
            0x05 => reader.number(2).map(Value::Number),
            0x06 | 0x17 => reader.number(4).map(Value::Number),
            0x07 => reader.number(8).map(Value::Number),
            0x0b => reader.number(1).map(Value::Number),
            0x0d => reader.sleb().map(Value::Signed),
            0x0f => reader.uleb().map(Value::Number),
            0x21 => Some(Value::Signed(implicit)),
            // Texts.
            0x08 => reader.text().map(Value::Text),
            0x0e => text(".debug_str", reader.u32()),
            0x1f => text(".debug_line_str", reader.u32()),
            // Something that is so.
            0x0c => reader.take(1).map(|_| Value::Other),
            0x19 => Some(Value::Other),
            // Other entries.
            0x10 => {
                // In version 2 it is as wide as an address.
                let wide = if self.version == 2 { self.wide } else { 4 };
                let at = usize::try_from(reader.number(wide)?).ok()?;
                Some(Value::Entry(at))
            }
            0x11 => of_unit(reader.number(1)),
            0x12 => of_unit(reader.number(2)),
            0x13 => of_unit(reader.number(4)),
            0x14 => of_unit(reader.number(8)),
            0x15 => of_unit(reader.uleb()),
            0x23 => reader.uleb().map(Value::Listed),
            // What is somewhere this does not look: read past.
            0x16 | 0x1a | 0x1b | 0x22 => reader.uleb().map(|_| Value::Other),
            0x1c | 0x1d | 0x1f20 | 0x1f21 => reader.take(4).map(|_| Value::Other),
            0x1e => reader.take(16).map(|_| Value::Other),
            0x20 | 0x24 => reader.take(8).map(|_| Value::Other),
            0x25 | 0x29 => reader.take(1).map(|_| Value::Other),
            0x26 | 0x2a => reader.take(2).map(|_| Value::Other),
            0x27 | 0x2b => reader.take(3).map(|_| Value::Other),
            0x28 | 0x2c => reader.take(4).map(|_| Value::Other),
            _ => None,
        }
    }

    /// The pieces of something that is not in one.
    fn ranges(&self, at: &Value<'_>) -> Option<Vec<(u32, u32)>> {
        let mut found = Vec::new();
        let mut base = self.base;
        if self.version < 5 {
            let &Value::Number(at) = at else {
                return None;
            };
            let section = self.elf.bytes(".debug_ranges");
            let mut reader = Reader::new(section, usize::try_from(at).ok()?);
            loop {
                let from = u32::try_from(reader.number(self.wide)?).ok()?;
                let to = u32::try_from(reader.number(self.wide)?).ok()?;
                match (from, to) {
                    (0, 0) => return Some(found),
                    (u32::MAX, _) => base = to,
                    _ => found.push((base.checked_add(from)?, base.checked_add(to)?)),
                }
            }
        }
        let section = self.elf.bytes(".debug_rnglists");
        let at = match *at {
            Value::Number(at) => usize::try_from(at).ok()?,
            Value::Listed(n) => {
                let row = usize::try_from(n).ok()?.checked_mul(4)?;
                let at = Reader::new(section, self.ranges.checked_add(row)?).u32()?;
                self.ranges.checked_add(at as usize)?
            }
            _ => return None,
        };
        let mut reader = Reader::new(section, at);
        let address = |reader: &mut Reader<'_>| {
            let at = reader.number(self.wide)?;
            u32::try_from(at).ok()
        };
        let number = |reader: &mut Reader<'_>| u32::try_from(reader.uleb()?).ok();
        loop {
            match reader.u8()? {
                0 => return Some(found),
                4 => {
                    let (from, to) = (number(&mut reader)?, number(&mut reader)?);
                    found.push((base.checked_add(from)?, base.checked_add(to)?));
                }
                5 => base = address(&mut reader)?,
                6 => found.push((address(&mut reader)?, address(&mut reader)?)),
                7 => {
                    let from = address(&mut reader)?;
                    found.push((from, from.checked_add(number(&mut reader)?)?));
                }
                // By an index into addresses that are in another file.
                _ => return None,
            }
        }
    }
}

/// The name of a file, without the folders before it.
fn last(path: &str) -> &str {
    path.rsplit(['/', '\\']).next().unwrap_or(path)
}

/// Runs the program that says which line each address came from, and answers
/// which files of the unit, by their numbers, are the one asked about.
/// `first` is the number of the first of them.
fn lines(
    elf: &Elf<'_>,
    at: usize,
    mine: &str,
    first: usize,
    rows: &mut Vec<Row>,
) -> Option<Vec<bool>> {
    let mut whole = Reader::new(elf.bytes(".debug_line"), at);
    let long = whole.u32()? as usize;
    let mut reader = whole.part(long)?;
    let version = reader.u16()?;
    if !(2..=5).contains(&version) {
        return None;
    }
    if version >= 5 {
        reader.take(2)?;
    }
    let header = reader.u32()? as usize;
    let mut header = reader.part(header)?;
    let step = u32::from(header.u8()?);
    if version >= 4 {
        header.u8()?;
    }
    let begins_so = header.u8()? != 0;
    let line_base = i32::from(header.u8()?.cast_signed());
    let line_range = header.u8()?;
    let opcodes = header.u8()?;
    let takes = header.take(usize::from(opcodes.saturating_sub(1)))?;
    // Counted from one before version 5, and from zero since.
    let mut files = Vec::new();
    if version >= 5 {
        table(elf, &mut header, |_| {})?;
        table(elf, &mut header, |name| files.push(last(name) == mine))?;
    } else {
        files.resize(1 - first.min(1), false);
        while !header.text()?.is_empty() {}
        loop {
            let name = header.text()?;
            if name.is_empty() {
                break;
            }
            for _ in 0..3 {
                header.uleb()?;
            }
            files.push(last(name) == mine);
        }
    }

    let new = (0_u32, 1_usize, 1_u32, begins_so);
    let (mut address, mut file, mut line, mut begins) = new;
    let is_mine = |file: usize| files.get(file) == Some(&true);
    let mut row = |address, file, line, begins, ends: bool| {
        if rows.len() < MOST {
            rows.push(Row {
                at: address,
                line: (is_mine(file) && !ends).then_some(line),
                begins,
                ends,
            });
        }
    };
    while !reader.is_over() {
        let code = reader.u8()?;
        if code >= opcodes {
            let by = code - opcodes;
            let far = u32::from(by.checked_div(line_range)?);
            address = address.wrapping_add(far.wrapping_mul(step));
            line = line.wrapping_add_signed(line_base + i32::from(by % line_range));
            row(address, file, line, begins, false);
            continue;
        }
        match code {
            0 => {
                let long = usize::try_from(reader.uleb()?).ok()?;
                let mut inside = reader.part(long)?;
                match inside.u8()? {
                    1 => {
                        row(address, file, line, begins, true);
                        (address, file, line, begins) = new;
                    }
                    2 => address = u32::try_from(inside.number(long - 1)?).ok()?,
                    _ => {}
                }
            }
            1 => row(address, file, line, begins, false),
            2 => {
                let far = u32::try_from(reader.uleb()?).ok()?;
                address = address.wrapping_add(far.wrapping_mul(step));
            }
            3 => line = line.wrapping_add_signed(i32::try_from(reader.sleb()?).ok()?),
            4 => file = usize::try_from(reader.uleb()?).ok()?,
            6 => begins = !begins,
            8 => {
                let far = u32::from((255 - opcodes).checked_div(line_range)?);
                address = address.wrapping_add(far.wrapping_mul(step));
            }
            9 => address = address.wrapping_add(u32::from(reader.u16()?)),
            _ => {
                for _ in 0..*takes.get(usize::from(code) - 1)? {
                    reader.uleb()?;
                }
            }
        }
    }
    Some(files)
}

/// A table of names of version 5, which says itself how it is written.
fn table<'a>(elf: &Elf<'a>, reader: &mut Reader<'a>, mut each: impl FnMut(&'a str)) -> Option<()> {
    let count = reader.u8()?;
    let mut shape = Vec::new();
    for _ in 0..count {
        shape.push((reader.uleb()?, reader.uleb()?));
    }
    let count = reader.uleb()?;
    if shape.is_empty() && count > 0 {
        return None;
    }
    for _ in 0..count {
        let mut name = "";
        for &(what, form) in &shape {
            let text = match form {
                0x08 => Some(reader.text()?),
                0x0e | 0x1f => {
                    let section = if form == 0x0e {
                        ".debug_str"
                    } else {
                        ".debug_line_str"
                    };
                    Reader::new(elf.bytes(section), reader.u32()? as usize).text()
                }
                0x0b => reader.take(1).map(|_| None)?,
                0x05 => reader.take(2).map(|_| None)?,
                0x06 => reader.take(4).map(|_| None)?,
                0x0f => reader.uleb().map(|_| None)?,
                0x1e => reader.take(16).map(|_| None)?,
                _ => return None,
            };
            if what == 1 {
                name = text.unwrap_or("");
            }
        }
        each(name);
    }
    Some(())
}

/// The rules in force at an address, on the way through a function.
#[derive(Debug, Clone, Copy, Default)]
struct Rules {
    by: u64,
    above: u64,
    /// How far below the frame each half of Y was kept.
    kept: [Option<u64>; 2],
}

/// Where each function keeps the way back, address by address.
fn frames(section: &[u8]) -> Vec<Frame> {
    let mut found = Vec::new();
    let mut reader = Reader::new(section, 0);
    while !reader.is_over() && found.len() < MOST {
        let Some(mut inside) = reader.u32().and_then(|long| reader.part(long as usize)) else {
            break;
        };
        // What all of them begin with is told once, apart, and named by its
        // place: that one is not a function.
        match inside.u32() {
            Some(u32::MAX) => {}
            Some(common) => {
                let _ = function(section, common as usize, &mut inside, &mut found);
            }
            None => break,
        }
    }
    found.sort_by_key(|frame| frame.at);
    found
}

fn function(
    section: &[u8],
    common: usize,
    inside: &mut Reader<'_>,
    found: &mut Vec<Frame>,
) -> Option<()> {
    let mut reader = Reader::new(section, common);
    let long = reader.u32()? as usize;
    let mut head = reader.part(long)?;
    head.u32()?;
    let version = head.u8()?;
    if !head.text()?.is_empty() {
        return None;
    }
    if version >= 4 {
        head.take(2)?;
    }
    let (code, data) = (head.uleb()?, head.sleb()?);
    if version == 1 {
        head.u8()?;
    } else {
        head.uleb()?;
    }
    let from = inside.u32()?;
    let end = from.checked_add(inside.u32()?)?;
    let mut rules = Rules::default();
    let mut machine = Machine {
        code: u32::try_from(code).ok()?,
        // Everything is kept below the frame, a byte at a time.
        below: data.checked_neg().and_then(|d| u64::try_from(d).ok())?,
        first: rules,
        saved: Vec::new(),
    };
    machine.run(&mut head, &mut rules, &mut |_, _| {})?;
    machine.first = rules;
    let mut at = from;
    let mut put = |from: u32, to: u32, rules: &Rules| {
        let above = u16::try_from(rules.above).ok();
        let half = |n: usize| rules.kept[n].and_then(|far| u16::try_from(far).ok());
        if let Some(above) = above.filter(|_| from < to && matches!(rules.by, 28 | 32)) {
            found.push(Frame {
                at: from,
                end: to,
                by_y: rules.by == 28,
                above,
                kept: half(0).zip(half(1)),
            });
        }
    };
    machine.run(inside, &mut rules, &mut |by, rules| {
        let to = at.saturating_add(by).min(end);
        put(at, to, rules);
        at = to;
    })?;
    put(at, end, &rules);
    Some(())
}

struct Machine {
    code: u32,
    below: u64,
    first: Rules,
    saved: Vec<Rules>,
}

impl Machine {
    /// Runs what says how the rules change. `on` is told how far the address
    /// goes, and the rules in force on the way.
    fn run(
        &mut self,
        reader: &mut Reader<'_>,
        rules: &mut Rules,
        on: &mut dyn FnMut(u32, &Rules),
    ) -> Option<()> {
        while !reader.is_over() {
            let code = reader.u8()?;
            let low = u64::from(code & 0x3f);
            let mut by = |units: u32, rules: &Rules| on(units.saturating_mul(self.code), rules);
            match (code >> 6, code) {
                (1, _) => by(u32::from(code & 0x3f), rules),
                (2, _) => keep(rules, low, reader.uleb()?.checked_mul(self.below)),
                (3, _) => keep(
                    rules,
                    low,
                    self.first.kept[usize::from(low == 29)].filter(|_| matches!(low, 28 | 29)),
                ),
                (_, 0) => {}
                (_, 0x02) => by(u32::from(reader.u8()?), rules),
                (_, 0x03) => by(u32::from(reader.u16()?), rules),
                (_, 0x04) => by(reader.u32()?, rules),
                (_, 0x0a) => {
                    if self.saved.len() > 64 {
                        return None;
                    }
                    self.saved.push(*rules);
                }
                (_, 0x0b) => *rules = self.saved.pop()?,
                (_, 0x0c) => (rules.by, rules.above) = (reader.uleb()?, reader.uleb()?),
                (_, 0x0d) => rules.by = reader.uleb()?,
                (_, 0x0e) => rules.above = reader.uleb()?,
                // Said of a register, and nothing of where it is.
                (_, 0x06..=0x08) => {
                    reader.uleb()?;
                }
                _ => return None,
            }
        }
        Some(())
    }
}

fn keep(rules: &mut Rules, register: u64, far: Option<u64>) {
    match register {
        28 => rules.kept[0] = far,
        29 => rules.kept[1] = far,
        _ => {}
    }
}

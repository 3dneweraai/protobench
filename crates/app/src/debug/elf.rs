//! The file the toolchain leaves beside the `.hex`: its sections and the
//! names of its functions. Only as much of ELF as avr-gcc writes: 32 bits,
//! the low byte first.

/// A look at some bytes, from one place on. What is not there is `None`: the
/// file may have been cut, or not be one.
#[derive(Debug, Clone, Copy)]
pub(super) struct Reader<'a> {
    bytes: &'a [u8],
    at: usize,
}

impl<'a> Reader<'a> {
    pub(super) fn new(bytes: &'a [u8], at: usize) -> Self {
        Self { bytes, at }
    }

    pub(super) fn at(&self) -> usize {
        self.at
    }

    pub(super) fn is_over(&self) -> bool {
        self.at >= self.bytes.len()
    }

    pub(super) fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let end = self.at.checked_add(count)?;
        let taken = self.bytes.get(self.at..end)?;
        self.at = end;
        Some(taken)
    }

    /// The next `count` bytes, to be read by themselves; what this one reads
    /// next is after them.
    pub(super) fn part(&mut self, count: usize) -> Option<Self> {
        let at = self.at;
        self.take(count)?;
        Some(Self {
            bytes: &self.bytes[..at + count],
            at,
        })
    }

    pub(super) fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }

    pub(super) fn u16(&mut self) -> Option<u16> {
        Some(u16::from_le_bytes(self.take(2)?.try_into().ok()?))
    }

    pub(super) fn u32(&mut self) -> Option<u32> {
        Some(u32::from_le_bytes(self.take(4)?.try_into().ok()?))
    }

    /// A number of so many bytes, up to eight.
    pub(super) fn number(&mut self, bytes: usize) -> Option<u64> {
        let taken = self.take(bytes)?;
        let mut whole = [0; 8];
        whole.get_mut(..bytes)?.copy_from_slice(taken);
        Some(u64::from_le_bytes(whole))
    }

    /// A number written seven bits at a time.
    pub(super) fn uleb(&mut self) -> Option<u64> {
        let (mut value, mut shift) = (0_u64, 0);
        loop {
            let byte = self.u8()?;
            if shift < 64 {
                value |= u64::from(byte & 0x7f) << shift;
            }
            shift += 7;
            if byte & 0x80 == 0 {
                return Some(value);
            }
        }
    }

    /// The same, for one that may be below zero.
    pub(super) fn sleb(&mut self) -> Option<i64> {
        let (mut value, mut shift) = (0_i64, 0);
        loop {
            let byte = self.u8()?;
            if shift < 64 {
                value |= i64::from(byte & 0x7f) << shift;
            }
            shift += 7;
            if byte & 0x80 == 0 {
                if shift < 64 && byte & 0x40 != 0 {
                    value |= -1 << shift;
                }
                return Some(value);
            }
        }
    }

    /// A text that ends in a zero.
    pub(super) fn text(&mut self) -> Option<&'a str> {
        let rest = self.bytes.get(self.at..)?;
        let long = rest.iter().position(|b| *b == 0)?;
        self.at += long + 1;
        std::str::from_utf8(&rest[..long]).ok()
    }
}

/// The program in such a file, as it goes in the flash: what is to be loaded
/// there, each part where it is to be, and nothing of the EEPROM or the fuses,
/// which are kept far after it.
#[cfg(any(test, target_arch = "wasm32"))]
pub(crate) fn program(bytes: &[u8]) -> Option<Vec<u16>> {
    if bytes.get(..6)? != [0x7f, b'E', b'L', b'F', 1, 1] {
        return None;
    }
    let table = Reader::new(bytes, 0x1c).u32()? as usize;
    let mut header = Reader::new(bytes, 0x2a);
    let (each, count) = (header.u16()?, header.u16()?);
    let mut flash = Vec::new();
    for n in 0..count {
        let at = table.checked_add(usize::from(n) * usize::from(each))?;
        let mut row = Reader::new(bytes, at);
        let (kind, from) = (row.u32()?, row.u32()? as usize);
        row.u32()?;
        let (to, size) = (row.u32()? as usize, row.u32()? as usize);
        // The largest of these chips has 256 kB.
        if kind != 1 || size == 0 || to >= 0x4_0000 {
            continue;
        }
        let held = bytes.get(from..from.checked_add(size)?)?;
        let end = to + held.len();
        if flash.len() < end {
            flash.resize(end, 0xff);
        }
        flash[to..end].copy_from_slice(held);
    }
    if flash.len() % 2 == 1 {
        flash.push(0xff);
    }
    let (words, _) = flash.as_chunks();
    Some(words.iter().map(|two| u16::from_le_bytes(*two)).collect())
}

#[derive(Debug, Clone, Copy)]
struct Section<'a> {
    name: &'a str,
    /// What it holds; nothing for one that is only room in the RAM.
    bytes: &'a [u8],
    address: u32,
    size: u32,
}

#[derive(Debug)]
pub(super) struct Elf<'a> {
    /// Which of the families of chips it is for, as avr-gcc numbers them.
    family: u8,
    sections: Vec<Section<'a>>,
}

impl<'a> Elf<'a> {
    pub(super) fn read(bytes: &'a [u8]) -> Option<Self> {
        // 32 bits, little endian.
        if bytes.get(..6)? != [0x7f, b'E', b'L', b'F', 1, 1] {
            return None;
        }
        let table = Reader::new(bytes, 0x20).u32()? as usize;
        let mut header = Reader::new(bytes, 0x2e);
        let (each, count, names) = (header.u16()?, header.u16()?, header.u16()?);
        let row = |n: u16| {
            let at = table.checked_add(usize::from(n) * usize::from(each))?;
            let mut row = Reader::new(bytes, at);
            let (name, kind) = (row.u32()?, row.u32()?);
            row.u32()?;
            let (address, from, size) = (row.u32()?, row.u32()? as usize, row.u32()?);
            // Room in the RAM, with nothing in the file.
            let held = if kind == 8 {
                &[][..]
            } else {
                bytes.get(from..from.checked_add(size as usize)?)?
            };
            Some((name as usize, held, address, size))
        };
        let (_, texts, ..) = row(names)?;
        let sections = (0..count).map(|n| {
            let (name, bytes, address, size) = row(n)?;
            Some(Section {
                name: Reader::new(texts, name).text()?,
                bytes,
                address,
                size,
            })
        });
        Some(Self {
            family: Reader::new(bytes, 0x24).u8()? & 0x7f,
            sections: sections.collect::<Option<_>>()?,
        })
    }

    fn section(&self, name: &str) -> Option<&Section<'a>> {
        self.sections.iter().find(|section| section.name == name)
    }

    /// What a section holds; nothing when there is none of that name.
    pub(super) fn bytes(&self, name: &str) -> &'a [u8] {
        self.section(name).map_or(&[], |section| section.bytes)
    }

    fn size(&self, name: &str) -> u32 {
        self.section(name).map_or(0, |section| section.size)
    }

    /// Bytes of flash the program takes, and of RAM its variables take.
    pub(super) fn sizes(&self) -> (u32, u32) {
        let data = self.size(".data");
        (
            self.size(".text").saturating_add(data),
            data.saturating_add(self.size(".bss"))
                .saturating_add(self.size(".noinit")),
        )
    }

    /// Where the variables end in the RAM: what the program asks for as it
    /// runs comes after, and the stack comes down to meet it.
    pub(super) fn end_of_variables(&self) -> u32 {
        [".data", ".bss", ".noinit"]
            .into_iter()
            .filter_map(|name| self.section(name))
            .map(|section| (section.address & 0xffff).saturating_add(section.size))
            .max()
            .unwrap_or_else(|| self.start_of_ram().into())
    }

    /// Where the RAM begins, after the registers and the I/O: those with more
    /// than 128 KB of flash have more of them.
    pub(super) fn start_of_ram(&self) -> u16 {
        if self.family == 6 { 0x200 } else { 0x100 }
    }

    /// The names of the symbols that are functions, or places in the
    /// program, or things in the memory: address, size, kind and name.
    pub(super) fn symbols(&self) -> Vec<Symbol<'a>> {
        let texts = self.bytes(".strtab");
        let mut table = Reader::new(self.bytes(".symtab"), 0);
        let mut found = Vec::new();
        while let Some(symbol) = Self::symbol(&mut table, texts) {
            found.push(symbol);
        }
        found.retain(|symbol| !symbol.name.is_empty());
        found
    }

    /// The next one, with no name when it is of nothing that is somewhere.
    fn symbol(table: &mut Reader<'a>, texts: &'a [u8]) -> Option<Symbol<'a>> {
        let name = table.u32()? as usize;
        let (address, size) = (table.u32()?, table.u32()?);
        let (info, _, section) = (table.u8()?, table.u8()?, table.u16()?);
        let is_somewhere = section != 0 && section < 0xff00;
        let name = Reader::new(texts, name).text();
        Some(Symbol {
            address,
            size,
            is_function: info & 0x0f == 2,
            is_variable: info & 0x0f == 1,
            is_global: info >> 4 != 0,
            name: name.filter(|_| is_somewhere).unwrap_or_default(),
        })
    }
}

#[derive(Debug, Clone, Copy)]
pub(super) struct Symbol<'a> {
    pub(super) address: u32,
    pub(super) size: u32,
    pub(super) is_function: bool,
    pub(super) is_variable: bool,
    pub(super) is_global: bool,
    pub(super) name: &'a str,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_of_seven_bits_at_a_time_is_read_with_its_sign() {
        let mut reader = Reader::new(&[0xe5, 0x8e, 0x26, 0x7f, 0x80, 0x7f, 0x80], 0);
        assert_eq!(reader.uleb(), Some(624_485));
        assert_eq!(reader.sleb(), Some(-1));
        assert_eq!(reader.sleb(), Some(-128));
        assert_eq!(reader.uleb(), None, "it does not end");
    }

    #[test]
    fn the_program_is_what_is_loaded_in_the_flash() {
        // A header, and the rows of what is loaded: the code, then the values
        // the variables start with, right after it, and the EEPROM.
        let mut file = vec![0x7f, b'E', b'L', b'F', 1, 1];
        file.resize(0x34, 0);
        file[0x1c] = 0x34;
        (file[0x2a], file[0x2c]) = (32, 3);
        let held = 0x34 + 3 * 32;
        for (from, address, to, size) in [
            (held, 0, 0, 4),
            (held + 4, 0x0080_0100, 4, 3),
            (held + 7, 0x0081_0000, 0x0081_0000, 1),
        ] {
            for word in [1, from, address, to, size, size, 5, 1] {
                file.extend(u32::to_le_bytes(word));
            }
        }
        file.extend([1, 2, 3, 4, 5, 6, 7, 8]);
        assert_eq!(program(&file), Some(vec![0x0201, 0x0403, 0x0605, 0xff07]));
        // One that was cut has none.
        file.truncate(file.len() - 3);
        assert_eq!(program(&file), None);
        assert_eq!(program(b":100000000C9434"), None);
    }

    #[test]
    fn what_is_no_such_file_is_refused() {
        for bytes in [&b""[..], b"\x7fELF", b":100000000C9434", &[0x7f; 64]] {
            assert!(Elf::read(bytes).is_none());
        }
    }
}

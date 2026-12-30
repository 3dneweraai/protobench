use protobench_engine_avr::parse_hex;

use crate::Problem;

/// The bytes a program may take in an Uno: the 32 KB of the flash but the last
/// 512, which are the bootloader's.
pub const LARGEST: usize = 0x7e00;

/// Bytes in a page of the flash, which is written a page at a time.
pub(crate) const PAGE: usize = 128;

/// A program as it goes in the flash, from address 0. It fits, and is not
/// empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    bytes: Vec<u8>,
}

impl Image {
    /// From the words of a program, as the simulator runs it.
    pub fn from_words(words: &[u16]) -> Result<Self, Problem> {
        // An erased flash reads as ones, and is no program.
        if words.iter().all(|word| *word == 0xffff) {
            return Err(Problem::Empty);
        }
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        if bytes.len() > LARGEST {
            return Err(Problem::TooLarge { bytes: bytes.len() });
        }
        Ok(Self { bytes })
    }

    /// From Intel HEX, what avr-gcc and the Arduino IDE write.
    pub fn from_hex(text: &str) -> Result<Self, Problem> {
        let words = parse_hex(text).map_err(|error| Problem::Unreadable { line: error.line })?;
        Self::from_words(&words)
    }

    /// The bytes it takes.
    pub fn size(&self) -> usize {
        self.bytes.len()
    }

    /// Its bytes.
    pub fn bytes(&self) -> &[u8] {
        &self.bytes
    }

    /// Its pages, each with its address in bytes, and ones where the last has
    /// nothing.
    pub(crate) fn pages(&self) -> impl Iterator<Item = (u16, [u8; PAGE])> {
        self.bytes
            .chunks(PAGE)
            .zip((0..).step_by(PAGE))
            .map(|(bytes, at)| {
                let mut page = [0xff; PAGE];
                for (cell, byte) in page.iter_mut().zip(bytes) {
                    *cell = *byte;
                }
                (at, page)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_cut_in_pages_and_the_last_filled_with_ones() {
        let image = Image::from_words(&[0x1234; 65]).unwrap();
        assert_eq!(image.size(), 130);
        let pages: Vec<_> = image.pages().collect();
        assert_eq!(pages.len(), 2);
        assert_eq!((pages[0].0, pages[1].0), (0, 128));
        assert_eq!(pages[0].1[..4], [0x34, 0x12, 0x34, 0x12]);
        assert_eq!(pages[1].1[..3], [0x34, 0x12, 0xff]);
    }

    #[test]
    fn what_does_not_fit_says_nothing_or_cannot_be_read_is_refused() {
        let fits = LARGEST / 2;
        assert_eq!(Image::from_words(&vec![0; fits]).unwrap().size(), LARGEST);
        assert_eq!(
            Image::from_words(&vec![0; fits + 1]),
            Err(Problem::TooLarge { bytes: 32_258 })
        );
        assert_eq!(Image::from_words(&[]), Err(Problem::Empty));
        assert_eq!(Image::from_words(&[0xffff; 9]), Err(Problem::Empty));
        assert_eq!(Image::from_hex(""), Err(Problem::Empty));
        assert_eq!(
            Image::from_hex(":0400000001020304F2\nhello"),
            Err(Problem::Unreadable { line: 2 })
        );
        let read = Image::from_hex(":0400000001020304F2\n:00000001FF").unwrap();
        assert_eq!(read.bytes(), [1, 2, 3, 4]);
    }
}

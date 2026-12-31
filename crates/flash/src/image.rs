use protobench_engine_avr::parse_hex;

use crate::{Problem, Way};

/// A program as it goes in the flash of a board, from address 0. It fits, and
/// is not empty.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Image {
    bytes: Vec<u8>,
    way: Way,
}

impl Image {
    /// For a board, from the words of a program, as the simulator runs it.
    pub fn from_words(way: Way, words: &[u16]) -> Result<Self, Problem> {
        // An erased flash reads as ones, and is no program.
        if words.iter().all(|word| *word == 0xffff) {
            return Err(Problem::Empty);
        }
        let bytes: Vec<u8> = words.iter().flat_map(|word| word.to_le_bytes()).collect();
        if bytes.len() > way.largest {
            return Err(Problem::TooLarge {
                bytes: bytes.len(),
                way,
            });
        }
        Ok(Self { bytes, way })
    }

    /// From Intel HEX, what avr-gcc and the Arduino IDE write.
    pub fn from_hex(way: Way, text: &str) -> Result<Self, Problem> {
        let words = parse_hex(text).map_err(|error| Problem::Unreadable { line: error.line })?;
        Self::from_words(way, &words)
    }

    /// The board it is for.
    pub fn way(&self) -> Way {
        self.way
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
    pub(crate) fn pages(&self) -> impl Iterator<Item = (u32, Vec<u8>)> {
        let size = self.way.page;
        self.bytes
            .chunks(size)
            .zip((0..).step_by(size))
            .map(move |(bytes, at)| {
                let mut page = bytes.to_vec();
                page.resize(size, 0xff);
                (at, page)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_program_is_cut_in_pages_and_the_last_filled_with_ones() {
        let image = Image::from_words(Way::UNO, &[0x1234; 65]).unwrap();
        assert_eq!(image.size(), 130);
        let pages: Vec<_> = image.pages().collect();
        assert_eq!(pages.len(), 2);
        assert_eq!((pages[0].0, pages[1].0), (0, 128));
        assert_eq!(pages[0].1[..4], [0x34, 0x12, 0x34, 0x12]);
        assert_eq!(pages[1].1[..3], [0x34, 0x12, 0xff]);
        // A Mega takes twice as much at once, and has pages past 64 KB.
        let image = Image::from_words(Way::MEGA, &vec![0x1234; 0x8001]).unwrap();
        let (at, last) = image.pages().last().unwrap();
        assert_eq!((at, last.len()), (0x1_0000, 256));
    }

    #[test]
    fn what_does_not_fit_says_nothing_or_cannot_be_read_is_refused() {
        for (way, bytes) in [
            (Way::UNO, 32_256),
            (Way::NANO, 30_720),
            (Way::MEGA, 253_952),
        ] {
            let words = vec![0; bytes / 2 + 1];
            let whole = Image::from_words(way, &words[1..]).unwrap();
            assert_eq!((whole.size(), whole.way()), (bytes, way));
            let bytes = bytes + 2;
            assert_eq!(
                Image::from_words(way, &words),
                Err(Problem::TooLarge { bytes, way })
            );
        }
        let uno = Way::UNO;
        assert_eq!(Image::from_words(uno, &[]), Err(Problem::Empty));
        assert_eq!(Image::from_words(uno, &[0xffff; 9]), Err(Problem::Empty));
        assert_eq!(Image::from_hex(uno, ""), Err(Problem::Empty));
        assert_eq!(
            Image::from_hex(uno, ":0400000001020304F2\nhello"),
            Err(Problem::Unreadable { line: 2 })
        );
        let read = Image::from_hex(uno, ":0400000001020304F2\n:00000001FF").unwrap();
        assert_eq!(read.bytes(), [1, 2, 3, 4]);
    }
}

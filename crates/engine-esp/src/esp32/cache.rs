use protobench_contracts::state;

/// Bytes of a line, lines of a way, and ways: 32 KB for each processor
/// (chapter 3 of the manual of the ESP32).
const LINE: u32 = 32;
const LINES: usize = 512;
const WAYS: usize = 2;
/// Nothing is there.
const EMPTY: u32 = u32::MAX;

/// Where code comes from the flash through a cache.
const CODE: std::ops::Range<u32> = 0x400c_2000..0x40c0_0000;

/// Ticks to bring a line from the flash: 152 clocks of 80 MHz. Those are 8 for
/// the command, 16 for the address and what follows it and 128 for 32 bytes,
/// on two wires, as the programs of the Arduino IDE set the flash up. The
/// clocks are counted from what goes on the wires, and not measured.
const BRINGS: u64 = 152 * 12;

/// Which lines of the flash one of the processors has near it. Only code is
/// counted: data read from the flash takes no longer than from memory.
#[derive(Debug)]
pub(super) struct Cache {
    /// The lines there are of each group, the one used last first. Which of
    /// the two goes when another comes is not documented.
    lines: Vec<[u32; WAYS]>,
}

state!(struct Cache { lines } leaves {});

impl Cache {
    pub(super) fn new() -> Self {
        Self {
            lines: vec![[EMPTY; WAYS]; LINES],
        }
    }

    pub(super) fn forget(&mut self) {
        self.lines.fill([EMPTY; WAYS]);
    }

    /// The line an address of code is in, if it comes through here.
    #[inline]
    pub(super) fn line(at: u32) -> Option<u32> {
        CODE.contains(&at).then_some(at / LINE)
    }

    /// Ticks until a line is there.
    #[inline]
    pub(super) fn brings(&mut self, line: u32) -> u64 {
        let ways = &mut self.lines[line as usize % LINES];
        if ways[0] == line {
            return 0;
        }
        let was = ways[1] == line;
        *ways = [line, ways[0]];
        if was { 0 } else { BRINGS }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_keeps_two_lines_of_each_group() {
        let mut cache = Cache::new();
        let group = |n| 0x200_6100 + n * LINES as u32;
        assert_eq!(cache.brings(group(0)), BRINGS);
        assert_eq!(cache.brings(group(1)), BRINGS);
        assert_eq!(cache.brings(group(0)), 0);
        assert_eq!(cache.brings(group(2)), BRINGS);
        assert_eq!(cache.brings(group(0)), 0);
        assert_eq!(cache.brings(group(1)), BRINGS);
        cache.forget();
        assert_eq!(cache.brings(group(1)), BRINGS);
    }

    #[test]
    fn only_code_of_the_flash_comes_through_it() {
        assert_eq!(Cache::line(0x4008_0000), None);
        assert_eq!(Cache::line(0x400d_0020), Some(0x0200_6801));
        assert_eq!(Cache::line(0x3f40_0000), None);
    }
}

use std::fmt::Write as _;

/// The most that is written the way avr-gcc does, in bytes: all a chip of the
/// AVR has room for.
const OF_AN_AVR: usize = 256 << 10;
/// The bytes to a line of what is larger.
const LONG: usize = 128;

/// Writes a program as Intel HEX, the way avr-gcc does: sixteen bytes a line,
/// from address 0. A line has room for 16 bits of its address, so each 64 KB
/// after the first begin with one that says where they are.
///
/// What no AVR has room for is the whole flash of a chip with its flash beside
/// it, a megabyte of it with the Wi-Fi. Its lines are longer, for the same
/// bytes in less text, and a line with nothing but erased bytes is left out.
/// The tools of those chips read this form too.
pub fn write_hex(program: &[u16]) -> String {
    let bytes: Vec<u8> = program.iter().flat_map(|word| word.to_le_bytes()).collect();
    let is_large = bytes.len() > OF_AN_AVR;
    let wide = if is_large { LONG } else { 16 };
    let mut text = String::new();
    for (block, of_block) in bytes.chunks(0x1_0000).enumerate() {
        if block > 0 {
            let block = u16::try_from(block).unwrap_or(u16::MAX);
            // In paragraphs of 16 bytes, as avr-objcopy counts, which goes up
            // to 1 MB; or in blocks, which goes up to 4 GB.
            let (kind, base) = if is_large {
                (4, block)
            } else {
                (2, block << 12)
            };
            record(&mut text, 0, kind, &base.to_be_bytes());
        }
        let is_last = (block + 1) << 16 >= bytes.len();
        let lines = of_block.chunks(wide).count();
        for (n, (data, at)) in (of_block.chunks(wide).zip((0..=u16::MAX).step_by(wide))).enumerate()
        {
            // The last says how long the program is, whatever is in it.
            let is_end = is_last && n + 1 == lines;
            if is_large && !is_end && data.iter().all(|byte| *byte == 0xff) {
                continue;
            }
            record(&mut text, at, 0, data);
        }
    }
    text.push_str(":00000001FF\n");
    text
}

/// A line of the file, with at most 255 bytes.
fn record(text: &mut String, at: u16, kind: u8, data: &[u8]) {
    let count = u8::try_from(data.len()).unwrap_or(u8::MAX);
    let [high, low] = at.to_be_bytes();
    let mut record = vec![count, high, low, kind];
    record.extend_from_slice(data);
    let sum = record
        .iter()
        .fold(0_u8, |sum, byte| sum.wrapping_add(*byte));
    record.push(sum.wrapping_neg());
    text.push(':');
    for byte in record {
        let _ = write!(text, "{byte:02X}");
    }
    text.push('\n');
}

#[cfg(test)]
mod tests {
    use protobench_engine_avr::parse_hex;

    use super::*;

    #[test]
    fn what_is_written_reads_back_the_same() {
        // Every length around a line, and every byte there is.
        // The last two go past 64 KB, and to the end of the largest chip.
        for length in [
            0_u32, 1, 7, 8, 9, 16, 17, 255, 4_096, 16_384, 32_768, 32_769, 131_072,
        ] {
            let program: Vec<u16> = (0..length)
                .map(|n| u16::try_from(n.wrapping_mul(0x9e37_79b9) >> 16).unwrap())
                .collect();
            let text = write_hex(&program);
            assert_eq!(parse_hex(&text).unwrap(), program, "{length} words");
            assert!(text.ends_with(":00000001FF\n"));
        }
    }

    #[test]
    fn a_program_past_64_kb_says_where_each_block_of_it_is() {
        let text = write_hex(&vec![0x9508; 0x1_0001]);
        let lines: Vec<&str> = text.lines().collect();
        // As avr-objcopy writes them, between the lines of the program.
        let bases: Vec<_> = (0..lines.len())
            .filter(|n| lines[*n].starts_with(":02000002"))
            .map(|n| (n, lines[n]))
            .collect();
        assert_eq!(
            bases,
            [(4_096, ":020000021000EC"), (8_193, ":020000022000DC")]
        );
        assert!(lines[4_095].starts_with(":10FFF000"));
        assert!(lines[4_097].starts_with(":10000000"));
        assert_eq!(lines[8_194..], [":02000000089561", ":00000001FF"]);
    }

    /// The flash of an ESP32 is larger than all an AVR has, with holes in it.
    #[test]
    fn a_whole_flash_is_read_back_the_same_and_its_holes_take_no_room() {
        let mut program = vec![0xffff; 1 << 20];
        for at in (0..0x4000).chain(0x8000..0x9000).chain(0xf_fff0..0x10_0000) {
            program[at] = u16::try_from(at & 0x7fff).unwrap();
        }
        let text = write_hex(&program);
        assert_eq!(parse_hex(&text).unwrap(), program);
        let bytes = 2 * (0x4000 + 0x1000 + 0x10);
        assert!(text.len() < bytes * 9 / 4, "{} letters", text.len());
        // One that ends in a hole is as long as it was.
        program.extend([0xffff; 500]);
        assert_eq!(parse_hex(&write_hex(&program)).unwrap(), program);
        // And there is an end to what is read.
        assert!(parse_hex(":020000040040BA\n:0100000000FF\n").is_err());
    }

    #[test]
    fn it_writes_what_avr_gcc_writes() {
        // The first line of the blink example, as avr-objcopy wrote it.
        let blink = include_str!("../../../examples/blink/blink.hex");
        let program = parse_hex(blink).unwrap();
        let written = write_hex(&program);
        assert_eq!(written.lines().next(), blink.lines().next());
        assert_eq!(parse_hex(&written).unwrap(), program);
    }
}

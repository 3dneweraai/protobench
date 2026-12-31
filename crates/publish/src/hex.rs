use std::fmt::Write as _;

/// Writes a program as Intel HEX, the way avr-gcc does: sixteen bytes a line,
/// from address 0. A line has room for 16 bits of its address, so each 64 KB
/// after the first begin with one that says where they are.
pub fn write_hex(program: &[u16]) -> String {
    let bytes: Vec<u8> = program.iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut text = String::new();
    for (block, bytes) in bytes.chunks(0x1_0000).enumerate() {
        if block > 0 {
            // In paragraphs of 16 bytes, as avr-objcopy counts: up to 1 MB.
            let base = u16::try_from(block << 12).unwrap_or(u16::MAX);
            record(&mut text, 0, 2, &base.to_be_bytes());
        }
        for (data, at) in bytes.chunks(16).zip((0..=u16::MAX).step_by(16)) {
            record(&mut text, at, 0, data);
        }
    }
    text.push_str(":00000001FF\n");
    text
}

/// A line of the file, with at most sixteen bytes.
fn record(text: &mut String, at: u16, kind: u8, data: &[u8]) {
    let count = u8::try_from(data.len()).unwrap_or(16);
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

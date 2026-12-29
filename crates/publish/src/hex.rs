use std::fmt::Write as _;

/// Writes a program as Intel HEX, the way avr-gcc does: sixteen bytes a line,
/// from address 0.
pub fn write_hex(program: &[u16]) -> String {
    let bytes: Vec<u8> = program.iter().flat_map(|word| word.to_le_bytes()).collect();
    let mut text = String::new();
    for (line, data) in bytes.chunks(16).enumerate() {
        // A line holds at most sixteen bytes, and flash ends well before 64 KB.
        let count = u8::try_from(data.len()).unwrap_or(16);
        let at = u16::try_from(line * 16).unwrap_or(u16::MAX).to_be_bytes();
        let mut record = vec![count, at[0], at[1], 0];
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
    text.push_str(":00000001FF\n");
    text
}

#[cfg(test)]
mod tests {
    use protobench_engine_avr::parse_hex;

    use super::*;

    #[test]
    fn what_is_written_reads_back_the_same() {
        // Every length around a line, and every byte there is.
        for length in [0_u16, 1, 7, 8, 9, 16, 17, 255, 4_096, 16_384] {
            let program: Vec<u16> = (0..length)
                .map(|n| n.wrapping_mul(0x9e37).rotate_left(3))
                .collect();
            let text = write_hex(&program);
            assert_eq!(parse_hex(&text).unwrap(), program, "{length} words");
            assert!(text.ends_with(":00000001FF\n"));
        }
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

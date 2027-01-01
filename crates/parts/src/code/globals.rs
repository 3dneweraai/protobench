//! The globals of a module, which are no part of its memory.
//!
//! Compiled code has one that changes, where its stack is, and that is where
//! it was each time a call ends. One more would be something the module keeps
//! that the bench does not see.

/// The section of a module its globals are in.
const GLOBALS: u8 = 6;

/// An unsigned number as WebAssembly writes one.
fn number(from: &mut &[u8]) -> Option<usize> {
    let mut all = 0_u64;
    for shift in (0..35).step_by(7) {
        let byte = byte(from)?;
        all |= u64::from(byte & 0x7f) << shift;
        if byte & 0x80 == 0 {
            return usize::try_from(all).ok();
        }
    }
    None
}

fn byte(from: &mut &[u8]) -> Option<u8> {
    let (first, rest) = from.split_first()?;
    *from = rest;
    Some(*first)
}

fn skip(from: &mut &[u8], long: usize) -> Option<()> {
    *from = from.get(long..)?;
    Some(())
}

/// How many of the globals of a sound module can change.
fn changing(wasm: &[u8]) -> Option<usize> {
    // Eight bytes say what the file is.
    let mut rest = wasm.get(8..)?;
    while !rest.is_empty() {
        let kind = byte(&mut rest)?;
        let long = number(&mut rest)?;
        let mut section = rest.get(..long)?;
        skip(&mut rest, long)?;
        if kind != GLOBALS {
            continue;
        }
        let count = number(&mut section)?;
        let mut changing = 0;
        for _ in 0..count {
            // What it holds: anything but a number is told by more bytes, and
            // is not taken.
            let is_number = matches!(byte(&mut section)?, 0x7c..=0x7f);
            changing += usize::from(byte(&mut section)? == 1);
            // What it starts at: one constant, or another global.
            match byte(&mut section)? {
                0x41 | 0x42 => while byte(&mut section)? & 0x80 != 0 {},
                0x23 => drop(number(&mut section)?),
                0x43 => skip(&mut section, 4)?,
                0x44 => skip(&mut section, 8)?,
                _ => return None,
            }
            if !is_number || byte(&mut section)? != 0x0b {
                return None;
            }
        }
        return Some(changing);
    }
    Some(0)
}

/// Whether at most one global of a module changes.
pub(super) fn is_one_at_most(wasm: &[u8]) -> bool {
    changing(wasm).is_some_and(|many| many <= 1)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_changes_counts() {
        let read = |text: &str| changing(&wat::parse_str(text).unwrap());
        assert_eq!(read("(module)"), Some(0));
        let some = "(module (memory 1)
            (global (mut i32) (i32.const 1048576)) (global i32 (i32.const -1))
            (global f64 (f64.const 0.5)) (global (mut i64) (i64.const -9))
            (global (mut f32) (f32.const 2)) (func))";
        assert_eq!(read(some), Some(3));
        assert!(!is_one_at_most(&wat::parse_str(some).unwrap()));
        assert_eq!(
            read("(module (global (mut funcref) (ref.null func)))"),
            None
        );
    }
}

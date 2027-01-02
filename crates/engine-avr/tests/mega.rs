//! What an `ATmega2560` does and an `ATmega328P` does not: 256 KB of flash, and
//! so an address of three bytes on the stack, instructions that go and read
//! past 64 KB, and a page of 256 bytes. Counted by hand from the datasheet.
//!
//! What every instruction does on it, in each way it can be written, is in the
//! tests of `engine-simavr`.

use protobench_contracts::{Engine, EngineError, Hertz, PinId, Time, Volt};
use protobench_engine_avr::{Atmega328p, Atmega2560, Mark, Trail, parse_hex};

mod asm;
use asm::serial::mov;
use asm::*;

/// `RAMPZ` and `EIND`, as OUT names them.
const RAMPZ: u16 = 0x3b;
const EIND: u16 = 0x3c;
const EICALL: u16 = 0x9519;
const ELPM_AFTER: u16 = 0x9007;
const RET: u16 = 0x9508;
/// Its vectors, two words each.
const VECTORS: usize = 57;
/// `EE_READY`, which asks for as long as the EEPROM is ready.
const EEPROM: usize = 30;

/// Where the boot section starts, in words, as the board is fused.
const BOOT: usize = 0x1_f000;
/// Words in a page, and the cycles it takes: 4.5 ms.
const PAGE: usize = 128;
const PAGE_TIME: u64 = 72_000;

fn clock() -> Hertz {
    Hertz::new(16_000_000).unwrap()
}

fn mega(program: &[u16]) -> Atmega2560 {
    Atmega2560::new(program, clock(), Volt(5.0)).unwrap()
}

/// Pieces of a program, each from the word it is at.
fn flash(pieces: &[(usize, Vec<u16>)]) -> Vec<u16> {
    let mut words = Vec::new();
    for (at, piece) in pieces {
        words.resize(words.len().max(at + piece.len()), 0xffff);
        words[*at..at + piece.len()].copy_from_slice(piece);
    }
    words
}

fn run(chip: &mut Atmega2560, cycles: u64) -> Result<(), EngineError> {
    let end = Time::from_ps(cycles * 62_500);
    let mut out = Vec::new();
    while chip.now() < end {
        chip.advance(end, &mut out)?;
    }
    Ok(())
}

/// What stopped a program.
fn refusal(program: &[u16]) -> String {
    let mut chip = mega(program);
    match run(&mut chip, 1_000) {
        Err(EngineError::Unsupported(what)) => what,
        other => panic!("{other:?}"),
    }
}

/// The three bytes on top of the stack, the last put there first.
fn top(chip: &Atmega2560) -> [u8; 3] {
    let sp = chip.stack_pointer();
    [1, 2, 3].map(|n| chip.data(sp + n).unwrap())
}

#[test]
fn a_call_past_128_kb_takes_three_bytes_of_the_stack_and_comes_back() {
    // From the second half of the flash to the first, and back to it.
    let from = 0x1_2345;
    let mut chip = mega(&flash(&[
        (0, vec![0x940d, 0x2345]),
        (0x4321, vec![RET]),
        (from, vec![0x940e, 0x4321, rjmp(-1)]),
    ]));
    assert_eq!(chip.stack_pointer(), 0x21ff);
    // JMP takes 3 cycles and CALL 5.
    run(&mut chip, 8).unwrap();
    assert_eq!(chip.program_counter(), 0x4321 * 2);
    assert_eq!((chip.cycles(), chip.stack_pointer()), (8, 0x21fc));
    assert_eq!(top(&chip), [0x01, 0x23, 0x47]);
    // And RET 5.
    run(&mut chip, 13).unwrap();
    assert_eq!(chip.program_counter(), 0x1_2347 * 2);
    assert_eq!((chip.cycles(), chip.stack_pointer()), (13, 0x21ff));
}

#[test]
fn eicall_goes_where_eind_and_z_point_and_icall_only_where_z_does() {
    let call = |word| {
        let program = words![
            ldi(16, 1),
            out(EIND, 16),
            ldi(30, 0x34),
            ldi(31, 0x12),
            word
        ];
        let mut chip = mega(&flash(&[
            (0, program),
            (0x1234, vec![rjmp(-1)]),
            (0x1_1234, vec![rjmp(-1)]),
        ]));
        run(&mut chip, 4 + 4).unwrap();
        chip.program_counter()
    };
    assert_eq!(call(EICALL), 0x1_1234 * 2);
    assert_eq!(call(0x9509), 0x1234 * 2);
}

#[test]
fn an_interrupt_takes_five_cycles_and_three_bytes_of_the_stack() {
    let main = 0x1_0100;
    let mut chip = mega(&flash(&[
        (0, vec![0x940d, 0x0100]),
        (2 * EEPROM, vec![rjmp(-1)]),
        (2 * VECTORS, vec![]),
        // EERIE, and one more instruction after SEI.
        (main, words![ldi(16, 0x08), out(EECR, 16), SEI, NOP, NOP]),
    ]));
    // JMP, LDI, OUT, SEI and NOP.
    run(&mut chip, 3 + 4).unwrap();
    assert_eq!(chip.program_counter() / 2, 0x1_0104);
    run(&mut chip, 3 + 4 + 4).unwrap();
    assert_eq!(chip.program_counter() / 2, 0x1_0104);
    run(&mut chip, 3 + 4 + 5).unwrap();
    assert_eq!(chip.program_counter(), 4 * 30);
    assert_eq!(top(&chip), [0x01, 0x01, 0x04]);
}

#[test]
fn elpm_reads_on_from_one_64_kb_to_the_next() {
    // Two bytes on each side of every line there is, and the end of the
    // flash, after which it begins again.
    let lines = [0x8000, 0x1_0000, 0x1_8000];
    let mut pieces: Vec<_> = lines
        .iter()
        .zip([0x2211, 0x6655, 0xaa99])
        .map(|(line, before)| (line - 1, vec![before, before + 0x2222]))
        .collect();
    for page in 0..4_u16 {
        // The low byte of the pair each LPM reads goes out in r20 to r23.
        let mut program = words![ldi(16, page), out(RAMPZ, 16), ldi(30, 0xfe), ldi(31, 0xff),];
        for d in 20..24 {
            program.extend([ELPM_AFTER | d << 4]);
        }
        program.push(rjmp(-1));
        pieces.insert(0, (0, program.clone()));
        let mut words = flash(&pieces);
        words.resize(0x2_0000, 0xeedd);
        pieces.remove(0);
        let mut chip = mega(&words);
        run(&mut chip, 4 + 4 * 3).unwrap();
        let read = [20, 21, 22, 23].map(|r| chip.data(r).unwrap());
        let right = match page {
            0 => [0x11, 0x22, 0x33, 0x44],
            1 => [0x55, 0x66, 0x77, 0x88],
            2 => [0x99, 0xaa, 0xbb, 0xcc],
            // LDI r16, 3, which is the first word there is.
            _ => [0xdd, 0xee, 0x03, 0xe0],
        };
        assert_eq!(read, right, "from the end of {page}");
        let z = [30, 31, 0x5b].map(|at| chip.data(at).unwrap());
        assert_eq!(z, [2, 0, (page.to_le_bytes()[0] + 1) % 4]);
    }
}

#[test]
fn a_bootloader_writes_a_page_past_128_kb() {
    let spm = |what: u16| words![ldi(17, what), out(SPMCSR, 17), SPM];
    let wait = || words![inp(18, SPMCSR), sbrc(18, 0), rjmp(-3)];
    // The page at 0x25600: RAMPZ has the 2, and bit 8 of the address is of the
    // page, not of the word in it.
    let point = |z: u16| words![ldi(30, z & 0xff), ldi(31, z >> 8)];
    let boot = words![
        ldi(16, 2),
        out(RAMPZ, 16),
        point(0x5600),
        spm(0x03),
        wait(),
        ldi(16, 0x25),
        mov(0, 16),
        ldi(16, 0x9a),
        mov(1, 16),
        point(0x56fe),
        spm(0x01),
        spm(0x05),
        wait(),
        spm(0x11),
        rjmp(-1),
    ];
    let mut words = vec![0x1234; BOOT];
    words.extend(boot);
    let mut chip = mega(&words).with_bootloader();
    assert_eq!(chip.program_counter(), 0x3_e000);
    run(&mut chip, 2 * PAGE_TIME + 200).unwrap();
    let word = |at: u32| u16::from_le_bytes([chip.flash(at), chip.flash(at + 1)]);
    let page: Vec<_> = (0x2_5600..0x2_5700).step_by(2).map(word).collect();
    assert_eq!(page.len(), PAGE);
    assert_eq!(page[PAGE - 1], 0x9a25);
    assert!(page[..PAGE - 1].iter().all(|word| *word == 0xffff));
    for at in [0x5600, 0x1_5600, 0x2_55fe, 0x2_5700, 0x3_5600] {
        assert_eq!(word(at), 0x1234, "{at:#x}");
    }
}

#[test]
fn spm_out_of_its_boot_section_is_told_by_its_size() {
    let what = refusal(&[ldi(17, 0x03), out(SPMCSR, 17), SPM]);
    assert!(what.contains("the last 8192 bytes"), "{what}");
    assert!(what.contains("a Mega 2560"), "{what}");
}

#[test]
fn a_debugger_finds_and_stops_what_is_past_64_kb() {
    let at = 0x1_8000_u32;
    let mut chip = mega(&flash(&[
        (0, vec![0x940c, 0xc000]),
        (0xc000, words![ldi(16, 7), sts(0x0300, 16), NOP, rjmp(-1)]),
    ]));
    assert_eq!(chip.instruction(at + 2), ("sts 0x0300, r16".to_owned(), 4));
    chip.stop_at(&[at + 6]);
    chip.look_for(Some(Trail::Write {
        from: 0x0300,
        count: 1,
    }));
    assert_eq!(run(&mut chip, 100), Err(EngineError::Paused));
    assert_eq!(chip.program_counter(), at + 6);
    assert_eq!(chip.stops(), [at + 6]);
    let mark: Option<Mark<u32>> = chip.last_mark();
    assert_eq!(
        mark.map(|mark| (mark.address, mark.after)),
        Some((at + 2, vec![7]))
    );
}

#[test]
fn what_is_not_simulated_stops_it_and_is_told_by_its_name() {
    let write = |at: u16| refusal(&words![ldi(16, 0x80), sts(at, 16)]);
    let what = write(0x74);
    assert!(what.contains("XMCRA, of the external memory"), "{what}");
    let what = write(0x2200);
    assert!(what.contains("past the RAM"), "{what}");
    let what = write(0x140);
    assert!(what.contains("no register"), "{what}");
}

#[test]
fn a_pin_is_told_by_its_port() {
    assert_eq!(Atmega2560::PINS, 86);
    assert_eq!(Atmega2560::pin('A', 0), Some(PinId(0)));
    // The light of the board.
    assert_eq!(Atmega2560::pin('B', 7), Some(PinId(15)));
    assert_eq!(Atmega2560::pin('L', 7), Some(PinId(85)));
    // Port G has six pins, and there is no port I.
    assert_eq!(Atmega2560::pin('G', 6), None);
    assert_eq!(Atmega2560::pin('I', 0), None);
    let chip = mega(&[]);
    let pins = &chip.descriptor().pins;
    assert_eq!(pins.len(), 86);
    assert_eq!((&*pins[15].name, &*pins[85].name), ("PB7", "PL7"));
}

/// A line of Intel HEX, with its sum.
fn record(kind: u8, at: u16, data: &[u8]) -> String {
    let [high, low] = at.to_be_bytes();
    let mut all = vec![u8::try_from(data.len()).unwrap(), high, low, kind];
    all.extend(data);
    let sum = all.iter().fold(0_u8, |sum, byte| sum.wrapping_sub(*byte));
    all.push(sum);
    let digits = all.iter().map(|byte| format!("{byte:02X}"));
    format!(":{}\n", digits.collect::<Vec<_>>().concat())
}

#[test]
fn a_program_of_more_than_64_kb_is_read_whole() {
    let end = record(1, 0, &[]);
    // From a base in blocks of 64 KB, as objcopy writes it past 1 MB, or in
    // paragraphs, as it does below that.
    for base in [record(4, 0, &[0, 2]), record(2, 0, &[0x20, 0])] {
        let hex = record(0, 0, &[1, 2]) + &base + &record(0, 0x10, &[3, 4]) + &end;
        let words = parse_hex(&hex).unwrap();
        assert_eq!(words.len(), 0x1_0009);
        assert_eq!((words[0], words[1]), (0x0201, 0xffff));
        assert_eq!(words[0x1_0008], 0x0403);
        mega(&words);
        // Which an Uno has no room for.
        let error = Atmega328p::new(&words, clock(), Volt(5.0)).unwrap_err();
        assert_eq!(error.to_string(), "65545 words do not fit in 16384");
    }
}

#[test]
fn no_file_makes_it_hold_more_than_a_chip_does() {
    // The flash beside an ESP32 is the largest there is: 4 MB.
    let last = record(4, 0, &[0, 0x3f]) + &record(0, 0xfffe, &[1, 2]);
    assert_eq!(parse_hex(&last).unwrap().len(), 0x20_0000);
    let past = record(4, 0, &[0, 0x3f]) + &record(0, 0xfffe, &[1, 2, 3, 4]);
    assert_eq!(parse_hex(&past).unwrap_err().line, 2);
    let far = record(4, 0, &[0xff, 0xff]) + &record(0, 0, &[1, 2]);
    assert_eq!(parse_hex(&far).unwrap_err().line, 2);
    // A base is of two bytes.
    assert_eq!(parse_hex(&record(4, 0, &[1])).unwrap_err().line, 1);
}

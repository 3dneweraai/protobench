//! The program writing to its own flash, as a bootloader does it, and the
//! resets that start one.
//!
//! The programs are written here, instruction by instruction, and put where
//! an Uno has its bootloader: the last 512 bytes of the flash.

use protobench_conformance::{Scenario, check, trace};
use protobench_contracts::{Engine, EngineError, Hertz, Span, Time, Volt};
use protobench_engine_avr::{Atmega328p, pb, pd};

mod asm;
use asm::serial::{add, line, mov};
use asm::*;

/// What the next SPM is asked to do.
const FILL: u16 = 0x01;
const ERASE: u16 = 0x03;
const WRITE: u16 = 0x05;
const OPEN: u16 = 0x11;

/// Where the boot section starts, in words, and the cycles a page takes:
/// 4.5 ms.
const BOOT: usize = 0x3f00;
const PAGE: u64 = 72_000;

/// Turns the LED of the board on and stays there: what the bootloaders here
/// put in the flash.
///
/// `sbi DDRB, 5`, `sbi PORTB, 5` and a jump to itself.
const LIT: [u16; 3] = [0x9a25, 0x9a2d, 0xcfff];

fn uno(program: &[u16]) -> Atmega328p {
    Atmega328p::new(program, Hertz::new(16_000_000).unwrap(), Volt(5.0)).unwrap()
}

/// A chip with `application` from address 0, and `boot` where the bootloader
/// goes, which it starts in.
fn booted(application: &[u16], boot: &[u16]) -> Atmega328p {
    let mut flash = application.to_vec();
    flash.resize(BOOT, 0xffff);
    flash.extend(boot);
    uno(&flash).with_bootloader()
}

fn scenario(cycles: u64) -> Scenario {
    Scenario {
        length: Span::from_ps(cycles * 62_500),
        inputs: Vec::new(),
    }
}

/// Runs up to `cycles` since the start, whatever the chip has to say.
fn run(chip: &mut Atmega328p, cycles: u64) -> Result<(), EngineError> {
    let end = Time::from_ps(cycles * 62_500);
    let mut out = Vec::new();
    while chip.now() < end {
        chip.advance(end, &mut out)?;
    }
    Ok(())
}

/// Asks for something and does it, with Z where it is.
fn spm(what: u16) -> Vec<u16> {
    words![ldi(17, what), out(SPMCSR, 17), SPM]
}

/// Waits for the page under way.
fn wait() -> Vec<u16> {
    words![inp(18, SPMCSR), sbrc(18, 0), rjmp(-3)]
}

/// Puts an address below 0x100 in Z.
fn point(z: u16) -> Vec<u16> {
    words![ldi(30, z), ldi(31, 0)]
}

/// Puts the three words of [`LIT`] in the buffer, from the address in Z.
fn fill() -> Vec<u16> {
    let word = |word: u16| {
        words![
            ldi(16, word & 0xff),
            mov(0, 16),
            ldi(16, word >> 8),
            mov(1, 16),
            spm(FILL),
        ]
    };
    let next = || words![ldi(16, 2), add(30, 16)];
    words![word(LIT[0]), next(), word(LIT[1]), next(), word(LIT[2])]
}

/// A bootloader that writes [`LIT`] to the page at 0x80 and goes there.
fn loader() -> Vec<u16> {
    words![
        point(0x80),
        spm(ERASE),
        wait(),
        fill(),
        point(0x80),
        spm(WRITE),
        wait(),
        spm(OPEN),
        ldi(30, 0x40), // the same place, in words
        IJMP,
    ]
}

#[test]
fn a_bootloader_writes_a_page_and_the_chip_runs_it() {
    let mut chip = booted(&[0x1234; 192], &loader());
    let scenario = scenario(3 * PAGE);
    let trace = trace(&mut chip, &scenario, scenario.length).unwrap();
    // Erasing and writing take a page's time each, and the rest next to none.
    let lit = line(&trace, pb(5));
    let at = lit
        .iter()
        .find(|(_, level)| *level == Some(true))
        .unwrap()
        .0;
    assert!((2 * PAGE..2 * PAGE + 200).contains(&at), "{at}");
    // The page has what was put in it and ones after, and the ones around it
    // what they had.
    let word = |at: u16| u16::from_le_bytes([chip.flash(at), chip.flash(at + 1)]);
    let page: Vec<_> = (0x80..0x100).step_by(2).map(word).collect();
    assert_eq!(page[..3], LIT);
    assert!(page[3..].iter().all(|word| *word == 0xffff));
    for at in (0..0x80).chain(0x100..0x180).step_by(2) {
        assert_eq!(word(at), 0x1234, "{at:#06x}");
    }
}

#[test]
fn how_a_run_is_cut_changes_nothing_and_power_brings_the_first_program_back() {
    let make = || Box::new(booted(&[0x1234; 192], &loader())) as Box<dyn Engine>;
    check(make, &scenario(2 * PAGE + 1_000)).unwrap();
    let mut chip = booted(&[0x1234; 192], &loader());
    run(&mut chip, 3 * PAGE).unwrap();
    assert_ne!(chip.flash(0x80), 0x34);
    chip.reset();
    assert_eq!((chip.flash(0x80), chip.flash(0x81)), (0x34, 0x12));
}

#[test]
fn what_was_written_to_is_neither_run_nor_read_until_it_is_opened() {
    let jump = words![point(0x80), spm(ERASE), wait(), IJMP];
    let error = run(&mut booted(&[0; 192], &jump), 2 * PAGE).unwrap_err();
    assert_eq!(
        error.to_string(),
        "not simulated: the program going to 0x0100, in the flash it wrote to and did not open \
         again (RWWSRE)"
    );
    // lpm r17, Z
    let read = words![point(0x80), spm(ERASE), wait(), 0x9114_u16];
    let error = run(&mut booted(&[0; 192], &read), 2 * PAGE).unwrap_err();
    assert_eq!(
        error.to_string(),
        "not simulated: a read of the flash it wrote to and did not open again (RWWSRE), by the \
         instruction at 0x7e10"
    );
    // A reset opens it.
    let mut chip = booted(&LIT, &words![point(0x80), spm(ERASE), rjmp(-1)]);
    run(&mut chip, 1_000).unwrap();
    chip.pull_reset();
    run(&mut chip, 2_000).unwrap();
}

#[test]
fn a_page_of_the_last_four_kilobytes_stops_the_processor() {
    let main = words![
        sbi(DDRB, 5),    // to 2
        ldi(30, 0),      // to 3
        ldi(31, 0x70),   // to 4
        ldi(17, ERASE),  // to 5
        out(SPMCSR, 17), // to 6
        SPM,             // to 7, and 4.5 ms more
        sbi(PINB, 5),    // two more
        rjmp(-1),
    ];
    let mut chip = booted(&[], &main);
    let scenario = scenario(PAGE + 100);
    let trace = trace(&mut chip, &scenario, scenario.length).unwrap();
    let lit = line(&trace, pb(5));
    assert_eq!(lit, [(2, Some(false)), (7 + PAGE + 2, Some(true))]);
}

#[test]
fn spm_out_of_the_boot_section_stops_the_run() {
    let error = run(&mut uno(&spm(ERASE)), 100).unwrap_err();
    assert_eq!(
        error.to_string(),
        "not simulated: SPM outside the last 512 bytes of the flash, where the chip of an Uno \
         ignores it, by the instruction at 0x0004"
    );
}

/// Reads what is not in the flash, with what `SPMCSR` asks for and Z, and shows
/// it on port D.
fn aside(what: u16, z: u16) -> Vec<u16> {
    words![
        ldi(16, 0xff),
        out(DDRD, 16),
        point(z),
        ldi(17, what),
        out(SPMCSR, 17),
        0x9114_u16, // lpm r17, Z
        out(PORTD, 17),
        rjmp(-1),
    ]
}

#[test]
fn a_program_reads_what_its_chip_is_and_how_it_is_fused() {
    let read = |mut chip: Atmega328p| {
        run(&mut chip, 100).unwrap();
        chip.data(0x2b).unwrap()
    };
    let signature = [0, 2, 4].map(|z| read(uno(&aside(0x21, z))));
    assert_eq!(signature, [0x1e, 0x95, 0x0f]);
    // Low, the lock bits, extended and high, as an Uno comes.
    let fuses = [0, 1, 2, 3].map(|z| read(uno(&aside(0x09, z))));
    assert_eq!(fuses, [0xff, 0xcf, 0xfd, 0xde]);
    // A Nano leaves more for its bootloader.
    let mut nano = uno(&aside(0x09, 3));
    nano.fused_for(2_048);
    assert_eq!(read(nano), 0xda);
    // And past the three cycles it reads the flash.
    let mut late = aside(0x09, 0);
    late.splice(6..6, [NOP; 4]);
    assert_eq!(read(uno(&late)), 0x0f);
}

/// Shows `MCUSR` on port D, and leaves it as it is.
fn why() -> Vec<u16> {
    words![
        ldi(16, 0xff),
        out(DDRD, 16),
        inp(17, MCUSR),
        out(PORTD, 17),
        rjmp(-1),
    ]
}

#[test]
fn the_pin_reset_starts_the_program_again_and_says_it_was_it() {
    let mut chip = uno(&why());
    run(&mut chip, 100).unwrap();
    assert_eq!(chip.data(0x2b), Some(0x01)); // PORF
    chip.pull_reset();
    assert_eq!(chip.data(0x2b), Some(0));
    assert_eq!(chip.program_counter(), 0);
    run(&mut chip, 200).unwrap();
    assert_eq!(chip.data(0x2b), Some(0x03)); // and EXTRF
}

#[test]
fn the_pins_are_let_go_by_a_reset() {
    let mut chip = uno(&words![sbi(DDRB, 5), sbi(PORTB, 5), rjmp(-1)]);
    run(&mut chip, 100).unwrap();
    chip.pull_reset();
    let end = Time::from_ps(101 * 62_500);
    let mut out = Vec::new();
    while chip.now() < end {
        chip.advance(end, &mut out).unwrap();
    }
    assert_eq!(out.len(), 1, "{out:?}");
    assert!(format!("{out:?}").contains("HighZ"), "{out:?}");
}

#[test]
fn a_reset_starts_in_the_bootloader_only_where_there_is_one() {
    let mut chip = booted(&LIT, &why());
    assert_eq!(chip.program_counter(), 0x7e00);
    run(&mut chip, 100).unwrap();
    chip.pull_reset();
    assert_eq!(chip.program_counter(), 0x7e00);
    let trace = {
        let scenario = scenario(100);
        let mut chip = booted(&LIT, &why());
        trace(&mut chip, &scenario, scenario.length).unwrap()
    };
    assert_ne!(line(&trace, pd(0)), []);
    chip.reset();
    assert_eq!(chip.program_counter(), 0x7e00);
}

#[test]
fn a_bootloader_smaller_than_its_section_is_reached_over_what_is_erased() {
    // As on a new Nano: 2 KB for a bootloader of 512 bytes, at their end.
    let mut flash = vec![0xffff; BOOT];
    flash.extend(LIT);
    let start = 0x4000 - 1_024;
    let mut nano = uno(&flash).with_bootloader_of(2_048);
    let slide = (BOOT - start) as u64;
    run(&mut nano, slide + 2).unwrap();
    assert_eq!(nano.data(0x25), Some(0));
    run(&mut nano, slide + 6).unwrap();
    assert_eq!(nano.data(0x25), Some(1 << 5));
    // An erased program is still told as one: nobody means to run it.
    let mut none = booted(&[], &words![0x940c, 0]);
    let wrong = run(&mut none, 100).unwrap_err();
    assert!(wrong.to_string().contains("0xffff at 0x0000"), "{wrong}");
}

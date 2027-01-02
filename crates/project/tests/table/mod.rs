//! Small circuits and small programs, to try what is told of them.

// Each test takes what it needs of it.
#![allow(dead_code)]

use protobench_project::{Kind, Part, Project, Terminal, Wire};

pub(crate) static RED: std::sync::LazyLock<Kind> =
    std::sync::LazyLock::new(|| Kind::ours("led").with_chosen("color", "red"));

pub(crate) fn ohms(ohms: f64) -> Kind {
    Kind::ours("resistor").with("ohms", ohms)
}

/// These parts, their legs loose on the desk, and wires between them and the
/// board: `D1.+` and `S1.1` are legs.
pub(crate) fn table(parts: &[(&str, Kind)], wires: &[[&str; 2]]) -> Project {
    let mut project = Project::empty("Test", "test.hex");
    let mut leg = 0;
    for (id, kind) in parts {
        let legs = kind.legs().iter().map(|_| {
            leg += 1;
            Terminal::Loose(leg)
        });
        project.parts.push(Part {
            id: (*id).to_owned(),
            kind: *kind,
            legs: legs.collect(),
            stand: None,
            turn: 0,
            name: None,
            locked: false,
            notes: Vec::new(),
            card: std::collections::BTreeMap::new(),
        });
    }
    for ends in wires {
        let [from, to] = ends.map(|end| point(&project, end));
        let color = "#2b2d31".to_owned();
        project.wires.push(Wire { from, to, color });
    }
    project.check().unwrap();
    project
}

/// A leg by its name, or by its number where it has none.
pub(crate) fn point(project: &Project, end: &str) -> Terminal {
    let Some((id, leg)) = end.split_once('.') else {
        return Terminal::parse(end).unwrap();
    };
    let part = project.parts.iter().find(|part| part.id == id).unwrap();
    let named = part.kind.legs().iter().position(|name| *name == leg);
    part.legs[named.unwrap_or_else(|| leg.parse::<usize>().unwrap() - 1)]
}

/// The registers of a pin, as an instruction names them, and its bit: where
/// it is read, and the two after it.
pub(crate) fn place(pin: u16) -> (u16, u16) {
    match pin {
        0..8 => (0x09, pin),
        8..14 => (0x03, pin - 8),
        _ => (0x06, pin - 14),
    }
}

/// `sbi`: sets a bit of a register.
pub(crate) fn sbi(register: u16, bit: u16) -> u16 {
    0x9a00 | register << 3 | bit
}

/// Makes a pin an output, low.
pub(crate) fn output(pin: u16) -> Vec<u16> {
    let (register, bit) = place(pin);
    vec![sbi(register + 1, bit)]
}

/// Makes a pin an output, high.
pub(crate) fn high(pin: u16) -> Vec<u16> {
    [output(pin), pulled_up(pin)].concat()
}

/// Sets a pin high: the pull-up of one that is an input.
pub(crate) fn pulled_up(pin: u16) -> Vec<u16> {
    let (register, bit) = place(pin);
    vec![sbi(register + 2, bit)]
}

/// Looks at a pin, and does nothing with it.
pub(crate) fn reads(pin: u16) -> Vec<u16> {
    let (register, bit) = place(pin);
    // `sbic`, and the `nop` it may skip.
    vec![0x9900 | register << 3 | bit, 0x0000]
}

/// Puts a value in a register that only `sts` gets to.
pub(crate) fn sts(register: u16, value: u16) -> Vec<u16> {
    // `ldi r24`, and `sts` of it.
    let ldi = 0xe080 | (value >> 4) << 8 | value & 0x0f;
    vec![ldi, 0x9380, register]
}

/// Measures A0 with the converter.
pub(crate) fn measures() -> Vec<u16> {
    // ADMUX to AVcc and the first input; ADCSRA on, and started.
    [sts(0x7c, 0x40), sts(0x7a, 0xc7)].concat()
}

/// `ldi`: puts a value in one of the upper registers.
fn ldi(register: u16, value: u16) -> u16 {
    0xe000 | (value >> 4) << 8 | (register - 16) << 4 | value & 0x0f
}

/// Changes a pin that is an output from low to high, or back.
pub(crate) fn toggle(pin: u16) -> Vec<u16> {
    let (register, bit) = place(pin);
    vec![sbi(register, bit)]
}

/// Does nothing for this many times 48 µs, 255 at most.
pub(crate) fn pause(times: u16) -> Vec<u16> {
    // Counts r18 down 256 times for each of r19.
    vec![ldi(19, times), 0x952a, 0xf7f1, 0x953a, 0xf7e1]
}

/// Does nothing for this many times 12.3 ms, 255 at most.
pub(crate) fn wait(times: u16) -> Vec<u16> {
    // The same, 256 times for each of r20.
    vec![
        ldi(20, times),
        0x952a,
        0xf7f1,
        0x953a,
        0xf7e1,
        0x954a,
        0xf7d1,
    ]
}

/// Sets an output high while a pin is low, and low while it is high.
pub(crate) fn follows(input: u16, out: u16) -> Vec<u16> {
    let ((read, bit), (port, to)) = (place(input), place(out));
    // `sbis` passes over the next when the pin is high, `sbic` when low.
    vec![
        0x9b00 | read << 3 | bit,
        sbi(port + 2, to),
        0x9900 | read << 3 | bit,
        0x9800 | (port + 2) << 3 | to,
    ]
}

/// Does the first once, and the other over and over.
pub(crate) fn forever(once: &[Vec<u16>], again: &[Vec<u16>]) -> Vec<u16> {
    let again = again.concat();
    let back = u16::try_from(again.len()).unwrap() + 1;
    // `rjmp`, to where that began.
    [once.concat(), again, vec![0xc000 | (0x1000 - back)]].concat()
}

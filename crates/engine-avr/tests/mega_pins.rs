//! The pins of an `ATmega2560` and the interrupts they ask for, by hand from
//! the datasheet: eleven ports, eight pins with an interrupt of their own,
//! three groups of eight that share one, and the two buses where that chip
//! has them.

use protobench_contracts::PinId;
use protobench_engine_avr::Atmega2560;

mod asm;
use asm::mega::*;
use asm::serial::line;
use asm::*;

/// `EICRB`, for `INT4` to `INT7`.
const EICRB: u16 = 0x6a;
/// `PINx` of each port, among the data. There is no port I.
const PORTS: [(char, u16); 11] = [
    ('A', 0x20),
    ('B', 0x23),
    ('C', 0x26),
    ('D', 0x29),
    ('E', 0x2c),
    ('F', 0x2f),
    ('G', 0x32),
    ('H', 0x100),
    ('J', 0x103),
    ('K', 0x106),
    ('L', 0x109),
];

#[test]
fn every_port_moves_its_own_pins_and_reads_them() {
    for (port, at) in PORTS {
        let there: Vec<_> = (0..8)
            .filter_map(|bit| Atmega2560::pin(port, bit))
            .collect();
        for (bit, moved) in (0..).zip(&there) {
            let main = words![
                ldi(16, 1 << bit),
                sts(at + 1, 16),
                sts(at + 2, 16),
                rjmp(-1)
            ];
            let trace = run(&image(&main, &[]), Vec::new(), 20);
            for pin in (0..Atmega2560::PINS).map(PinId) {
                let told = line(&trace, pin);
                let is_high = told.iter().any(|(_, level)| *level == Some(true));
                assert_eq!(is_high, pin == *moved, "{port}{bit}, {pin:?}");
            }
            // And the other way: only this pin is high outside.
            let main = words![lds(17, at), rjmp(-1)];
            let mut chip = mega(&image(&main, &[]));
            follow(&mut chip, vec![volts(0, *moved, 5.0)], 20);
            let read = chip.data(17).unwrap();
            assert_eq!(u16::from(read), 1 << bit, "{port}{bit}");
        }
    }
}

#[test]
fn the_pins_port_g_has_not_read_as_zero() {
    let main = words![
        ldi(16, 0xff),
        sts(0x33, 16),
        sts(0x34, 16),
        lds(17, 0x33),
        lds(18, 0x34),
        rjmp(-1)
    ];
    let mut chip = mega(&image(&main, &[]));
    follow(&mut chip, Vec::new(), 20);
    let read = [17, 18].map(|r| chip.data(r).unwrap());
    assert_eq!(read, [0x3f, 0x3f]);
}

/// The pin of `INTn`.
fn outside(n: u16) -> PinId {
    pin(if n < 4 { 'D' } else { 'E' }, n)
}

/// Lets `INTn` in, minding what `ISCn` says, and sleeps as `SMCR` says. The
/// handler flips the light, and takes `INTn` out.
fn minding(n: u16, sense: u16, smcr: u16) -> Vec<u16> {
    let control = if n < 4 { EICRA } else { EICRB };
    let main = words![
        sbi(DDRB, 7),                    // 3 to 5
        ldi(16, sense << (2 * (n % 4))), // to 6
        sts(control, 16),                // to 8
        ldi(16, 1 << n),                 // to 9
        out(EIMSK, 16),                  // to 10
        ldi(16, smcr),                   // to 11
        out(SMCR, 16),                   // to 12
        SEI,                             // to 13
        SLEEP,                           // to 14
        rjmp(-2),
    ];
    let handler = [out(EIMSK, 1), sbi(PINB, 7), RETI];
    image(&main, &[(1 + usize::from(n), &handler)])
}

#[test]
fn each_of_eight_pins_has_an_interrupt_of_its_own() {
    for n in 0..8 {
        // Up at 1 000 and down at 2 000. Then 5 cycles to wake and 5 to the
        // vector, 3 in `jmp`, 1 in `out`, 2 in `sbi`.
        let moves = || {
            vec![
                volts(0, outside(n), 0.0),
                volts(1_000, outside(n), 5.0),
                volts(2_000, outside(n), 0.0),
            ]
        };
        for (sense, at) in [(1, 1_016), (2, 2_016), (3, 1_016)] {
            let trace = run(&minding(n, sense, 0x01), moves(), 4_000);
            assert_eq!(flips(&trace, light()), [at], "INT{n} minding {sense}");
        }
    }
}

#[test]
fn an_edge_of_the_first_four_wakes_any_sleep_and_of_the_others_only_idle() {
    // Power-down and power-save wait 16 384 cycles for the crystal, and
    // standby 6.
    let sleeps = [
        (0x05, 16_384),
        (0x07, 16_384),
        (0x0d, 6),
        (0x0f, 6),
        (0x03, 0),
    ];
    for n in 0..8 {
        let falls = || vec![volts(0, outside(n), 5.0), volts(1_000, outside(n), 0.0)];
        for (smcr, starting) in sleeps {
            let told = format!("INT{n}, SMCR {smcr:#04x}");
            let edge = run(&minding(n, 2, smcr), falls(), 20_000);
            let at = [1_016 + starting];
            let woken = if n < 4 { &at[..] } else { &[] };
            assert_eq!(flips(&edge, light()), woken, "{told}");
            // A level wakes it on any of them.
            let level = run(&minding(n, 0, smcr), falls(), 20_000);
            assert_eq!(flips(&level, light()), at, "{told}");
        }
    }
}

#[test]
fn an_edge_that_woke_it_is_served_though_the_pin_went_back() {
    let short = vec![
        volts(0, outside(2), 5.0),
        volts(1_000, outside(2), 0.0),
        volts(1_003, outside(2), 5.0),
    ];
    let trace = run(&minding(2, 2, 0x05), short, 20_000);
    assert_eq!(flips(&trace, light()), [17_400]);
}

/// The pin of `PCINTn`.
fn changing(n: u16) -> PinId {
    match n {
        0..8 => pin('B', n),
        8 => pin('E', 0),
        9..16 => pin('J', n - 9),
        _ => pin('K', n - 16),
    }
}

#[test]
fn each_of_the_other_twenty_four_asks_for_the_interrupt_of_its_group() {
    // On a pin of a port with no such interrupt, as one of them is the light.
    let shown = pin('A', 0);
    for n in 0..24 {
        let group = n / 8;
        // Bit `n` of its mask alone, then all but that one.
        for (mask, woken) in [(1 << (n % 8), true), (0xff & !(1 << (n % 8)), false)] {
            let main = words![
                sbi(0x01, 0),            // 3 to 5
                ldi(16, 1 << group),     // to 6
                sts(PCICR, 16),          // to 8
                ldi(16, mask),           // to 9
                sts(PCMSK0 + group, 16), // to 11
                ldi(16, 0x01),           // to 12
                out(SMCR, 16),           // to 13
                SEI,                     // to 14
                SLEEP,                   // to 15
                rjmp(-2),
            ];
            let handler = [sbi(0x00, 0), RETI];
            let words = image(&main, &[(9 + usize::from(group), &handler)]);
            let inputs = vec![volts(0, changing(n), 0.0), volts(1_000, changing(n), 5.0)];
            let trace = run(&words, inputs, 2_000);
            // Three to notice, 5 to wake, 5 to the vector, 3 and 2.
            let at: &[u64] = if woken { &[1_018] } else { &[] };
            assert_eq!(flips(&trace, shown), at, "PCINT{n}, mask {mask:#04x}");
        }
    }
}

#[test]
fn those_that_asked_together_are_served_from_the_lowest_vector_up() {
    // All eight with an interrupt of their own and one of each group move
    // while nothing is let interrupt. Each handler leaves its number in the
    // RAM, from 0x300 up.
    let main = words![
        ldi(16, 0xaa),
        sts(EICRA, 16),
        sts(EICRB, 16),
        ldi(16, 0xff),
        out(EIMSK, 16),
        sts(PCMSK0, 16),
        sts(PCMSK0 + 1, 16),
        sts(PCMSK0 + 2, 16),
        ldi(16, 0x07),
        sts(PCICR, 16),
        ldi(26, 0x00),
        ldi(27, 0x03),
        ldi(17, 0),
        dec(17),
        brne(-2),
        SEI,
        rjmp(-1),
    ];
    let handlers: Vec<Vec<u16>> = (1..=11)
        .map(|vector| vec![ldi(18, vector), 0x920d | 18 << 4, RETI])
        .collect();
    let handlers: Vec<(usize, &[u16])> = (1..).zip(handlers.iter().map(Vec::as_slice)).collect();
    let mut chip = mega(&image(&main, &handlers));
    let all = (0..8).map(outside).chain([20, 12, 3].map(changing));
    let mut inputs: Vec<_> = all.clone().map(|pin| volts(0, pin, 5.0)).collect();
    // The last of them first.
    let falls = (100..).zip(all.collect::<Vec<_>>().into_iter().rev());
    inputs.extend(falls.map(|(at, pin)| volts(at, pin, 0.0)));
    follow(&mut chip, inputs, 1_500);
    let served: Vec<_> = (0x300..0x30c).map(|at| chip.data(at).unwrap()).collect();
    assert_eq!(served, [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 0]);
}

#[test]
fn the_spi_is_on_the_first_four_pins_of_port_b() {
    let main = words![
        ldi(16, 0x07), // SS, SCK and MOSI
        out(DDRB, 16),
        ldi(16, 0x50), // a master, on the clock over 4
        out(SPCR, 16),
        ldi(16, 0xa5),
        out(SPDR, 16),
        rjmp(-1),
    ];
    let trace = run(&image(&main, &[]), Vec::new(), 200);
    let clock = flips(&trace, pin('B', 1));
    assert_eq!(clock.len(), 16);
    // What is on MOSI at each edge up, the highest bit first.
    let data = line(&trace, pin('B', 2));
    let bits = clock.iter().step_by(2).map(|up| {
        let before = data.iter().take_while(|(at, _)| at < up);
        before.last().unwrap().1.unwrap()
    });
    let byte = bits.fold(0, |byte, bit| byte << 1 | u8::from(bit));
    assert_eq!(byte, 0xa5);
}

#[test]
fn the_two_wires_are_on_the_first_two_pins_of_port_d() {
    let main = words![
        ldi(16, 0x03), // the pull-ups
        out(PORTD, 16),
        ldi(16, 10),
        sts(TWBR, 16),
        ldi(16, 0xa4), // START
        sts(TWCR, 16),
        rjmp(-1),
    ];
    let inputs = vec![volts(0, pin('D', 0), 5.0), volts(0, pin('D', 1), 5.0)];
    let mut chip = mega(&image(&main, &[]));
    let trace = follow(&mut chip, inputs, 400);
    // SDA goes down, and then SCL.
    let low = |bit| {
        let told = line(&trace, pin('D', bit));
        let mut low = told.iter().filter(|(_, level)| *level == Some(false));
        low.next().map(|(at, _)| *at)
    };
    let (clock, data) = (low(0).unwrap(), low(1).unwrap());
    assert!(data < clock, "SDA at {data}, SCL at {clock}");
    assert_eq!(chip.data(TWSR), Some(0x08));
}

//! I²C as a master: the period of its clock, "the CPU clock frequency over
//! 16 + 2 × TWBR × the prescaler" (21.5.2).

use super::*;
use crate::asm::*;
use protobench_core::Bench;
use protobench_engine_avr::{PINS, pc};

#[test]
fn the_clock_of_i2c_is_as_the_datasheet_says() {
    let mut case = Case::new("the clock");
    for power in 0..4_u16 {
        for rate in [0, 1, 2, 12, 32, 72, 127, 152, 255] {
            let period = 16 + 2 * u64::from(rate) * 4_u64.pow(power.into());
            for found in periods(rate, power, period) {
                same(&mut case, found, period, || {
                    format!("TWBR {rate}, over 4 to the {power}")
                });
            }
        }
    }
    keep("i2c", Unit::Cycles, vec![case], &[]);
}

/// Three clocks of an address nobody answers, on two wires that the pull-ups
/// of the chip hold.
fn periods(rate: u16, power: u16, period: u64) -> [Option<u64>; 3] {
    let main = words![
        put(0x28, 0x30),
        put(TWBR, rate),
        put(TWSR, power),
        put(TWCR, 0xa4),
        // Until the START is made.
        lds(17, TWCR),
        sbrs(17, 7),
        rjmp(-4),
        put(TWDR, 0x81),
        put(TWCR, 0x84),
        rjmp(-1),
    ];
    let mut bench = Bench::new();
    let chip = bench.add(uno(&program(&main, TWI, &[RETI])));
    let nets: Vec<_> = (0..PINS)
        .map(|pin| {
            let net = bench.net(format!("pin {pin}"));
            bench.connect(net, chip, PinId(pin)).unwrap();
            net
        })
        .collect();
    let clock = nets[usize::from(pc(5).0)];
    // The wires are up, and the START is about to be.
    let mut at = 14;
    bench.run_until(cycle(at)).unwrap();
    let mut was = true;
    let mut rises = Vec::new();
    while rises.len() < 4 && at < 200 + 8 * period {
        at += 1;
        bench.run_until(cycle(at)).unwrap();
        let level = bench.voltage(clock).is_some_and(|volts| volts.0 > 2.5);
        if level && !was {
            rises.push(at);
        }
        was = level;
    }
    [0, 1, 2].map(|n| Some(rises.get(n + 1)? - rises[n]))
}

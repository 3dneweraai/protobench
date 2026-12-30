//! The SPI as a master: its clock at every rate, and every bit where the other
//! side samples it, in every mode and both orders.

use super::*;
use crate::asm::*;
use protobench_engine_avr::pb;

/// `SPR1`, `SPR0` and `SPI2X`, and what the clock is divided by (table 18-5).
const RATES: [(u16, u16, u64); 8] = [
    (0, 1, 2),
    (0, 0, 4),
    (1, 1, 8),
    (1, 0, 16),
    (2, 1, 32),
    (2, 0, 64),
    (3, 1, 64),
    (3, 0, 128),
];

#[test]
fn the_spi_is_as_the_datasheet_says() {
    let mut clock = Case::new("the clock");
    let mut bits = Case::new("the bits, where they are sampled");
    for (rate, double, divided) in RATES {
        for mode in 0..4 {
            for lowest_first in [false, true] {
                for byte in [0x53, 0xca] {
                    let order = u16::from(lowest_first) << 5;
                    let main = [
                        // SS, MOSI and SCK are outputs, and SS is high.
                        put(0x24, 0x2c),
                        put(0x25, 0x04),
                        put(0x4d, double),
                        put(0x4c, 0x50 | order | mode << 2 | rate),
                        // Written up to cycle 17.
                        vec![ldi(17, byte), out(SPDR, 17), rjmp(-1)],
                    ]
                    .concat();
                    let trace = follow(
                        &program(&main, SPI_STC, &[RETI]),
                        Vec::new(),
                        17 + 17 * divided,
                    );
                    let what = |n: usize| {
                        format!("over {divided}, mode {mode}, {order:#x}, {byte:#x}, edge {n}")
                    };
                    let mut edges = flips(&trace, pb(5));
                    edges.retain(|at| *at > 17);
                    for n in 1..16 {
                        let half = edges.get(n).map(|at| at - edges[n - 1]);
                        same(&mut clock, half, divided / 2, || what(n));
                    }
                    if edges.len() > 16 {
                        clock.saw(false, 0.0, || what(17));
                    }
                    // Sampled at the first edge of each clock, or at the
                    // second (table 18-2).
                    let data = line(&trace, pb(3));
                    let sampled = edges.iter().skip(usize::from(mode & 1)).step_by(2);
                    for (n, at) in sampled.enumerate().take(8) {
                        let bit = if lowest_first { n } else { 7 - n };
                        let said = byte >> bit & 1 == 1;
                        let is_right = [at - 1, *at].map(|at| level_at(&data, at) == said);
                        bits.saw(is_right == [true; 2], 0.0, || {
                            format!("{}: not {said}", what(n))
                        });
                    }
                }
            }
        }
    }
    keep("spi", Unit::Cycles, vec![clock, bits], &[]);
}

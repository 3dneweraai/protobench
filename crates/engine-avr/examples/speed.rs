//! How fast the bench runs a blink with a load:
//! `cargo run --release -p protobench-engine-avr --example speed`

use std::time::Instant;

use protobench_contracts::{Hertz, Ohm, PinId, Span, Time, Volt};
use protobench_core::Bench;
use protobench_engine_avr::Atmega328p;
use protobench_parts::Load;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let blink = [0x9a25, 0x9a1d, 0xe604, 0x950a, 0xf7f1, 0xcffb];
    let mhz16 = Hertz::new(16_000_000).ok_or("a clock needs a frequency")?;
    let mut bench = Bench::new();
    let chip = bench.add(Atmega328p::new(&blink, mhz16, Volt(5.0))?);
    let load = bench.add(Load::new(Volt(0.0), Ohm(220.0)));
    let led = bench.net("led");
    bench.connect(led, chip, PinId(5))?;
    bench.connect(led, load, Load::PIN)?;

    let simulated = Span::from_ms(10_000);
    let start = Instant::now();
    bench.run_until(Time::ZERO + simulated)?;
    let ratio = simulated.as_secs_f64() / start.elapsed().as_secs_f64();
    println!("{ratio:.1}x the speed of the real chip");
    Ok(())
}

//! How fast the bench runs a strip of WS2812 lights, whose bits are 1.25 µs
//! long: `cargo run --release -p protobench-project --example strip_pace`

use std::time::{Duration, Instant};

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_project::{Project, build};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let project = Project::read(include_str!("../../../examples/rainbow/rainbow.json"))?;
    let program = parse_hex(include_str!("../../../examples/rainbow/rainbow.hex"))?;
    let mut built = build(&project, &program)?;
    let strip = project.parts.iter().position(|p| p.id == "PX1");
    let pixels = built.pixels(strip.ok_or("a strip")?);
    let pixels = pixels.ok_or("its lights")?.clone();

    // In slices of 50 µs, to tell the time that goes on sending a picture,
    // 240 µs of bits and the 50 µs that show it, from the time between two.
    let slice = Span::from_us(50);
    let simulated = Span::from_ms(10_000);
    let slices = usize::try_from(simulated.as_ps() / slice.as_ps())?;
    let mut took = Vec::with_capacity(slices);
    let mut sending = Duration::ZERO;
    let start = Instant::now();
    for _ in 0..slices {
        let (before, shown) = (Instant::now(), pixels.shows());
        built.run_until(built.bench.now() + slice)?;
        took.push(before.elapsed());
        if pixels.shows() != shown {
            sending += took.iter().rev().take(7).sum::<Duration>();
        }
    }
    let whole = start.elapsed().as_secs_f64();
    let pictures = f64::from(pixels.shows());
    let each = sending.as_secs_f64() / pictures;
    println!(
        "{:.1}x the speed of the real chip with {:.1} pictures a second",
        simulated.as_secs_f64() / whole,
        pictures / simulated.as_secs_f64()
    );
    println!(
        "{:.2}x while the bits of a picture go out: {:.2} ms for each",
        240e-6 / each,
        each * 1e3
    );
    Ok(())
}

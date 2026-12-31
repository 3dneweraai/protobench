//! What the chip is at while it runs each of the programs beside, as a number
//! made from all of its state: two systems that print the same lines ran the
//! same, to the last bit.
//!
//! `cargo run -p protobench-engine-esp --example digest-esp`. `scripts/same.sh`
//! holds this system to a browser.

use protobench_air::{AccessPoint, Air, Network, NetworkSettings, Page, PointSettings};
use protobench_contracts::{Drive, Engine as _, Input, Output, Span, Time, Volt};
use protobench_engine_esp::Esp32c3;

/// Each program, and how many milliseconds of it.
const PROGRAMS: [(&str, &[u8], u64); 3] = [
    ("blink", include_bytes!("../programs/blink.bin"), 1_500),
    ("parts", include_bytes!("../programs/parts.bin"), 200),
    (
        "connected",
        include_bytes!("../programs/connected.bin"),
        3_000,
    ),
];
/// Milliseconds between one line and the next.
const EVERY: u64 = 50;

/// FNV-1a, in 64 bits.
fn digest(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |sum, byte| {
        (sum ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

#[cfg(not(target_arch = "wasm32"))]
fn say(line: &str) {
    println!("{line}");
}

/// What a page has for a terminal.
#[cfg(target_arch = "wasm32")]
fn say(line: &str) {
    web_sys::console::log_1(&line.into());
}

/// The network the last of them looks for.
fn air() -> Air {
    let point = AccessPoint::new(PointSettings {
        name: "Protobench".into(),
        password: Some("a good password".into()),
        ..PointSettings::default()
    });
    let mut network = Network::new(NetworkSettings::default());
    network.web_mut().set("/hello", Page::text("good morning"));
    Air::new(point.expect("a good network"), network)
}

/// Runs to `end` with each pin on nothing but itself.
fn run(chip: &mut Esp32c3, end: Time) {
    let mut out = Vec::new();
    while chip.now() < end {
        chip.advance(end, &mut out).expect("it is all simulated");
        let now = chip.now();
        for output in out.drain(..) {
            if let Output::Drive { pin, drive } = output {
                let voltage = match drive {
                    Drive::Source { voltage, .. } => Some(voltage),
                    Drive::HighZ => None,
                };
                chip.apply(now, Input::Pin { pin, voltage })
                    .expect("a pin takes what it drives");
            }
        }
    }
}

fn main() {
    for (name, program, lasts) in PROGRAMS {
        let mut chip = Esp32c3::new(Esp32c3::ROM, program, Volt(3.3)).expect("it fits");
        chip.set_air(air());
        let mut state = Vec::new();
        for ms in (EVERY..=lasts).step_by(EVERY as usize) {
            run(&mut chip, Time::ZERO + Span::from_ms(ms));
            state.clear();
            chip.snapshot(&mut state).expect("it says what it is at");
            say(&format!("{name} {ms} ms: {:016x}", digest(&state)));
        }
    }
}

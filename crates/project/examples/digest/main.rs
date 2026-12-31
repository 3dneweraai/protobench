//! What every example is at, instant after instant, as a number made from all
//! of its state: two systems that print the same lines ran the same, to the
//! last bit of every voltage.
//!
//! `cargo run -p protobench-project --example digest`. `scripts/same.sh` holds
//! this system to a browser.

use protobench_contracts::Span;
use protobench_core::BenchError;
use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Kind, Project, build};

#[path = "../../tests/all/mod.rs"]
mod all;
#[path = "../../tests/all/hand.rs"]
mod hand;

/// Milliseconds of each, and between one line and the next.
const LASTS: u32 = 400;
const EVERY: u32 = 25;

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

fn main() {
    for (name, project, hex) in all::EXAMPLES {
        let project = Project::read(project).expect("an example opens");
        let program = parse_hex(hex).expect("an example has a program");
        let mut built = build(&project, &program).expect("an example builds");
        let mut state = Vec::new();
        for n in 1..=LASTS {
            hand::does(n, &project, &mut built).expect("a hand does what it can");
            let until = built.bench.now() + Span::from_ms(1);
            built.run_until(until).expect("an example runs");
            if n % EVERY == 0 {
                state.clear();
                built.snapshot(&mut state).expect("it says what it is at");
                say(&format!("{name} {n} ms: {:016x}", digest(&state)));
            }
        }
    }
}

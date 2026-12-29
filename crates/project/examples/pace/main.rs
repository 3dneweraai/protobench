//! How fast the bench runs, on one thread: the same few programs for the same
//! simulated time, in simulated seconds for each real one, and in events, each
//! a moment at which something changed on the wires.
//!
//! `cargo run --release -p protobench-project --example pace`, with the name
//! of a case after `--` to run that one alone. `scripts/pace.sh` measures the
//! same in a browser.

use std::error::Error;

use protobench_contracts::{Span, Time};
use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Project, build};
use web_time::{Duration, Instant};

/// A program on a bench, and how long to run it.
struct Case {
    name: &'static str,
    about: &'static str,
    project: &'static str,
    hex: &'static str,
    /// In simulated milliseconds.
    lasts: u64,
}

macro_rules! example {
    ($name:literal, $ending:literal) => {
        include_str!(concat!(
            "../../../../examples/",
            $name,
            "/",
            $name,
            ".",
            $ending
        ))
    };
}

const BLINK: &str = example!("blink", "json");

const CASES: [Case; 10] = [
    Case {
        name: "idle",
        about: "a jump to itself",
        project: BLINK,
        hex: ":02000000FFCF30\n:00000001FF\n",
        lasts: 100_000,
    },
    Case {
        name: "blink",
        about: "the example, which waits in _delay_ms()",
        project: BLINK,
        hex: example!("blink", "hex"),
        lasts: 100_000,
    },
    Case {
        name: "delay",
        about: "the blink of the Arduino IDE, which waits in delay()",
        project: BLINK,
        hex: include_str!("delay.hex"),
        lasts: 2_000,
    },
    Case {
        name: "pwm",
        about: "the dimmer: PWM of timer 1, asleep between ticks",
        project: example!("dimmer", "json"),
        hex: example!("dimmer", "hex"),
        lasts: 5_000,
    },
    Case {
        name: "serial",
        about: "115200 baud with no rest",
        project: BLINK,
        hex: include_str!("serial.hex"),
        lasts: 500,
    },
    Case {
        name: "i2c",
        about: "the plotter: a display of dots at 400 kHz",
        project: example!("plotter", "json"),
        hex: example!("plotter", "hex"),
        lasts: 2_000,
    },
    Case {
        name: "spi",
        about: "the running light: a shift register at 4 MHz",
        project: example!("chaser", "json"),
        hex: example!("chaser", "hex"),
        lasts: 20_000,
    },
    Case {
        name: "dht",
        about: "the weather station: a DHT told by time",
        project: example!("weather", "json"),
        hex: example!("weather", "hex"),
        lasts: 10_000,
    },
    Case {
        name: "strip",
        about: "the rainbow: 30 pictures a second to a WS2812 strip",
        project: example!("rainbow", "json"),
        hex: example!("rainbow", "hex"),
        lasts: 5_000,
    },
    Case {
        name: "frame",
        about: "the same, only while the bits of a picture go out",
        project: example!("rainbow", "json"),
        hex: example!("rainbow", "hex"),
        lasts: 1_000,
    },
];

/// Times each case is run: the best says what the program costs, and the
/// median how much of the computer others took.
const RUNS: usize = 7;

/// What the window runs between two of its pictures.
const PICTURE: Span = Span::from_ms(16);

/// The bits of a picture for eight lights, and how long the wire rests before
/// they show.
const BITS: Span = Span::from_us(240);
const RESTS: Span = Span::from_us(50);

/// One run: what was simulated, how long it took and how much happened.
struct Run {
    simulated: Span,
    took: Duration,
    events: u64,
}

impl Case {
    fn built(&self) -> Result<Built, Box<dyn Error>> {
        Ok(build(&Project::read(self.project)?, &parse_hex(self.hex)?)?)
    }

    fn end(&self) -> Time {
        Time::ZERO + Span::from_ms(self.lasts)
    }

    fn whole(&self) -> Result<Run, Box<dyn Error>> {
        let mut built = self.built()?;
        let start = Instant::now();
        // A picture of the window at a time, as it is run there.
        while built.bench.now() < self.end() {
            built.run_until(self.end().min(built.bench.now() + PICTURE))?;
        }
        Ok(Run {
            simulated: Span::from_ms(self.lasts),
            took: start.elapsed(),
            events: built.bench.events(),
        })
    }

    /// The instants at which the bits of each picture begin to go out, to a
    /// microsecond.
    fn pictures(&self) -> Result<Vec<Time>, Box<dyn Error>> {
        let mut built = self.built()?;
        let strip = Project::read(self.project)?.parts;
        let strip = strip.iter().position(|part| part.id == "PX1");
        let pixels = strip.and_then(|strip| built.pixels(strip)).cloned();
        let pixels = pixels.ok_or("no strip to look at")?;
        let mut found = Vec::new();
        while built.bench.now() < self.end() {
            let shown = pixels.shows();
            built.run_until(built.bench.now() + Span::from_us(1))?;
            if pixels.shows() != shown {
                let ago = BITS.as_ps() + RESTS.as_ps();
                found.push(Time::from_ps(built.bench.now().as_ps() - ago));
            }
        }
        Ok(found)
    }

    /// Only what goes on while the bits of a picture go out.
    fn sending(&self, pictures: &[Time]) -> Result<Run, Box<dyn Error>> {
        let mut built = self.built()?;
        let (mut took, mut events) = (Duration::ZERO, 0);
        for &from in pictures {
            built.run_until(from)?;
            let before = built.bench.events();
            let start = Instant::now();
            built.run_until(from + BITS)?;
            took += start.elapsed();
            events += built.bench.events() - before;
        }
        let pictures = u64::try_from(pictures.len())?;
        Ok(Run {
            simulated: Span::from_ps(BITS.as_ps() * pictures),
            took,
            events,
        })
    }

    fn measure(&self) -> Result<String, Box<dyn Error>> {
        let pictures = match self.name {
            "frame" => Some(self.pictures()?),
            _ => None,
        };
        let mut runs = Vec::with_capacity(RUNS);
        for _ in 0..RUNS {
            runs.push(match &pictures {
                Some(pictures) => self.sending(pictures)?,
                None => self.whole()?,
            });
        }
        runs.sort_by_key(|run| run.took);
        let pace = |run: &Run| run.simulated.as_secs_f64() / run.took.as_secs_f64();
        let (best, median) = (&runs[0], &runs[RUNS / 2]);
        #[allow(clippy::cast_precision_loss)]
        let events = best.events as f64;
        Ok(format!(
            "{:<7}{:>10.2}{:>10.2}{:>13.0}{:>13.0}   {}",
            self.name,
            pace(best),
            pace(median),
            events / best.simulated.as_secs_f64(),
            events / best.took.as_secs_f64(),
            self.about,
        ))
    }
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
    // A page has no arguments, and runs them all.
    let only = std::env::args().nth(1);
    say("case     best x  median x events/sim s    events/s");
    for case in &CASES {
        if only.as_ref().is_some_and(|only| only != case.name) {
            continue;
        }
        match case.measure() {
            Ok(line) => say(&line),
            Err(error) => say(&format!("{}: {error}", case.name)),
        }
    }
    say("done");
}

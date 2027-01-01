//! A touch sensor, a TTP223: its output is high while a finger is on it.

use protobench_part::{Bench, Leg, Part, Span, Time, part};

// In the order of the `legs` of part.json.
const GND: Leg = Leg(0);
const IO: Leg = Leg(1);
const VCC: Leg = Leg(2);

/// The first of the `settings` of part.json.
const TOUCHED: usize = 0;

/// What its output resists, in ohms.
const OUTPUT: f64 = 500.0;
/// How often it looks for a finger, and how many looks in a row have to agree.
const EVERY: Span = Span::from_ms(15);
const LOOKS: u8 = 4;

#[derive(Default)]
struct Touch {
    is_on: bool,
    /// For how many looks the finger was not as the output says.
    other: u8,
}

impl Touch {
    fn tell(&self, bench: &mut Bench) {
        bench.pull(IO, if self.is_on { VCC } else { GND }, OUTPUT);
    }
}

impl Part for Touch {
    fn new(_: &mut Bench) -> Self {
        Self::default()
    }

    /// Its power came or went, by the `fed` of part.json. Without it the bench
    /// lets go of its legs.
    fn fed(&mut self, bench: &mut Bench, at: Time, is_fed: bool) {
        *self = Self::default();
        if is_fed {
            self.tell(bench);
            bench.wake_at(at + EVERY);
        } else {
            bench.sleep();
        }
    }

    /// The time it asked for came.
    fn wake(&mut self, bench: &mut Bench, at: Time) {
        bench.wake_at(at + EVERY);
        let is_touched = bench.setting(TOUCHED) > 0.5;
        if is_touched == self.is_on {
            self.other = 0;
            return;
        }
        self.other += 1;
        if self.other == LOOKS {
            (self.is_on, self.other) = (is_touched, 0);
            self.tell(bench);
        }
    }
}

part!(Touch);

//! What a point of the circuit does, written down as it happens.

use protobench_contracts::{NodeId, PinId, Time, Volt};

use crate::bench::{EngineId, NetId};

/// Less than this is not a voltage that moved, but what a solver leaves
/// behind.
const HAIR: f64 = 1e-4;

/// A point of the circuit being watched.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ProbeId(pub(crate) usize);

/// An instant at which the voltage of a watched point moved.
///
/// Until it, the voltage went in a straight line from what the moment before
/// left. A wire that goes from low to high has one, with the two voltages; a
/// capacitor that fills has many, each with the same voltage twice.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Moment {
    /// When.
    pub at: Time,
    /// What it had got to; `None` while nothing holds it.
    pub before: Option<Volt>,
    /// What it left at that instant.
    pub after: Option<Volt>,
}

/// What a probe is on.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Point {
    Net(NetId),
    /// A pin of an engine, whether it is on a net or not.
    Pin(EngineId, PinId),
}

/// A probe, and what it saw since it was last asked.
#[derive(Debug)]
pub(crate) struct Probe {
    pub(crate) point: Point,
    /// Its node, once the circuit is wired.
    pub(crate) node: Option<NodeId>,
    /// The last moment written down. It may have been taken since.
    last: Option<Moment>,
    seen: Vec<Moment>,
}

impl Probe {
    pub(crate) fn new(point: Point) -> Self {
        Self {
            point,
            node: None,
            last: None,
            seen: Vec::new(),
        }
    }

    pub(crate) fn take(&mut self) -> Vec<Moment> {
        std::mem::take(&mut self.seen)
    }

    /// As a new one: what it saw is of a time that is not this one.
    pub(crate) fn forget(&mut self) {
        (self.last, self.seen) = (None, Vec::new());
    }

    /// The voltage at once after something changed.
    pub(crate) fn jump(&mut self, at: Time, now: Option<Volt>) {
        let before = self.last.map_or(now, |last| last.after);
        if self.last.is_some() && is_same(before, now) {
            return;
        }
        let moment = Moment {
            at,
            before,
            after: now,
        };
        // What settles in more than one round at an instant is one moment.
        if let Some(last) = self.seen.last_mut().filter(|last| last.at == at) {
            last.after = now;
            self.last = Some(*last);
            return;
        }
        self.write(moment);
    }

    /// The voltage at `at`, after it slid there since `from`.
    pub(crate) fn slide(&mut self, from: Time, at: Time, now: Option<Volt>) {
        let Some(last) = self.last else {
            return self.jump(at, now);
        };
        if is_same(last.after, now) {
            return;
        }
        if last.at < from {
            // It was still until then.
            self.write(Moment {
                at: from,
                before: last.after,
                after: last.after,
            });
        }
        self.write(Moment {
            at,
            before: now,
            after: now,
        });
    }

    fn write(&mut self, moment: Moment) {
        self.last = Some(moment);
        self.seen.push(moment);
    }
}

fn is_same(a: Option<Volt>, b: Option<Volt>) -> bool {
    match (a, b) {
        (Some(a), Some(b)) => (a.0 - b.0).abs() < HAIR,
        (None, None) => true,
        _ => false,
    }
}

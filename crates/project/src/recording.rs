//! Points of a bench that runs, recorded together.

use protobench_core::ProbeId;
use protobench_instruments::Capture;

use crate::{Built, Terminal};

/// A recording of some points of a [`Built`], as it goes on. When that goes back
/// in time so does the recording: see [`Capture::go_to`].
#[derive(Debug)]
pub struct Recording {
    probes: Vec<ProbeId>,
    capture: Capture,
    /// How many times the bench had gone to another instant by now.
    rewound: u64,
    /// See [`Past::dropped`](crate::Past::dropped). `None` on a bench that
    /// remembers nothing.
    dropped: Option<u32>,
}

impl Recording {
    /// Begins to record these points, from now on, each called by its name.
    /// Answers the first that nothing is plugged in at, when there is one, and
    /// then records none.
    pub fn new(built: &mut Built, points: &[(String, Terminal)]) -> Result<Self, Terminal> {
        let mut probes = Vec::new();
        for (_, at) in points {
            let Some(probe) = built.watch(*at) else {
                for probe in probes {
                    built.bench.unwatch(probe);
                }
                return Err(*at);
            };
            probes.push(probe);
        }
        let names = points.iter().map(|(name, _)| name.clone()).collect();
        let mut recording = Self {
            probes,
            capture: Capture::new(names, built.bench.now()),
            rewound: built.bench.rewound().0,
            dropped: built.dropped(),
        };
        // How they are now.
        recording.collect(built);
        Ok(recording)
    }

    /// Takes in what they did since this was last done: also after the bench
    /// went to another instant and something else is done to it, and never while
    /// an instant is being searched for, when where it is means nothing.
    ///
    /// A bench that remembers its run says when it went another way. Of one
    /// that does not, it is found by comparing.
    pub fn collect(&mut self, built: &mut Built) {
        let ((rewound, to), dropped) = (built.bench.rewound(), built.dropped());
        let went_another_way = dropped != self.dropped;
        if went_another_way {
            // Before it went back, if it did: this is of a run that is no more.
            self.capture.forget_later();
        }
        match rewound - self.rewound {
            0 => {}
            // It went back more than once since it was last asked, and on in
            // another way at one of them: which one is not known, nor what of
            // the recording still holds.
            2.. if went_another_way => self.capture.begin_at(to),
            _ if dropped.is_some() => self.capture.along_to(to),
            _ => self.capture.go_to(to),
        }
        if went_another_way {
            // And what it just set aside is of that run too.
            self.capture.forget_later();
        }
        (self.rewound, self.dropped) = (rewound, dropped);
        let probes = self.probes.iter();
        let seen: Vec<_> = probes.map(|probe| built.bench.seen(*probe)).collect();
        self.capture.take(&seen, built.bench.now());
    }

    /// Records one more point from now on. Answers whether there is something
    /// plugged in there.
    pub fn add(&mut self, built: &mut Built, name: String, at: Terminal) -> bool {
        let Some(probe) = built.watch(at) else {
            return false;
        };
        // What the others did up to now, for all of them to be known as far.
        self.collect(built);
        self.probes.push(probe);
        self.capture.add(name);
        self.collect(built);
        true
    }

    /// Lets go of one of the points, by its place, and of what it did.
    pub fn remove(&mut self, built: &mut Built, point: usize) {
        if point < self.probes.len() {
            built.bench.unwatch(self.probes.remove(point));
            self.capture.remove(point);
        }
    }

    /// What was recorded, when the bench it was on is there no more.
    pub fn left(self) -> Capture {
        self.capture
    }

    /// Lets go of the points. What was recorded stays with who asks for it.
    pub fn stop(self, built: &mut Built) -> Capture {
        for probe in self.probes {
            built.bench.unwatch(probe);
        }
        self.capture
    }

    /// What was recorded up to now.
    pub fn capture(&self) -> &Capture {
        &self.capture
    }
}

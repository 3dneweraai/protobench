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
        };
        // How they are now.
        recording.collect(built);
        Ok(recording)
    }

    /// Takes in what they did since this was last done: also after the bench
    /// went to another instant and something else is done to it, and never while
    /// an instant is being searched for, when where it is means nothing.
    pub fn collect(&mut self, built: &mut Built) {
        let (rewound, to) = built.bench.rewound();
        if rewound != self.rewound {
            self.rewound = rewound;
            self.capture.go_to(to);
        }
        let probes = self.probes.iter();
        let seen: Vec<_> = probes.map(|probe| built.bench.seen(*probe)).collect();
        self.capture.take(&seen, built.bench.now());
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

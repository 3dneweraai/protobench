use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Fidelity, Input, Ohm, Output, PinId, PinInfo, Stop,
    Time, Volt, snapshots, state,
};

/// A push button to ground, pressed and released at set instants. It does not
/// bounce yet.
#[derive(Debug)]
pub struct Button {
    descriptor: Descriptor,
    /// Instants at which it changes, starting released.
    toggles: Vec<Time>,
    done: usize,
    now: Time,
}
state!(struct Button {
    done, now,
} leaves { descriptor, toggles });

impl Button {
    /// Its only pin; the other side is on ground.
    pub const PIN: PinId = PinId(0);
    /// Resistance of the closed contact.
    pub const CONTACT: Ohm = Ohm(0.1);

    /// `toggles`: pressed at the first instant, released at the second, and so
    /// on. Sorted here; an instant given twice counts once.
    pub fn new(mut toggles: Vec<Time>) -> Self {
        toggles.sort_unstable();
        toggles.dedup();
        Self {
            descriptor: Descriptor {
                name: "button".into(),
                fidelity: Fidelity::Behaviour,
                capabilities: Vec::new(),
                pins: vec![PinInfo { name: "1".into() }],
            },
            toggles,
            done: 0,
            now: Time::ZERO,
        }
    }
}

impl Engine for Button {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        self.toggles.get(self.done).copied()
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        let Some(at) = self.next_event().filter(|at| *at <= deadline) else {
            self.now = deadline;
            return Ok(Stop::Deadline);
        };
        self.now = at;
        self.done += 1;
        let pressed = self.done % 2 == 1;
        let drive = if pressed {
            Drive::Source {
                voltage: Volt(0.0),
                resistance: Self::CONTACT,
            }
        } else {
            Drive::HighZ
        };
        out.push(Output::Drive {
            pin: Self::PIN,
            drive,
        });
        Ok(Stop::Output)
    }

    fn apply(&mut self, at: Time, _: Input) -> Result<(), EngineError> {
        self.now = at;
        Ok(())
    }

    fn reset(&mut self) {
        self.now = Time::ZERO;
        self.done = 0;
    }

    snapshots!();
}

use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Fidelity, Input, Ohm, Output, PinId, PinInfo, Stop,
    Time, Volt, snapshots, state,
};

/// A resistor from a net to a fixed voltage, such as a load to ground.
#[derive(Debug)]
pub struct Load {
    descriptor: Descriptor,
    drive: Drive,
    now: Time,
    announced: bool,
}
state!(struct Load {
    now, announced,
} leaves { descriptor, drive });

impl Load {
    /// Its only pin.
    pub const PIN: PinId = PinId(0);

    /// A resistor whose other end is at `voltage`.
    pub fn new(voltage: Volt, resistance: Ohm) -> Self {
        Self {
            descriptor: Descriptor {
                name: "load".into(),
                fidelity: Fidelity::Behaviour,
                capabilities: Vec::new(),
                pins: vec![PinInfo { name: "1".into() }],
            },
            drive: Drive::Source {
                voltage,
                resistance,
            },
            now: Time::ZERO,
            announced: false,
        }
    }
}

impl Engine for Load {
    fn descriptor(&self) -> &Descriptor {
        &self.descriptor
    }

    fn now(&self) -> Time {
        self.now
    }

    fn next_event(&self) -> Option<Time> {
        (!self.announced).then_some(self.now)
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        if self.announced {
            self.now = deadline;
            return Ok(Stop::Deadline);
        }
        self.announced = true;
        out.push(Output::Drive {
            pin: Self::PIN,
            drive: self.drive,
        });
        Ok(Stop::Output)
    }

    fn apply(&mut self, at: Time, _: Input) -> Result<(), EngineError> {
        self.now = at;
        Ok(())
    }

    fn reset(&mut self) {
        self.now = Time::ZERO;
        self.announced = false;
    }

    snapshots!();
}

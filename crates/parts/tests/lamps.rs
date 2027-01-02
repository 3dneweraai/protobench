//! The library of the tests, from its folder to the bench: what loads a
//! library is proven with one that is not ours.

use std::{path::Path, sync::LazyLock};

use protobench_conformance::{Scenario, check};
use protobench_contracts::{
    Descriptor, Drive, Engine, EngineError, Input, Output, PinId, Span, Stop, Time, Volt,
};
use protobench_library::{Library, Package, pack_folder};
use protobench_parts::{Works, works};

const FOLDER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../library/tests/lamps");

static LAMPS: LazyLock<Library> = LazyLock::new(|| {
    let packed = pack_folder(Path::new(FOLDER)).unwrap();
    Library::read(&packed).unwrap()
});

fn part(id: &str) -> &'static Package {
    LAMPS.parts.iter().find(|part| part.id == id).unwrap()
}

fn at_ms(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

fn flasher() -> Box<dyn Works> {
    works(part("flasher"), &[("ms", 5.0)]).unwrap().unwrap()
}

/// The flasher with all of its state: what drives its legs, and its code.
struct Whole(Box<dyn Works>, Box<dyn Engine>);

impl Whole {
    fn new() -> Self {
        let works = flasher();
        let engine = works.engine().unwrap();
        Self(works, engine)
    }
}

impl Engine for Whole {
    fn descriptor(&self) -> &Descriptor {
        self.1.descriptor()
    }

    fn now(&self) -> Time {
        self.1.now()
    }

    fn next_event(&self) -> Option<Time> {
        self.1.next_event()
    }

    fn advance(&mut self, deadline: Time, out: &mut Vec<Output>) -> Result<Stop, EngineError> {
        self.1.advance(deadline, out)
    }

    fn apply(&mut self, at: Time, input: Input) -> Result<(), EngineError> {
        self.1.apply(at, input)
    }

    fn reset(&mut self) {
        self.1.reset();
    }

    fn snapshot(&self, to: &mut Vec<u8>) -> Result<(), EngineError> {
        self.0.save(to);
        self.1.snapshot(to)
    }

    fn rewind(&mut self, from: &mut &[u8]) -> Result<(), EngineError> {
        self.0.restore(from)?;
        self.1.rewind(from)
    }
}

fn volts(pin: u16, at: Time, volts: f64) -> (Time, Input) {
    let voltage = Some(Volt(volts));
    let pin = PinId(pin);
    (at, Input::Pin { pin, voltage })
}

#[test]
fn the_code_is_what_its_text_says() {
    for part in [
        "parts/flasher",
        "../amplifiers/parts/chooser",
        "../remote/parts/remote",
    ] {
        let folder = Path::new(FOLDER).join(part);
        let made = wat::parse_file(folder.join("code.wat")).unwrap();
        let file = folder.join("code.wasm");
        if std::env::var_os("PROTOBENCH_WRITE").is_some() {
            std::fs::write(&file, &made).unwrap();
        }
        assert!(
            std::fs::read(file).unwrap() == made,
            "{part}: write it again with PROTOBENCH_WRITE=1"
        );
    }
}

#[test]
fn one_that_is_a_circuit_has_no_code() {
    assert!(works(part("lamp"), &[("ohms", 220.0)]).unwrap().is_none());
}

#[test]
fn one_with_code_runs_by_it() {
    let flasher = flasher();
    let mut engine = flasher.engine().unwrap();
    for (at, input) in [volts(2, at_ms(0), 0.0), volts(0, at_ms(1), 5.0)] {
        engine.apply(at, input).unwrap();
    }
    let mut went = Vec::new();
    while engine.now() < at_ms(17) {
        let mut out = Vec::new();
        engine.advance(at_ms(17), &mut out).unwrap();
        for output in out {
            let Output::Drive { pin, drive } = output else {
                continue;
            };
            let Drive::Source { voltage, .. } = drive else {
                panic!("it is fed: {drive:?}");
            };
            assert_eq!(pin, PinId(1));
            went.push((engine.now(), voltage.0));
        }
    }
    let told = [(1, 0.0), (6, 5.0), (11, 0.0), (16, 5.0)];
    assert_eq!(went, told.map(|(at, volts)| (at_ms(at), volts)));
}

#[test]
fn it_passes_the_checks_of_an_engine() {
    let scenario = Scenario {
        length: Span::from_ms(60),
        inputs: vec![
            volts(2, at_ms(0), 0.0),
            volts(0, at_ms(1), 5.0),
            volts(0, at_ms(23), 0.0),
            volts(0, at_ms(31), 5.0),
        ],
    };
    check(|| Box::new(Whole::new()), &scenario).unwrap();
}

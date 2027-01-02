use protobench_contracts::{
    Drive, Engine, EngineError, Input, Ohm, Output, PinId, Span, State, Time, Volt,
};
use protobench_library::{Across, Code, Ear, Face, Fed, OnBus, Threshold};

use super::{Coded, EACH, MODULE};
use crate::works::Works;

/// A part in the text of WebAssembly: `body` goes in the module, whose block
/// is at 1024.
fn code(body: &str, hears: Vec<Ear>, passes: bool) -> &'static Code {
    let text = format!(
        "(module (memory (export \"memory\") 1) \
         (func (export \"protobench_1\") (result i32) (i32.const 1024)) {body})"
    );
    Box::leak(Box::new(Code {
        wasm: wat::parse_str(text).unwrap(),
        fed: Some(Fed {
            by: 0,
            against: 2,
            volts: 4.0,
        }),
        hears,
        passes,
        after: 0.0,
        hair: 0.0,
        told_as: None,
        shows: None,
        size: None,
        lights: 0,
        at_once: Vec::new(),
    }))
}

const LEVEL: Ear = Ear::Level {
    leg: 1,
    at: Threshold::Volts([2.5, 2.5]),
};

/// Pulls leg 3 to the supply while leg 2 is high, and to ground while it is
/// not.
const FOLLOWS: &str = "
    (func (export \"heard\") (param i64 i64)
      (i64.store (i32.const 1464) (i64.const 8))
      (f64.store (i32.const 1568) (f64.const 100))
      (i32.store (i32.const 1552)
        (select (i32.const 1) (i32.const 3)
          (i32.eqz (i64.eqz (i64.load (i32.const 1424)))))))
    (func (export \"wake\") (param i64) (i64.store (i32.const 1432) (i64.const -1)))";

fn new(code: &'static Code) -> (Coded, Box<dyn Engine>) {
    let coded = Coded::with("one", code, 4, &[], 0).unwrap();
    let engine = coded.engine().unwrap();
    (coded, engine)
}

fn volts(engine: &mut dyn Engine, at: u64, pin: u16, volts: f64) -> Result<(), EngineError> {
    let voltage = Some(Volt(volts));
    let pin = PinId(pin);
    engine.apply(Time::from_ps(at), Input::Pin { pin, voltage })
}

fn runs(engine: &mut dyn Engine, until: u64) -> Result<Vec<Output>, EngineError> {
    let mut out = Vec::new();
    engine.advance(Time::from_ps(until), &mut out)?;
    Ok(out)
}

#[test]
fn a_part_hears_a_leg_and_pulls_another() {
    let (_, mut engine) = new(code(FOLLOWS, vec![LEVEL], false));
    let engine = &mut *engine;
    assert_eq!(runs(engine, 5).unwrap(), []);
    volts(engine, 10, 0, 5.0).unwrap();
    volts(engine, 20, 1, 5.0).unwrap();
    assert_eq!(engine.next_event(), Some(Time::from_ps(20)));
    let pulled = |to| Output::Drive {
        pin: PinId(3),
        drive: Drive::Source {
            voltage: Volt(to),
            resistance: Ohm(100.0),
        },
    };
    assert_eq!(runs(engine, 20).unwrap(), [pulled(5.0)]);
    // Its leg goes where its supply goes, with nobody asking it.
    volts(engine, 30, 0, 4.5).unwrap();
    assert_eq!(runs(engine, 30).unwrap(), [pulled(4.5)]);
    volts(engine, 40, 1, 0.0).unwrap();
    assert_eq!(runs(engine, 40).unwrap(), [pulled(0.0)]);
    // With nothing to feed it, it lets go.
    volts(engine, 50, 0, 0.0).unwrap();
    let gone = Output::Drive {
        pin: PinId(3),
        drive: Drive::HighZ,
    };
    assert_eq!(runs(engine, 50).unwrap(), [gone]);
}

#[test]
fn a_contact_closes_when_its_code_says_and_goes_back_in_time() {
    // Branch 1 is 100 Ω while leg 2 is high, and open while it is not.
    let body = "(func (export \"heard\") (param i64 i64)
        (i64.store (i32.const 1432) (i64.const -1))
        (i64.store (i32.const 1472) (i64.const 2))
        (f64.store (i32.const 2448)
          (select (f64.const 1e9) (f64.const 100) (i64.eqz (i64.load (i32.const 1424))))))
      (func (export \"pass\") (param i64 f64))";
    let chip = |at_once| {
        let mut chip = code(body, vec![LEVEL], true).clone();
        chip.at_once = at_once;
        new(Box::leak(Box::new(chip)))
    };
    let (mut coded, mut engine) = chip(vec![1]);
    let engine = &mut *engine;
    volts(engine, 10, 0, 5.0).unwrap();
    assert_eq!(runs(engine, 15).unwrap(), []);
    volts(engine, 20, 1, 5.0).unwrap();
    assert_eq!(engine.next_event(), Some(Time::from_ps(20)));
    let now = |ohms| Output::Resists {
        branch: 1,
        resistance: Ohm(ohms),
    };
    assert_eq!(runs(engine, 20).unwrap(), [now(100.0)]);
    assert_eq!(engine.next_event(), None);
    let mut then = Vec::new();
    coded.save(&mut then);
    engine.snapshot(&mut then).unwrap();
    for _ in 0..2 {
        volts(engine, 30, 1, 0.0).unwrap();
        assert_eq!(runs(engine, 30).unwrap(), [now(1e9)]);
        let mut from = &then[..];
        coded.restore(&mut from).unwrap();
        engine.rewind(&mut from).unwrap();
        assert_eq!(from.len(), 0);
    }
    // It is told once, and not again when a millisecond is over.
    let mut passed = Vec::new();
    coded.pass(Span::from_ms(1), 5.0, &mut passed).unwrap();
    assert_eq!(passed, []);
    // One that does not say so is told of then.
    let (mut coded, mut engine) = chip(vec![]);
    volts(&mut *engine, 10, 0, 5.0).unwrap();
    volts(&mut *engine, 20, 1, 5.0).unwrap();
    assert_eq!(runs(&mut *engine, 20).unwrap(), []);
    coded.pass(Span::from_ms(1), 5.0, &mut passed).unwrap();
    assert_eq!(passed, [(1, 100.0)]);
}

/// Hears the pulses of leg 1, which go to `at`, with room for four. It goes no
/// further once the first at 4096 was high for 250.3 ms.
fn pulses(at: i32) -> &'static Code {
    let hears = Ear::Pulses {
        leg: 1,
        at: Threshold::Volts([1.0, 3.0]),
        rests: 50e-6,
    };
    let body = format!(
        "(data (i32.const 2968) \"\\{:02x}\\{:02x}\\{:02x}\\{:02x}\\04\")
         (data (i32.const 3000) \"just so\")
         (func (export \"burst\") (param i64 i32 i32)
           (if (i32.eqz (local.get 1)) (then (return)))
           (if (i64.eq (i64.load (i32.const 4096)) (i64.const 250300000000)) (then
             (i32.store (i32.const 2960) (i32.const 3000))
             (i32.store (i32.const 2964) (i32.const 7)))))",
        at.to_le_bytes()[0],
        at.to_le_bytes()[1],
        at.to_le_bytes()[2],
        at.to_le_bytes()[3],
    );
    code(&body, vec![hears], false)
}

/// Its wire goes high for 250.3 ms, and low.
fn blinks(code: &'static Code) -> Result<Vec<Output>, EngineError> {
    let (_, mut engine) = new(code);
    let engine = &mut *engine;
    volts(engine, 10, 0, 5.0)?;
    volts(engine, 20, 1, 5.0)?;
    volts(engine, 250_300_000_020, 1, 0.0)?;
    runs(engine, 251_000_000_000)
}

#[test]
fn a_pulse_is_told_whole_however_long_it_is() {
    let told = blinks(pulses(4096)).unwrap_err().to_string();
    assert!(told.contains("just so"), "{told}");
}

#[test]
fn pulses_that_would_go_outside_its_memory_go_nowhere() {
    for at in [65_533, 65_536, 70_000, i32::MAX, -1] {
        assert_eq!(blinks(pulses(at)).unwrap(), [], "{at}");
    }
}

#[test]
fn what_is_no_resistance_stops_the_run() {
    let does = |branch: bool, ohms: &str, plus: &str| {
        let (mask, at) = if branch { (1472, 2440) } else { (1464, 1568) };
        let body = format!(
            "(func (export \"heard\") (param i64 i64)
               (i64.store (i32.const {mask}) (i64.const 8))
               (i32.store (i32.const 1552) (i32.const 1))
               (f64.store (i32.const 1560) (f64.const {plus}))
               (f64.store (i32.const {}) (f64.const {ohms})))",
            if branch { at + 24 } else { at }
        );
        let (_, mut engine) = new(code(&body, vec![LEVEL], false));
        volts(&mut *engine, 10, 0, 5.0)?;
        volts(&mut *engine, 20, 1, 5.0)
    };
    for branch in [false, true] {
        assert_eq!(does(branch, "100", "0"), Ok(()));
        for ohms in ["nan", "0", "-5", "-inf"] {
            let told = does(branch, ohms, "0").unwrap_err().to_string();
            assert!(told.contains("no resistance"), "{ohms}: {told}");
        }
    }
    for plus in ["nan", "inf"] {
        assert!(does(false, "100", plus).is_err(), "{plus}");
    }
}

#[test]
fn what_it_keeps_goes_back_in_time_with_it() {
    let (mut coded, mut engine) = new(code(FOLLOWS, vec![LEVEL], false));
    let engine = &mut *engine;
    volts(engine, 10, 0, 5.0).unwrap();
    volts(engine, 20, 1, 5.0).unwrap();
    runs(engine, 20).unwrap();
    let kept = |coded: &Coded, engine: &dyn Engine| {
        let mut kept = Vec::new();
        coded.save(&mut kept);
        engine.snapshot(&mut kept).unwrap();
        kept
    };
    let then = kept(&coded, engine);
    volts(engine, 30, 1, 0.0).unwrap();
    runs(engine, 30).unwrap();
    assert!(kept(&coded, engine) != then);
    let mut from = &then[..];
    coded.restore(&mut from).unwrap();
    engine.rewind(&mut from).unwrap();
    assert_eq!(from.len(), 0);
    assert!(kept(&coded, engine) == then);
}

#[test]
fn one_that_never_ends_is_stopped_at_the_same_place() {
    let forever = "
        (func (export \"heard\") (param i64 i64) (loop $l
          (i32.store (i32.const 8) (i32.add (i32.load (i32.const 8)) (i32.const 1)))
          (br $l)))
        (func (export \"wake\") (param i64) (i64.store (i32.const 1432) (i64.const -1)))";
    let count = || {
        let (coded, mut engine) = new(code(forever, vec![LEVEL], false));
        volts(&mut *engine, 10, 0, 5.0).unwrap();
        let wrong = volts(&mut *engine, 20, 1, 5.0).unwrap_err();
        assert!(wrong.to_string().contains(&EACH.to_string()), "{wrong}");
        let guest = super::lock(&coded.guest);
        super::number::<4>(guest.memory.data(&guest.store), 8)
    };
    let first = count();
    assert!(first != [0; 4]);
    assert_eq!(count(), first);
}

#[test]
fn what_it_has_for_a_millisecond_is_for_all_its_calls() {
    let some = "
        (func (export \"heard\") (param i64 i64) (local i32)
          (local.set 2 (i32.const 60000))
          (loop $l
            (local.set 2 (i32.sub (local.get 2) (i32.const 1)))
            (br_if $l (local.get 2))))
        (func (export \"wake\") (param i64) (i64.store (i32.const 1432) (i64.const -1)))";
    let (_, mut engine) = new(code(some, vec![LEVEL], false));
    let engine = &mut *engine;
    volts(engine, 10, 0, 5.0).unwrap();
    let (mut at, mut calls) = (20, 0);
    let wrong = loop {
        at += 1;
        calls += 1;
        let told = volts(engine, at, 1, if calls % 2 == 1 { 5.0 } else { 0.0 });
        match told {
            Ok(()) => assert!(calls < 100),
            Err(wrong) => break wrong,
        }
    };
    assert!(calls > 1, "{wrong}");
    // And the next millisecond it has as much again.
    let later = Span::from_ms(1).as_ps();
    let level = if calls % 2 == 1 { 0.0 } else { 5.0 };
    volts(engine, later, 1, level).unwrap();
}

#[test]
fn it_goes_no_further_and_says_why() {
    let why = "
        (data (i32.const 64) \"no such thing\")
        (func (export \"heard\") (param i64 i64)
          (i32.store (i32.const 2960) (i32.const 64))
          (i32.store (i32.const 2964) (i32.const 13)))";
    let (_, mut engine) = new(code(why, vec![LEVEL], false));
    volts(&mut *engine, 10, 0, 5.0).unwrap();
    let wrong = volts(&mut *engine, 20, 1, 5.0).unwrap_err();
    assert_eq!(wrong, EngineError::Unsupported("no such thing".into()));
}

#[test]
fn what_it_must_not_do_is_refused_before_it_runs() {
    let refused = |body: &str| {
        let code = code(body, vec![LEVEL], false);
        Coded::with("one", code, 4, &[], 0).unwrap_err()
    };
    let heard = "(func (export \"heard\") (param i64 i64))";
    assert!(refused("").contains("`heard`"));
    assert!(refused("(func (export \"heard\") (param i32))").contains("`heard`"));
    // It starts by nothing but what the bench calls.
    let starts = refused(&format!("{heard} (func $s) (start $s)"));
    assert!(starts.contains("start function"), "{starts}");
    let text = |text: &str| {
        let code: &'static Code = Box::leak(Box::new(Code {
            wasm: wat::parse_str(text).unwrap(),
            fed: None,
            hears: Vec::new(),
            passes: true,
            after: 0.0,
            hair: 0.0,
            told_as: None,
            shows: None,
            size: None,
            lights: 0,
            at_once: Vec::new(),
        }));
        Coded::with("one", code, 2, &[], 0).unwrap_err()
    };
    let asks = text("(module (import \"env\" \"open\" (func)) (memory (export \"memory\") 1))");
    assert!(asks.contains("`open`"), "{asks}");
    assert!(text("(module)").contains("`memory`"));
    let is_large = text("(module (memory (export \"memory\") 17))");
    assert!(is_large.contains("does not start"), "{is_large}");
    let outside = text(
        "(module (memory (export \"memory\") 1) \
         (func (export \"protobench_1\") (result i32) (i32.const 65528)))",
    );
    assert!(outside.contains("block"), "{outside}");
    let never = text(
        "(module (memory (export \"memory\") 1) \
         (func (export \"protobench_1\") (result i32) (loop $l (br $l)) (unreachable)))",
    );
    assert!(never.contains("does not start"), "{never}");
}

#[test]
fn a_module_that_is_none_or_is_too_large_is_refused() {
    let code = |wasm: Vec<u8>| -> &'static Code {
        Box::leak(Box::new(Code {
            wasm,
            fed: None,
            hears: Vec::new(),
            passes: true,
            after: 0.0,
            hair: 0.0,
            told_as: None,
            shows: None,
            size: None,
            lights: 0,
            at_once: Vec::new(),
        }))
    };
    let none = super::check("one", code(b"not a module".to_vec())).unwrap_err();
    assert!(none.contains("not read"), "{none}");
    let large = super::check("one", code(vec![0; MODULE + 1])).unwrap_err();
    assert!(large.contains("257 KB"), "{large}");
}

#[test]
fn its_memory_grows_up_to_the_lid_and_goes_back() {
    // Each time it passes it asks for a page, and writes at the end of it.
    let grows = "
        (func (export \"pass\") (param i64 f64) (local i32)
          (local.set 2 (memory.grow (i32.const 1)))
          (if (i32.ne (local.get 2) (i32.const -1)) (then
            (i32.store (i32.mul (local.get 2) (i32.const 65536)) (i32.const 7)))))";
    let code: &'static Code = Box::leak(Box::new(Code {
        fed: None,
        ..code(grows, Vec::new(), true).clone()
    }));
    let mut coded = Coded::with("one", code, 2, &[], 0).unwrap();
    let pass = |coded: &mut Coded| coded.pass(Span::from_ms(1), 0.0, &mut Vec::new()).unwrap();
    pass(&mut coded);
    pass(&mut coded);
    let mut then = Vec::new();
    coded.save(&mut then);
    (0..40).for_each(|_| pass(&mut coded));
    let size = |coded: &Coded| {
        let guest = super::lock(&coded.guest);
        guest.memory.data_size(&guest.store)
    };
    assert_eq!(size(&coded), super::MEMORY);
    coded.restore(&mut &then[..]).unwrap();
    assert_eq!(size(&coded), 3 << 16);
    let mut again = Vec::new();
    coded.save(&mut again);
    assert!(again == then);
}

#[test]
fn it_is_told_its_numbers_and_then_its_choices() {
    // It shows on a leg the sum of its second number and its first choice.
    let sums = "
        (func (export \"set\")
          (i64.store (i32.const 1464) (i64.const 8))
          (i32.store (i32.const 1552) (i32.const 3))
          (f64.store (i32.const 1568) (f64.const 100))
          (f64.store (i32.const 1560) (f64.add
            (f64.load (i32.const 1352))
            (f64.convert_i32_s (i32.load (i32.const 1408))))))
        (func (export \"heard\") (param i64 i64))
        (func (export \"wake\") (param i64) (i64.store (i32.const 1432) (i64.const -1)))";
    let set = |to: f64| [("one", 7.0), ("two", to), ("is", 1.0)];
    let code = code(sums, vec![LEVEL], false);
    let mut coded = Coded::with("one", code, 4, &set(1.5), 2).unwrap();
    let mut engine = coded.engine().unwrap();
    let engine = &mut *engine;
    volts(engine, 10, 0, 5.0).unwrap();
    let is_at = |out: &[Output], to: f64| match out {
        [
            Output::Drive {
                drive: Drive::Source { voltage, .. },
                ..
            },
        ] => *voltage == Volt(to),
        _ => false,
    };
    assert!(is_at(&runs(engine, 10).unwrap(), 2.5));
    coded.set(&set(2.0)).unwrap();
    assert!(is_at(&runs(engine, 20).unwrap(), 3.0));
}

/// As many lights as it says it has, and no more.
#[test]
fn it_shows_as_many_lights_as_it_says() {
    // Each time it passes it lights the last of twelve, and then shows them.
    let lights = "
        (func (export \"pass\") (param i64 f64)
          (i32.store (i32.const 4140) (i32.const 0xff8001))
          (i32.store (i32.const 4144) (i32.const 1))
          (i32.store (i32.const 2952) (i32.const 4096))
          (i32.store (i32.const 2956) (i32.const 1)))";
    let code: &'static Code = Box::leak(Box::new(Code {
        fed: None,
        shows: Some(Face::Lights),
        lights: 12,
        ..code(lights, Vec::new(), true).clone()
    }));
    let mut coded = Coded::with("one", code, 2, &[], 0).unwrap();
    let pixels = coded.pixels().unwrap().clone();
    assert_eq!(pixels.colors(), [[0; 3]; 12]);
    coded.pass(Span::from_ms(1), 0.0, &mut Vec::new()).unwrap();
    let mut lit = vec![[0; 3]; 12];
    lit[11] = [0xff, 0x80, 1];
    assert_eq!((pixels.colors(), pixels.shows()), (lit, 1));
}

/// Something lets go of a leg, and that is not for it to go to 0 V.
#[test]
fn what_holds_a_leg_is_told_apart_from_its_voltage() {
    // It pulls leg 3 to the supply while something holds leg 1, as many volts
    // above it as it was told so: once each time.
    let holds = "
        (func (export \"held\") (param i64 i32 i32)
          (if (i32.ne (local.get 1) (i32.const 1)) (then (unreachable)))
          (i64.store (i32.const 1464) (i64.const 8))
          (i32.store (i32.const 1552) (local.get 2))
          (f64.store (i32.const 1560)
            (f64.add (f64.load (i32.const 1560)) (f64.const 1)))
          (f64.store (i32.const 1568) (f64.const 100)))
        (func (export \"wake\") (param i64) (i64.store (i32.const 1432) (i64.const -1)))";
    let code = code(holds, vec![Ear::Held { leg: 1 }], false);
    let (mut coded, mut engine) = new(code);
    let engine = &mut *engine;
    let hold = |engine: &mut dyn Engine, at: u64, voltage: Option<Volt>| {
        let pin = PinId(1);
        let input = Input::Pin { pin, voltage };
        engine.apply(Time::from_ps(at), input).unwrap();
        runs(engine, at).unwrap()
    };
    let does = |drive| {
        let pin = PinId(3);
        vec![Output::Drive { pin, drive }]
    };
    let pulled = |to| {
        does(Drive::Source {
            voltage: Volt(to),
            resistance: Ohm(100.0),
        })
    };
    // With no power it is told of nothing, and then of what is.
    assert_eq!(hold(engine, 10, Some(Volt(0.0))), []);
    volts(engine, 20, 0, 5.0).unwrap();
    assert_eq!(runs(engine, 20).unwrap(), pulled(6.0));
    // The voltage of the leg is nothing to it.
    assert_eq!(hold(engine, 30, Some(Volt(3.0))), []);
    let mut then = Vec::new();
    coded.save(&mut then);
    engine.snapshot(&mut then).unwrap();
    assert_eq!(hold(engine, 40, None), does(Drive::HighZ));
    assert_eq!(hold(engine, 50, Some(Volt(0.0))), pulled(8.0));
    // And it goes back in time with what it knew.
    let mut from = &then[..];
    coded.restore(&mut from).unwrap();
    engine.rewind(&mut from).unwrap();
    assert_eq!(from.len(), 0);
    assert_eq!(hold(engine, 40, Some(Volt(1.0))), []);
    assert_eq!(hold(engine, 50, None), does(Drive::HighZ));
    // Power that went and came back tells it all again.
    hold(engine, 60, Some(Volt(1.0)));
    volts(engine, 70, 0, 0.0).unwrap();
    assert_eq!(runs(engine, 70).unwrap(), does(Drive::HighZ));
    volts(engine, 80, 0, 5.0).unwrap();
    assert_eq!(runs(engine, 80).unwrap(), pulled(9.0));
}

/// It says between which voltages one is nothing to it, and is woken when that
/// is anywhere else: once for all that moves together.
#[test]
fn a_part_is_woken_when_a_voltage_leaves_where_it_is_nothing_to_it() {
    // It pulls leg 3 above the supply, by a volt more each time it is woken and
    // by what it hears leave. That is nothing to it from there to 2 V more.
    let counts = "
        (func (export \"wake\") (param i64)
          (i64.store (i32.const 1432) (i64.const -1))
          (i64.store (i32.const 1464) (i64.const 8))
          (i32.store (i32.const 1552) (i32.const 1))
          (i32.store (i32.const 4096)
            (i32.add (i32.load (i32.const 4096)) (i32.const 1)))
          (f64.store (i32.const 1560)
            (f64.add (f64.convert_i32_u (i32.load (i32.const 4096)))
              (f64.load (i32.const 2976))))
          (f64.store (i32.const 1568) (f64.const 100))
          (f64.store (i32.const 2984) (f64.load (i32.const 2976)))
          (f64.store (i32.const 2992)
            (f64.add (f64.load (i32.const 2976)) (f64.const 2))))";
    let made = |across| {
        let (coded, mut engine) = new(code(counts, vec![Ear::Leaves(across)], false));
        volts(&mut *engine, 20, 0, 5.0).unwrap();
        runs(&mut *engine, 20).unwrap();
        (coded, engine)
    };
    let to = |outputs: Vec<Output>| match outputs[..] {
        [
            Output::Drive {
                drive: Drive::Source { voltage, .. },
                ..
            },
        ] => Some(voltage.0),
        [] => None,
        _ => panic!("{outputs:?}"),
    };
    let (mut coded, mut engine) = made(Across::Legs([1, 3]));
    let engine = &mut *engine;
    // What is from 0 to 0 until it says so is anywhere but 0, and both legs
    // moved by when it is woken.
    volts(engine, 30, 1, 40.0).unwrap();
    volts(engine, 30, 3, 20.0).unwrap();
    let first = to(runs(engine, 30).unwrap()).unwrap();
    // Together by any voltage, or apart by less than 2 V more, is nothing.
    volts(engine, 40, 1, 31.0).unwrap();
    volts(engine, 40, 3, 11.0).unwrap();
    assert_eq!(to(runs(engine, 40).unwrap()), None);
    volts(engine, 50, 1, 33.0).unwrap();
    assert_eq!(to(runs(engine, 50).unwrap()), None);
    let mut then = Vec::new();
    coded.save(&mut then);
    engine.snapshot(&mut then).unwrap();
    for _ in 0..2 {
        volts(engine, 60, 1, 33.5).unwrap();
        assert_eq!(engine.next_event(), Some(Time::from_ps(60)));
        assert_eq!(to(runs(engine, 60).unwrap()), Some(first + 1.0 + 2.5));
        volts(engine, 70, 1, 33.0).unwrap();
        assert_eq!(to(runs(engine, 70).unwrap()), Some(first + 2.0 + 2.0));
        // And it goes back in time with what it said.
        let mut from = &then[..];
        coded.restore(&mut from).unwrap();
        engine.rewind(&mut from).unwrap();
        assert_eq!(from.len(), 0);
    }

    // Of a leg, from its ground.
    let (_leg, mut engine) = made(Across::Leg(1));
    let engine = &mut *engine;
    volts(engine, 30, 1, 0.5).unwrap();
    volts(engine, 30, 2, 0.5).unwrap();
    assert_eq!(to(runs(engine, 30).unwrap()), None);
    volts(engine, 40, 1, 0.0).unwrap();
    assert_eq!(to(runs(engine, 40).unwrap()), Some(5.0 + 2.0 - 0.5));
    // And of what it pulls, here to 6 V: how far the leg stays below that.
    let (_pull, mut engine) = made(Across::Pull(3));
    let engine = &mut *engine;
    volts(engine, 30, 3, 4.0).unwrap();
    assert_eq!(to(runs(engine, 30).unwrap()), None);
    volts(engine, 40, 3, 3.0).unwrap();
    assert_eq!(to(runs(engine, 40).unwrap()), Some(5.0 + 2.0 + 3.0));
}

#[test]
fn a_leg_stays_where_it_is_for_less_than_a_hair() {
    let made = |hair| {
        let code: &'static Code = Box::leak(Box::new(Code {
            hair,
            ..code(FOLLOWS, vec![LEVEL], false).clone()
        }));
        let (coded, mut engine) = new(code);
        volts(&mut *engine, 10, 0, 5.0).unwrap();
        volts(&mut *engine, 20, 1, 5.0).unwrap();
        assert_eq!(runs(&mut *engine, 20).unwrap().len(), 1);
        (coded, engine)
    };
    let moves = |engine: &mut dyn Engine, at: u64, to: f64| {
        volts(engine, at, 0, to).unwrap();
        !runs(engine, at).unwrap().is_empty()
    };
    let (_none, mut follows) = made(0.0);
    assert!(moves(&mut *follows, 30, 5.000_1));
    let (_hair, mut stays) = made(1e-3);
    let engine = &mut *stays;
    // It is from where it was told last that it counts, and not step by step.
    assert!(!moves(engine, 30, 5.000_4));
    assert!(!moves(engine, 40, 5.000_8));
    assert!(moves(engine, 50, 5.001_2));
    assert!(!moves(engine, 60, 5.000_4));
    // To be let go of is no hair.
    volts(engine, 70, 1, 0.0).unwrap();
    assert_eq!(runs(engine, 70).unwrap().len(), 1);
}

/// A part that shows at 4096 what is in `data`, from the start.
/// A master on the wires of a part: where it is in time, and whether the part
/// pulls SDA low.
struct Master<'a> {
    engine: &'a mut dyn Engine,
    at: u64,
    pulls: bool,
}

impl Master<'_> {
    const SDA: u16 = 1;
    const SCL: u16 = 3;

    /// Moves a wire, and sees what the part does in the microsecond after it.
    fn moves(&mut self, wire: u16, high: bool) {
        volts(self.engine, self.at, wire, if high { 5.0 } else { 0.0 }).unwrap();
        self.at += 1_000_000;
        loop {
            let out = runs(self.engine, self.at).unwrap();
            if out.is_empty() {
                break;
            }
            for output in out {
                if let Output::Drive { pin, drive } = output {
                    assert_eq!(pin, PinId(Self::SDA));
                    self.pulls = drive != Drive::HighZ;
                }
            }
        }
    }

    /// One clock: what the wire is while it is high.
    fn bit(&mut self, high: bool) -> bool {
        self.moves(Self::SDA, high);
        self.moves(Self::SCL, true);
        let is_high = high && !self.pulls;
        self.moves(Self::SCL, false);
        is_high
    }

    /// Calls an address to read from it. What it gives, if somebody answers.
    fn read(&mut self, address: u8) -> Option<u8> {
        for (wire, high) in [(Self::SDA, true), (Self::SCL, true), (Self::SDA, false)] {
            self.moves(wire, high);
        }
        self.moves(Self::SCL, false);
        for n in (0..8).rev() {
            self.bit((address << 1 | 1) >> n & 1 == 1);
        }
        let answers = !self.bit(true);
        let given = (0..8).fold(0, |byte, _| byte << 1 | u8::from(answers && self.bit(true)));
        self.bit(true);
        self.moves(Self::SDA, false);
        self.moves(Self::SCL, true);
        self.moves(Self::SDA, true);
        answers.then_some(given)
    }
}

/// On a bus, at 0x50. What it gives is how many calls it heard of.
fn on_bus(more: &str, hears: Vec<Ear>) -> &'static Code {
    let body = format!(
        "{more}
         (func (export \"called\") (param i64 i32)
           (i32.store (i32.const 5004) (i32.add (i32.const 1) (i32.load (i32.const 5004)))))
         (func (export \"take\") (param i64 i32) (result i32) (i32.const 1))
         (func (export \"give\") (param i64) (result i32) (i32.load (i32.const 5004)))
         (func (export \"wake\") (param i64) (i64.store (i32.const 1432) (i64.const -1)))"
    );
    code(&body, hears, false)
}

/// Lets two calls go by, and answers from the third on.
const BUSY: &str = "
    (func (export \"answers\") (param i64 i32) (result i32)
      (i32.store (i32.const 5000) (i32.add (i32.const 1) (i32.load (i32.const 5000))))
      (i32.gt_s (i32.load (i32.const 5000)) (i32.const 2)))";

#[test]
fn a_part_that_is_busy_does_not_answer_at_its_own_address() {
    let bus = Ear::I2c(OnBus {
        address: 0x50,
        adds: Vec::new(),
        sda: 1,
        scl: 3,
    });
    for (more, expected) in [
        (BUSY, [None, None, Some(1), Some(2)]),
        // One that says nothing of it answers always.
        ("", [1, 2, 3, 4].map(Some)),
    ] {
        let (_, mut engine) = new(on_bus(more, vec![bus.clone()]));
        volts(&mut *engine, 10, 0, 5.0).unwrap();
        let mut master = Master {
            engine: &mut *engine,
            at: 1_000,
            pulls: false,
        };
        // Who calls another is nothing to it, and it is not asked.
        assert_eq!(master.read(0x51), None);
        assert_eq!([(); 4].map(|()| master.read(0x50)), expected);
    }
    // One that is on no bus has nobody to answer.
    let refused = Coded::with("one", code(BUSY, Vec::new(), false), 4, &[], 0).unwrap_err();
    assert!(refused.contains("`answers`"), "{refused}");
}

fn shows(face: Face, data: &str) -> Result<Coded, String> {
    shows_so_many(face, None, data)
}

fn shows_so_many(face: Face, size: Option<[usize; 2]>, data: &str) -> Result<Coded, String> {
    let body = format!(
        "(data (i32.const 4096) \"{data}\")
         (func (export \"set\")
           (i32.store (i32.const 2952) (i32.const 4096))
           (i32.store (i32.const 2956) (i32.const 1)))
         (func (export \"pass\") (param i64 f64)
           (i32.store (i32.const 2956) (i32.const 2))
           (i32.store8 (i32.const 4103) (i32.const 0xc0)))"
    );
    let code: &'static Code = Box::leak(Box::new(Code {
        shows: Some(face),
        size,
        lights: 0,
        at_once: Vec::new(),
        ..code(&body, Vec::new(), true).clone()
    }));
    Coded::with("one", code, 4, &[], 0)
}

#[test]
fn a_glass_has_as_many_characters_and_dots_as_it_says() {
    // 3200 dots, the last of them dark, then the 80 characters and the light.
    let dots = format!("{}\\80", "\\00".repeat(399));
    let line = |letter: &str| letter.repeat(20);
    let text = ["a", "b", "c", "d"].map(line).concat();
    let four = Some([20, 4]);
    let glass = shows_so_many(Face::Characters, four, &format!("{dots}{text}\\01")).unwrap();
    let screen = glass.screen().unwrap();
    assert_eq!((screen.size(), screen.dots().len()), ([20, 4], 100));
    assert_eq!(screen.lines(), ["a", "b", "c", "d"].map(line));
    assert!(screen.is_lit() && screen.dot(99, 31) && !screen.dot(98, 31));
    assert!(!screen.dot(100, 31) && !screen.dot(99, 32));
    // The usual one is as it was: 40 words of dots, and two lines of 16.
    let usual = format!("{}{}\\01", "\\00".repeat(160), "e".repeat(32));
    let usual = shows(Face::Characters, &usual).unwrap();
    let screen = usual.screen().unwrap();
    assert_eq!(screen.dots().len(), 40);
    assert_eq!(screen.lines(), ["e".repeat(16), "e".repeat(16)]);

    // Of 128 by 32 and with every bit set, those below are on no glass.
    let all = format!("{}\\00\\01\\00\\00", "\\ff".repeat(1024));
    let thin = shows_so_many(Face::Dots, Some([128, 32]), &all).unwrap();
    let panel = thin.panel().unwrap();
    assert_eq!((panel.size(), panel.count()), ([128, 32], 4096));
    assert!(panel.dot(127, 31) && !panel.dot(127, 32));
    assert_eq!(panel.bounds(), Some([0, 0, 127, 31]));
    assert_eq!(panel.drawn().len(), 32);
    let small = shows_so_many(Face::Dots, Some([72, 40]), &all).unwrap();
    assert_eq!(small.panel().unwrap().count(), 72 * 40);
    let full = shows(Face::Dots, &all).unwrap();
    assert_eq!(full.panel().unwrap().count(), 8192);
}

#[test]
fn the_steps_of_a_motor_and_the_time_of_a_clock_are_shown() {
    let pass = |coded: &mut Coded| coded.pass(Span::from_ms(1), 0.0, &mut Vec::new()).unwrap();
    // 2.0 is 0x4000000000000000, and with the sign, -2.0.
    let two = "\\00\\00\\00\\00\\00\\00\\00\\40";
    let mut motor = shows(Face::Steps, &format!("{two}\\01")).unwrap();
    let steps = motor.steps().unwrap();
    assert_eq!(
        (steps.lost.to_bits(), steps.is_clashing),
        (2_f64.to_bits(), true)
    );
    assert!(motor.clock().is_none() && motor.asked().is_none());
    pass(&mut motor);
    assert_eq!(motor.steps().unwrap().lost.to_bits(), (-2_f64).to_bits());
    let none = "\\00\\00\\00\\00\\00\\00\\f8\\7f";
    assert!(shows(Face::Steps, none).is_err());

    let counts = format!("{two}\\03\\00\\00\\00\\02\\00\\00\\00\\01");
    let mut clock = shows(Face::Hours, &counts).unwrap();
    // Whoever holds it goes on seeing it.
    let hours = clock.clock().unwrap().clone();
    assert_eq!(hours.shown(), Some(2.0));
    let asked = clock.asked().unwrap();
    let counts = [asked.answered(), asked.too_short(), asked.too_soon()];
    assert_eq!(counts, [3, 2, 1]);
    assert!(clock.steps().is_none());
    let mut then = Vec::new();
    clock.save(&mut then);
    pass(&mut clock);
    // Below zero it stands still.
    assert_eq!(hours.shown(), None);
    clock.restore(&mut &then[..]).unwrap();
    assert_eq!(hours.shown(), Some(2.0));
    assert_eq!(
        shows(Face::Hours, none).unwrap().clock().unwrap().shown(),
        None
    );
}

/// The wires of a bus, on legs 4 and 5, moved a step at a time, and who answers.
struct Wires {
    engine: Box<dyn Engine>,
    at: u64,
}

impl Wires {
    const SDA: u16 = 3;
    const SCL: u16 = 4;

    /// Takes a leg somewhere, and tells what the part does to SDA by then.
    fn to(&mut self, leg: u16, to: f64) -> Vec<Output> {
        self.at += 5_000_000;
        volts(&mut *self.engine, self.at, leg, to).unwrap();
        runs(&mut *self.engine, self.at + 1_000_000).unwrap()
    }

    fn start(&mut self) {
        self.to(Self::SDA, 0.0);
        self.to(Self::SCL, 0.0);
    }

    /// Sends an address and lets go: whether anybody was there.
    fn sends(&mut self, address: u8) -> bool {
        let mut said = Vec::new();
        for bit in (0..8).rev() {
            let is_high = (address << 1) >> bit & 1 == 1;
            self.to(Self::SDA, if is_high { 5.0 } else { 0.0 });
            self.to(Self::SCL, 5.0);
            said = self.to(Self::SCL, 0.0);
        }
        let low = |one: &Output| {
            matches!(
                one,
                Output::Drive {
                    pin: PinId(Self::SDA),
                    drive: Drive::Source { .. }
                }
            )
        };
        let is_there = said.iter().any(low);
        // The clock of the answer, and a STOP.
        for (leg, to) in [(4, 5.0), (4, 0.0), (3, 0.0), (4, 5.0), (3, 5.0)] {
            self.to(leg, to);
        }
        is_there
    }

    fn calls(&mut self, address: u8) -> bool {
        self.start();
        self.sends(address)
    }
}

#[test]
fn its_address_is_what_its_legs_make_it_as_the_bus_starts() {
    let bus = OnBus {
        address: 0x68,
        adds: vec![(1, 1), (5, 2)],
        sda: 3,
        scl: 4,
    };
    let takes = "
        (func (export \"take\") (param i64 i32) (result i32) (i32.const 1))
        (func (export \"give\") (param i64) (result i32) (i32.const 0))";
    let code = code(takes, vec![Ear::I2c(bus)], false);
    let coded = Coded::with("one", code, 6, &[], 0).unwrap();
    let engine = coded.engine().unwrap();
    let mut wires = Wires { engine, at: 0 };
    for (leg, to) in [(0, 5.0), (3, 5.0), (4, 5.0)] {
        wires.to(leg, to);
    }
    let answers = |wires: &mut Wires| {
        let all = 0x60..0x70;
        all.filter(|at| wires.calls(*at)).collect::<Vec<u8>>()
    };
    // What nothing holds is at 0 V here, and that is low.
    assert_eq!(answers(&mut wires), [0x68]);
    wires.to(1, 5.0);
    assert_eq!(answers(&mut wires), [0x69]);
    wires.to(5, 3.3);
    assert_eq!(answers(&mut wires), [0x6b]);
    // Half the supply is not more than half.
    wires.to(5, 2.5);
    assert_eq!(answers(&mut wires), [0x69]);

    // One that moves after the START counts from the next, and so it does for
    // whoever goes back to that moment.
    wires.start();
    wires.to(1, 0.0);
    let (mut state, at) = (Vec::new(), wires.at);
    wires.engine.snapshot(&mut state).unwrap();
    assert!(wires.sends(0x69));
    assert_eq!(answers(&mut wires), [0x68]);
    wires.engine.rewind(&mut &state[..]).unwrap();
    wires.at = at;
    assert!(wires.sends(0x69));
    assert!(!wires.calls(0x69));
}

use protobench_contracts::{Drive, Engine, Ohm, Output, Stop, Time, Volt};

use super::*;
use crate::{Decoder, Edge, Fault, Level, Line, Names, Player, rows};

/// What each line of a wave is at, up to an instant, when nothing else is on
/// it.
fn played(wave: &Wave, until: u64) -> Vec<Line> {
    wave.check().unwrap();
    let mut player = Player::new(wave, 5.0, 50.0, true);
    let mut edges: Vec<Vec<Edge>> = vec![Vec::new(); wave.outputs().len()];
    let mut out = Vec::new();
    while player.advance(Time::from_ps(until), &mut out).unwrap() == Stop::Output {
        for output in out.drain(..) {
            let Output::Drive { pin, drive } = output else {
                continue;
            };
            let to = match drive {
                Drive::HighZ => Level::Open,
                Drive::Source { voltage, .. } => Level::of(voltage.0 > 2.5),
            };
            let at = player.now().as_ps();
            edges[usize::from(pin.0)].push(Edge { at, to });
        }
    }
    let line = |edges| Line::new(0, until, Level::Open, edges);
    edges.into_iter().map(line).collect()
}

const MS: u64 = 1_000_000_000;

#[test]
fn a_square_wave_has_its_frequency_and_its_duty() {
    let wave = Wave::Square {
        hertz: 1_000.0,
        duty: 0.3,
    };
    let line = &played(&wave, 20 * MS)[0];
    let measure = line.measure(MS, 11 * MS);
    assert_eq!(measure.hertz(), Some(1_000.0));
    assert_eq!(measure.duty(), Some(0.3));
    // One that is always high never changes, and does not go around for it.
    let still = Wave::Square {
        hertz: 1_000.0,
        duty: 1.0,
    };
    assert_eq!(played(&still, 20 * MS)[0].edges().len(), 1);
    assert_eq!(still.plan(5.0, 50.0).every, None);
}

#[test]
fn a_period_that_does_not_divide_does_not_drift() {
    let wave = Wave::Pulses {
        count: 3_000,
        high: 1.0 / 7e6,
        low: 2.0 / 7e6,
        every: None,
    };
    let line = &played(&wave, 10 * MS)[0];
    let last = line.edges().last().unwrap();
    // The last goes low two sevenths before the end.
    let end = (3_000.0_f64 * 3.0 - 2.0) / 7e6 * 1e12;
    #[allow(clippy::cast_precision_loss)]
    let at = last.at as f64;
    assert!((at - end).abs() <= 1.0, "{at} {end}");
    assert_eq!(line.edges().len(), 6_000);
}

#[test]
fn a_train_of_pulses_comes_again_when_it_is_told_to() {
    let train = |every| Wave::Pulses {
        count: 3,
        high: 1e-6,
        low: 2e-6,
        every,
    };
    let rises = |wave: &Wave| {
        let line = &played(wave, MS)[0];
        let up = line.edges().iter().filter(|edge| edge.to == Level::High);
        up.map(|edge| edge.at / 1_000_000).collect::<Vec<_>>()
    };
    assert_eq!(rises(&train(None)), [0, 3, 6]);
    assert_eq!(rises(&train(Some(4e-4)))[..5], [0, 3, 6, 400, 403]);
    // As soon as it is over is soon enough, and before that is not.
    assert_eq!(rises(&train(Some(9e-6)))[..5], [0, 3, 6, 9, 12]);
    let said = train(Some(5e-6)).check().unwrap_err();
    assert!(said.contains("`every`"), "{said}");
}

#[test]
fn a_sine_and_a_ramp_go_where_they_say() {
    let volts = |wave: &Wave| -> Vec<f64> {
        let steps = wave.plan(5.0, 50.0).steps;
        let volts = steps.iter().map(|step| match step.drive {
            Drive::Source { voltage, .. } => voltage.0,
            Drive::HighZ => f64::NAN,
        });
        volts.collect()
    };
    let sine = volts(&Wave::Sine {
        hertz: 100.0,
        low: 1.0,
        high: 4.0,
    });
    #[allow(clippy::cast_precision_loss)]
    let mean = sine.iter().sum::<f64>() / sine.len() as f64;
    let most = sine.iter().copied().fold(0.0, f64::max);
    let least = sine.iter().copied().fold(5.0, f64::min);
    assert!((mean - 2.5).abs() < 1e-9, "{mean}");
    assert!((most - 4.0).abs() < 1e-3 && (least - 1.0).abs() < 1e-3);
    let ramp = volts(&Wave::Ramp {
        start: 5.0,
        end: 0.0,
        seconds: 0.01,
    });
    assert_eq!((ramp[0], ramp[ramp.len() - 1]), (5.0, 0.0));
    assert!(ramp.array_windows().all(|[a, b]| a > b));
}

#[test]
fn a_message_reads_back_as_it_was_written() {
    let wave = Wave::Serial {
        text: "Olá!\n".to_owned(),
        baud: 19_200.0,
        every: Some(0.01),
    };
    let lines = played(&wave, 19 * MS);
    let decoder = Decoder::uart(0, None);
    assert_eq!(decoder.baud(&lines), Some(19_200.0));
    let items = decoder.read(&lines, 0).items;
    let rows = rows(&items, &Names::new());
    let texts: Vec<&str> = rows.iter().map(|row| row.text.as_str()).collect();
    assert_eq!(texts, ["\"Olá!\\n\"", "\"Olá!\\n\""]);
}

#[test]
fn a_master_on_i2c_writes_and_then_reads() {
    let wave = Wave::I2c {
        address: 0x68,
        write: vec![0x3B],
        read: 2,
        hertz: 100_000.0,
        every: None,
    };
    let lines = played(&wave, 2 * MS);
    let read = Decoder::I2c { sda: 0, scl: 1 }.read(&lines, 0);
    let rows = rows(&read.items, &Names::new());
    // Nobody is there: the bus is left high where who is would answer.
    let expected = "S 0x68 W NAK 3B NAK Sr 0x68 R NAK FF FF NAK P";
    assert_eq!(rows[0].text, expected);
    // The clock is up for half of each bit.
    let clock = lines[1].edges();
    let highs = clock.array_windows().filter(|[a, _]| a.to == Level::High);
    let highs: Vec<u64> = highs.map(|[a, b]| b.at - a.at).collect();
    assert_eq!(highs[5], 5_000_000);
}

#[test]
fn spi_is_sent_as_each_mode_reads_it() {
    for mode in 0..4 {
        for lowest_first in [false, true] {
            let wave = Wave::Spi {
                bytes: vec![0xA5, 0x0F, 0x80],
                hertz: 1e6,
                mode,
                lowest_first,
                every: None,
            };
            let decoder = Decoder::Spi {
                clock: 0,
                data: [Some(1), None],
                select: Some(2),
                mode,
                lowest_first,
            };
            let items = decoder.read(&played(&wave, MS), 0).items;
            assert!(items.iter().all(|item| item.fault.is_none()));
            let text = &rows(&items, &Names::new())[0].text;
            assert_eq!(text, "A5 0F 80", "mode {mode}, {lowest_first}");
        }
    }
}

#[test]
fn a_table_does_what_is_written_in_it() {
    let table = |steps: &[(f64, Option<f64>)]| Wave::Table {
        steps: steps.to_vec(),
        every: None,
    };
    let wave = table(&[(0.0, Some(5.0)), (0.001, None), (0.002, Some(0.0))]);
    let edges = played(&wave, 3 * MS)[0].edges().to_vec();
    let to = [(0, Level::High), (MS, Level::Open), (2 * MS, Level::Low)];
    assert_eq!(edges, to.map(|(at, to)| Edge { at, to }));
    for wrong in [
        &[][..],
        &[(0.0, Some(9.0))],
        &[(0.002, None), (0.001, None)],
        &[(f64::NAN, None)],
    ] {
        assert!(table(wrong).check().is_err(), "{wrong:?}");
    }
}

#[test]
fn what_no_generator_can_do_is_refused_and_does_nothing() {
    let serial = |text: &str, baud| Wave::Serial {
        text: text.to_owned(),
        baud,
        every: None,
    };
    let square = |hertz, duty| Wave::Square { hertz, duty };
    for wave in [
        square(0.0, 0.5),
        square(f64::NAN, 0.5),
        square(f64::INFINITY, 0.5),
        square(50.0, 1.5),
        serial("", 9_600.0),
        serial("hi", 0.0),
        serial(&"a".repeat(2_000), 9_600.0),
    ] {
        assert!(wave.check().is_err(), "{wave:?}");
        let mut player = Player::new(&wave, 5.0, 50.0, true);
        let stop = player.advance(Time::from_ps(MS), &mut Vec::new());
        assert_eq!(stop, Ok(Stop::Deadline));
    }
    // Nor with no resistance at all.
    assert_eq!(square(50.0, 0.5).plan(5.0, 0.0), Plan::default());
}

#[test]
fn it_is_turned_off_and_on_at_the_instant_it_is_told_to() {
    let wave = Wave::Square {
        hertz: 1_000.0,
        duty: 0.5,
    };
    let mut player = Player::new(&wave, 5.0, 50.0, true);
    let mut out = Vec::new();
    let mut next = |player: &mut Player, until: u64| {
        out.clear();
        let stop = player.advance(Time::from_ps(until), &mut out).unwrap();
        let first = out.first().map(|output| match output {
            Output::Drive { drive, .. } => *drive,
            other => panic!("{other:?}"),
        });
        assert_eq!(stop == Stop::Output, first.is_some());
        (player.now().as_ps(), first)
    };
    let volts = |volts| Drive::Source {
        voltage: Volt(volts),
        resistance: Ohm(50.0),
    };
    assert_eq!(next(&mut player, MS), (0, Some(volts(5.0))));
    assert_eq!(next(&mut player, MS / 4), (MS / 4, None));
    // Long before the wave itself has anything to do.
    let now = Time::from_ps(MS / 3);
    player.set(&wave, 5.0, 50.0, false, now);
    assert_eq!(next(&mut player, MS), (MS / 3, Some(Drive::HighZ)));
    assert_eq!(next(&mut player, 9 * MS), (9 * MS, None));
    assert!(!player.is_on());
    player.set(&wave, 3.0, 50.0, true, Time::from_ps(9 * MS));
    assert_eq!(next(&mut player, 20 * MS), (9 * MS, Some(volts(3.0))));
    let half = 9 * MS + MS / 2;
    assert_eq!(next(&mut player, 20 * MS), (half, Some(volts(0.0))));
}

#[test]
fn a_wave_is_the_same_on_file() {
    let text = r#"{"wave":"i2c","address":39,"write":[8],"hertz":100000.0}"#;
    let wave: Wave = serde_json::from_str(text).unwrap();
    assert_eq!(serde_json::to_string(&wave).unwrap(), text);
    let text = r#"{"wave":"table","steps":[[0.0,5.0],[0.5,null]],"every":1.0}"#;
    let wave: Wave = serde_json::from_str(text).unwrap();
    assert_eq!(serde_json::to_string(&wave).unwrap(), text);
}

#[test]
fn a_line_left_alone_has_no_faults_of_its_own() {
    // What a generator lets go of is not a line held low.
    let wave = Wave::Table {
        steps: vec![(0.0, Some(5.0)), (0.001, None)],
        every: None,
    };
    let lines = played(&wave, 30 * MS);
    let items = Decoder::uart(0, Some(9_600.0)).read(&lines, 0).items;
    let is_break = |fault: &Fault| *fault == Fault::Break;
    assert!(!items.iter().filter_map(|i| i.fault.as_ref()).any(is_break));
}

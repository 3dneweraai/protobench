//! The logic analyzer, on lines that real firmware moves.

use protobench_contracts::{Span, Time};
use protobench_engine_avr::parse_hex;
use protobench_instruments::{Capture, Level, Limit, Line, Look, Trigger, Way, csv, vcd};
use protobench_project::{Built, Project, Recording, Terminal, build};

mod recorded;
use recorded::record_by;

/// The shift register of the chaser: its clock, its data and its latch.
const LINES: [Terminal; 3] = [
    Terminal::Digital(13),
    Terminal::Digital(11),
    Terminal::Digital(10),
];

fn chaser() -> Built {
    let project = Project::read(include_str!("../../../examples/chaser/chaser.json")).unwrap();
    let hex = parse_hex(include_str!("../../../examples/chaser/chaser.hex")).unwrap();
    build(&project, &hex).unwrap()
}

/// Records some points for a time, a slice of it at once.
fn record(built: &mut Built, points: &[Terminal], span: Span, slice: Span) -> Capture {
    record_by(built, points, span, slice, |_| {})
}

#[test]
fn every_edge_of_a_bus_is_recorded_at_its_cycle() {
    let capture = record(
        &mut chaser(),
        &LINES,
        Span::from_ms(100),
        Span::from_ms(100),
    );
    let [clock, _, latch] = capture.lines() else {
        panic!("three lines")
    };
    // Two bytes, the one of the start and the one after 80 ms.
    let rises = |line: &Line| {
        let edges = line.edges().iter();
        edges.filter(|edge| edge.to == Level::High).count()
    };
    assert_eq!((rises(clock), rises(latch)), (16, 2));
    let cycle = 62_500;
    for line in capture.lines() {
        assert!(
            line.edges()
                .iter()
                .all(|edge| edge.at.is_multiple_of(cycle))
        );
    }
    // The clock of the bus is a quarter of that of the chip.
    let first = clock.edges().iter().find(|edge| edge.to == Level::High);
    let first = first.unwrap().at;
    let byte = clock.measure(first, first + 28 * cycle);
    assert_eq!((byte.rises, byte.hertz()), (7, Some(4e6)));
    assert_eq!(byte.duty(), Some(0.5));
    // It is the same in one go and a little at a time.
    let cut = record(&mut chaser(), &LINES, Span::from_ms(100), Span::from_us(3));
    assert_eq!(cut.lines(), capture.lines());
}

#[test]
fn a_trigger_finds_the_moment_in_what_the_program_does() {
    let capture = record(&mut chaser(), &LINES, Span::from_ms(100), Span::from_ms(1));
    let lines = capture.lines();
    let find = |trigger: Trigger, from| trigger.look(lines, from);
    // The register shows a byte when its latch goes up.
    let up = Trigger::Edge {
        line: 2,
        way: Way::Up,
    };
    let Look::Found(shown) = find(up.clone(), 0) else {
        panic!("it never shows anything")
    };
    let clocked = lines[0].between(0, shown);
    let ticks = clocked.iter().filter(|edge| edge.to == Level::High);
    assert_eq!(ticks.count(), 8);
    // The next is a step of the light later: 80 ms.
    let Look::Found(next) = find(up, shown + 1) else {
        panic!("the light does not move")
    };
    let step = Time::from_ps(next) - Time::from_ps(shown);
    assert!((step.as_secs_f64() - 0.08).abs() < 1e-4, "{step:?}");
    // The clock up while the data is: the first 1 that is sent, which is the
    // last bit of 1.
    let one = Trigger::Pattern(vec![(0, Level::High), (1, Level::High)]);
    let one = find(one, 0).found().unwrap();
    let before = lines[0].between(0, one).iter();
    assert_eq!(before.filter(|edge| edge.to == Level::High).count(), 8);
    // The clock rests for long between two bytes, and only there.
    let rest = Trigger::Pulse {
        line: 0,
        level: Level::Low,
        limit: Limit::Wider(1_000_000_000),
    };
    let rest = find(rest, 0).found().unwrap();
    assert!(rest > shown && rest < next);
}

#[test]
fn what_was_recorded_is_written_to_files() {
    let capture = record(
        &mut chaser(),
        &LINES,
        Span::from_ms(100),
        Span::from_ms(100),
    );
    let changes = |n: usize| capture.lines()[n].edges().len();
    let file = vcd(&capture, 0, u64::MAX);
    // One line for each change, by the letter of its line, after what each
    // was at to begin with.
    for (n, id) in ['!', '"', '#'].into_iter().enumerate() {
        let of = |line: &&str| line.len() == 2 && line.ends_with(id);
        let count = file.lines().filter(of).count();
        assert_eq!(count, changes(n) + 1, "{}", capture.names()[n]);
    }
    assert!(file.contains("$timescale 100 ps $end"), "{}", &file[..300]);
    let table = csv(&capture, 0, u64::MAX);
    assert_eq!(table.lines().next(), Some("time_s,D13,D11,D10"));
    assert!(
        table
            .lines()
            .skip(1)
            .all(|line| line.split(',').count() == 4)
    );
}

#[test]
fn a_recording_begins_when_it_is_asked_for_and_not_where_nothing_is() {
    let mut built = chaser();
    let nowhere = Terminal::parse("j1").unwrap();
    let points = [("D13".to_owned(), LINES[0]), ("j1".to_owned(), nowhere)];
    assert_eq!(Recording::new(&mut built, &points).err(), Some(nowhere));

    let begins = Time::ZERO + Span::from_ms(50);
    built.run_until(begins).unwrap();
    let mut recording = Recording::new(&mut built, &points[..1]).unwrap();
    assert_eq!(recording.capture().names(), ["D13"]);
    built.run_until(begins + Span::from_ms(50)).unwrap();
    recording.collect(&mut built);
    // The byte of the start went by before, and the next comes at 80 ms.
    let capture = recording.stop(&mut built);
    assert_eq!(capture.range(), (50_000_000_000, 100_000_000_000));
    let edges = capture.lines()[0].edges().iter();
    assert_eq!(edges.filter(|edge| edge.to == Level::High).count(), 8);
}

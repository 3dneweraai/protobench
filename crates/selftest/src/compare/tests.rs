use std::time::Duration;

use protobench_engine_avr::parse_hex;
use protobench_project::{Board, Kind, Project, Terminal};

use super::*;

fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

fn ms(ms: u64) -> Duration {
    Duration::from_millis(ms)
}

fn blink() -> (Project, Vec<u16>) {
    let project = Project::read(include_str!("../../../../examples/blink/blink.json"));
    let program = parse_hex(include_str!("../../../../examples/blink/blink.hex"));
    (project.unwrap(), program.unwrap())
}

fn weather() -> (Project, Vec<u16>) {
    let project = Project::read(include_str!("../../../../examples/weather/weather.json"));
    let program = parse_hex(include_str!("../../../../examples/weather/weather.hex"));
    (project.unwrap(), program.unwrap())
}

/// The levels a board tells of in three seconds.
fn heard(project: &Project, program: &[u16]) -> Levels {
    let mut twin = Twin::new(project, program).unwrap();
    let mut levels = Levels::default();
    levels.hear(&twin.go(Duration::from_secs(3)).unwrap());
    levels
}

/// What a board says in a while, as it comes over a cable: in handfuls.
fn said(project: &Project, program: &[u16], time: Duration) -> Lines {
    let mut twin = Twin::new(project, program).unwrap();
    let mut lines = Lines::default();
    while twin.clock() < time {
        let bytes = twin.go(ms(16)).unwrap();
        lines.hear(twin.clock(), &bytes);
    }
    lines
}

/// The bytes of a shadow on a board whose pins are at `pins` in each frame.
fn told(frames: u32, pins: impl Fn(u32) -> u32) -> Vec<u8> {
    let frame = |n: u32| {
        let pins = pins(n);
        let bit = |pin: u32, to: u32| (pins >> pin & 1) << to;
        let first = 0x80 | (n % 8) << 4 | pins >> 4 & 0x0f;
        let second = bit(2, 5) | bit(3, 6) | pins >> 14 & 0x1f;
        let third = pins >> 8 & 0x3f | bit(19, 6);
        [first, second, third].map(|byte| u8::try_from(byte).unwrap())
    };
    (0..frames).flat_map(frame).collect()
}

fn levels(frames: u32, pins: impl Fn(u32) -> u32) -> Levels {
    let mut levels = Levels::default();
    levels.hear(&told(frames, pins));
    levels
}

/// Pin 8, up and down every so many frames.
fn square(every: u32) -> impl Fn(u32) -> u32 {
    move |frame| (frame / every % 2) << 8
}

const D8: Used = Used {
    number: 8,
    is_driven: true,
};

fn likely(real: &Levels, simulated: &Levels) -> Likely {
    by_levels(&pins(real, simulated, &[D8]))
}

#[test]
fn a_program_is_told_of_and_does_what_it_did() {
    let (project, program) = blink();
    let shadow = shadow(&project, &program).unwrap();
    let numbers: Vec<(u8, bool)> = shadow
        .used
        .iter()
        .map(|used| (used.number, used.is_driven))
        .collect();
    assert_eq!(numbers, [(2, false), (8, true), (13, true)]);
    let levels = heard(&project, &shadow.program);
    // No frame is lost: they are as long as the time that went by.
    let short = Duration::from_secs(3).saturating_sub(levels.time());
    assert!(short < ms(5), "{:?}", levels.time());
    // A button nobody presses, and the light of the board that is off.
    assert_eq!(levels.of(2).last().map(|edge| edge.1), Some(true));
    assert_eq!(levels.of(13), [(Duration::ZERO, false)]);
    // On for a quarter of a second, off for another. What goes along with the
    // program takes a little of its time.
    let edges = levels.of(8);
    let turns: Vec<Duration> = edges[1..]
        .array_windows()
        .map(|[from, to]| to.0.saturating_sub(from.0))
        .collect();
    assert!(turns.len() >= 9, "{edges:?}");
    for turn in turns {
        assert!((ms(250)..ms(262)).contains(&turn), "{edges:?}");
    }
}

#[test]
fn two_boards_that_are_the_same_do_not_part() {
    let (project, program) = blink();
    let shadow = shadow(&project, &program).unwrap();
    let one = heard(&project, &shadow.program);
    let pins = pins(&one, &one, &shadow.used);
    assert_eq!(pins.len(), 3);
    assert_eq!(by_levels(&pins), Likely::Same);
}

#[test]
fn a_pin_that_touches_ground_is_told() {
    let (project, program) = blink();
    let shadow = shadow(&project, &program).unwrap();
    let mut there = project.clone();
    there.add_wire(at("D8"), at("GND2"));
    let real = heard(&there, &shadow.program);
    let pins = pins(&real, &heard(&project, &shadow.program), &shadow.used);
    let stuck = Likely::Stuck {
        pin: at("D8"),
        high: false,
    };
    assert_eq!(by_levels(&pins), stuck);
}

#[test]
fn a_button_that_is_held_down_is_told_before_what_comes_of_it() {
    let (project, program) = blink();
    let shadow = shadow(&project, &program).unwrap();
    let mut there = project.clone();
    there.add_wire(at("D2"), at("GND2"));
    let real = heard(&there, &shadow.program);
    let pins = pins(&real, &heard(&project, &shadow.program), &shadow.used);
    // The light stays on too.
    assert!(
        pins.iter()
            .filter(|pin| pin.parting != Parting::Same)
            .count()
            > 1
    );
    assert_eq!(by_levels(&pins), Likely::Input { pin: at("D2") });
}

#[test]
fn a_program_that_cannot_be_told_of_says_why() {
    let (project, program) = weather();
    assert_eq!(shadow(&project, &program), Err(NoShadow::Serial));

    let (project, program) = blink();
    let mut full = program.clone();
    full.resize(16_100, 0xffff);
    assert_eq!(shadow(&project, &full), Err(NoShadow::Full));
    // One that stays where it is, with no vectors.
    assert_eq!(shadow(&project, &[0xcfff]), Err(NoShadow::Odd));
    let mut project = project;
    project.add_wire(at("D1"), at("a28"));
    project.add_part(Kind::ours("button"), vec![at("b28"), at("b30")]);
    assert_eq!(shadow(&project, &program), Err(NoShadow::Cable));

    // On a Mega what a program says is compared, and its pins are not.
    let mega = Project::empty("one", "one.hex").on(Board::named("mega").unwrap());
    assert_eq!(shadow(&mega, &[0xcfff]), Err(NoShadow::Chip));
    // `ldi r16, 8`, `sts UCSR0B, r16` and a loop.
    let speaks = [0xe008, 0x9300, 0x00c1, 0xcfff];
    assert_eq!(shadow(&mega, &speaks), Err(NoShadow::Serial));
}

#[test]
fn frames_are_found_after_what_is_none_and_when_some_are_lost() {
    let pins = |frame: u32| (frame % 2) << 2 | (frame / 3 % 2) << 13 | (frame / 5 % 2) << 19;
    let whole = levels(40, pins);
    assert_eq!(whole.time(), Duration::from_micros(768 * 40));
    assert_eq!(whole.of(2).len(), 40);
    let edge = |frame: u32| Duration::from_micros(768) * frame;
    assert_eq!(
        whole.of(13)[..3],
        [(edge(0), false), (edge(3), true), (edge(6), false)]
    );
    assert_eq!(whole.of(19)[..2], [(edge(0), false), (edge(5), true)]);

    // Something of the bootloader first, and two frames and a half gone.
    let mut bytes = b"\x14\x10".to_vec();
    let told = told(40, pins);
    bytes.extend(&told[..30]);
    bytes.extend(&told[37..]);
    let mut some = Levels::default();
    some.hear(&bytes);
    assert_eq!(some.time(), whole.time());
    assert_eq!(some.of(19)[..2], whole.of(19)[..2]);
}

#[test]
fn how_two_pins_part_is_told_by_its_kind() {
    let simulated = levels(4_000, square(300));
    let apart = |real: &Levels| real.against(&simulated, 8).unwrap();
    // Within what two resonators are off by, and a frame late.
    let near = levels(4_000, |frame| square(301)((frame + 1).min(4_000)));
    assert_eq!(apart(&near), Parting::Same);

    let Parting::Timing { by } = apart(&levels(4_000, square(330))) else {
        panic!("{:?}", apart(&levels(4_000, square(330))));
    };
    assert!((by - 0.1).abs() < 0.01, "{by}");
    assert!(matches!(
        likely(&levels(4_000, square(330)), &simulated),
        Likely::Timing { .. }
    ));

    let still = levels(4_000, |_| 1 << 8);
    assert_eq!(apart(&still), Parting::Still { high: true });
    assert_eq!(still.against(&still, 8), Some(Parting::Same));
    let low = levels(4_000, |_| 0);
    assert_eq!(low.against(&still, 8), Some(Parting::Level { high: false }));
    assert_eq!(simulated.against(&low, 8), Some(Parting::Restless));

    // The same until frame 1500, and then no more.
    let ends = levels(4_000, |frame| square(300)(frame.min(1_499)));
    let Parting::Unlike { at } = apart(&ends) else {
        panic!("{:?}", apart(&ends));
    };
    assert_eq!(at, ms(1_152));

    // Too fast to follow: by how much of the time it is high.
    let share = |of: u32| levels(4_000, move |frame| u32::from(frame * 7 % 10 < of) << 8);
    assert_eq!(share(3).against(&share(3), 8), Some(Parting::Same));
    let Some(Parting::Share { by }) = share(6).against(&share(3), 8) else {
        panic!("{:?}", share(6).against(&share(3), 8));
    };
    assert!((by - 0.3).abs() < 0.01, "{by}");

    // Nothing was heard of one of them.
    assert_eq!(Levels::default().against(&simulated, 8), None);
    assert_eq!(likely(&Levels::default(), &simulated), Likely::Early);
}

/// Lines that come a tenth of a second apart, or a little slower.
fn lines(slower: f64, text: impl Fn(u32) -> String) -> Lines {
    let mut lines = Lines::default();
    for n in 0..20 {
        let at = Duration::from_secs_f64(f64::from(n) * 0.1 * slower);
        lines.hear(at, format!("{}\r\n", text(n)).as_bytes());
    }
    lines
}

fn by_lines(real: &Lines, simulated: &Lines) -> Likely {
    by_text(real, simulated, &pairs(real.all(), simulated.all()))
}

fn wave(n: u32) -> f64 {
    f64::from(n * 37 % 200) + 300.0
}

#[test]
fn what_makes_the_text_part_is_told_by_its_kind() {
    let simulated = lines(1.0, |n| format!("A0: {} of 1023", wave(n)));
    let real =
        |change: fn(f64) -> f64| lines(1.0, move |n| format!("A0: {} of 1023", change(wave(n))));
    assert_eq!(by_lines(&simulated, &simulated), Likely::Same);
    // Two counts are nothing.
    assert_eq!(by_lines(&real(|v| v + 2.0), &simulated), Likely::Same);
    assert_eq!(
        by_lines(&real(|v| v + 25.0), &simulated),
        Likely::Offset { by: 25.0 }
    );
    let Likely::Scale { by } = by_lines(&real(|v| (v * 1.2).round()), &simulated) else {
        panic!("{:?}", by_lines(&real(|v| (v * 1.2).round()), &simulated));
    };
    assert!((by - 0.2).abs() < 0.01, "{by}");
    assert_eq!(by_lines(&real(|v| 800.0 - v), &simulated), Likely::Measured);

    let slow = lines(1.1, |n| format!("A0: {} of 1023", wave(n)));
    let Likely::Timing { by } = by_lines(&slow, &simulated) else {
        panic!("{:?}", by_lines(&slow, &simulated));
    };
    assert!((by - 0.1).abs() < 0.001, "{by}");

    let other = lines(1.0, |n| {
        if n < 7 {
            format!("A0: {} of 1023", wave(n))
        } else {
            "no sensor".to_owned()
        }
    });
    assert_eq!(by_lines(&other, &simulated), Likely::Unlike { at: ms(700) });

    assert_eq!(by_lines(&Lines::default(), &simulated), Likely::Quiet);
    assert_eq!(
        by_lines(&Lines::default(), &Lines::default()),
        Likely::Early
    );
    let mut odd = Lines::default();
    odd.hear(ms(0), &[0xf8, 0x80, 0x00, 0x78, 0xfe, b'\n']);
    assert_eq!(by_lines(&odd, &simulated), Likely::Garbled);
}

#[test]
fn a_line_only_one_board_said_does_not_part_the_rest() {
    let line = |text: &str| Line {
        at: Duration::ZERO,
        text: text.to_owned(),
    };
    let simulated = ["one", "two", "three", "four"].map(line);
    let real = ["one", "ready", "two", "four", "five"].map(line);
    let pairs = pairs(&real, &simulated);
    let sides: Vec<_> = pairs
        .iter()
        .map(|pair| (pair.real, pair.simulated))
        .collect();
    assert_eq!(
        sides,
        [
            (Some(0), Some(0)),
            (Some(1), None),
            (Some(2), Some(1)),
            (None, Some(2)),
            (Some(3), Some(3)),
        ]
    );
    assert_eq!(first_apart(&pairs), Some(1));
}

#[test]
fn a_number_is_told_from_a_name() {
    let line = |text: &str| Line {
        at: Duration::ZERO,
        text: text.to_owned(),
    };
    let like = |real: &str, simulated: &str| pairs(&[line(real)], &[line(simulated)])[0].like;
    assert_eq!(like("A0 512", "A1 512"), Like::Unlike);
    assert_eq!(like("A0 512", "A0 700"), Like::Numbers);
    assert_eq!(like("t=-3.25 °C", "t=-3.24 °C"), Like::Same);
    assert_eq!(like("t=-3.25 °C", "t=3.25 °C"), Like::Numbers);
    assert_eq!(like("1,2,3", "1,2"), Like::Unlike);
    assert_eq!(like("", "x"), Like::Unlike);
    assert_eq!(like("-", "5."), Like::Unlike);
}

#[test]
fn a_sensor_in_other_air_makes_other_numbers() {
    let (project, program) = weather();
    let time = Duration::from_secs(9);
    let simulated = said(&project, &program, time);
    assert!(simulated.all().len() > 2, "{:?}", simulated.all());
    assert_eq!(
        by_lines(&said(&project, &program, time), &simulated),
        Likely::Same
    );
    let mut there = project.clone();
    for part in &mut there.parts {
        if part.kind.is("dht11") {
            part.kind = part.kind.with("celsius", 27.0).with("humidity", 60.0);
        }
    }
    let real = said(&there, &program, time);
    assert_eq!(by_lines(&real, &simulated), Likely::Measured);
}

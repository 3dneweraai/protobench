//! Every decoder, on firmware that speaks its protocol in the emulator.

use protobench_contracts::Span;
use protobench_engine_avr::parse_hex;
use protobench_instruments::{
    Capture, Decoded, Decoder, Fault, Item, Level, Look, Names, Row, Trigger, Want, What, rows,
};
use protobench_project::{Built, Kind, Project, Recording, Terminal, build};

mod recorded;
use recorded::record_by;

/// A point by its name.
fn at(name: &str) -> Terminal {
    Terminal::parse(name).unwrap()
}

macro_rules! example {
    ($name:literal) => {{
        let text = include_str!(concat!("../../../examples/", $name, "/", $name, ".json"));
        let hex = include_str!(concat!("../../../examples/", $name, "/", $name, ".hex"));
        (Project::read(text).unwrap(), parse_hex(hex).unwrap())
    }};
}

fn started(project: &Project, program: &[u16], after: Span) -> Built {
    let mut built = build(project, program).unwrap();
    built.run_until(built.bench.now() + after).unwrap();
    built
}

/// Records some points and reads them. What is read a little at a time, as it
/// comes, has to be what is read of the whole at once.
fn read(built: &mut Built, points: &[Terminal], decoder: &Decoder, span: Span) -> Vec<Item> {
    let mut live = Decoded::new(decoder.clone());
    // Not a round number, so that it cuts through anything.
    let slice = Span::from_ps(span.as_ps() / 613);
    let capture = record_by(built, points, span, slice, |capture| {
        live.take(capture);
    });
    same(&capture, decoder, &live)
}

fn same(capture: &Capture, decoder: &Decoder, live: &Decoded) -> Vec<Item> {
    let mut whole = Decoded::new(decoder.clone());
    whole.take(capture);
    assert_eq!(live.items(), whole.items());
    whole.items().to_vec()
}

fn texts(rows: &[Row]) -> Vec<&str> {
    rows.iter().map(|row| row.text.as_str()).collect()
}

/// Everything the analyzer reads, on one board: see `talker.c`. A display of
/// characters is on the bus, and nothing at 0x3C.
fn talker() -> (Project, Built) {
    let mut project = Project::empty("talker", "talker.hex");
    let legs = project.loose(4);
    project.add_part(Kind::ours("lcd"), legs.clone());
    for (leg, to) in legs.into_iter().zip(["GND", "5V", "A4", "A5"]) {
        project.add_wire(leg, at(to));
    }
    let legs = project.loose(2);
    project.add_part(Kind::ours("resistor").with("ohms", 4_700.0), legs.clone());
    for (leg, to) in legs.into_iter().zip(["5V", "D2"]) {
        project.add_wire(leg, at(to));
    }
    let hex = parse_hex(include_str!("firmware/talker.hex")).unwrap();
    let built = build(&project, &hex).unwrap();
    (project, built)
}

const ROUND: Span = Span::from_ms(40);

#[test]
fn a_serial_port_is_read_at_a_rate_nobody_told() {
    let (_, mut built) = talker();
    let decoder = Decoder::uart(0, None);
    let items = read(&mut built, &[at("D1")], &decoder, ROUND);
    let rows = rows(&items, &Names::new());
    assert_eq!(texts(&rows), ["\"ok\\n\"", "\"ok\\n\""]);
    assert!(rows.iter().all(|row| row.faults.is_empty()));
}

#[test]
fn what_was_read_goes_back_with_the_run_and_is_read_again() {
    let (_, mut built) = talker();
    let points = [at("D1"), at("A4"), at("A5")].map(|at| (at.to_string(), at));
    let decoders = [Decoder::uart(0, None), Decoder::I2c { sda: 1, scl: 2 }];
    let mut recording = Recording::new(&mut built, &points).unwrap();
    let mut live = decoders.clone().map(Decoded::new);
    let mut look = |built: &mut Built, slices: u32| {
        for _ in 0..slices {
            let next = built.bench.now() + Span::from_us(1_300);
            built.run_until(next).unwrap();
            recording.collect(built);
        }
        recording.collect(built);
        let capture = recording.capture();
        let read = decoders.iter().zip(&mut live).map(|(decoder, live)| {
            live.take(capture);
            same(capture, decoder, live)
        });
        read.collect::<Vec<_>>()
    };
    // In the middle of a round.
    let first = look(&mut built, 20);
    let mut kept = Vec::new();
    built.snapshot(&mut kept).unwrap();
    let all = look(&mut built, 20);
    assert!(first.iter().zip(&all).all(|(first, all)| first != all));
    built.rewind(&kept).unwrap();
    assert_eq!(look(&mut built, 0), first);
    built.rewind(&kept).unwrap();
    assert_eq!(look(&mut built, 20), all);
}

#[test]
fn the_rate_is_the_one_the_port_was_set_to() {
    let (_, mut built) = talker();
    let points = [at("D1"), at("D4")];
    let capture = record_by(&mut built, &points, ROUND, ROUND, |_| {});
    let baud = |line| Decoder::uart(line, None).baud(capture.lines());
    // It goes at 117647, for 16 MHz has no nearer.
    assert_eq!((baud(0), baud(1)), (Some(115_200.0), Some(9_600.0)));
    assert_eq!(baud(7), None);
}

#[test]
fn a_frame_with_no_stop_bit_is_told_as_that() {
    let (_, mut built) = talker();
    let decoder = Decoder::uart(0, Some(9_600.0));
    let items = read(&mut built, &[at("D4")], &decoder, Span::from_ms(20));
    let told: Vec<_> = items.iter().map(|i| (i.what, i.fault.clone())).collect();
    let frame = |value| What::Frame { value };
    let expected = [
        (frame(0xF0), None),
        (frame(0xF0), None),
        (frame(0x55), Some(Fault::NoStop)),
    ];
    assert_eq!(told, expected);
    let said = Fault::NoStop.said(&Names::new());
    assert!(said.en.contains("no stop bit") && said.pt.contains("bit de parada"));
}

#[test]
fn i2c_says_who_answers_by_name_and_who_does_not() {
    let (project, mut built) = talker();
    let points = [at("A4"), at("A5")];
    let decoder = Decoder::I2c { sda: 0, scl: 1 };
    let items = read(&mut built, &points, &decoder, Span::from_ms(20));
    let names = project.on_i2c(points[0], points[1]);
    let rows = rows(&items, &names);
    assert_eq!(texts(&rows), ["S 0x27 LCD1 W 08 P", "S 0x3C W NAK P"]);
    assert_eq!(rows[0].faults, []);
    assert_eq!(rows[1].faults, [Fault::NoAnswer(0x3C)]);
    assert_eq!(
        rows[1].faults[0].said(&names).en,
        "no ACK from 0x3C: nothing on the bus answers at that address"
    );
}

#[test]
fn a_whole_picture_goes_to_the_display_of_dots() {
    let (project, program) = example!("plotter");
    let mut built = build(&project, &program).unwrap();
    let points = [at("A4"), at("A5")];
    let decoder = Decoder::I2c { sda: 0, scl: 1 };
    let items = read(&mut built, &points, &decoder, Span::from_ms(300));
    assert!(items.iter().all(|item| item.fault.is_none()));
    let to = |item: &&Item| matches!(item.what, What::Address { address: 0x3C, .. });
    let talks = items.iter().filter(to).count();
    let data = |item: &&Item| matches!(item.what, What::Data { .. });
    assert!(talks > 2, "{talks}");
    // More than the 1024 bytes of a picture.
    assert!(items.iter().filter(data).count() > 1_024);
}

#[test]
fn spi_is_read_in_all_four_modes() {
    let (_, mut built) = talker();
    let points = ["D13", "D11", "D10"].map(at);
    let capture = record_by(&mut built, &points, Span::from_ms(20), ROUND, |_| {});
    // Each time somebody is selected is another mode.
    let select = capture.lines()[2].edges();
    let falls = select.iter().filter(|e| e.to == Level::Low);
    let falls: Vec<u64> = falls.map(|edge| edge.at).collect();
    assert_eq!(falls.len(), 4);
    for (mode, fell) in (0..4).zip(falls) {
        let over = capture.lines()[2].between(fell + 1, u64::MAX)[0].at;
        let decoder = Decoder::Spi {
            clock: 0,
            data: [Some(1), None],
            select: Some(2),
            mode,
            lowest_first: false,
        };
        let read = decoder.read(capture.lines(), 0);
        let said = read.items.iter();
        let said = said.filter(|item| item.from > fell && item.from < over);
        let said: Vec<What> = said.map(|item| item.what).collect();
        assert_eq!(said, [What::Byte(0xA5), What::Byte(0x0F)], "mode {mode}");
    }
}

#[test]
fn spi_with_nobody_selected_goes_by_the_rests_of_the_clock() {
    let (project, program) = example!("chaser");
    let mut built = build(&project, &program).unwrap();
    let decoder = Decoder::Spi {
        clock: 0,
        data: [Some(1), None],
        select: None,
        mode: 0,
        lowest_first: false,
    };
    let points = [at("D13"), at("D11")];
    let items = read(&mut built, &points, &decoder, Span::from_ms(400));
    let rows = rows(&items, &Names::new());
    // The light goes one on every 80 ms.
    assert_eq!(texts(&rows), ["01", "02", "04", "08", "10"]);
}

#[test]
fn one_wire_says_that_nobody_is_there() {
    let (_, mut built) = talker();
    let decoder = Decoder::OneWire { line: 0 };
    let items = read(&mut built, &[at("D2")], &decoder, ROUND);
    let rows = rows(&items, &Names::new());
    assert_eq!(texts(&rows), ["RESET! CC SKIP ROM 44"; 2]);
    assert_eq!(rows[0].faults, [Fault::Nobody]);
}

#[test]
fn a_sensor_says_how_warm_and_how_damp_it_is() {
    let (mut project, program) = example!("weather");
    let sensor = project.parts.iter_mut().find(|p| p.kind.is("dht11"));
    sensor.unwrap().kind = Kind::ours("dht11")
        .with("celsius", 31.0)
        .with("humidity", 47.0);
    let decoder = Decoder::Dht { line: 0 };
    let span = Span::from_ms(2_500);
    let mut built = started(&project, &program, Span::from_ms(1_500));
    let items = read(&mut built, &[at("D2")], &decoder, span);
    let told: Vec<What> = items.iter().map(|item| item.what).collect();
    let climate = What::Climate {
        percent: 470,
        celsius: 310,
    };
    assert!(told.contains(&climate), "{items:?}");
    assert!(items.iter().all(|item| item.fault.is_none()), "{items:?}");
    let text = &rows(&items, &Names::new())[0].text;
    assert!(text.ends_with("47% 31°C"), "{text}");

    // With the sensor gone, it is asked and nothing answers.
    let sensor = project.parts.iter().position(|p| p.kind.is("dht11"));
    project.remove_part(sensor.unwrap());
    let mut built = started(&project, &program, Span::from_ms(1_500));
    let items = read(&mut built, &[at("D2")], &decoder, span);
    assert_ne!(items, []);
    let is_silent = |item: &Item| matches!(item.fault, Some(Fault::Silent(_)));
    assert!(items.iter().all(is_silent), "{items:?}");
}

#[test]
fn a_strip_of_lights_is_read_as_the_colors_it_shows() {
    let (project, program) = example!("rainbow");
    let mut built = build(&project, &program).unwrap();
    let decoder = Decoder::Ws2812 { line: 0 };
    let items = read(&mut built, &[at("D6")], &decoder, Span::from_ms(100));
    assert!(
        items.len() >= 16 && items.len().is_multiple_of(8),
        "{}",
        items.len()
    );
    assert!(items.iter().all(|item| item.fault.is_none()), "{items:?}");
    // The last eight are what the strip itself says it shows.
    let strip = project
        .parts
        .iter()
        .position(|p| p.kind == Kind::ours("ws2812"));
    let shown = built.pixels(strip.unwrap()).unwrap().colors();
    let sent: Vec<What> = items[items.len() - 8..].iter().map(|i| i.what).collect();
    let shown: Vec<What> = shown.into_iter().map(What::Color).collect();
    assert_eq!(sent, shown);
}

#[test]
fn a_duty_and_an_angle_are_told_once_while_they_last() {
    let (_, mut built) = talker();
    let decoder = Decoder::Servo { line: 0 };
    let items = read(&mut built, &[at("D9")], &decoder, Span::from_ms(190));
    let told: Vec<_> = items.iter().map(|item| item.what).collect();
    let [What::Servo { count, high }, What::Servo { high: then, .. }] = told[..] else {
        panic!("two angles: {told:?}")
    };
    assert!((4..=7).contains(&count), "{count}");
    assert_eq!((high, then), (1_500_000_000, 1_000_000_000));
    assert_eq!(
        (What::angle(high), What::angle(then)),
        (Some(90.0), Some(45.0))
    );

    let (_, mut built) = talker();
    let decoder = Decoder::Pwm { line: 0 };
    let items = read(&mut built, &[at("D9")], &decoder, Span::from_ms(190));
    assert_eq!(items.len(), 2, "{items:?}");
    let (hertz, duty) = (
        items[0].what.hertz().unwrap(),
        items[0].what.duty().unwrap(),
    );
    assert!((hertz - 50.0).abs() < 1e-9 && (duty - 0.075).abs() < 1e-9);
}

#[test]
fn a_recording_starts_at_what_is_said_on_a_bus() {
    let (_, mut built) = talker();
    let points = [at("A4"), at("A5"), at("D1")];
    let capture = record_by(&mut built, &points, ROUND, ROUND, |_| {});
    let i2c = Decoder::I2c { sda: 0, scl: 1 };
    let look = |decoder: &Decoder, want| {
        let decoder = decoder.clone();
        let look = Trigger::Frame { decoder, want }.look(capture.lines(), 0);
        look.found()
    };
    let items = i2c.read(capture.lines(), 0).items;
    let of = |address: u8| {
        let is = |i: &&Item| matches!(i.what, What::Address { address: a, .. } if a == address);
        items.iter().find(is).map(|item| item.from)
    };
    assert_eq!(look(&i2c, Want::Any), Some(items[0].from));
    assert!(of(0x3C).is_some());
    assert_eq!(look(&i2c, Want::Address(0x3C)), of(0x3C));
    assert_eq!(look(&i2c, Want::Broken), of(0x3C));
    assert_eq!(look(&i2c, Want::Address(0x50)), None);
    let uart = Decoder::uart(2, Some(115_200.0));
    let letter = look(&uart, Want::Value(u16::from(b'k'))).unwrap();
    let first = look(&uart, Want::Any).unwrap();
    assert!(letter > first && letter - first < 200_000_000);

    // As it comes, it is found at the same instant.
    let trigger = Trigger::Frame {
        decoder: i2c,
        want: Want::Address(0x3C),
    };
    let (_, mut built) = talker();
    let (mut from, mut found) = (0, None);
    record_by(&mut built, &points, ROUND, Span::from_us(37), |capture| {
        if found.is_none() {
            match trigger.look(capture.lines(), from) {
                Look::Found(at) => found = Some(at),
                Look::From(next) => from = next,
            }
        }
    });
    assert_eq!(found, of(0x3C));
}

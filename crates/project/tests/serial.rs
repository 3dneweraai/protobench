//! The board's serial port, from the program in the chip to the computer at
//! the other end of the USB cable, and back.

use protobench_contracts::{Span, Time};
use protobench_engine_avr::parse_hex;
use protobench_project::{Built, Kind, Project, Terminal, build};

fn talk() -> (Project, Built) {
    let project = Project::read(include_str!("../../../examples/talk/talk.json")).unwrap();
    let program = parse_hex(include_str!("../../../examples/talk/talk.hex")).unwrap();
    let built = build(&project, &program).unwrap();
    (project, built)
}

fn wait(built: &mut Built, ms: u64) {
    let until = built.bench.now() + Span::from_ms(ms);
    built.run_until(until).unwrap();
}

/// What the board said since the last time.
fn said(built: &Built) -> String {
    String::from_utf8(built.serial.take()).unwrap()
}

fn typed(built: &mut Built, text: &str) {
    built.serial.send(built.bench.now(), text.as_bytes());
}

#[test]
fn the_board_says_hello_at_the_rate_it_was_set_to() {
    let (_, mut built) = talk();
    // The chip starts at a million baud, with nothing turned on.
    let framing = built.serial.framing();
    assert_eq!(framing.bit, Span::from_us(1));
    assert!(!framing.sends && !framing.listens);

    // A byte of ten bits at 9600 baud takes a little over a millisecond.
    wait(&mut built, 15);
    assert_eq!(said(&built), "Hello. Type on");
    wait(&mut built, 20);
    assert_eq!(said(&built), ", off or knob.\n");
    wait(&mut built, 100);
    assert_eq!(said(&built), "");

    let framing = built.serial.framing();
    assert_eq!(framing.bit, Span::from_ps(104 * 16 * 62_500));
    assert!((framing.baud() - 9_615.4).abs() < 0.1);
    assert_eq!((framing.bits, framing.odd, framing.stops), (8, None, 1));
    assert!(framing.sends && framing.listens);
    assert_eq!(built.serial.broken(), 0);
}

#[test]
fn it_does_what_is_typed_and_answers() {
    let (project, mut built) = talk();
    let led = project.parts.iter().position(|p| p.id == "D1").unwrap();
    wait(&mut built, 50);
    assert_eq!(said(&built), "Hello. Type on, off or knob.\n");
    assert!(built.current(led) < 1e-6);

    typed(&mut built, "on\n");
    assert_eq!(built.serial.waiting(), 3);
    wait(&mut built, 30);
    assert_eq!(built.serial.waiting(), 0);
    assert_eq!(said(&built), "The light is on.\n");
    assert!(built.current(led) > 0.010);

    // Two lines at once, and each ended as another computer would.
    typed(&mut built, "off\r\nwho\r\n");
    wait(&mut built, 60);
    assert_eq!(said(&built), "The light is off.\nWhat is \"who\"?\n");
    assert!(built.current(led) < 1e-6);
    assert_eq!(built.serial.broken(), 0);
}

#[test]
fn it_says_where_the_knob_is_when_it_is_turned() {
    let (project, mut built) = talk();
    let knob = project.parts.iter().position(|p| p.id == "R1").unwrap();
    wait(&mut built, 300);
    assert_eq!(said(&built), "Hello. Type on, off or knob.\n");

    let (ohms, turn) = (10_000.0, 0.75);
    built
        .set(
            knob,
            Kind::ours("potentiometer")
                .with("ohms", ohms)
                .with("turn", turn),
        )
        .unwrap();
    wait(&mut built, 300);
    let heard = said(&built);
    let number = heard.strip_prefix("The knob is at ").unwrap();
    let number: u32 = number.strip_suffix(" of 1023.\n").unwrap().parse().unwrap();
    assert!(number.abs_diff(767) < 16, "{heard}");

    typed(&mut built, "knob\n");
    wait(&mut built, 60);
    assert_eq!(said(&built), heard);
}

#[test]
fn the_wire_has_the_bits_for_anything_plugged_in_it() {
    // A wire from pin 1 to the breadboard: what is at its other end sees
    // each bit of what the board says.
    let mut project = Project::read(include_str!("../../../examples/talk/talk.json")).unwrap();
    let wire = r##"{"from": "D1", "to": "a30", "color": "#ffffff"}"##;
    project.wires.push(serde_json::from_str(wire).unwrap());
    let program = parse_hex(include_str!("../../../examples/talk/talk.hex")).unwrap();
    let mut built = build(&project, &program).unwrap();
    let net = built.net(Terminal::parse("a30").unwrap()).unwrap();
    let is_high = |built: &Built| built.bench.voltage(net).is_some_and(|v| v.0 > 2.5);

    let bit = Span::from_ps(104 * 16 * 62_500);
    let mut at = Time::ZERO;
    while said(&built).is_empty() {
        at = at + Span::from_us(10);
        built.run_until(at).unwrap();
        assert!(at < Time::ZERO + Span::from_ms(5), "nothing said");
    }
    // The "H" is in when its stop bit is half over: a bit later, the start
    // bit of the "e" is.
    let mut levels = Vec::new();
    for n in 1..=40 {
        built
            .run_until(at + Span::from_ps(n * bit.as_ps()))
            .unwrap();
        levels.push(u8::from(is_high(&built)));
    }
    // "ello": each a start bit, the byte from its low end, a stop bit.
    let frame = |byte: u8| {
        let mut bits = vec![0];
        bits.extend((0..8).map(|n| byte >> n & 1));
        bits.push(1);
        bits
    };
    let expected: Vec<u8> = b"ello".iter().flat_map(|byte| frame(*byte)).collect();
    assert_eq!(levels, expected);
}

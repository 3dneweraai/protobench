//! Programs as `arduino-cli` makes them, on a bench with parts around the
//! chip. What they are and how they were made: `programs/README.md`.

use protobench_air::{AccessPoint, Air, Message, Network, NetworkSettings, Page, PointSettings};
use protobench_contracts::{Element, EngineError, NodeId, Ohm, PinId, Span, Time, Volt};
use protobench_core::{Bench, EngineId, NetId, ProbeId};
use protobench_engine_esp::Esp32c3;
use protobench_parts::{Button, Device, Framing, I2c, Line, Load, Pixels, Strip, UsbSerial};

const BLINK: &[u8] = include_bytes!("../programs/blink.bin");
const PARTS: &[u8] = include_bytes!("../programs/parts.bin");
const CONNECTED: &[u8] = include_bytes!("../programs/connected.bin");

fn ms(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

/// A chip, and a computer on its serial port.
struct Rig {
    bench: Bench,
    chip: EngineId,
    line: Line,
    /// The wire it talks on.
    sends: NetId,
    said: String,
}

impl Rig {
    fn new(program: &[u8]) -> Self {
        let mut bench = Bench::new();
        let chip = bench.add(Esp32c3::new(Esp32c3::ROM, program, Volt(3.3)).unwrap());
        let line = Line::new(|| Framing {
            bit: Span::from_ps(1_000_000_000_000 / 115_200),
            bits: 8,
            odd: None,
            stops: 1,
            sends: true,
            listens: true,
        });
        let sends = bench.net("sends");
        bench.connect(sends, chip, PinId(21)).unwrap();
        let mut rig = Self {
            line: line.clone(),
            bench,
            chip,
            sends,
            said: String::new(),
        };
        let usb = rig.bench.add(UsbSerial::new(line, Volt(3.3)));
        rig.bench.connect(sends, usb, UsbSerial::RX).unwrap();
        rig.join("hears", 20, usb, UsbSerial::TX);
        rig
    }

    /// A wire from a pin of the chip to one of a part.
    fn join(&mut self, name: &str, gpio: u16, part: EngineId, pin: PinId) -> NetId {
        let net = self.wire(name, gpio);
        self.bench.connect(net, part, pin).unwrap();
        net
    }

    fn wire(&mut self, name: &str, gpio: u16) -> NetId {
        let net = self.bench.net(name);
        self.bench.connect(net, self.chip, PinId(gpio)).unwrap();
        net
    }

    /// A net held at a voltage.
    fn rail(&mut self, name: &str, volts: f64) -> NetId {
        let source = self.bench.add(Load::new(Volt(volts), Ohm(0.01)));
        let net = self.bench.net(name);
        self.bench.connect(net, source, Load::PIN).unwrap();
        net
    }

    fn resistor(&mut self, ohms: f64, from: NetId, to: NetId) {
        let resistor = Element::Resistor {
            a: NodeId(0),
            b: NodeId(0),
            resistance: Ohm(ohms),
        };
        self.bench.part(resistor, from, to).unwrap();
    }

    fn run(&mut self, until: Time) {
        self.bench.run_until(until).unwrap();
        let said = self.line.take();
        self.said.push_str(&String::from_utf8_lossy(&said));
    }

    /// Types a letter and gives what is said in the next 60 ms.
    fn ask(&mut self, letter: &str) -> String {
        let now = self.bench.now();
        self.said.clear();
        self.line.send(now, letter.as_bytes());
        self.run(now + Span::from_ms(60));
        self.said.trim_end().to_owned()
    }

    /// When a wire went up or down since this was last asked.
    fn edges(&mut self, probe: ProbeId) -> Vec<(Time, bool)> {
        let up = |volts: Option<Volt>| volts.is_some_and(|volts| volts.0 > 1.65);
        let seen = self.bench.seen(probe);
        seen.iter()
            .filter(|moment| up(moment.before) != up(moment.after))
            .map(|moment| (moment.at, up(moment.after)))
            .collect()
    }
}

/// A rig that is ready for a letter.
fn parts() -> Rig {
    Rig::new(PARTS)
}

fn ready(rig: &mut Rig) {
    rig.run(ms(80));
    assert!(rig.said.ends_with("ready\r\n"), "{:?}", rig.said);
}

#[test]
fn a_program_of_the_arduino_starts_blinks_and_talks() {
    let mut rig = Rig::new(BLINK);
    let led = rig.wire("led", 2);
    let led = rig.bench.watch_net(led).unwrap();
    rig.run(ms(3_000));
    let edges = rig.edges(led);
    assert!(edges[0].1 && edges[0].0 < ms(100), "{edges:?}");
    // Each half lasts 500 ms, as long as nothing else has to be done.
    for pair in edges.windows(2) {
        let lasted = (pair[1].0 - pair[0].0).as_secs_f64();
        assert!((0.499..0.506).contains(&lasted), "{edges:?}");
        assert_ne!(pair[0].1, pair[1].1);
    }
    let times: Vec<u32> = rig
        .said
        .lines()
        .filter_map(|line| line.parse().ok())
        .collect();
    assert_eq!(times.len(), 2, "{:?}", rig.said);
    assert_eq!(times[1] - times[0], 1_000);
}

#[test]
fn pwm_has_the_frequency_and_the_share_it_is_told() {
    let mut rig = parts();
    let led = rig.wire("led", 3);
    let led = rig.bench.watch_net(led).unwrap();
    ready(&mut rig);
    rig.edges(led);
    assert_eq!(rig.ask("p"), "pwm");
    let edges = rig.edges(led);
    assert!(edges.len() > 80, "{}", edges.len());
    for four in edges.windows(3).filter(|three| three[0].1).skip(2) {
        let high = (four[1].0 - four[0].0).as_secs_f64();
        let period = (four[2].0 - four[0].0).as_secs_f64();
        assert!((period * 1e3 - 1.0).abs() < 1e-3, "{period}");
        assert!((high / period - 0.25).abs() < 1e-3, "{high} of {period}");
    }
    // Up to all the time in 20 ms: each time longer, or as long.
    assert_eq!(rig.ask("f"), "fade");
    let edges = rig.edges(led);
    let highs: Vec<Span> = edges
        .windows(2)
        .filter(|two| two[0].1)
        .map(|two| two[1].0 - two[0].0)
        .collect();
    assert!(highs.is_sorted(), "{highs:?}");
    let first = highs[0].as_secs_f64() * 1e6;
    assert!((250.0..300.0).contains(&first), "{first}");
    let full = highs.iter().filter(|high| **high == highs[highs.len() - 1]);
    assert!((30..45).contains(&full.count()), "{highs:?}");
}

#[test]
fn the_converter_reads_what_is_on_the_pin() {
    for (volts, within) in [(0.1, 4.0), (0.5, 4.0), (1.2, 4.0), (2.4, 4.0)] {
        let mut rig = parts();
        let sensor = rig.wire("sensor", 0);
        let source = rig.rail("source", volts * 2.0);
        let ground = rig.rail("ground", 0.0);
        rig.resistor(10_000.0, source, sensor);
        rig.resistor(10_000.0, sensor, ground);
        ready(&mut rig);
        let said = rig.ask("a");
        let words: Vec<&str> = said.split(' ').collect();
        let read: f64 = words[2].parse().unwrap();
        assert!(
            (read - volts * 1_000.0).abs() <= within,
            "{said} at {volts} V"
        );
    }
}

#[test]
fn a_press_interrupts_the_program_when_it_comes() {
    let mut rig = parts();
    let presses = vec![ms(100), ms(110), ms(223), ms(230)];
    let button = rig.bench.add(Button::new(presses));
    rig.join("button", 1, button, Button::PIN);
    ready(&mut rig);
    let mut pressed = |after: u64, times: u32| -> i64 {
        rig.run(ms(after));
        let said = rig.ask("b");
        let at = said.strip_prefix(&format!("presses {times} at "));
        at.unwrap_or_else(|| panic!("{said}")).parse().unwrap()
    };
    let (first, second) = (pressed(115, 1), pressed(240, 2));
    // Its clock counts microseconds, from some time after the power.
    assert!((second - first - 123_000).abs() <= 1, "{first} {second}");
}

#[test]
fn a_press_wakes_a_program_that_waits() {
    let mut rig = parts();
    let press = ms(100) + Span::from_us(433);
    let button = rig.bench.add(Button::new(vec![press]));
    rig.join("button", 1, button, Button::PIN);
    let woken = rig.wire("woken", 4);
    let woken = rig.bench.watch_net(woken).unwrap();
    ready(&mut rig);
    rig.edges(woken);
    assert_eq!(rig.ask("d"), "slept");
    // Its interrupt comes after the press, and not in the past of a processor
    // that was not looked at since it began to wait.
    let edges = rig.edges(woken);
    assert_eq!(edges.len(), 1, "{edges:?}");
    let after = edges[0].0 - press;
    assert!(
        after > Span::from_us(1) && after < Span::from_us(20),
        "{after:?}"
    );
}

/// Pins that move by themselves while the system of the program counts its own
/// time, and two presses while it waits.
#[test]
fn how_the_run_of_a_program_is_cut_changes_nothing() {
    let run = |step: Span| {
        let mut rig = parts();
        let button = rig
            .bench
            .add(Button::new([120, 124, 133, 137].map(ms).to_vec()));
        rig.join("button", 1, button, Button::PIN);
        let nets = [rig.wire("led", 3), rig.wire("woken", 4), rig.sends];
        let probes = nets.map(|net| rig.bench.watch_net(net).unwrap());
        let (mut now, end) = (Time::ZERO, ms(160));
        let mut letters = [(ms(80), "p"), (ms(85), "f"), (ms(110), "d")].into_iter();
        let mut next = letters.next();
        while now < end {
            let stop = next.map_or(end, |(at, _)| at);
            now = stop.min(now + step);
            rig.run(now);
            if let Some((_, letter)) = next.filter(|_| now == stop) {
                rig.line.send(now, letter.as_bytes());
                next = letters.next();
            }
        }
        let edges = probes.map(|probe| rig.edges(probe));
        (rig.said, edges)
    };
    let whole = run(Span::from_ms(160));
    assert!(whole.0.contains("fade") && whole.0.contains("slept"));
    assert!(whole.1.iter().all(|edges| edges.len() > 1));
    for step in [Span::from_ns(23_456), Span::from_us(777)] {
        assert!(run(step) == whole, "in steps of {step:?}");
    }
}

/// 256 bytes: the first byte written is the place, and it goes on from there.
#[derive(Debug)]
struct Bytes {
    kept: Vec<u8>,
    at: Option<u8>,
}

impl Device for Bytes {
    fn answers(&self, address: u8) -> bool {
        address == 0x50
    }

    fn called(&mut self, _: Time, reads: bool) -> Result<(), EngineError> {
        if !reads {
            self.at = None;
        }
        Ok(())
    }

    fn take(&mut self, _: Time, byte: u8) -> Result<bool, EngineError> {
        match self.at {
            Some(at) => {
                self.kept[usize::from(at)] = byte;
                self.at = Some(at.wrapping_add(1));
            }
            None => self.at = Some(byte),
        }
        Ok(true)
    }

    fn give(&mut self, _: Time) -> Result<u8, EngineError> {
        let at = self.at.unwrap_or(0);
        self.at = Some(at.wrapping_add(1));
        Ok(self.kept[usize::from(at)])
    }

    fn reset(&mut self) {
        self.at = None;
    }
}

type Memory = I2c<Bytes>;

#[test]
fn a_part_on_the_two_wires_is_written_and_read() {
    let mut rig = parts();
    let mut kept = vec![0; 256];
    kept[0x13] = 0x3c;
    let memory = rig.bench.add(I2c::new("memory", Bytes { kept, at: None }));
    // At 5 V it would want 3.5 V for a high level, which this chip has not.
    let feed = rig.rail("feed", 4.5);
    let ground = rig.rail("ground", 0.0);
    rig.bench.connect(feed, memory, Memory::VCC).unwrap();
    rig.bench.connect(ground, memory, Memory::GND).unwrap();
    let up = rig.rail("up", 3.3);
    for (name, gpio, pin) in [("sda", 8, Memory::SDA), ("scl", 9, Memory::SCL)] {
        let wire = rig.join(name, gpio, memory, pin);
        rig.resistor(4_700.0, up, wire);
    }
    ready(&mut rig);
    assert_eq!(rig.ask("i"), "i2c 0 2 a5 3c");
    let memory: &Memory = rig.bench.engine(memory).unwrap();
    assert_eq!(memory.device().kept[0x12], 0xa5);
}

#[test]
fn nobody_on_the_two_wires_is_told_to_the_program() {
    let mut rig = parts();
    ready(&mut rig);
    // 4, "other error", and not the 2 of an Uno: that is how the core 4.0.0
    // passes on what the driver of Espressif says of an address nobody takes.
    assert_eq!(rig.ask("i"), "i2c 4 0");
}

#[test]
fn bytes_go_out_and_come_in_at_the_speed_of_the_clock() {
    let mut rig = parts();
    let data = rig.wire("data", 7);
    rig.bench.connect(data, rig.chip, PinId(5)).unwrap();
    let clock = rig.wire("clock", 6);
    let clock = rig.bench.watch_net(clock).unwrap();
    ready(&mut rig);
    rig.edges(clock);
    assert_eq!(rig.ask("s"), "spi 9f 00");
    let rises: Vec<Time> = rig
        .edges(clock)
        .into_iter()
        .filter_map(|(at, up)| up.then_some(at))
        .collect();
    assert_eq!(rises.len(), 16);
    for two in rises[..8].windows(2) {
        assert_eq!(two[1] - two[0], Span::from_us(1));
    }
}

#[test]
fn a_strip_of_lights_shows_the_colors_it_is_sent() {
    let mut rig = parts();
    let pixels = Pixels::new();
    let strip = rig.bench.add(Strip::new(pixels.clone()));
    let feed = rig.rail("feed", 3.7);
    let ground = rig.rail("ground", 0.0);
    rig.bench.connect(feed, strip, Strip::VCC).unwrap();
    rig.bench.connect(ground, strip, Strip::GND).unwrap();
    rig.join("lights", 10, strip, Strip::DIN);
    ready(&mut rig);
    assert_eq!(rig.ask("n"), "pixels");
    assert_eq!(pixels.colors()[..3], [[255, 0, 0], [0, 128, 0], [1, 2, 3]]);
    assert_eq!((pixels.shows(), pixels.strays()), (1, 0));
}

/// The network the sketch of `connected.ino` joins.
fn air() -> Air {
    let point = AccessPoint::new(PointSettings {
        name: "Protobench".into(),
        password: Some("a good password".into()),
        ..PointSettings::default()
    });
    let mut network = Network::new(NetworkSettings::default());
    network.web_mut().set("/hello", Page::text("good morning"));
    Air::new(point.unwrap(), network)
}

#[test]
fn it_joins_a_network_and_talks_to_a_page_and_to_a_broker() {
    let mut rig = Rig::new(CONNECTED);
    let chip = rig.chip;
    let light = rig.wire("light", 3);
    let light = rig.bench.watch_net(light).unwrap();
    let button = rig.bench.add(Button::new(vec![ms(2_600)]));
    rig.join("button", 1, button, Button::PIN);
    rig.bench
        .engine_mut::<Esp32c3>(chip)
        .unwrap()
        .set_air(air());
    rig.run(ms(2_500));
    assert!(
        rig.said.ends_with("192.168.1.100\r\n200 good morning\n"),
        "{:?}",
        rig.said
    );
    let now = rig.bench.now();
    let engine = rig.bench.engine_mut::<Esp32c3>(chip).unwrap();
    engine.change_air(now, |air| {
        air.network_mut().publish(Message {
            topic: "board/light".into(),
            content: b"64".to_vec(),
            ..Message::default()
        });
    });
    rig.run(ms(3_000));
    assert!(rig.said.ends_with("board/light is 64\n"), "{:?}", rig.said);
    // A quarter of the time up.
    let edges = rig.edges(light);
    let last = &edges[edges.len() - 3..];
    let (first, period) = (last[1].0 - last[0].0, last[2].0 - last[0].0);
    let share = first.as_secs_f64() / period.as_secs_f64();
    let share = if last[0].1 { share } else { 1.0 - share };
    assert!((share - 0.25).abs() < 1e-3, "{share}");
    let engine: &Esp32c3 = rig.bench.engine(chip).unwrap();
    let messages = engine.air().unwrap().network().broker().messages();
    let told: Vec<(&str, &[u8])> = messages
        .iter()
        .map(|one| (one.topic.as_str(), &one.content[..]))
        .collect();
    assert_eq!(told[0], ("board/state", &b"here"[..]));
    assert!(told.contains(&("board/button", &b"down"[..])), "{told:?}");
}

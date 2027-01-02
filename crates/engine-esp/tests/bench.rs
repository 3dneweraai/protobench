//! Programs as `arduino-cli` makes them, on a bench with parts around the
//! chip. What they are and how they were made: `programs/README.md`.

use std::marker::PhantomData;

use protobench_air::{AccessPoint, Air, Message, Network, NetworkSettings, Page, PointSettings};
use protobench_contracts::{
    Element, EngineError, NodeId, Ohm, PinId, PinUse, Reads, Span, Time, Volt,
};
use protobench_core::{Bench, EngineId, NetId, ProbeId};
use protobench_engine_esp::{Chip, Esp32, Esp32c3};
use protobench_library::ours;
use protobench_parts::{Button, Device, Framing, I2c, Line, Load, UsbSerial, works};

/// What the programs for a chip are, and the pins they use of it: each is the
/// same sketch but for those.
trait Board: Chip {
    const BLINK: &[u8];
    const PARTS: &[u8];
    const CONNECTED: &[u8];

    const LED: u16;
    const SENSOR: u16;
    const BUTTON: u16;
    const LIGHTS: u16;
    /// The data and the clock of the I²C.
    const I2C: [u16; 2];
    /// The clock of the SPI, what comes in and what goes out.
    const SPI: [u16; 3];

    /// When it has started and its program runs, in milliseconds.
    const STARTED: u64;
    /// The first pulse of a fade from nothing, in microseconds. The core waits
    /// for the PWM to be at nothing first, but only in the ESP32: in the others
    /// the fade goes on from what there was.
    const FADES_FROM: std::ops::Range<f64>;
    /// How far from the voltage the converter may read, in millivolts.
    const READS_WITHIN: f64;
}

impl Board for Esp32c3 {
    const BLINK: &[u8] = include_bytes!("../programs/blink.bin");
    const PARTS: &[u8] = include_bytes!("../programs/parts.bin");
    const CONNECTED: &[u8] = include_bytes!("../programs/connected.bin");

    const LED: u16 = 3;
    const SENSOR: u16 = 0;
    const BUTTON: u16 = 1;
    const LIGHTS: u16 = 10;
    const I2C: [u16; 2] = [8, 9];
    const SPI: [u16; 3] = [6, 5, 7];
    const STARTED: u64 = 80;
    const FADES_FROM: std::ops::Range<f64> = 250.0..300.0;
    const READS_WITHIN: f64 = 4.0;
}

impl Board for Esp32 {
    const BLINK: &[u8] = include_bytes!("../programs/esp32/blink.bin");
    const PARTS: &[u8] = include_bytes!("../programs/esp32/parts.bin");
    const CONNECTED: &[u8] = include_bytes!("../programs/esp32/connected.bin");

    const LED: u16 = 25;
    const SENSOR: u16 = 34;
    const BUTTON: u16 = 27;
    const LIGHTS: u16 = 13;
    const I2C: [u16; 2] = [21, 22];
    const SPI: [u16; 3] = [18, 19, 23];
    const STARTED: u64 = 130;
    const FADES_FROM: std::ops::Range<f64> = 45.0..55.0;
    const READS_WITHIN: f64 = 4.0;
}

/// Runs each test on each chip.
macro_rules! on_each_chip {
    ($($name:ident)*) => {
        mod esp32c3 {
            $(#[test]
            fn $name() {
                super::$name::<protobench_engine_esp::Esp32c3>();
            })*
        }

        mod esp32 {
            $(#[test]
            fn $name() {
                super::$name::<protobench_engine_esp::Esp32>();
            })*
        }
    };
}

fn ms(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

on_each_chip! {
    a_program_of_the_arduino_starts_blinks_and_talks
    pwm_has_the_frequency_and_the_share_it_is_told
    the_converter_reads_what_is_on_the_pin
    a_press_interrupts_the_program_when_it_comes
    what_the_program_does_with_each_pin_is_told
    a_press_wakes_a_program_that_waits
    how_the_run_of_a_program_is_cut_changes_nothing
    a_part_on_the_two_wires_is_written_and_read
    nobody_on_the_two_wires_is_told_to_the_program
    bytes_go_out_and_come_in_at_the_speed_of_the_clock
    a_strip_of_lights_shows_the_colors_it_is_sent
    it_joins_a_network_and_talks_to_a_page_and_to_a_broker
}

/// A chip, and a computer on its serial port.
struct Rig<C> {
    kind: PhantomData<C>,
    bench: Bench,
    chip: EngineId,
    line: Line,
    /// The wire it talks on.
    sends: NetId,
    said: String,
}

impl<C: Board> Rig<C> {
    fn new(program: &[u8]) -> Self {
        let mut bench = Bench::new();
        let chip = bench.add(C::new(C::ROM, program, Volt(3.3)).unwrap());
        let line = Line::new(|| Framing {
            bit: Span::from_ps(1_000_000_000_000 / 115_200),
            bits: 8,
            odd: None,
            stops: 1,
            sends: true,
            listens: true,
        });
        let sends = bench.net("sends");
        bench.connect(sends, chip, C::TALKS[0]).unwrap();
        let mut rig = Self {
            kind: PhantomData,
            line: line.clone(),
            bench,
            chip,
            sends,
            said: String::new(),
        };
        let usb = rig.bench.add(UsbSerial::new(line, Volt(3.3)));
        rig.bench.connect(sends, usb, UsbSerial::RX).unwrap();
        rig.join("hears", C::TALKS[1].0, usb, UsbSerial::TX);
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
fn parts<C: Board>() -> Rig<C> {
    Rig::new(C::PARTS)
}

fn ready<C: Board>(rig: &mut Rig<C>) {
    rig.run(ms(C::STARTED));
    assert!(rig.said.ends_with("ready\r\n"), "{:?}", rig.said);
}

fn a_program_of_the_arduino_starts_blinks_and_talks<C: Board>() {
    let mut rig = Rig::<C>::new(C::BLINK);
    let led = rig.wire("led", 2);
    let led = rig.bench.watch_net(led).unwrap();
    rig.run(ms(3_000));
    let edges = rig.edges(led);
    assert!(edges[0].1 && edges[0].0 < ms(C::STARTED), "{edges:?}");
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

fn pwm_has_the_frequency_and_the_share_it_is_told<C: Board>() {
    let mut rig = parts::<C>();
    let led = rig.wire("led", C::LED);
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
    assert!(C::FADES_FROM.contains(&first), "{first}");
    let full = highs.iter().filter(|high| **high == highs[highs.len() - 1]);
    assert!((30..45).contains(&full.count()), "{highs:?}");
}

fn the_converter_reads_what_is_on_the_pin<C: Board>() {
    for volts in [0.2, 0.5, 1.2, 2.4] {
        let mut rig = parts::<C>();
        let sensor = rig.wire("sensor", C::SENSOR);
        let source = rig.rail("source", volts * 2.0);
        let ground = rig.rail("ground", 0.0);
        rig.resistor(10_000.0, source, sensor);
        rig.resistor(10_000.0, sensor, ground);
        ready(&mut rig);
        let said = rig.ask("a");
        let words: Vec<&str> = said.split(' ').collect();
        let read: f64 = words[2].parse().unwrap();
        assert!(
            (read - volts * 1_000.0).abs() <= C::READS_WITHIN,
            "{said} at {volts} V"
        );
    }
}

fn a_press_interrupts_the_program_when_it_comes<C: Board>() {
    let mut rig = parts::<C>();
    let presses = [20, 30, 143, 150].map(|after| ms(C::STARTED + after));
    let button = rig.bench.add(Button::new(presses.to_vec()));
    rig.join("button", C::BUTTON, button, Button::PIN);
    ready(&mut rig);
    let mut pressed = |after: u64, times: u32| -> i64 {
        rig.run(ms(C::STARTED + after));
        let said = rig.ask("b");
        let at = said.strip_prefix(&format!("presses {times} at "));
        at.unwrap_or_else(|| panic!("{said}")).parse().unwrap()
    };
    let (first, second) = (pressed(35, 1), pressed(160, 2));
    // Its clock counts microseconds, from some time after the power. The first
    // time, its code may have to come from the flash.
    assert!(
        (122_990..=123_001).contains(&(second - first)),
        "{first} {second}"
    );
}

fn what_the_program_does_with_each_pin_is_told<C: Board>() {
    let mut rig = parts::<C>();
    let does = |rig: &Rig<C>, pin: u16| -> PinUse {
        let chip = rig.bench.engine::<C>(rig.chip).unwrap();
        chip.pin_use(PinId(pin))
    };
    ready(&mut rig);
    assert!(!does(&rig, C::LED).is_used(), "{:?}", does(&rig, C::LED));
    assert!(!does(&rig, C::SENSOR).is_measured);
    let button = does(&rig, C::BUTTON);
    assert!(button.is_pulled_up && !button.was_output, "{button:?}");
    assert_eq!(button.reads, Reads::Yes);
    let buses = C::I2C.into_iter().chain(C::TALKS.map(|pin| pin.0));
    for pin in buses {
        let bus = does(&rig, pin);
        assert!(bus.is_on_bus && !bus.is_output, "{pin} {bus:?}");
    }
    rig.ask("p");
    rig.ask("a");
    let led = does(&rig, C::LED);
    assert!(led.is_output && led.was_raised && !led.is_on_bus, "{led:?}");
    let sensor = does(&rig, C::SENSOR);
    assert!(sensor.is_measured && !sensor.was_output, "{sensor:?}");
}

fn a_press_wakes_a_program_that_waits<C: Board>() {
    let mut rig = parts::<C>();
    let press = ms(C::STARTED + 20) + Span::from_us(433);
    let button = rig.bench.add(Button::new(vec![press]));
    rig.join("button", C::BUTTON, button, Button::PIN);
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
fn how_the_run_of_a_program_is_cut_changes_nothing<C: Board>() {
    let at = |after| ms(C::STARTED + after);
    let run = |step: Span| {
        let mut rig = parts::<C>();
        let button = rig
            .bench
            .add(Button::new([40, 44, 53, 57].map(at).to_vec()));
        rig.join("button", C::BUTTON, button, Button::PIN);
        let nets = [rig.wire("led", C::LED), rig.wire("woken", 4), rig.sends];
        let probes = nets.map(|net| rig.bench.watch_net(net).unwrap());
        let (mut now, end) = (Time::ZERO, at(80));
        let mut letters = [(at(0), "p"), (at(5), "f"), (at(30), "d")].into_iter();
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
    let whole = run(Span::from_ms(C::STARTED + 80));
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

fn a_part_on_the_two_wires_is_written_and_read<C: Board>() {
    let mut rig = parts::<C>();
    let mut kept = vec![0; 256];
    kept[0x13] = 0x3c;
    let memory = rig.bench.add(I2c::new("memory", Bytes { kept, at: None }));
    // At 5 V it would want 3.5 V for a high level, which this chip has not.
    let feed = rig.rail("feed", 4.5);
    let ground = rig.rail("ground", 0.0);
    rig.bench.connect(feed, memory, Memory::VCC).unwrap();
    rig.bench.connect(ground, memory, Memory::GND).unwrap();
    let up = rig.rail("up", 3.3);
    for (name, gpio, pin) in [
        ("sda", C::I2C[0], Memory::SDA),
        ("scl", C::I2C[1], Memory::SCL),
    ] {
        let wire = rig.join(name, gpio, memory, pin);
        rig.resistor(4_700.0, up, wire);
    }
    ready(&mut rig);
    assert_eq!(rig.ask("i"), "i2c 0 2 a5 3c");
    let memory: &Memory = rig.bench.engine(memory).unwrap();
    assert_eq!(memory.device().kept[0x12], 0xa5);
}

fn nobody_on_the_two_wires_is_told_to_the_program<C: Board>() {
    let mut rig = parts::<C>();
    ready(&mut rig);
    // 4, "other error", and not the 2 of an Uno: that is how the core 4.0.0
    // passes on what the driver of Espressif says of an address nobody takes.
    assert_eq!(rig.ask("i"), "i2c 4 0");
}

fn bytes_go_out_and_come_in_at_the_speed_of_the_clock<C: Board>() {
    let mut rig = parts::<C>();
    let [clock, comes, goes] = C::SPI;
    let data = rig.wire("data", goes);
    rig.bench.connect(data, rig.chip, PinId(comes)).unwrap();
    let clock = rig.wire("clock", clock);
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

fn a_strip_of_lights_shows_the_colors_it_is_sent<C: Board>() {
    let mut rig = parts::<C>();
    let package = ours().iter().find(|part| part.id == "ws2812").unwrap();
    let leg = |name: &str| {
        let leg = package.legs.iter().position(|leg| leg.name == name);
        PinId(u16::try_from(leg.unwrap()).unwrap())
    };
    let code = works(package, &[]).unwrap().unwrap();
    let strip = rig.bench.add_boxed(code.engine().unwrap());
    let feed = rig.rail("feed", 3.7);
    let ground = rig.rail("ground", 0.0);
    rig.bench.connect(feed, strip, leg("VCC")).unwrap();
    rig.bench.connect(ground, strip, leg("GND")).unwrap();
    rig.join("lights", C::LIGHTS, strip, leg("DIN"));
    ready(&mut rig);
    assert_eq!(rig.ask("n"), "pixels");
    let pixels = code.pixels().unwrap();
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

fn it_joins_a_network_and_talks_to_a_page_and_to_a_broker<C: Board>() {
    let mut rig = Rig::<C>::new(C::CONNECTED);
    let chip = rig.chip;
    let light = rig.wire("light", C::LED);
    let light = rig.bench.watch_net(light).unwrap();
    let button = rig.bench.add(Button::new(vec![ms(2_600)]));
    rig.join("button", C::BUTTON, button, Button::PIN);
    rig.bench.engine_mut::<C>(chip).unwrap().set_air(air());
    rig.run(ms(2_500));
    assert!(
        rig.said.ends_with("192.168.1.100\r\n200 good morning\n"),
        "{:?}",
        rig.said
    );
    let now = rig.bench.now();
    let engine = rig.bench.engine_mut::<C>(chip).unwrap();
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
    let engine: &C = rig.bench.engine(chip).unwrap();
    let messages = engine.air().unwrap().network().broker().messages();
    let told: Vec<(&str, &[u8])> = messages
        .iter()
        .map(|one| (one.topic.as_str(), &one.content[..]))
        .collect();
    assert_eq!(told[0], ("board/state", &b"here"[..]));
    assert!(told.contains(&("board/button", &b"down"[..])), "{told:?}");
}

/// The light, lit before the first sleep and held, and the button.
#[test]
fn it_sleeps_and_starts_anew_when_it_is_woken() {
    const SLEEPING: &[u8] = include_bytes!("../programs/sleeping.bin");
    let mut rig = Rig::<Esp32c3>::new(SLEEPING);
    let press = ms(1_500);
    let button = rig.bench.add(Button::new(vec![press]));
    rig.join("button", 1, button, Button::PIN);
    let light = rig.wire("light", 3);
    let light = rig.bench.watch_net(light).unwrap();

    rig.run(ms(400));
    let text = std::mem::take(&mut rig.said);
    assert!(text.contains("rst:0x1 (POWERON)"), "{text}");
    assert!(
        text.ends_with("start 1 1, woken by 0\r\ngood night\r\n"),
        "{text}"
    );
    let lit = rig.edges(light);
    assert_eq!(lit.len(), 1, "{lit:?}");
    assert!(lit[0].1);

    rig.run(ms(1_499));
    let text = std::mem::take(&mut rig.said);
    assert!(text.contains("rst:0x5 (DSLEEP)"), "{text}");
    // What is always on was kept, and nothing else.
    assert!(
        text.ends_with("start 2 1, woken by 4\r\ngood night\r\n"),
        "{text}"
    );
    // It stayed lit, asleep and through the start, until it was let go.
    let dark = rig.edges(light);
    assert_eq!(dark.len(), 1, "{dark:?}");
    let slept = dark[0].0 - lit[0].0;
    assert!(
        (0.55..0.65).contains(&slept.as_secs_f64()),
        "{slept:?}, with the start"
    );

    rig.run(ms(2_000));
    assert!(rig.said.contains("rst:0x5 (DSLEEP)"), "{}", rig.said);
    assert!(
        rig.said.ends_with("start 3 1, woken by 7\r\npins 2\r\n"),
        "{}",
        rig.said
    );
}

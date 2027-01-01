//! Runs a program for a chip of the ESP32 family and prints what it says on its serial
//! port: what is on the bench is also here, to be repeated by hand.

use std::{
    io::{self, Write as _},
    process::ExitCode,
    time::Instant,
};

use protobench_air::{AccessPoint, Air, Network, NetworkSettings, Page, PointSettings};
use protobench_contracts::{Drive, Input, Output, PinId, Span, Time, Volt};
use protobench_engine_esp::{Chip, Esp32, Esp32c3};

const HELP: &str = "\
Runs a program for an ESP32 or an ESP32-C3 and prints what it says on its serial
port. Which of them it is for is in the program.

    esp <image> [options]

<image> is the whole flash, as `arduino-cli compile --output-dir` leaves it in
<sketch>.ino.merged.bin.

    --for <ms>               how long to run it for, 1000 unless told
    --type <ms>=<text>       types the text on the serial port then
    --down <ms>=<gpio>       a button pulls the pin down from then on
    --up <ms>=<gpio>         and lets it go
    --network <name>         there is a network of that name around
    --password <password>    which asks for it
    --name <name>            a name that leads to the server of that network
    --page <path>=<text>     a page the server has
    --pins                   prints each change of a pin too
    --usb                    prints what comes out of the USB port of an
                             ESP32-C3 instead";

/// The serial port of the chip, as a computer sees it, is at 115200 8N1.
const BIT: u64 = 1_000_000_000_000 / 115_200;

/// Something that happens to a pin.
struct Event {
    at: Time,
    pin: PinId,
    /// Whether something outside pulls it up, down, or lets it go.
    level: Option<bool>,
}

#[derive(Default)]
struct Asked {
    image: String,
    until: u64,
    typed: Vec<(u64, String)>,
    events: Vec<Event>,
    network: Option<String>,
    password: Option<String>,
    names: Vec<String>,
    pages: Vec<(String, String)>,
    pins: bool,
    usb: bool,
}

fn asked() -> Result<Asked, String> {
    let mut asked = Asked {
        until: 1_000,
        ..Asked::default()
    };
    let mut words = std::env::args().skip(1);
    while let Some(word) = words.next() {
        let mut next = || {
            words
                .next()
                .ok_or(format!("{word} wants something after it"))
        };
        let number = |text: &str| -> Result<u64, String> {
            text.parse().map_err(|_| format!("{text:?} is no number"))
        };
        let pair = |text: String| -> Result<(String, String), String> {
            text.split_once('=')
                .map(|(a, b)| (a.to_owned(), b.to_owned()))
                .ok_or(format!("{word} wants two things with = in between"))
        };
        match word.as_str() {
            "--for" => asked.until = number(&next()?)?,
            "--type" => {
                let (at, text) = pair(next()?)?;
                asked.typed.push((number(&at)?, text));
            }
            "--down" | "--up" => {
                let (at, pin) = pair(next()?)?;
                let pin = number(&pin)?;
                asked.events.push(Event {
                    at: ms(number(&at)?),
                    pin: PinId(pin.try_into().map_err(|_| format!("no pin {pin}"))?),
                    level: (word == "--down").then_some(false),
                });
            }
            "--network" => asked.network = Some(next()?),
            "--password" => asked.password = Some(next()?),
            "--name" => asked.names.push(next()?),
            "--page" => asked.pages.push(pair(next()?)?),
            "--pins" => asked.pins = true,
            "--usb" => asked.usb = true,
            _ if word.starts_with('-') || !asked.image.is_empty() => return Err(HELP.into()),
            _ => asked.image = word,
        }
    }
    if asked.image.is_empty() {
        return Err(HELP.into());
    }
    Ok(asked)
}

fn ms(ms: u64) -> Time {
    Time::ZERO + Span::from_ms(ms)
}

/// The network there is around.
fn air(asked: &Asked) -> Result<Option<Air>, String> {
    let Some(name) = &asked.network else {
        return Ok(None);
    };
    let point = AccessPoint::new(PointSettings {
        name: name.clone(),
        password: asked.password.clone(),
        ..PointSettings::default()
    })
    .map_err(|why| why.to_string())?;
    let mut network = Network::new(NetworkSettings::default());
    for name in &asked.names {
        network.set_name(name, Some(network.server()));
    }
    for (path, text) in &asked.pages {
        network.web_mut().set(path, Page::text(text));
    }
    Ok(Some(Air::new(point, network)))
}

/// What typing a text does to the wire, bit by bit.
fn typing(at: u64, text: &str, hears: PinId, events: &mut Vec<Event>) {
    let first = ms(at).as_ps();
    for (n, byte) in (0..).zip(text.bytes()) {
        let frame = u32::from(byte) << 1 | 1 << 9;
        events.extend((0..10).map(|bit| Event {
            at: Time::from_ps(first + (n * 10 + bit) * BIT),
            pin: hears,
            level: Some(frame >> bit & 1 == 1),
        }));
    }
}

/// Hears the frames on a wire: when the one that is coming began, and what
/// there is of it.
struct Ear {
    up: bool,
    began: Option<u64>,
    bits: u32,
    count: u64,
}

impl Ear {
    /// The wire has another level from `at` on. Gives the byte that is over.
    fn hear(&mut self, at: u64, up: bool) -> Option<u8> {
        let mut byte = None;
        if let Some(began) = self.began {
            // Each bit is read in its middle.
            while self.count < 10 && began + self.count * BIT + BIT / 2 < at {
                self.bits |= u32::from(self.up) << self.count;
                self.count += 1;
            }
            if self.count == 10 {
                byte = (self.bits >> 9 & 1 == 1).then_some((self.bits >> 1 & 0xff) as u8);
                self.began = None;
            }
        }
        if self.began.is_none() && self.up && !up {
            (self.began, self.bits, self.count) = (Some(at), 0, 0);
        }
        self.up = up;
        byte
    }
}

/// Bytes that came out of the USB port of a chip that has one.
type Usb<C> = fn(&mut C) -> Vec<u8>;

/// The number of the chip a program is for, if it begins at `at`.
fn is_for(image: &[u8], at: usize) -> Option<u8> {
    let header = image.get(at..at + 24)?;
    (header[0] == 0xe9).then_some(header[12])
}

fn start() -> Result<(), String> {
    let asked = asked()?;
    let image = std::fs::read(&asked.image).map_err(|why| format!("{}: {why}", asked.image))?;
    // The bootloader of each chip is where its ROM looks for it.
    match (is_for(&image, 0), is_for(&image, 0x1000)) {
        (Some(5), _) => run::<Esp32c3>(asked, &image, |chip| {
            let told = chip.take_usb();
            told.into_iter().map(|(_, byte)| byte).collect()
        }),
        (_, Some(0)) => run::<Esp32>(asked, &image, |_| Vec::new()),
        _ => Err(format!(
            "{} is no whole flash of an ESP32 or an ESP32-C3",
            asked.image
        )),
    }
}

fn run<C: Chip>(asked: Asked, image: &[u8], usb: Usb<C>) -> Result<(), String> {
    let mut chip = C::new(C::ROM, image, Volt(3.3)).map_err(|why| why.to_string())?;
    if let Some(air) = air(&asked)? {
        chip.set_air(air);
    }
    let mut events = asked.events;
    for (at, text) in &asked.typed {
        typing(*at, text, C::TALKS[1], &mut events);
    }
    events.sort_by_key(|event| event.at);
    let mut events = events.into_iter().peekable();

    let mut to = io::stdout().lock();
    let mut say = |byte: &[u8]| to.write_all(byte).and_then(|()| to.flush());
    let mut ear = Ear {
        up: true,
        began: None,
        bits: 0,
        count: 0,
    };
    // What the chip does to each pin, and what the outside does.
    let mut inside = [None; 40];
    let mut outside = [None; 40];
    let (end, begun, mut out) = (ms(asked.until), Instant::now(), Vec::new());
    let mut stopped = Ok(());
    while chip.now() < end {
        let next = events.peek().map_or(end, |event| event.at.min(end));
        if let Err(why) = chip.advance(next, &mut out) {
            stopped = Err(why.to_string());
            break;
        }
        let now = chip.now();
        let mut changed = Vec::new();
        for output in out.drain(..) {
            let Output::Drive { pin, drive } = output else {
                continue;
            };
            if asked.pins {
                let does = match drive {
                    Drive::HighZ => "let go".into(),
                    Drive::Source {
                        voltage,
                        resistance,
                    } => format!("{:.1} V through {:.0} ohms", voltage.0, resistance.0),
                };
                eprintln!("{:>13.6} ms  GPIO{} {does}", in_ms(now), pin.0);
            }
            inside[usize::from(pin.0)] = match drive {
                Drive::Source { voltage, .. } => Some(voltage),
                Drive::HighZ => None,
            };
            changed.push(pin);
        }
        while let Some(event) = events.next_if(|event| event.at <= now) {
            let place = outside
                .get_mut(usize::from(event.pin.0))
                .ok_or(format!("no pin {}", event.pin.0))?;
            *place = event.level;
            changed.push(event.pin);
        }
        for pin in changed {
            let place = usize::from(pin.0);
            let held = outside[place].map(|up| Volt(if up { 3.3 } else { 0.0 }));
            let voltage = held.or(inside[place]);
            chip.apply(now, Input::Pin { pin, voltage })
                .map_err(|why| why.to_string())?;
            if pin == C::TALKS[0] && !asked.usb {
                let up = voltage.is_none_or(|voltage| voltage.0 > 1.65);
                if let Some(byte) = ear.hear(now.as_ps(), up) {
                    say(&[byte]).map_err(|why| why.to_string())?;
                }
            }
        }
        for byte in usb(&mut chip) {
            if asked.usb {
                say(&[byte]).map_err(|why| why.to_string())?;
            }
        }
    }
    if let Some(byte) = ear.hear(chip.now().as_ps(), true).filter(|_| !asked.usb) {
        say(&[byte]).map_err(|why| why.to_string())?;
    }
    eprintln!(
        "\n{:.3} ms of the chip in {:.0} ms",
        in_ms(chip.now()),
        begun.elapsed().as_secs_f64() * 1e3
    );
    if let Some(air) = chip.air() {
        for one in air.network().web().requests() {
            eprintln!("{} {} answered {}", one.method, one.path, one.status);
        }
        for one in air.network().broker().messages() {
            let content = String::from_utf8_lossy(&one.content);
            eprintln!("{} says {content:?} on {}", one.from, one.topic);
        }
    }
    stopped
}

fn in_ms(at: Time) -> f64 {
    (at - Time::ZERO).as_secs_f64() * 1e3
}

fn main() -> ExitCode {
    match start() {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("{why}");
            ExitCode::FAILURE
        }
    }
}

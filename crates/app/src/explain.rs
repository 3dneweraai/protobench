//! What each thing on the desk is, what it does, and what goes on in it now.

use protobench_contracts::PinId;
use protobench_project::{
    Along, Asked, Board, Keys, Kind, Panel, Range, Screen, Terminal, Unit, date, guide::Now,
};
use protobench_view::Thing;

use crate::{
    guide::{self, say, words_of},
    points,
    select::row_name,
    sim::{STILL, Sim},
    sound::Voice,
    text::{board_name, describe, quantity, short, tr},
};
/// How many letters of the name of a part are said along with something else.
const LETTERS: usize = 18;

/// A thing, explained.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Explanation {
    pub(crate) name: String,
    /// What it is and what it does, for someone who has never seen one.
    pub(crate) about: String,
    /// What is measured there now, a name and a value each.
    pub(crate) now: Vec<(&'static str, String)>,
    /// The way current takes through it, from pin to pin.
    pub(crate) way: Option<Vec<String>>,
    /// It is only drawn: what happens in it is not simulated.
    pub(crate) drawn_only: bool,
}

/// Where a circuit is entered from something on the desk. `None` when it is not
/// on any.
pub(crate) fn entry(thing: Thing, sim: &Sim) -> Option<(Along, Option<Terminal>)> {
    match thing {
        Thing::Part(n) => {
            sim.opened.project.parts.get(n)?;
            Some((Along::Part(n), None))
        }
        Thing::Wire(n) => {
            let wire = sim.opened.project.wires.get(n)?;
            Some((Along::Wire(n), Some(wire.from)))
        }
        Thing::Leg { part, leg } => {
            let at = *sim.opened.project.parts.get(part)?.legs.get(leg)?;
            Some((Along::Strip, Some(at)))
        }
        Thing::Pin(at) | Thing::Hole(at) => {
            sim.built.net(at)?;
            Some((Along::Strip, Some(at)))
        }
        _ => None,
    }
}

fn way(thing: Thing, sim: &Sim) -> Option<Vec<String>> {
    let (at, terminal) = entry(thing, sim)?;
    let route = sim.paths.route(&sim.paths.circuit(at, terminal))?;
    let mut steps = vec![pin_name(route.from)];
    let parts = &sim.opened.project.parts;
    steps.extend(route.parts.iter().map(|n| parts[*n].id.clone()));
    steps.push(pin_name(route.to));
    Some(steps)
}

pub(crate) fn pin_name(pin: Terminal) -> String {
    match pin {
        Terminal::Ground | Terminal::GroundAlso(_) => "GND".to_owned(),
        Terminal::Five | Terminal::FiveAlso(_) => "5V".to_owned(),
        other => other.to_string(),
    }
}

/// What a wire is for, in as few words as fit on it: the pin, and what is at
/// the other end.
pub(crate) fn tag(wire: usize, sim: &Sim) -> Option<String> {
    let from = sim.opened.project.wires.get(wire)?.from;
    let parts = &sim.opened.project.parts;
    let pin = sim.paths.pin(from);
    if let Some(pin @ (Terminal::Ground | Terminal::Five)) = pin {
        return Some(pin_name(pin));
    }
    // A resistor is on the way to something more interesting.
    let is_on_the_way = |n: &usize| parts[*n].kind.package().guide.is_on_the_way;
    let near = sim.paths.parts_at(from);
    let main = near.iter().copied().find(|n| !is_on_the_way(n));
    let main = main.or_else(|| {
        let legs = near.iter().flat_map(|n| parts[*n].legs.iter().copied());
        let power = |leg| {
            sim.paths
                .pin(leg)
                .is_some_and(|p| matches!(p, Terminal::Ground | Terminal::Five))
        };
        let mut beyond = legs
            .filter(|leg| !power(*leg))
            .flat_map(|leg| sim.paths.parts_at(leg));
        beyond.find(|n| !is_on_the_way(n))
    });
    let near = main.or(near.first().copied());
    // The name a person gave it says more than what it is, and which of its
    // legs it is more than either, where it has many alike.
    let name = near.map(|n| {
        let part = &parts[n];
        let guide = &part.kind.package().guide;
        let leg = || {
            let net = sim.built.net(from);
            let mut legs = part.legs.iter().zip(part.kind.legs());
            legs.find(|leg| sim.built.net(*leg.0) == net)
                .map(|leg| *leg.1)
        };
        let whole = || match &guide.tag {
            _ if guide.is_on_the_way => part.id.clone(),
            Some(tag) => say(words_of(tag)).to_owned(),
            None => describe(part.kind),
        };
        let leg = guide.tag_by_leg.then(leg).flatten().map(str::to_owned);
        match &part.name {
            Some(own) if guide.tag_by_leg => {
                format!("{} {}", short(own, LETTERS), leg.unwrap_or_else(whole))
            }
            Some(own) => short(own, LETTERS),
            None => leg.unwrap_or_else(whole),
        }
    });
    let words: Vec<String> = pin.map(pin_name).into_iter().chain(name).collect();
    (!words.is_empty()).then(|| words.join(" – "))
}

/// What a sensor feels, to be read over it on the bench.
pub(crate) fn reading(kind: Kind) -> Option<String> {
    let reading = kind.package().guide.reading.as_ref()?;
    let is_on = |name: &String| {
        let mut settings = kind.settings().into_iter();
        settings.any(|(known, at)| known == name && at != 0.0)
    };
    let is_there = reading.when.as_ref().is_none_or(is_on);
    is_there.then(|| kind.filled(say(words_of(&reading.says))))
}

/// Where a wire ends, in words: a hole, a pin, or a leg of a part.
fn end_name(end: Terminal, sim: &Sim) -> String {
    let parts = &sim.opened.project.parts;
    let leg = parts
        .iter()
        .filter(|part| part.is_loose())
        .find_map(|part| {
            let leg = part.legs.iter().position(|leg| *leg == end)?;
            Some(points::leg_name(part, leg))
        });
    leg.unwrap_or_else(|| end.to_string())
}

/// Its name, for the pointer passing over it. A point says what it is joined
/// to as well.
pub(crate) fn name(thing: Thing, sim: &Sim) -> String {
    let project = &sim.opened.project;
    match thing {
        Thing::Part(n) => project.parts.get(n).map_or_else(String::new, |part| {
            format!("{} · {}", row_name(part), describe(part.kind))
        }),
        Thing::Wire(n) => project.wires.get(n).map_or_else(String::new, |wire| {
            format!(
                "{} {} – {}",
                tr("Wire", "Fio"),
                end_name(wire.from, sim),
                end_name(wire.to, sim)
            )
        }),
        Thing::Leg { part, leg } => {
            let end = project.parts.get(part).and_then(|part| part.legs.get(leg));
            end.map_or_else(String::new, |end| points::told(*end, sim))
        }
        Thing::Pin(at) | Thing::Hole(at) => points::told(at, sim),
        Thing::OtherPin(name) => other_pin(name).to_owned(),
        Thing::Board => board_name(project.board).to_owned(),
        _ => {
            let [name, _] = fixed_of(project.board, thing);
            name
        }
    }
}

pub(crate) fn explain(thing: Thing, sim: &Sim) -> Explanation {
    let project = &sim.opened.project;
    let about_fixed = || {
        let [_, about] = fixed_of(project.board, thing);
        about
    };
    let (about, now) = match thing {
        Thing::Part(n) => match project.parts.get(n) {
            Some(part) => (guide::about(part.kind), part_now(n, part.kind, sim)),
            None => Default::default(),
        },
        Thing::Wire(n) => {
            let about = tr(
                "Joins two points as if they were one. The color is for people to follow: black is \
                 ground, red is 5 V, and each signal has its own.",
                "Liga dois pontos como se fossem um só. A cor é pra gente se achar: preto é GND, \
                 vermelho é 5 V e cada sinal tem a sua.",
            );
            let end = project.wires.get(n).map(|wire| wire.from);
            let mut now = end.map(|end| net_now(end, sim)).unwrap_or_default();
            let current = quantity(sim.wire_current(n).abs(), "A");
            now.insert(0, (tr("Current", "Corrente"), current));
            (about.to_owned(), now)
        }
        Thing::Leg { part, leg } => {
            let about = tr(
                "The end of a leg, loose on the desk. Drag from it to join it with a wire to a \
                 pin or to another leg. It takes as many wires as you like.",
                "A ponta de uma perna, solta na mesa. Puxe daqui pra ligar um fio até um pino ou \
                 outra perna. Cabem quantos fios quiser.",
            );
            let end = project.parts.get(part).and_then(|part| part.legs.get(leg));
            let now = end.map(|end| net_now(*end, sim)).unwrap_or_default();
            (about.to_owned(), now)
        }
        Thing::Pin(pin) => (about_pin(project.board, pin), net_now(pin, sim)),
        Thing::OtherPin(name) => (about_other_pin(project.board, name), Vec::new()),
        Thing::Hole(hole) => {
            let mut about = about_hole(hole);
            if let Some(pin) = project.board.pin_by(hole) {
                let on = tr(
                    "The board stands in this column, so all of them are its pin",
                    "A placa está em pé nesta coluna, então todos eles são o pino",
                );
                about = format!("{about} {on} {}.", pin_name(pin));
            }
            (about, net_now(hole, sim))
        }
        Thing::BoardLed | Thing::Tiny(0) => {
            let part = sim.built.board_led;
            let bench = &sim.built.bench;
            let current = bench.part_current(part).map_or(0.0, |i| i.0);
            let now = vec![(tr("Current", "Corrente"), quantity(current, "A"))];
            (about_fixed(), now)
        }
        Thing::Chip => {
            let now = vec![(
                tr("Running for", "Rodando há"),
                format!("{:.2} s", sim.seconds()),
            )];
            (about_fixed(), now)
        }
        _ => (about_fixed(), Vec::new()),
    };
    Explanation {
        name: name(thing, sim),
        about,
        now,
        way: way(thing, sim),
        drawn_only: matches!(
            thing,
            Thing::OtherPin(_)
                | Thing::Usb
                | Thing::PowerJack
                | Thing::Crystal
                | Thing::Capacitor { .. }
                | Thing::Regulator
                | Thing::UsbChip
                | Thing::Tiny(1..)
                | Thing::Screw(_)
                | Thing::Programming
                | Thing::Reset
                | Thing::PowerLed
                | Thing::SerialLed { .. }
                | Thing::Fuse
                | Thing::Diode
                | Thing::PowerSwitch
        ),
    }
}

/// A line of a display, as words: between marks, so that the room it leaves at
/// the start shows, and with a box for each character the program drew itself,
/// which no font here has.
pub(crate) fn written(line: &str) -> String {
    format!("“{}”", line.trim_end().replace('\u{fffd}', "▯"))
}

/// The current and the voltage of a part as a meter shows them: one with no
/// sides to it has no sign either, whichever way round it sits.
pub(crate) fn metered(kind: Kind, current: f64, volts: f64) -> (f64, f64) {
    if kind.package().is_unsigned {
        (current.abs(), volts.abs())
    } else {
        (current, volts)
    }
}

/// What is read off a part now, in the lines its guide lists, and then what a
/// meter shows of it.
fn part_now(n: usize, kind: Kind, sim: &Sim) -> Vec<Line> {
    // As a meter reads them: a pin that flickers shows its average.
    let (current, volts) = (sim.current(n), sim.voltage(n));
    let reads = &kind.package().guide.now;
    let mut now: Vec<Line> = reads
        .iter()
        .flat_map(|read| read_now(read, n, kind, sim))
        .collect();
    let has = |is: fn(&Now) -> bool| reads.iter().any(is);
    if has(|read| matches!(read, Now::Amps { .. })) {
        return now;
    }
    if has(|read| matches!(read, Now::Outputs { .. })) {
        // What it takes for itself, and what it hands on to its outputs.
        let from = tr("From the supply", "Da alimentação");
        now.push((from, quantity(current, "A")));
        now.push((tr("Supply", "Alimentação"), quantity(volts, "V")));
        return now;
    }
    let (current, volts) = metered(kind, current, volts);
    now.push((tr("Current", "Corrente"), quantity(current, "A")));
    now.push((tr("Across it", "Entre as pernas"), quantity(volts, "V")));
    now.push((tr("Power", "Potência"), quantity(volts * current, "W")));
    now
}

/// Something that is read, and what it is at.
type Line = (&'static str, String);

fn read_now(read: &'static Now, n: usize, kind: Kind, sim: &Sim) -> Vec<Line> {
    let state = |is: &str| vec![(tr("State", "Estado"), is.to_owned())];
    let is_held = || {
        let held = tr("pressed", "apertado");
        if sim.is_held(n) {
            held
        } else {
            tr("released", "solto")
        }
    };
    match read {
        Now::Lit if sim.current(n) > 1e-4 => state(tr("lit", "aceso")),
        Now::Lit => state(tr("off", "apagado")),
        Now::Pressed => state(is_held()),
        Now::Set => {
            let mut settings = kind.package().settings.iter().zip(kind.settings());
            let set = settings.find_map(|(range, (_, at))| {
                let [off, on] = range.ends()?;
                Some(if at == 0.0 { off } else { on })
            });
            set.map_or_else(Vec::new, |set| state(&say(words_of(set)).to_lowercase()))
        }
        Now::Sounds => {
            let least = kind.package().sounds_from();
            let is_loud = least.is_some_and(|least| sim.current(n) > least);
            state(if is_loud {
                tr("beeping", "apitando")
            } else {
                tr("quiet", "quieto")
            })
        }
        Now::Note => {
            let hertz = |voice: Voice| format!("{:.0} Hz", voice.hertz);
            let quiet = || tr("quiet", "quieto").to_owned();
            vec![(tr("Note", "Nota"), sim.voice(n).map_or_else(quiet, hertz))]
        }
        Now::Pull { rest, pulled, .. } => {
            let is_pulled = sim.built.moves(n).is_pulled;
            state(say(words_of(if is_pulled { pulled } else { rest })))
        }
        Now::Angle => {
            let angle = sim.built.moves(n).angle;
            let mut now = vec![(tr("Angle", "Ângulo"), format!("{angle:.0}°"))];
            let steps = sim.built.steps(n).unwrap_or_default();
            if steps.lost.abs() >= 1.0 {
                let lost = format!("{:.0}", steps.lost.abs());
                now.push((tr("Steps lost", "Passos perdidos"), lost));
            }
            if steps.is_clashing {
                let told = tr("against each other", "uma contra a outra");
                now.push((tr("Coils", "Bobinas"), told.to_owned()));
            }
            now
        }
        Now::Lines => lines_now(n, sim),
        Now::Keys => keys_now(n, sim),
        Now::Clicks => {
            let mut now = clicks_now(n, kind, sim);
            now.push((tr("Button", "Botão"), is_held().to_owned()));
            now
        }
        Now::Answers { .. } => answers_now(n, kind, sim),
        Now::Time => time_now(n, sim),
        Now::Pixels => pixels_now(n, sim),
        Now::Dots => dots_now(n, sim),
        Now::Picture => picture_now(n, sim),
        Now::Outputs { let_go_by } => {
            let told = match outputs(sim, n, let_go_by) {
                None => format!("{} {let_go_by}", tr("let go by", "soltas pelo")),
                Some(bits) => bits,
            };
            vec![(tr("Outputs Q7 to Q0", "Saídas Q7 a Q0"), told)]
        }
        Now::Amps { branch, told, .. } => {
            let amps = sim.currents(n).get(branch - 1).copied();
            let amps = quantity(amps.unwrap_or(0.0), "A");
            vec![(say(words_of(told)), amps)]
        }
        Now::Volts { told } => vec![(say(words_of(told)), quantity(sim.voltage(n), "V"))],
        Now::Stored => stored_now(n, kind, sim),
        Now::Speed | Now::Segments => Vec::new(),
    }
}

fn lines_now(n: usize, sim: &Sim) -> Vec<Line> {
    let screen = sim.built.screen(n);
    let [first, second] = screen.map(Screen::lines).unwrap_or_default();
    let is_lit = screen.is_some_and(Screen::is_lit);
    let light = if is_lit {
        tr("on", "acesa")
    } else {
        tr("off", "apagada")
    };
    vec![
        (tr("First line", "Primeira linha"), written(&first)),
        (tr("Second line", "Segunda linha"), written(&second)),
        (tr("Light", "Luz de fundo"), light.to_owned()),
    ]
}

fn keys_now(n: usize, sim: &Sim) -> Vec<Line> {
    let keys = sim.built.keys(n).unwrap_or_default();
    let printed = &sim.opened.project.parts[n].kind.package().keys;
    let names = |keys: Keys| {
        let all = keys.held().filter_map(|key| printed.names.get(key));
        all.map(String::as_str).collect::<Vec<_>>().join(" ")
    };
    let held = names(keys);
    let mut now = vec![(
        tr("Keys held", "Teclas apertadas"),
        if held.is_empty() {
            tr("none", "nenhuma").to_owned()
        } else {
            held
        },
    )];
    if keys.read() != keys {
        now.push((tr("A program reads", "O programa lê"), names(keys.read())));
    }
    now
}

/// What the clicks of a knob are set to go to, for one that is turned.
pub(crate) fn turned_to(kind: Kind) -> i64 {
    let mut settings = kind.package().settings.iter().zip(kind.settings());
    let clicks = settings.find(|(range, _)| range.unit == Some(Unit::Clicks));
    // It is a whole number, and not a large one.
    #[allow(clippy::cast_possible_truncation)]
    clicks.map_or(0, |(_, (_, at))| at as i64)
}

fn clicks_now(n: usize, kind: Kind, sim: &Sim) -> Vec<Line> {
    let position = turned_to(kind);
    let knob = sim.built.knob(n);
    let at = knob.map_or(position, |knob| knob.click());
    let is_turning = knob.is_some_and(|knob| knob.is_turning());
    let [a, b] = knob.map_or([false; 2], |knob| knob.contacts());
    let wire = |is_closed| {
        let low = tr("low", "em baixo");
        let level = if is_closed {
            low
        } else {
            tr("high", "em cima")
        };
        level.to_owned()
    };
    vec![
        (
            tr("Click", "Clique"),
            if is_turning {
                format!("{at:+} → {position:+}")
            } else {
                format!("{at:+}")
            },
        ),
        ("CLK", wire(a)),
        ("DT", wire(b)),
    ]
}

fn answers_now(n: usize, kind: Kind, sim: &Sim) -> Vec<Line> {
    let one = |range: &Range| {
        let (digits, told) = (usize::from(range.decimals), kind.told(&range.name));
        let unit = match range.unit {
            Some(Unit::Celsius) => " °C",
            Some(Unit::Percent) => "%",
            _ => "",
        };
        format!("{:.digits$}{unit}", told.unwrap_or_default())
    };
    let tells: Vec<_> = kind.package().settings.iter().map(one).collect();
    let asked = sim.built.asked(n);
    let answered = asked.map_or(0, Asked::answered);
    let refused = asked.map_or(0, |a| a.too_short() + a.too_soon());
    let mut now = vec![
        (tr("It tells", "Ele informa"), tells.join(", ")),
        (tr("Answers given", "Respostas dadas"), answered.to_string()),
    ];
    if refused > 0 {
        let why = tr("Asked wrong", "Perguntas erradas");
        now.push((why, refused.to_string()));
    }
    now
}

fn time_now(n: usize, sim: &Sim) -> Vec<Line> {
    let Some(clock) = sim.built.clock(n) else {
        return Vec::new();
    };
    let stands = || tr("it stands still", "está parado").to_owned();
    vec![
        (
            tr("It shows", "Ele marca"),
            clock.shown().map_or_else(stands, date::told),
        ),
        (
            tr("Times read", "Vezes lido"),
            clock.asked().answered().to_string(),
        ),
    ]
}

fn pixels_now(n: usize, sim: &Sim) -> Vec<Line> {
    let Some(pixels) = sim.built.pixels(n) else {
        return Vec::new();
    };
    let colors = pixels.colors();
    let lit = colors.iter().filter(|color| **color != [0; 3]).count();
    let mut now = vec![
        (
            tr("Lights on", "Luzes acesas"),
            format!("{lit} {} {}", tr("of", "de"), colors.len()),
        ),
        (
            tr("Told to show", "Mandaram mostrar"),
            format!("{} ×", pixels.shows()),
        ),
    ];
    if let Some(high) = pixels.stray() {
        #[allow(clippy::cast_precision_loss)]
        let us = high.as_ps() as f64 / 1e6;
        let what = format!("{} ({us:.2} µs)", pixels.strays());
        now.push((tr("Pulses off time", "Pulsos fora do tempo"), what));
    }
    let names = [
        ["Light 1", "Luz 1"],
        ["Light 2", "Luz 2"],
        ["Light 3", "Luz 3"],
        ["Light 4", "Luz 4"],
        ["Light 5", "Luz 5"],
        ["Light 6", "Luz 6"],
        ["Light 7", "Luz 7"],
        ["Light 8", "Luz 8"],
    ];
    for ([english, portuguese], [red, green, blue]) in names.into_iter().zip(colors) {
        let color = format!("#{red:02x}{green:02x}{blue:02x}");
        now.push((tr(english, portuguese), color));
    }
    now
}

fn dots_now(n: usize, sim: &Sim) -> Vec<Line> {
    let panel = sim.built.panel(n);
    let is_on = panel.is_some_and(Panel::is_on);
    let count = panel.map_or(0, Panel::count);
    let level = panel.map_or(0.0, Panel::brightness);
    let glass = if is_on {
        tr("on", "ligada")
    } else {
        tr("off", "desligada")
    };
    vec![
        (tr("Glass", "Tela"), glass.to_owned()),
        (
            tr("Dots lit", "Pontos acesos"),
            format!("{count} {} 8192", tr("of", "de")),
        ),
        (tr("Brightness", "Brilho"), format!("{:.0}%", level * 100.0)),
    ]
}

fn picture_now(n: usize, sim: &Sim) -> Vec<Line> {
    let Some(picture) = sim.built.picture(n) else {
        return Vec::new();
    };
    let glass = if !picture.is_lit() {
        tr("no light behind it", "sem luz atrás")
    } else if picture.is_on() {
        tr("on", "ligada")
    } else {
        tr("white: nothing woke it", "branca: nada a acordou")
    };
    let mut now = vec![(tr("Glass", "Tela"), glass.to_owned())];
    if picture.is_on() {
        let [red, green, blue] = picture.ground();
        let ground = format!("#{red:02x}{green:02x}{blue:02x}");
        now.push((tr("Background", "Fundo"), ground));
        let drawn = picture.drawn().map_or(0, |(count, _)| count);
        let all = picture.across() * picture.down();
        let drawn = format!("{drawn} {} {all}", tr("of", "de"));
        now.push((tr("Dots drawn on it", "Pontos desenhados"), drawn));
    }
    now
}

fn stored_now(n: usize, kind: Kind, sim: &Sim) -> Vec<Line> {
    let volts = sim.voltage(n);
    let taken = sim.current(n) * volts.signum();
    let state = if taken > STILL {
        tr("filling", "enchendo")
    } else if taken < -STILL {
        tr("giving back", "devolvendo")
    } else {
        tr("at rest", "parado")
    };
    let farads = kind.capacitance().unwrap_or_default();
    let energy = quantity(farads * volts * volts / 2.0, "J");
    vec![
        (tr("State", "Estado"), state.to_owned()),
        (tr("Energy stored", "Energia guardada"), energy),
    ]
}

/// What the bits a part puts out are at, the last one first, and `None` while
/// the leg that lets go of them does. A bit is high above halfway from the
/// ground to the supply of the part.
pub(crate) fn outputs(sim: &Sim, n: usize, let_go_by: &str) -> Option<String> {
    let part = &sim.opened.project.parts[n];
    let volts = |leg: usize| {
        let net = part.legs.get(leg).and_then(|leg| sim.built.net(*leg));
        let volts = net.and_then(|net| sim.built.bench.voltage(net));
        volts.map_or(0.0, |volts| volts.0)
    };
    let names = part.kind.legs();
    let named = |name: &str| names.iter().position(|leg| *leg == name).map_or(0.0, volts);
    let half = f64::midpoint(named("GND"), named("VCC"));
    if named(let_go_by) > half {
        return None;
    }
    let bits = &part.kind.package().bits;
    let mut told = String::new();
    for (n, leg) in bits.iter().enumerate().rev() {
        told.push(if volts(*leg) > half { '1' } else { '0' });
        if n > 0 && n % 4 == 0 {
            told.push(' ');
        }
    }
    Some(told)
}

/// The voltage at a terminal, and the parts it reaches.
fn net_now(terminal: Terminal, sim: &Sim) -> Vec<(&'static str, String)> {
    let net = sim.built.net(terminal);
    let volts = net.and_then(|net| sim.built.bench.voltage(net));
    let volts = match (net, volts) {
        (None, _) => tr("nothing plugged in", "nada ligado").to_owned(),
        (_, None) => tr("floating: nothing holds it", "solto: nada segura").to_owned(),
        (_, Some(volts)) => quantity(volts.0, "V"),
    };
    let mut now = vec![(tr("Voltage", "Tensão"), volts)];
    let Some(net) = net else {
        return now;
    };
    let reaches = |leg: &Terminal| sim.built.net(*leg) == Some(net);
    let project = &sim.opened.project;
    let parts = project.parts.iter().filter(|p| p.legs.iter().any(reaches));
    let mut names: Vec<String> = parts.map(|p| p.id.clone()).collect();
    let ends = project.wires.iter().flat_map(|w| [w.from, w.to]);
    let ends = ends.chain(project.seats_in_use().map(|(pin, _)| pin));
    let mut pins: Vec<Terminal> = ends
        .filter(|end| {
            !matches!(
                end,
                Terminal::Hole { .. } | Terminal::Rail { .. } | Terminal::Loose(_)
            )
        })
        .filter(|end| *end != terminal && reaches(end))
        .collect();
    pins.sort_unstable();
    pins.dedup();
    names.extend(pins.iter().map(ToString::to_string));
    if !names.is_empty() {
        now.push((tr("Reaches", "Chega em"), names.join(", ")));
    }
    now
}

/// Puts in a text what a pin of a board gives when it is high, `{high}`, and
/// the number it measures that as, `{most}`.
fn of_pins(board: Board, words: &str) -> String {
    let (high, most) = if is_at_five(board) {
        ("5 V", "1023")
    } else {
        (tr("3.3 V", "3,3 V"), "4095")
    };
    words.replace("{high}", high).replace("{most}", most)
}

/// Whether the pins of a board are at 5 V, as those of an Uno.
fn is_at_five(board: Board) -> bool {
    board.logic().0 > 4.0
}

fn about_pin(board: Board, pin: Terminal) -> String {
    of_pins(board, &about_pin_of_any(board, pin))
}

fn about_pin_of_any(board: Board, pin: Terminal) -> String {
    let general = if is_at_five(board) {
        tr(
            "A pin the program controls. As an output it gives {high} or 0 V, up to about 20 mA. \
             As an input it tells whether what is on it is high or low.",
            "Um pino que o programa controla. Como saída, dá {high} ou 0 V, até uns 20 mA. Como \
             entrada, diz se o que está ligado nele está em nível alto ou baixo.",
        )
    } else {
        tr(
            "A pin the program controls. As an output it gives {high} or 0 V, up to about 20 mA. \
             As an input it tells whether what is on it is high or low. It takes no more than \
             {high}: 5 V on it would damage a real one.",
            "Um pino que o programa controla. Como saída, dá {high} ou 0 V, até uns 20 mA. Como \
             entrada, diz se o que está ligado nele está em nível alto ou baixo. Não aguenta mais \
             que {high}: 5 V nele estragaria um de verdade.",
        )
    };
    match pin {
        Terminal::Ground | Terminal::GroundAlso(_) => {
            return tr(
                "The 0 V everything is measured from. Current comes out of 5 V or of a pin, goes \
                 through the circuit and returns here: without this path, nothing works.",
                "O 0 V, de onde tudo é medido. A corrente sai do 5 V ou de um pino, passa pelo \
                 circuito e volta por aqui: sem esse caminho, nada funciona.",
            )
            .to_owned();
        }
        Terminal::Five | Terminal::FiveAlso(_) => {
            return tr(
                "5 V all the time, to power what you plug in. Joined straight to GND, it is a \
                 short circuit.",
                "5 V o tempo todo, pra alimentar o que você ligar. Ligado direto no GND, é um \
                 curto-circuito.",
            )
            .to_owned();
        }
        Terminal::Three => {
            return tr(
                "3.3 V all the time, for the parts that 5 V would burn. It gives much less \
                 current than the 5 V does.",
                "3,3 V o tempo todo, para as peças que o 5 V queimaria. Dá bem menos corrente do \
                 que o 5 V.",
            )
            .to_owned();
        }
        _ => {}
    }
    let chip = board.chip();
    let Some(its) = board.chip_pin(pin) else {
        return general.to_owned();
    };
    if !chip.is_digital(its) {
        return tr(
            "Measures a voltage from 0 to {high}, as the other analog pins do, and nothing else: it \
             is no digital pin.",
            "Mede uma tensão de 0 a {high}, como os outros pinos analógicos, e mais nada: não \
             funciona como pino digital.",
        )
        .to_owned();
    }
    let mut told = vec![if matches!(pin, Terminal::Analog(_)) {
        tr(
            "Measures a voltage from 0 to {high}, as a number from 0 to {most}: a knob, a light \
             sensor. It also works as a digital pin.",
            "Mede uma tensão de 0 a {high}, como um número de 0 a {most}: um potenciômetro, um \
             sensor de luz. Também funciona como pino digital.",
        )
    } else {
        general
    }];
    told.extend(also(board, pin, its));
    told.join(" ")
}

/// What a pin of a board can do besides, each in a sentence.
fn also(board: Board, pin: Terminal, its: PinId) -> Vec<&'static str> {
    let chip = board.chip();
    let mut told = Vec::new();
    if board.measures(pin) && !matches!(pin, Terminal::Analog(_)) {
        told.push(tr(
            "This one can also measure a voltage from 0 to {high}, as a number from 0 to {most}.",
            "Este também mede uma tensão de 0 a {high}, como um número de 0 a {most}.",
        ));
    }
    let talks = [board.listens(), board.prints()].contains(&pin);
    if talks && board.is_usb_inside() {
        told.push(tr(
            "This one is also Serial0, for a module that talks by a serial port. What Serial \
             prints goes by the USB, and is on no pin.",
            "Este também é a Serial0, pra um módulo que conversa por uma porta serial. O que a \
             Serial imprime vai pelo USB, e não está em pino nenhum.",
        ));
    } else if talks {
        told.push(tr(
            "This one is also the serial port, which talks to the computer: best left free.",
            "Este também é a porta serial, que conversa com o computador: melhor deixar livre.",
        ));
    } else if chip.talks(its) {
        told.push(tr(
            "This one is also part of another serial port, for a module that talks by one.",
            "Este também faz parte de outra porta serial, pra um módulo que conversa por uma.",
        ));
    }
    if chip.interrupts(its) {
        told.push(tr(
            "This one can also interrupt the program the moment something changes.",
            "Este também pode interromper o programa na hora em que algo muda.",
        ));
    }
    if chip.dims(its) {
        told.push(tr(
            "This one can also dim an LED or set the speed of a motor, by switching very fast \
             (PWM).",
            "Este também regula o brilho de um LED ou a velocidade de um motor, ligando e \
             desligando muito rápido (PWM).",
        ));
    }
    if board.two_wire().contains(&pin) {
        told.push(tr(
            "This one is also part of the I²C bus, for sensors and displays.",
            "Este também faz parte do barramento I²C, de sensores e displays.",
        ));
    }
    if board.spi().contains(&pin) {
        told.push(tr(
            "This one is also part of the SPI bus, for memory cards and screens.",
            "Este também faz parte do barramento SPI, de cartões de memória e telas.",
        ));
    }
    if board.light() == pin && board.lights_low() {
        told.push(tr(
            "This one also has the board's own LED on it, which lights while the pin is low.",
            "Neste também está o LED da própria placa, que acende com o pino em nível baixo.",
        ));
    } else if board.light() == pin {
        told.push(tr(
            "This one also has the board's own LED on it, marked L.",
            "Neste também está o LED da própria placa, marcado com L.",
        ));
    }
    told
}

/// The name of a pin that does nothing here, as it is printed on the board.
pub(crate) fn other_pin(name: &str) -> &str {
    // Its second one on a Nano.
    let name = if name == "RST2" { "RST" } else { name };
    name.split(' ').next().unwrap_or(name)
}

fn about_other_pin(board: Board, name: &str) -> String {
    let [sda, scl] = board.two_wire().map(|at| at.to_string());
    let told = match name {
        "VIN" => tr(
            "Where power comes in with no USB, 7 to 12 V. It goes through the regulator, and is \
             joined to the power jack on a board that has one.",
            "Por onde a energia entra sem o USB, de 7 a 12 V. Passa pelo regulador, e está ligado \
             ao conector de energia na placa que tem um.",
        ),
        "3V3" => tr(
            "3.3 V, for parts that 5 V would damage. It gives little current, about 50 mA.",
            "3,3 V, pra peças que o 5 V estragaria. Dá pouca corrente, uns 50 mA.",
        ),
        "RST" | "RST2" => tr(
            "Joined to GND, it restarts the program, as the button does.",
            "Ligado no GND, reinicia o programa, igual ao botão.",
        ),
        "IOREF" => tr(
            "Tells a board stacked on top which voltage the pins work at: 5 V here.",
            "Diz a uma placa encaixada em cima em que tensão os pinos trabalham: aqui, 5 V.",
        ),
        "AREF" => tr(
            "The voltage that counts as the highest for the analog pins, when 5 V is too much.",
            "A tensão que vale como máximo pros pinos analógicos, quando 5 V é demais.",
        ),
        "SDA" => tr(
            "The data line of the I²C bus, for sensors and displays. It is the same as {sda}.",
            "A linha de dados do barramento I²C, de sensores e displays. É o mesmo que o {sda}.",
        ),
        "SCL" => tr(
            "The clock line of the I²C bus, for sensors and displays. It is the same as {scl}.",
            "A linha de relógio do barramento I²C, de sensores e displays. É o mesmo que o {scl}.",
        ),
        _ => tr(
            "Goes nowhere: it is kept for later boards.",
            "Não vai a lugar nenhum: é reservado pra placas futuras.",
        ),
    };
    told.replace("{sda}", &sda).replace("{scl}", &scl)
}

fn about_hole(hole: Terminal) -> String {
    match hole {
        Terminal::Rail { plus, .. } => {
            let use_for = if plus {
                tr(
                    "The red line is for the positive side, such as 5 V.",
                    "A linha vermelha é pro positivo, como o 5 V.",
                )
            } else {
                tr("The blue line is for GND.", "A linha azul é pro GND.")
            };
            let joined = tr(
                "All the holes along this line are joined inside, from end to end, to spread power \
                 over the breadboard.",
                "Todos os furos desta linha são ligados por dentro, de ponta a ponta, pra levar a \
                 energia pela protoboard.",
            );
            format!("{joined} {use_for}")
        }
        Terminal::Hole { row, column } => {
            let (first, last) = if row < 5 { ('a', 'e') } else { ('f', 'j') };
            let joined = tr(
                "are joined inside. What goes into one is connected to whatever is in the others. \
                 The gap in the middle parts the two sides.",
                "são ligados por dentro. O que entra num deles fica conectado ao que estiver nos \
                 outros. O vão do meio separa os dois lados.",
            );
            let holes = tr("Holes", "Os furos");
            let to = tr("to", "a");
            format!("{holes} {first}{column} {to} {last}{column} {joined}")
        }
        _ => String::new(),
    }
}

/// What is told of something of a board, with the name of its chip, how much
/// that holds and how fast it goes.
fn of_board(board: Board, words: &str) -> String {
    let chip = board.chip();
    words
        .replace("{chip}", chip.called())
        .replace("{flash}", &(chip.flash() / 1024).to_string())
        .replace("{ram}", &(chip.ram() / 1024).to_string())
        .replace("{steps}", &(board.clock().0.get() / 1_000_000).to_string())
        .replace("{light}", board.light().to_string().trim_start_matches('D'))
}

/// What is always on the desk, as it is of a board: where one of 3.3 V is not
/// as an Uno, it has words of its own.
fn fixed_of(board: Board, thing: Thing) -> [String; 2] {
    let (name, about) = (!is_at_five(board))
        .then_some(thing)
        .and_then(of_three_volts)
        .unwrap_or_else(|| fixed(thing));
    [name, about].map(|words| of_board(board, words))
}

/// What is not on a board of 3.3 V as it is on an Uno.
fn of_three_volts(thing: Thing) -> Option<(&'static str, &'static str)> {
    Some(match thing {
        Thing::Crystal => (
            tr("Crystal", "Cristal"),
            tr(
                "Vibrates 40 million times a second, always at the same pace. From that beat the \
                 chip makes its own, and the one its radio needs.",
                "Vibra 40 milhões de vezes por segundo, sempre no mesmo ritmo. Dessa batida o \
                 chip faz a dele, e a que o rádio precisa.",
            ),
        ),
        Thing::Regulator => (
            tr("Voltage regulator", "Regulador de tensão"),
            tr(
                "Brings the 5 V of the USB down to the 3.3 V the chip and the 3V3 pin run on. \
                 What is left over becomes heat.",
                "Baixa o 5 V do USB para os 3,3 V do chip e do pino 3V3. O que sobra vira calor.",
            ),
        ),
        Thing::BoardLed => (
            tr("LED on pin {light}", "LED no pino {light}"),
            tr(
                "The board's own LED. It is joined to 3.3 V and not to GND: it lights while the \
                 program has pin {light} low, and is out while it has it high.",
                "O LED da própria placa. Ele está ligado no 3,3 V e não no GND: acende enquanto o \
                 programa deixa o pino {light} em nível baixo, e apaga em nível alto.",
            ),
        ),
        _ => return None,
    })
}

/// The name and the explanation of what is always on the desk.
fn fixed(thing: Thing) -> (&'static str, &'static str) {
    match thing {
        Thing::Chip => (
            tr("{chip} microcontroller", "Microcontrolador {chip}"),
            tr(
                "The brain. It runs your program, about {steps} million steps a second, reading and \
                 driving the pins. It holds {flash} KB of program and {ram} KB of memory. Here it \
                 runs the same compiled program a real one would.",
                "O cérebro. Roda o seu programa, uns {steps} milhões de passos por segundo, lendo e \
                 acionando os pinos. Guarda {flash} KB de programa e {ram} KB de memória. Aqui ele \
                 roda o mesmo programa compilado que rodaria num de verdade.",
            ),
        ),
        Thing::Breadboard => (
            tr("Breadboard", "Protoboard"),
            tr(
                "For building circuits with no soldering: parts and wires just plug in. Click on a \
                 hole to see which others it is joined to.",
                "Pra montar circuito sem solda: é só encaixar peças e fios. Clique num furo pra \
                 ver com quais outros ele é ligado.",
            ),
        ),
        Thing::Board => (
            tr("Board", "Placa"),
            tr(
                "Holds the microcontroller and what it needs to work: power, a clock, USB, and \
                 pins to plug things into. The lines are the copper that joins them.",
                "Reúne o microcontrolador e o que ele precisa pra funcionar: energia, relógio, USB \
                 e pinos pra ligar coisas. Os traços são o cobre que liga tudo.",
            ),
        ),
        Thing::Usb => (
            "USB",
            tr(
                "Joins the board to a computer: it powers the board and brings in new programs.",
                "Liga a placa no computador: alimenta a placa e recebe programas novos.",
            ),
        ),
        Thing::PowerJack => (
            tr("Power jack", "Conector de energia"),
            tr(
                "Powers the board from an adapter of 7 to 12 V, when there is no USB.",
                "Alimenta a placa com uma fonte de 7 a 12 V, quando não há USB.",
            ),
        ),
        Thing::Crystal => (
            tr("Crystal", "Cristal"),
            tr(
                "Vibrates 16 million times a second, always at the same pace: it is the beat the \
                 board works to, and what makes its timing exact.",
                "Vibra 16 milhões de vezes por segundo, sempre no mesmo ritmo: é a batida que a \
                 placa segue, e o que deixa a contagem de tempo exata.",
            ),
        ),
        Thing::Capacitor { input: true } => (
            tr("Input capacitor, 47 µF", "Capacitor de entrada, 47 µF"),
            tr(
                "Stores a little energy from the power jack and gives it back in an instant, so \
                 the regulator gets a steady voltage. The dark side of its top is the negative.",
                "Guarda um pouco da energia que vem do conector e devolve na hora, pro regulador \
                 receber uma tensão firme. O lado escuro em cima é o negativo.",
            ),
        ),
        Thing::Capacitor { input: false } => (
            tr("Output capacitor, 47 µF", "Capacitor de saída, 47 µF"),
            tr(
                "Holds the 5 V steady when something draws more current all of a sudden, such as \
                 a motor starting. The dark side of its top is the negative.",
                "Segura o 5 V firme quando algo puxa mais corrente de repente, tipo um motor \
                 ligando. O lado escuro em cima é o negativo.",
            ),
        ),
        Thing::Regulator => (
            tr("Voltage regulator", "Regulador de tensão"),
            tr(
                "Brings what comes in through the power jack down to a steady 5 V. What is left \
                 over becomes heat.",
                "Baixa o que entra pelo conector de energia pra 5 V firmes. O que sobra vira calor.",
            ),
        ),
        Thing::UsbChip => (
            tr("USB chip", "Chip do USB"),
            tr(
                "Translates between the computer's USB and the serial port of the microcontroller.",
                "Traduz entre o USB do computador e a porta serial do microcontrolador.",
            ),
        ),
        Thing::Tiny(n) => tiny(n),
        Thing::Screw(_) => (
            tr("Screw hole", "Furo de parafuso"),
            tr(
                "Fixes the board to a box or a base with a 3 mm screw. No copper comes near it.",
                "Prende a placa numa caixa ou base com um parafuso de 3 mm. Nenhum cobre passa \
                 perto dele.",
            ),
        ),
        Thing::Programming => (
            tr("Programming pins (ICSP)", "Pinos de gravação (ICSP)"),
            tr(
                "Write a program straight into the chip, with no USB. They are also the SPI bus.",
                "Gravam um programa direto no chip, sem passar pelo USB. São também o barramento \
                 SPI.",
            ),
        ),
        Thing::Reset => (
            tr("Reset button", "Botão de reset"),
            tr(
                "Restarts the program from the beginning. Here, use the round arrow at the top.",
                "Recomeça o programa do início. Aqui, use a seta redonda lá em cima.",
            ),
        ),
        Thing::BoardLed => (
            tr("LED L, on pin 13", "LED L, no pino 13"),
            tr(
                "The board's own LED: it lights when the program raises pin 13, so you can test \
                 something with nothing plugged in.",
                "O LED da própria placa: acende quando o programa liga o pino 13, e dá pra testar \
                 algo sem ligar nada.",
            ),
        ),
        Thing::PowerLed => (
            tr("LED ON", "LED ON"),
            tr(
                "Lit while the board has power.",
                "Fica aceso enquanto a placa tem energia.",
            ),
        ),
        Thing::SerialLed { sends: true } => (
            tr("LED TX", "LED TX"),
            tr(
                "Blinks as the board sends data to the computer, over USB.",
                "Pisca quando a placa manda dados pro computador, pelo USB.",
            ),
        ),
        Thing::SerialLed { sends: false } => (
            tr("LED RX", "LED RX"),
            tr(
                "Blinks as data comes from the computer, such as a new program.",
                "Pisca quando chegam dados do computador, tipo um programa novo.",
            ),
        ),
        Thing::Fuse => (
            tr("USB fuse", "Fusível do USB"),
            tr(
                "Cuts the power when something draws more than the computer can give, about \
                 500 mA, and works again once it cools. It protects the USB port.",
                "Corta a energia quando algo puxa mais do que o computador aguenta dar, uns \
                 500 mA, e volta sozinho quando esfria. Protege a porta USB.",
            ),
        ),
        Thing::Diode => (
            tr("Diode", "Diodo"),
            tr(
                "Lets current in from the power jack one way only: an adapter with its poles \
                 swapped does no harm.",
                "Só deixa a corrente do conector de energia entrar num sentido: uma fonte com os \
                 polos trocados não estraga nada.",
            ),
        ),
        Thing::PowerSwitch => (
            tr("Power selector", "Seletor de energia"),
            tr(
                "Picks where the board gets its power: from the jack when something is plugged in \
                 there, from the USB when not.",
                "Escolhe de onde vem a energia: do conector quando há uma fonte ligada nele, do \
                 USB quando não há.",
            ),
        ),
        Thing::Part(_)
        | Thing::Leg { .. }
        | Thing::Wire(_)
        | Thing::Pin(_)
        | Thing::OtherPin(_)
        | Thing::Hole(_) => ("", ""),
    }
}

/// Each of the tiny resistors and capacitors, in the order the board has them.
fn tiny(n: usize) -> (&'static str, &'static str) {
    match n {
        0 => (
            tr("Resistor of LED L, 1 kΩ", "Resistor do LED L, 1 kΩ"),
            tr(
                "Limits the current of the LED on pin 13. Without it, that LED would burn.",
                "Limita a corrente do LED do pino 13. Sem ele, esse LED queimaria.",
            ),
        ),
        1 => (
            tr("Resistor of LED TX, 1 kΩ", "Resistor do LED TX, 1 kΩ"),
            tr(
                "Limits the current of the LED that shows data leaving.",
                "Limita a corrente do LED que mostra os dados saindo.",
            ),
        ),
        2 => (
            tr("Resistor of LED RX, 1 kΩ", "Resistor do LED RX, 1 kΩ"),
            tr(
                "Limits the current of the LED that shows data arriving.",
                "Limita a corrente do LED que mostra os dados chegando.",
            ),
        ),
        3 => (
            tr("Chip capacitor, 100 nF", "Capacitor do chip, 100 nF"),
            tr(
                "A tiny reserve right beside the microcontroller. Each time the chip switches it \
                 needs a gulp of current, and takes it from here, too fast for it to come from \
                 far.",
                "Uma reserva minúscula colada no microcontrolador. Cada vez que o chip chaveia, \
                 ele precisa de um gole de corrente, e pega daqui, rápido demais pra vir de longe.",
            ),
        ),
        4 => (
            tr("Reset resistor, 10 kΩ", "Resistor do reset, 10 kΩ"),
            tr(
                "Keeps the reset pin at 5 V, so the chip does not restart by itself. The button \
                 wins over it and pulls the pin to GND.",
                "Mantém o pino de reset em 5 V, pro chip não reiniciar sozinho. O botão vence ele \
                 e puxa o pino pro GND.",
            ),
        ),
        5 => (
            tr("Resistor of LED ON, 1 kΩ", "Resistor do LED ON, 1 kΩ"),
            tr(
                "Limits the current of the LED that shows the board has power.",
                "Limita a corrente do LED que mostra que a placa tem energia.",
            ),
        ),
        6 => (
            tr("5 V capacitor, 100 nF", "Capacitor do 5 V, 100 nF"),
            tr(
                "Takes the fast noise out of the 5 V, which the large capacitors are too slow for.",
                "Tira o ruído rápido do 5 V, pro qual os capacitores grandes são lentos demais.",
            ),
        ),
        _ => (
            tr("Crystal capacitor, 22 pF", "Capacitor do cristal, 22 pF"),
            tr(
                "There are two, one on each leg of the crystal. They help it start to vibrate and \
                 keep it on the right pace.",
                "São dois, um em cada perna do cristal. Ajudam ele a começar a vibrar e a ficar no \
                 ritmo certo.",
            ),
        ),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use protobench_contracts::Span;

    use super::*;
    use crate::Opened;

    /// The blink of the examples, on a Nano.
    pub(crate) fn on_a_nano() -> Sim {
        let mut opened = Opened::blink().unwrap();
        let nano = Board::named("nano").unwrap();
        let there = protobench_arrange::change_board(&opened.project, nano);
        opened.project = there.unwrap().project;
        Sim::new(opened).unwrap()
    }

    fn terminal(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    #[test]
    fn everything_has_a_name_and_an_explanation() {
        let sim = Sim::new(Opened::blink().unwrap()).unwrap();
        let mut things = vec![
            Thing::Breadboard,
            Thing::Board,
            Thing::Usb,
            Thing::PowerJack,
            Thing::Chip,
            Thing::Crystal,
            Thing::Capacitor { input: true },
            Thing::Capacitor { input: false },
            Thing::Regulator,
            Thing::UsbChip,
            Thing::Screw(0),
            Thing::Programming,
            Thing::Reset,
            Thing::BoardLed,
            Thing::PowerLed,
            Thing::SerialLed { sends: true },
            Thing::SerialLed { sends: false },
            Thing::Fuse,
            Thing::Diode,
            Thing::PowerSwitch,
        ];
        things.extend((0..9).map(Thing::Tiny));
        things.extend((0..sim.opened.project.parts.len()).map(Thing::Part));
        things.extend((0..sim.opened.project.wires.len()).map(Thing::Wire));
        let pins = (0..14).map(Terminal::Digital);
        let pins = pins.chain((0..6).map(Terminal::Analog));
        things.extend(
            pins.chain([Terminal::Ground, Terminal::Five])
                .map(Thing::Pin),
        );
        let others = ["SCL", "SDA", "AREF", "NC", "IOREF", "RST", "3V3", "VIN"];
        things.extend(others.map(Thing::OtherPin));
        things.extend(["a1", "j30", "T+3", "B-9"].map(|h| Thing::Hole(terminal(h))));
        for thing in things {
            let explained = explain(thing, &sim);
            assert!(!explained.name.is_empty(), "{thing:?}");
            assert!(explained.about.len() > 20, "{thing:?}");
        }
    }

    #[test]
    fn each_pin_is_told_by_what_its_board_has_there() {
        let [uno, nano] = ["uno", "nano"].map(|id| Board::named(id).unwrap());
        let told = |board, pin: &str| about_pin(board, terminal(pin));
        let has = |pin: &str, english, portuguese| told(uno, pin).contains(tr(english, portuguese));
        for (pin, does) in [
            ("D0", "serial"),
            ("D3", "PWM"),
            ("D9", "PWM"),
            ("D11", "PWM"),
            ("D11", "SPI"),
            ("D13", "SPI"),
            ("A4", "I²C"),
            ("A5", "I²C"),
        ] {
            assert!(has(pin, does, does), "{pin}: {does}");
        }
        for (pin, does) in [("D4", "PWM"), ("D2", "PWM"), ("A3", "I²C"), ("D9", "SPI")] {
            assert!(!has(pin, does, does), "{pin}: {does}");
        }
        assert!(has("D2", "interrupt", "interromper") && has("D3", "interrupt", "interromper"));
        assert!(!has("D4", "interrupt", "interromper"));
        assert!(has("D13", "marked L", "marcado com L"));
        // With no port behind it, it measures and does nothing else.
        let digital = tr("no digital pin", "não funciona como pino digital");
        assert!(told(nano, "A7").contains(digital) && !told(nano, "A5").contains(digital));
        assert!(about_other_pin(uno, "SDA").contains("A4"));
        assert!(about_other_pin(uno, "SCL").contains("A5"));
    }

    #[test]
    fn it_says_what_goes_on_right_now() {
        let mut sim = Sim::new(Opened::blink().unwrap()).unwrap();
        sim.run_for(Span::from_ms(100));
        let value = |thing, at: usize| explain(thing, &sim).now[at].1.clone();
        assert_eq!(value(Thing::Part(1), 0), tr("lit", "aceso"));
        // The anode's column: the LED and its resistor.
        assert_eq!(value(Thing::Hole(terminal("a12")), 1), "R1, D1");
        assert_eq!(value(Thing::Hole(terminal("a12")), 0), "1.75 V");
        assert_eq!(value(Thing::Pin(terminal("D2")), 1), "S1");
        assert_eq!(value(Thing::Hole(terminal("a8")), 1), "R1, D8");
        let empty = value(Thing::Hole(terminal("a1")), 0);
        assert_eq!(empty, tr("nothing plugged in", "nada ligado"));
    }

    /// The turntable, a while after its button was pressed.
    fn turned(project: &str) -> Sim {
        let project = protobench_project::Project::read(project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        sim.run_for(Span::from_ms(50));
        sim.hold(Some(0));
        for ms in [100, 1_600] {
            sim.run_for(Span::from_ms(ms));
            sim.hold(None);
        }
        sim
    }

    #[test]
    fn it_says_how_a_stepper_goes_and_that_its_pins_are_swapped() {
        let mut examples = crate::EXAMPLES.iter();
        let ours = examples.find(|e| e.firmware == "turntable.hex").unwrap();
        let now = |sim: &Sim| explain(Thing::Part(1), sim).now;
        let good = now(&turned(ours.project));
        assert_eq!(good[0].1, "90°");
        assert_eq!(good[1].0, tr("Current", "Corrente"));

        // The two wires in the middle, one in the place of the other.
        let swapped = ours.project.replace("\"D9\"", "\"D?\"");
        let swapped = swapped
            .replace("\"D10\"", "\"D9\"")
            .replace("\"D?\"", "\"D10\"");
        let bad = now(&turned(&swapped));
        assert_ne!(bad[0].1, "90°");
        let said = |name: &str| bad.iter().find(|(is, _)| *is == name).map(|(_, at)| &**at);
        let against = tr("against each other", "uma contra a outra");
        assert_eq!(said(tr("Coils", "Bobinas")), Some(against));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_press_turns_the_turntable_on_the_bench() {
        use crate::app::tests::{picture, place, window};
        use egui_kittest::kittest::Queryable;

        let size = eframe::egui::vec2(1360.0, 860.0);
        let mut harness = window(size, eframe::egui::Theme::Light);
        harness.run_steps(4);
        harness.state_mut().sim.budget = f64::INFINITY;
        harness.state_mut().open_ours("turntable");
        harness.run_steps(4);
        let button = place(&harness, Thing::Part(0), size);
        harness.hover_at(button);
        harness.drag_at(button);
        harness.run_steps(8);
        harness.drop_at(button);
        let motor = place(&harness, Thing::Part(1), size);
        harness.hover_at(motor);
        harness.drag_at(motor);
        harness.drop_at(motor);
        harness.run_steps(110);
        picture(&mut harness, "turntable.png");
        assert_eq!(harness.state().sim.error, None);
        harness.get_by_label("90°");
    }

    #[test]
    fn it_says_what_a_shift_register_shows() {
        let chaser = crate::EXAMPLES
            .iter()
            .find(|e| e.firmware == "chaser.hex")
            .unwrap();
        let project = protobench_project::Project::read(chaser.project).unwrap();
        let program = Opened::program_called(&project.firmware).unwrap();
        let mut sim = Sim::new(Opened { project, program }).unwrap();
        let chip = Thing::Part(0);
        assert!(explain(chip, &sim).name.starts_with("U1"));
        // The light is on the third LED from 160 ms to 240 ms.
        sim.run_for(Span::from_ms(180));
        sim.run_for(Span::from_ms(40));
        let now = explain(chip, &sim).now;
        assert_eq!(now[0].1, "0000 0100");
        // The 6.65 mA of the LED, and the 50 µA it takes for itself.
        assert_eq!(now[1].1, "6.70 mA");
        assert_eq!(now[2].1, "5.00 V");
        // A wire says which leg of the chip it goes to.
        let wires = &sim.opened.project.wires;
        let tags: Vec<String> = (0..wires.len()).filter_map(|n| tag(n, &sim)).collect();
        assert_eq!(
            tags[..5],
            ["D11 – DS", "D13 – SHCP", "D10 – STCP", "Q0", "Q1"]
        );
    }

    #[test]
    fn a_nano_is_told_by_its_name_its_pins_and_their_columns() {
        let sim = on_a_nano();
        let project = &sim.opened.project;
        assert_eq!(name(Thing::Board, &sim), "Arduino Nano");
        for (thing, _) in sim.scene.board_pins() {
            let explained = explain(thing, &sim);
            assert!(!explained.name.is_empty(), "{thing:?}");
            assert!(explained.about.len() > 20, "{thing:?}");
        }
        assert_eq!(name(Thing::OtherPin("RST2"), &sim), "RST");
        // Those that only measure are not told as the others are.
        let about = |at: &str| explain(Thing::Pin(terminal(at)), &sim).about;
        assert_eq!(about("A6"), about("A7"));
        assert_ne!(about("A7"), about("A5"));
        // A hole of the column of a pin is that pin, with nothing in it too.
        let beside = project.plug(terminal("D9")).unwrap();
        let told = explain(Thing::Hole(beside), &sim).about;
        assert!(told.ends_with("D9."), "{told}");
        // And what is on it reaches the pin.
        let beside = project.plug(terminal("D8")).unwrap();
        let now = explain(Thing::Hole(beside), &sim).now;
        assert_eq!(now[1].1, "R1, D8");
    }
}

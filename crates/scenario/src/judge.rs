//! Whether what must be true is, and what is told of it when it is not.

use protobench_contracts::Time;
use protobench_library::Shows;
use protobench_project::{Built, Finding, Kind, Pick, Project, Record, Severity, Terminal, fill};

use crate::{
    amount::Unit,
    expect::{Check, Shade, Subject, Want, color_name, hex},
    ledger::{DARK, LIT, Ledger, Search, Track},
};

/// Through a buzzer that beeps by itself, in amperes: with more it is heard.
const LOUD: f64 = 0.008;
/// Up to this a pin of the chip reads low, and from the other high, in volts.
const LOW: f64 = 1.5;
const HIGH: f64 = 3.0;
/// Slower than this, in percent of its speed, a motor is stopped.
const STILL: f64 = 2.0;

/// The bench as it is now.
#[derive(Debug, Clone, Copy)]
pub struct View<'a> {
    /// What is on it, set as it is now.
    pub project: &'a Project,
    /// It, running.
    pub built: &'a Built,
    /// What was seen of the run.
    pub record: &'a Record,
    /// What is wrong with it.
    pub findings: &'a [Finding],
}

impl View<'_> {
    fn now(&self) -> Time {
        self.built.bench.now()
    }

    /// The voltage of a pin or of a leg; `None` when nothing holds it.
    fn volts(&self, at: Terminal) -> Option<f64> {
        let net = self.built.net(at)?;
        Some(self.built.bench.voltage(net)?.0)
    }

    /// What is wrong, or only what would break something.
    fn wrong(&self, subject: Subject) -> impl Iterator<Item = &Finding> {
        let all = self.findings.iter();
        all.filter(move |finding| {
            subject != Subject::Dangers || finding.severity == Severity::Breaks
        })
    }
}

/// How a light looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Look {
    Lit,
    Glowing,
    Dark,
}

fn look(amps: f64) -> Look {
    if amps > LIT {
        Look::Lit
    } else if amps < DARK {
        Look::Dark
    } else {
        Look::Glowing
    }
}

/// The segments that make each mark, A in the lowest bit. Where there is more
/// than one way to draw it, all of them.
const MARKS: [(char, &[u8]); 18] = [
    ('0', &[0x3f]),
    ('1', &[0x06, 0x30]),
    ('2', &[0x5b]),
    ('3', &[0x4f]),
    ('4', &[0x66]),
    ('5', &[0x6d]),
    ('6', &[0x7d, 0x7c]),
    ('7', &[0x07, 0x27]),
    ('8', &[0x7f]),
    ('9', &[0x6f, 0x67]),
    ('A', &[0x77, 0x5f]),
    ('B', &[0x7c]),
    ('C', &[0x39, 0x58]),
    ('D', &[0x5e]),
    ('E', &[0x79]),
    ('F', &[0x71]),
    ('-', &[0x40]),
    (' ', &[0x00]),
];

/// Whether these segments, with the point in the highest bit, are that mark.
fn is_mark(segments: u8, text: &str) -> bool {
    let (mark, point) = text
        .strip_suffix('.')
        .map_or((text, 0), |mark| (mark, 0x80));
    let mark = mark.chars().next().unwrap_or(' ');
    let found = MARKS.iter().find(|(known, _)| *known == mark);
    segments & 0x80 == point && found.is_some_and(|(_, ways)| ways.contains(&(segments & 0x7f)))
}

/// What a digit shows, for a person: the mark, or its segments.
fn mark(segments: u8) -> String {
    let shown = segments & 0x7f;
    let point = if segments & 0x80 == 0 { "" } else { "." };
    let found = MARKS.iter().find(|(_, ways)| ways.contains(&shown));
    if let Some((mark, _)) = found {
        return format!("{mark}{point}");
    }
    let lit = "ABCDEFG".chars().enumerate();
    let lit = lit.filter(|(n, _)| shown >> n & 1 == 1);
    lit.map(|(_, name)| name).collect::<String>() + point
}

/// What a check goes by, all of it as it is now.
struct Sight<'a> {
    ledger: &'a Ledger,
    view: &'a View<'a>,
    subject: Subject,
}

impl Sight<'_> {
    fn part(&self) -> Option<usize> {
        match self.subject {
            Subject::Part(part) => Some(part),
            _ => None,
        }
    }

    fn kind(&self) -> Option<Kind> {
        let part = self.view.project.parts.get(self.part()?)?;
        Some(part.kind)
    }

    fn track(&self) -> Option<&Track> {
        match self.subject {
            Subject::Part(part) => self.ledger.part(part),
            Subject::Pin(pin) => self.ledger.pin(pin),
            Subject::Led => Some(&self.ledger.led),
            _ => None,
        }
    }

    /// Something measured of the track, and nothing where there is none.
    fn of(&self, measure: impl Fn(&Ledger, &Track) -> f64) -> f64 {
        self.track()
            .map_or(0.0, |track| measure(self.ledger, track))
    }

    fn amps(&self) -> f64 {
        self.of(Ledger::amps)
    }

    /// The voltage across a part, or on a pin.
    fn volts(&self) -> f64 {
        self.of(Ledger::volts)
    }

    fn light(&self) -> f64 {
        self.of(Ledger::light)
    }

    fn peak(&self) -> f64 {
        self.of(|_, track| track.peak)
    }

    /// Which of the lights of a part are lit, the first in the lowest bit.
    fn ways(&self) -> u8 {
        let is_lit = |way| self.of(|ledger, track| ledger.way(track, way)) > LIT;
        (0..8).map(|way| u8::from(is_lit(way)) << way).sum()
    }

    fn color(&self) -> [bool; 3] {
        if let Some(picture) = self.picture() {
            let ground = if picture.is_lit() {
                picture.ground()
            } else {
                [0; 3]
            };
            // What is under half of the brightest only tints it.
            let half = ground.iter().max().map_or(0, |most| most / 2);
            return ground.map(|part| part > half);
        }
        let ways = self.ways();
        [0, 1, 2].map(|way| ways >> way & 1 == 1)
    }

    /// The colors of a strip, from its first light.
    fn colors(&self) -> Vec<[u8; 3]> {
        let pixels = self.part().and_then(|part| self.view.built.pixels(part));
        pixels.map_or_else(Vec::new, |pixels| pixels.colors().to_vec())
    }

    fn lines(&self) -> Vec<String> {
        let screen = self.part().and_then(|part| self.view.built.screen(part));
        screen.map_or_else(Vec::new, |screen| screen.lines().to_vec())
    }

    /// How many dots are lit, or drawn over the colour of most.
    fn dots(&self) -> u32 {
        if let Some(picture) = self.picture() {
            return picture.drawn().map_or(0, |(count, _)| count);
        }
        let panel = self.part().and_then(|part| self.view.built.panel(part));
        let panel = panel.filter(|panel| panel.is_on());
        panel.map_or(0, protobench_project::Panel::count)
    }

    fn picture(&self) -> Option<protobench_project::Picture> {
        self.view.built.picture(self.part()?)
    }

    fn shows(&self, what: Shows) -> bool {
        let kind = self.kind();
        kind.is_some_and(|kind| kind.package().shows.contains(&what))
    }

    /// How it looks to an eye.
    fn look(&self) -> Look {
        let is_lit = if self.kind().is_some_and(|kind| kind.package().has_screen()) {
            let screen = self.part().and_then(|part| self.view.built.screen(part));
            screen.is_some_and(protobench_project::Screen::is_lit)
        } else if self.shows(Shows::Dots) {
            self.dots() > 0
        } else if let Some(picture) = self.picture() {
            picture.is_lit()
        } else if self.shows(Shows::Colors) {
            self.colors().iter().any(|color| *color != [0; 3])
        } else {
            return look(self.light());
        };
        if is_lit { Look::Lit } else { Look::Dark }
    }

    fn blinks(&self) -> Option<f64> {
        self.track()?.blinks(self.view.now())
    }

    fn pulses(&self) -> Option<(f64, f64)> {
        self.track()?.pulses(self.view.now())
    }

    /// For how much of the time a pin is high, in percent.
    fn duty(&self) -> f64 {
        let share = self.pulses().map(|(_, share)| share);
        share.unwrap_or_else(|| self.of(Ledger::high)) * 100.0
    }

    /// The level a pin was at for all of the last millisecond, if it was at
    /// one.
    fn level(&self) -> Option<bool> {
        let Subject::Pin(pin) = self.subject else {
            return None;
        };
        let volts = self.view.volts(pin)?;
        let last = self.track()?.last;
        if volts >= HIGH && last.on == last.span {
            return Some(true);
        }
        (volts <= LOW && last.on.as_ps() == 0).then_some(false)
    }

    fn angle(&self) -> f64 {
        let part = self.part().unwrap_or(usize::MAX);
        self.view.built.moves(part).angle
    }

    fn speed(&self) -> f64 {
        let part = self.part().unwrap_or(usize::MAX);
        self.view.built.moves(part).speed() * 100.0
    }

    fn is_pulled(&self) -> bool {
        let part = self.part().unwrap_or(usize::MAX);
        self.view.built.moves(part).is_pulled
    }

    /// The note a passive buzzer is given.
    fn note(&self) -> Option<f64> {
        let tone = self.part().and_then(|part| self.view.built.tone(part))?;
        tone.hertz(self.view.now())
    }

    fn is_heard(&self) -> bool {
        if self.shows(Shows::Note) {
            self.note().is_some()
        } else {
            self.light() > LOUD
        }
    }

    /// The outputs of a shift register, from the last to the first; `None`
    /// while it lets go of them.
    fn outputs(&self) -> Option<[bool; 8]> {
        let part = self.view.project.parts.get(self.part()?)?;
        let at = |name: &str| {
            let leg = part.kind.legs().iter().position(|leg| *leg == name);
            let leg = leg.and_then(|leg| part.legs.get(leg));
            let volts = leg.and_then(|leg| self.view.volts(*leg));
            volts.unwrap_or(0.0)
        };
        let half = f64::midpoint(at("GND"), at("VCC"));
        let is_high = |n: usize| at(&format!("Q{n}")) > half;
        (at("OE") <= half).then(|| std::array::from_fn(|n| is_high(7 - n)))
    }

    fn is_burning(&self) -> bool {
        self.part().is_some_and(|part| self.view.record.burns(part))
    }

    /// The names of what is wrong.
    fn wrong(&self) -> Vec<String> {
        let all = self.view.wrong(self.subject);
        all.map(|finding| finding.id(self.view.project)).collect()
    }
}

impl Check {
    /// Whether it is true now. `search` is how far it got in what the board
    /// said, and is its own from when it begins to be asked.
    pub(crate) fn holds(&self, ledger: &Ledger, view: &View<'_>, search: &mut Search) -> bool {
        let sight = self.sight(ledger, view);
        match &self.want {
            Want::Lit => sight.look() == Look::Lit,
            Want::Dark => sight.look() == Look::Dark,
            Want::Blinking => sight.blinks().is_some(),
            Want::Blinks(goal) => sight.blinks().is_some_and(|hertz| goal.holds(hertz)),
            Want::Color(goal) => sight.color() == *goal,
            Want::Colors(goal) => {
                let colors = sight.colors();
                let mut pairs = goal.iter().zip(&colors);
                goal.len() <= colors.len() && pairs.all(|(goal, color)| goal.is(*color))
            }
            Want::Shows(goal) => {
                let lines = sight.lines();
                match &goal[..] {
                    [one] => lines.iter().any(|line| one.is_in(line)),
                    all => all.iter().zip(&lines).all(|(goal, line)| goal.is_in(line)),
                }
            }
            Want::Digit(goal) => is_mark(sight.ways(), goal),
            Want::Dots(goal) => goal.holds(f64::from(sight.dots())),
            Want::Angle(goal) => goal.holds(sight.angle()),
            Want::Turning => sight.speed() > STILL,
            Want::Stopped => sight.speed() <= STILL,
            Want::Speed(goal) => goal.holds(sight.speed()),
            Want::Pulled => sight.is_pulled(),
            Want::Released => !sight.is_pulled(),
            Want::Sounding => sight.is_heard(),
            Want::Silent => !sight.is_heard(),
            Want::Sounds(goal) => sight.note().is_some_and(|hertz| goal.holds(hertz)),
            Want::Outputs(goal) => sight.outputs().is_some_and(|outputs| {
                let mut pairs = goal.iter().zip(outputs);
                pairs.all(|(goal, is_high)| goal.is_none_or(|goal| goal == is_high))
            }),
            Want::High => sight.level() == Some(true),
            Want::Low => sight.level() == Some(false),
            Want::Floating => match self.subject {
                Subject::Pin(pin) => view.volts(pin).is_none(),
                _ => false,
            },
            Want::Duty(goal) => goal.holds(sight.duty()),
            Want::Frequency(goal) => sight.pulses().is_some_and(|(hertz, _)| goal.holds(hertz)),
            Want::Current(goal) => goal.holds(sight.amps()),
            Want::Peak(goal) => goal.holds(sight.peak()),
            Want::Voltage(goal) => goal.holds(sight.volts()),
            Want::Burning => sight.is_burning(),
            Want::Prints(goal) => ledger.serial.seek(goal, search),
            Want::PrintsNot(text) => {
                // Once said, it is said.
                let text = std::slice::from_ref(text);
                search.found == 0 && !ledger.serial.seek(text, search)
            }
            Want::Nothing => sight.wrong().is_empty(),
            Want::Found(name) => {
                let is_it = |id: &String| id == name || id.split(':').next() == Some(name.as_str());
                sight.wrong().iter().any(is_it)
            }
        }
    }

    fn sight<'a>(&self, ledger: &'a Ledger, view: &'a View<'a>) -> Sight<'a> {
        Sight {
            ledger,
            view,
            subject: self.subject,
        }
    }

    /// What should be true, as a sentence with no end.
    pub(crate) fn expected(&self, pick: Pick) -> String {
        let should = |want: String| {
            let text = pick("{name} should {want}", "{name} deveria {want}");
            fill(text, &[("name", &self.name), ("want", &want)])
        };
        let one = |english, portuguese| should(pick(english, portuguese).to_owned());
        let with = |english, portuguese, value: &str| {
            should(fill(pick(english, portuguese), &[("value", value)]))
        };
        match &self.want {
            Want::Lit => one("be lit", "estar aceso"),
            Want::Dark => one("be dark", "estar apagado"),
            Want::Blinking => one("be blinking", "estar piscando"),
            Want::Blinks(goal) => with(
                "blink at {value}",
                "piscar a {value}",
                &goal.words(Unit::Hertz, pick),
            ),
            Want::Color(goal) => with("be {value}", "estar {value}", color_name(*goal)),
            Want::Colors(goal) => {
                let names: Vec<String> = goal.iter().copied().map(Shade::name).collect();
                with("show {value}", "mostrar {value}", &names.join(" "))
            }
            Want::Shows(goal) => {
                let lines: Vec<String> = goal.iter().map(|p| format!("\"{}\"", p.text)).collect();
                with("show {value}", "mostrar {value}", &lines.join(", "))
            }
            Want::Digit(goal) => with("show {value}", "mostrar {value}", &format!("\"{goal}\"")),
            Want::Dots(goal) => with(
                "have {value} dots lit",
                "ter {value} pontos acesos",
                &goal.words(Unit::Dots, pick),
            ),
            Want::Angle(goal) => with(
                "be at {value}",
                "estar em {value}",
                &goal.words(Unit::Degrees, pick),
            ),
            Want::Turning => one("be turning", "estar girando"),
            Want::Stopped => one("be stopped", "estar parado"),
            Want::Speed(goal) => with(
                "turn at {value} of its speed",
                "girar a {value} da velocidade",
                &goal.words(Unit::Percent, pick),
            ),
            Want::Pulled => one("be pulled", "estar atracado"),
            Want::Released => one("be released", "estar solto"),
            Want::Sounding => one("be sounding", "estar tocando"),
            Want::Silent => one("be silent", "estar em silêncio"),
            Want::Sounds(goal) => with(
                "sound at {value}",
                "tocar a {value}",
                &goal.words(Unit::Hertz, pick),
            ),
            Want::Outputs(goal) => {
                let bits = goal.iter().map(|bit| match bit {
                    Some(true) => '1',
                    Some(false) => '0',
                    None => 'x',
                });
                let bits: String = bits.collect();
                with("have {value} on Q7 to Q0", "ter {value} do Q7 ao Q0", &bits)
            }
            Want::High => one("be high", "estar em nível alto"),
            Want::Low => one("be low", "estar em nível baixo"),
            Want::Floating => one("be held by nothing", "não estar preso a nada"),
            Want::Duty(goal) => with(
                "be high for {value} of the time",
                "ficar em nível alto {value} do tempo",
                &goal.words(Unit::Percent, pick),
            ),
            Want::Frequency(goal) => with(
                "go up and down at {value}",
                "subir e descer a {value}",
                &goal.words(Unit::Hertz, pick),
            ),
            Want::Current(goal) => with(
                "have {value} through it",
                "ter {value} passando por ele",
                &goal.words(Unit::Amperes, pick),
            ),
            Want::Peak(goal) => with(
                "peak at {value}",
                "ter um pico de {value}",
                &goal.words(Unit::Amperes, pick),
            ),
            Want::Voltage(goal) => with(
                "be at {value}",
                "estar com {value}",
                &goal.words(Unit::Volts, pick),
            ),
            Want::Burning => one("take more than it takes", "receber mais do que aguenta"),
            Want::Prints(goal) => {
                let texts: Vec<String> = goal.iter().map(|p| format!("\"{}\"", p.text)).collect();
                let text = pick(
                    "the board should say {value}",
                    "a placa deveria dizer {value}",
                );
                let then = pick(", then ", ", depois ");
                fill(text, &[("value", &texts.join(then))])
            }
            Want::PrintsNot(goal) => fill(
                pick(
                    "the board should not say \"{value}\"",
                    "a placa não deveria dizer \"{value}\"",
                ),
                &[("value", &goal.text)],
            ),
            Want::Nothing if self.subject == Subject::Dangers => pick(
                "nothing should be about to break",
                "nada deveria estar pra estragar",
            )
            .to_owned(),
            Want::Nothing => pick(
                "there should be no problem",
                "não deveria haver nenhum problema",
            )
            .to_owned(),
            Want::Found(name) => fill(
                pick(
                    "there should be the problem {value}",
                    "deveria haver o problema {value}",
                ),
                &[("value", name)],
            ),
        }
    }

    /// What there is in its place now, as a sentence with no end.
    pub(crate) fn seen(&self, ledger: &Ledger, view: &View<'_>, pick: Pick) -> String {
        let sight = self.sight(ledger, view);
        let one = |english, portuguese| pick(english, portuguese).to_owned();
        let with =
            |english, portuguese, value: &str| fill(pick(english, portuguese), &[("value", value)]);
        match &self.want {
            Want::Lit | Want::Dark => {
                let is_lamp = sight.kind().is_none_or(|kind| kind.package().lights > 0);
                let said = match sight.look() {
                    Look::Lit => one("it was lit", "estava aceso"),
                    Look::Glowing => one("it only glowed", "só brilhava fraquinho"),
                    Look::Dark => one("it was dark", "estava apagado"),
                };
                if !is_lamp {
                    return said;
                }
                let amps = Unit::Amperes.tell(sight.light());
                said + &with(", with {value} through it", ", com {value} passando", &amps)
            }
            Want::Blinking | Want::Blinks(_) => match (sight.blinks(), sight.look()) {
                (Some(hertz), _) => {
                    let hertz = Unit::Hertz.tell(hertz);
                    with("it blinked at {value}", "piscava a {value}", &hertz)
                }
                (None, Look::Dark) => one(
                    "it was dark, and did not come on often enough to be a blink",
                    "estava apagado, e não acendeu vezes o bastante pra ser um pisca",
                ),
                (None, _) => one(
                    "it was on, and did not go off and on often enough to be a blink",
                    "estava aceso, e não apagou e acendeu vezes o bastante pra ser um pisca",
                ),
            },
            Want::Color(_) => with(
                "it was {value}",
                "estava {value}",
                color_name(sight.color()),
            ),
            Want::Colors(_) => {
                let colors: Vec<String> = sight.colors().into_iter().map(hex).collect();
                with("it showed {value}", "mostrava {value}", &colors.join(" "))
            }
            Want::Shows(_) => {
                let lines = sight.lines();
                let lines: Vec<String> = lines.iter().map(|line| format!("|{line}|")).collect();
                with("it showed {value}", "mostrava {value}", &lines.join(" "))
            }
            Want::Digit(_) => {
                let shown = format!("\"{}\"", mark(sight.ways()));
                with("it showed {value}", "mostrava {value}", &shown)
            }
            Want::Dots(_) => {
                let dots = sight.dots().to_string();
                with("it had {value}", "tinha {value}", &dots)
            }
            Want::Angle(_) => {
                let angle = Unit::Degrees.tell(sight.angle());
                with("it was at {value}", "estava em {value}", &angle)
            }
            Want::Turning | Want::Stopped | Want::Speed(_) => {
                let speed = Unit::Percent.tell(sight.speed());
                with(
                    "it turned at {value} of its speed",
                    "girava a {value} da velocidade",
                    &speed,
                )
            }
            Want::Pulled | Want::Released => {
                if sight.is_pulled() {
                    one("it was pulled", "estava atracado")
                } else {
                    one("it was released", "estava solto")
                }
            }
            Want::Sounding | Want::Silent | Want::Sounds(_) => match sight.note() {
                Some(hertz) => {
                    let hertz = Unit::Hertz.tell(hertz);
                    with("it sounded at {value}", "tocava a {value}", &hertz)
                }
                None if sight.is_heard() => one("it was sounding", "estava tocando"),
                None => one("it was silent", "estava em silêncio"),
            },
            Want::Outputs(_) => match sight.outputs() {
                Some(outputs) => {
                    let bits = outputs.map(|is_high| if is_high { '1' } else { '0' });
                    with("it had {value}", "tinha {value}", &String::from_iter(bits))
                }
                None => one(
                    "its outputs were let go of, by OE",
                    "as saídas estavam soltas, pelo OE",
                ),
            },
            Want::High | Want::Low | Want::Floating => self.level(&sight, pick),
            Want::Duty(_) => {
                let duty = Unit::Percent.tell(sight.duty());
                with(
                    "it was high for {value} of the time",
                    "ficava em nível alto {value} do tempo",
                    &duty,
                )
            }
            Want::Frequency(_) => match sight.pulses() {
                Some((hertz, _)) => {
                    let hertz = Unit::Hertz.tell(hertz);
                    with(
                        "it went up and down at {value}",
                        "subia e descia a {value}",
                        &hertz,
                    )
                }
                None => one(
                    "it did not go up and down often enough to tell",
                    "não subiu e desceu vezes o bastante pra dizer",
                ),
            },
            Want::Current(_) => {
                let amps = Unit::Amperes.tell(sight.amps());
                with("it had {value}", "tinha {value}", &amps)
            }
            Want::Peak(_) => {
                let amps = Unit::Amperes.tell(sight.peak());
                with("it peaked at {value}", "teve um pico de {value}", &amps)
            }
            Want::Voltage(_) => {
                let volts = Unit::Volts.tell(sight.volts());
                with("it was at {value}", "estava com {value}", &volts)
            }
            Want::Burning => one("it took no more than it takes", "não passou do que aguenta"),
            Want::Prints(_) => match ledger.serial.since() {
                (0, _) => one("it said nothing more", "ela não disse mais nada"),
                (1, last) => with(
                    "it only said \"{value}\"",
                    "ela só disse \"{value}\"",
                    &last.unwrap_or_default(),
                ),
                (count, last) => {
                    let text = pick(
                        "none of what it said was that, and the last of {count} lines was \"{last}\"",
                        "nada do que ela disse era isso, e a última de {count} linhas foi \"{last}\"",
                    );
                    let last = last.unwrap_or_default();
                    fill(text, &[("count", &count.to_string()), ("last", &last)])
                }
            },
            Want::PrintsNot(_) => one("it did", "ela disse"),
            Want::Nothing => match view.wrong(self.subject).next() {
                Some(finding) => {
                    let words = finding.words(view.project, pick, |part| &part.id);
                    format!("{} {}", words.what, words.cure)
                }
                None => one("there was none", "não havia nenhum"),
            },
            Want::Found(_) => {
                let wrong = sight.wrong();
                if wrong.is_empty() {
                    one("there was none", "não havia nenhum")
                } else {
                    with("there was {value}", "havia {value}", &wrong.join(", "))
                }
            }
        }
    }

    /// What a pin was at.
    fn level(&self, sight: &Sight<'_>, pick: Pick) -> String {
        if let Some((hertz, _)) = sight.pulses() {
            let text = pick(
                "it went up and down at {hertz}, high for {duty} of the time",
                "subia e descia a {hertz}, em nível alto {duty} do tempo",
            );
            let hertz = Unit::Hertz.tell(hertz);
            let duty = Unit::Percent.tell(sight.duty());
            return fill(text, &[("hertz", &hertz), ("duty", &duty)]);
        }
        let volts = match self.subject {
            Subject::Pin(pin) => sight.view.volts(pin),
            _ => None,
        };
        let Some(volts) = volts else {
            return pick("nothing held it", "nada o segurava").to_owned();
        };
        let text = if volts >= HIGH {
            pick(
                "it was high, at {volts}",
                "estava em nível alto, com {volts}",
            )
        } else if volts <= LOW {
            pick(
                "it was low, at {volts}",
                "estava em nível baixo, com {volts}",
            )
        } else {
            pick(
                "it was in between, at {volts}",
                "estava no meio do caminho, com {volts}",
            )
        };
        fill(text, &[("volts", &Unit::Volts.tell(volts))])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_digit_is_known_by_any_way_of_drawing_it() {
        for (segments, text, is) in [
            (0x4f, "3", true),
            (0x7c, "6", true),
            (0x7d, "6", true),
            (0xcf, "3.", true),
            (0xcf, "3", false),
            (0x4f, "3.", false),
            (0x00, "", true),
            (0x80, ".", true),
            (0x40, "-", true),
            (0x40, "8", false),
        ] {
            assert_eq!(is_mark(segments, text), is, "{segments:x} {text:?}");
        }
        assert_eq!(mark(0xcf), "3.");
        assert_eq!(mark(0x01), "A");
    }
}

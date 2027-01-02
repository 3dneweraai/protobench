//! Testing the wiring of the real board, and comparing it with the simulated
//! one, in the panel of the real board. The board is visited on its port, and
//! what it brought back is worked out here, a little in each frame.

use std::{
    sync::mpsc::{Receiver, TryRecvError},
    time::Duration,
};

use eframe::egui::{self, Align, Align2, Label, RichText, Stroke, Ui, vec2};
use protobench_flash::{Failure as Unsent, Image, Problem};
use protobench_project::{Project, Terminal};
use protobench_selftest::{
    Failure, Heard, Judge, Left, Plan, Refusal, Verdict,
    compare::{
        Levels, Likely, Line, Lines, NoShadow, Parting, Pin, Twin, Used, by_levels, by_text,
        first_apart, pairs, pins, shadow,
    },
    visit::{After, Stage, Stopped},
};

use super::{
    errand::{At, Brought, Errand, HANDFUL, STARTS, Word},
    letter,
    marks::{Spot, among, named, row, spots},
    name, parting, waves,
};
use crate::{
    Opened,
    app::App,
    board::{Board, Trouble, tick, title, told, trouble_said, usual, verdict, way, way_to},
    text::tr,
    theme::{self, Tokens, icon},
};

/// How long the pins of the two boards are compared for.
const PINS: Duration = Duration::from_secs(5);
/// How long what the two print is: a program that prints often does so every
/// second or two.
const WORDS: Duration = Duration::from_secs(8);
/// How much the simulated board does in a frame, in handfuls: some more than
/// the real one, which has to be written to first.
const GOES: usize = 2;
/// About how many things a test tries.
const ROUND: usize = 60;
/// Of what may be wrong at one place, how many are told.
const MOST: usize = 4;

/// What is asked of the real board.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asked {
    /// Whether it is wired as the project says.
    Wiring,
    /// Whether it does what the simulated one does.
    Twin,
}

/// What the panel keeps of it.
#[derive(Debug, Default)]
pub(super) struct Selftest {
    pub(super) job: Option<Job>,
    pub(super) came: Option<Came>,
    /// Whether what there is to see just changed, and may be out of sight.
    pub(super) is_fresh: bool,
}

/// What came of the last one, and the project it was about.
#[derive(Debug)]
pub(super) struct Came {
    pub(super) project: Project,
    /// What the board was left with, if it was visited.
    after: Option<After>,
    what: Result<Told, Halt>,
}

/// What a real board told.
#[derive(Debug)]
enum Told {
    Wiring {
        verdict: Verdict,
        /// The pins that were only half tested.
        left: Vec<(Terminal, Left)>,
        /// What the board said, to be told on.
        heard: Heard,
    },
    Pins {
        likely: Likely,
        pins: Vec<Pin>,
        /// How the pins of the real one and of the simulated one went.
        went: Box<[Levels; 2]>,
    },
    Words {
        likely: Likely,
        /// All that the real one and the simulated one printed.
        said: [Vec<Line>; 2],
        /// The line of the real board and that of the simulated one, where
        /// they part.
        apart: Option<[Option<String>; 2]>,
    },
}

/// Why there is nothing to tell.
#[derive(Debug)]
enum Halt {
    /// This circuit is not tested.
    Refused(Refusal),
    /// The two cannot be compared.
    NoShadow(NoShadow),
    /// The simulated board stopped, or makes no circuit.
    Halted,
    /// The board told nothing of its pins.
    Mute,
    /// The talk with the test program broke off.
    Unheard(Failure),
    /// The port, or sending a program.
    Trouble(Trouble),
}

/// One that is going on.
#[derive(Debug)]
pub(super) struct Job {
    port: String,
    project: Project,
    /// The program the board is left with.
    own: Image,
    /// What the board is to be visited for, until it is.
    errand: Option<Errand>,
    words: Option<Receiver<Word>>,
    at: Option<At>,
    after: Option<After>,
    does: Does,
}

#[derive(Debug)]
enum Does {
    Wiring {
        plan: Plan,
        /// Once the board said what it feels.
        judge: Option<Box<Judge>>,
        heard: Heard,
        /// How many things it tried. It goes round more than once, and nobody
        /// knows how often before the end.
        tried: usize,
    },
    Twin(Box<Race>),
}

/// The simulated board, which does the same as the real one.
#[derive(Debug)]
struct Race {
    twin: Twin,
    said: Said,
    /// It stopped for good.
    is_out: bool,
    real: Option<Real>,
}

/// What the simulated board is compared by.
#[derive(Debug)]
enum Said {
    Pins {
        used: Vec<Used>,
        levels: Levels,
    },
    Words {
        lines: Lines,
        /// When its first word came.
        first: Option<Duration>,
        /// Whether the speed it talks at is known, and the real one was
        /// visited to hear it.
        is_asked: bool,
    },
}

/// What the real one did.
#[derive(Debug)]
enum Real {
    Levels(Levels),
    Lines(Lines),
}

impl From<Stopped> for Halt {
    fn from(why: Stopped) -> Self {
        match why {
            Stopped::Unsent(failure) => Self::Trouble(Trouble::Failed(failure)),
            Stopped::Unheard(failure) => Self::Unheard(failure),
            _ => Self::Trouble(halfway()),
        }
    }
}

/// It ended with no word of why, which it never does by itself.
fn halfway() -> Trouble {
    Trouble::Failed(Unsent {
        problem: Problem::Stopped,
        is_halfway: true,
    })
}

fn unsent(problem: Problem) -> Halt {
    Halt::Trouble(Trouble::Failed(Unsent {
        problem,
        is_halfway: false,
    }))
}

impl Race {
    /// How long it goes for: what it prints counts from its first word.
    fn until(&self) -> Duration {
        match &self.said {
            Said::Pins { .. } => PINS,
            Said::Words { first, .. } => first.unwrap_or(STARTS) + WORDS,
        }
    }

    fn is_done(&self) -> bool {
        self.is_out || self.twin.clock() >= self.until()
    }

    /// Goes on for a frame.
    fn go(&mut self) {
        for _ in 0..GOES {
            if self.is_done() {
                return;
            }
            let Some(bytes) = self.twin.go(HANDFUL) else {
                self.is_out = true;
                return;
            };
            match &mut self.said {
                Said::Pins { levels, .. } => levels.hear(&bytes),
                Said::Words { lines, first, .. } if !bytes.is_empty() => {
                    let now = self.twin.clock();
                    let since = now.saturating_sub(*first.get_or_insert(now));
                    lines.hear(since, &bytes);
                }
                Said::Words { .. } => {}
            }
        }
    }

    /// The speed to hear the real one at, once, as soon as the simulated one
    /// set its own.
    fn asks(&mut self) -> Option<u32> {
        let framing = self.twin.built().serial.framing();
        let is_known = framing.sends || self.twin.clock() >= STARTS;
        match &mut self.said {
            Said::Words { is_asked, .. } if is_known && !*is_asked => {
                *is_asked = true;
                Some(usual(framing.baud()))
            }
            _ => None,
        }
    }

    /// Whether the real board was not troubled yet, and need not be.
    fn is_lost(&self) -> bool {
        let waits = matches!(
            self.said,
            Said::Words {
                is_asked: false,
                ..
            }
        );
        self.is_out && waits
    }

    /// Where the two part.
    fn told(&self, real: &Real) -> Result<Told, Halt> {
        if self.is_out {
            return Err(Halt::Halted);
        }
        match (real, &self.said) {
            (Real::Levels(real), Said::Pins { used, levels }) => {
                if real.time().is_zero() {
                    return Err(Halt::Mute);
                }
                let pins = pins(real, levels, used);
                Ok(Told::Pins {
                    likely: by_levels(&pins),
                    pins,
                    went: Box::new([real.clone(), levels.clone()]),
                })
            }
            (Real::Lines(real), Said::Words { lines, .. }) => {
                let pairs = pairs(real.all(), lines.all());
                let likely = by_text(real, lines, &pairs);
                let apart = first_apart(&pairs).and_then(|n| pairs.get(n));
                let apart = apart.filter(|_| likely != Likely::Same);
                let text = |all: &[Line], n: Option<usize>| {
                    let line = n.and_then(|n| all.get(n));
                    line.map(|line| line.text.trim_end().to_owned())
                };
                let apart = apart.map(|pair| {
                    [
                        text(real.all(), pair.real),
                        text(lines.all(), pair.simulated),
                    ]
                });
                Ok(Told::Words {
                    likely,
                    said: [real.all().to_vec(), lines.all().to_vec()],
                    apart,
                })
            }
            _ => Err(Halt::Halted),
        }
    }
}

impl Job {
    /// Makes ready to ask this of the board on a port. What cannot be is told
    /// before the port is touched.
    fn new(asked: Asked, project: &Project, program: &[u16], port: &str) -> Result<Self, Halt> {
        let way = way_to(project.board).ok_or(Halt::Refused(Refusal::Chip))?;
        let own = Image::from_words(way, program).map_err(unsent)?;
        let (does, errand) = match asked {
            Asked::Wiring => {
                let plan = Plan::new(project).map_err(Halt::Refused)?;
                let errand = Errand::Feel {
                    plan: plan.clone(),
                    own: own.clone(),
                };
                (
                    Does::Wiring {
                        plan,
                        judge: None,
                        heard: Heard::default(),
                        tried: 0,
                    },
                    Some(errand),
                )
            }
            Asked::Twin => race(project, program, &own)?,
        };
        Ok(Self {
            port: port.to_owned(),
            project: project.clone(),
            own,
            errand,
            words: None,
            at: None,
            after: None,
            does,
        })
    }

    /// Takes in what came from the port since the last frame. Answers once the
    /// visit is over.
    fn hear(&mut self) -> Option<Result<Brought, Trouble>> {
        let words = self.words.as_ref()?;
        let over = loop {
            match words.try_recv() {
                Ok(Word::At(at)) => self.at = Some(at),
                Ok(Word::Over(over)) => break over,
                Err(TryRecvError::Empty) => return None,
                Err(TryRecvError::Disconnected) => break Err(halfway()),
            }
        };
        self.words = None;
        Some(over)
    }

    /// Keeps what a visit brought.
    fn keep(&mut self, brought: Brought) -> Result<(), Halt> {
        match (brought, &mut self.does) {
            (
                Brought::Felt(visit),
                Does::Wiring {
                    plan, judge, heard, ..
                },
            ) => {
                self.after = Some(visit.left);
                *heard = visit.heard?;
                let made = Judge::new(&self.project, plan, heard.clone());
                *judge = Some(Box::new(made.ok_or(Halt::Halted)?));
            }
            (Brought::Seen(visit), Does::Twin(race)) => {
                self.after = Some(visit.left);
                race.real = Some(Real::Levels(visit.heard?));
            }
            (Brought::Said(lines), Does::Twin(race)) => {
                self.after = Some(After::Returned);
                race.real = Some(Real::Lines(lines));
            }
            _ => return Err(Halt::Trouble(halfway())),
        }
        Ok(())
    }

    /// Goes on for a frame. Answers once it is over.
    fn go(&mut self, board: &mut Board, ctx: &egui::Context) -> Option<Result<Told, Halt>> {
        if let Some(over) = self.hear() {
            board.is_back();
            if let Err(halt) = over.map_err(Halt::Trouble).and_then(|it| self.keep(it)) {
                return Some(Err(halt));
            }
        }
        let told = match &mut self.does {
            Does::Wiring {
                plan,
                judge,
                heard,
                tried,
            } => {
                let verdict = judge.as_mut().and_then(|judge| {
                    *tried += 1;
                    judge.step()
                });
                verdict.map(|verdict| {
                    let left = plan.left().to_vec();
                    let heard = std::mem::take(heard);
                    Ok(Told::Wiring {
                        verdict,
                        left,
                        heard,
                    })
                })
            }
            Does::Twin(race) => {
                race.go();
                if race.is_lost() {
                    return Some(Err(Halt::Halted));
                }
                if let Some(baud) = race.asks() {
                    self.errand = Some(Errand::Hear {
                        own: self.own.clone(),
                        baud,
                        time: WORDS,
                    });
                }
                let is_done = race.is_done();
                let real = race.real.as_ref().filter(|_| is_done);
                real.map(|real| race.told(real))
            }
        };
        if !board.is_busy()
            && let Some(errand) = self.errand.take()
        {
            self.words = Some(board.visit(ctx, &self.port, errand));
        }
        told
    }

    /// How much of it is behind, from 0 to 1, what is being done, and how far
    /// that is.
    fn way(&self) -> (f32, &'static str, String) {
        let among = tr("of", "de");
        if let Does::Wiring {
            judge: Some(judge),
            tried,
            ..
        } = &self.does
        {
            let (done, of) = judge.progress();
            let doing = tr(
                "Working out what the board felt",
                "Interpretando o que a placa sentiu",
            );
            let words = format!("{done} {among} {of}");
            // Always on, and never at the end before it is.
            let part = 0.82 + 0.17 * share(*tried, tried + ROUND);
            return (part, doing, words);
        }
        match self.at {
            None => {
                let doing = tr("Getting ready", "Preparando");
                (0.0, doing, String::new())
            }
            Some(At::Stage(Stage::Sending(at))) => {
                let (part, words) = told(at);
                let doing = tr(
                    "A program goes to the board",
                    "Um programa vai para a placa",
                );
                (0.25 * part, doing, words)
            }
            Some(At::Stage(Stage::Asking(done, of))) => {
                let doing = tr("Feeling the wires", "Sentindo os fios");
                let words = format!("{done} {among} {of}");
                (0.25 + 0.3 * share(done, of), doing, words)
            }
            Some(At::Stage(Stage::Returning(at))) => {
                let (part, words) = told(at);
                let doing = tr(
                    "The program of the project goes back",
                    "O programa do projeto volta para a placa",
                );
                (0.55 + 0.25 * part, doing, words)
            }
            Some(At::Heard(done, of)) => {
                let doing = tr("Watching the board", "Observando a placa");
                let (done, of) = (done.as_secs_f32(), of.as_secs_f32());
                let words = format!("{done:.1} s {among} {of:.1} s");
                (0.25 + 0.3 * (done / of.max(0.1)).min(1.0), doing, words)
            }
            Some(_) => {
                let doing = tr("Talking to the board", "Conversando com a placa");
                (0.25, doing, String::new())
            }
        }
    }
}

// There are some hundreds of either.
#[allow(clippy::cast_precision_loss)]
fn share(done: usize, of: usize) -> f32 {
    (done as f32 / of.max(1) as f32).min(1.0)
}

/// The simulated board on its mark, and what the real one is visited for, when
/// that is known already.
fn race(project: &Project, program: &[u16], own: &Image) -> Result<(Does, Option<Errand>), Halt> {
    let (twin, said, errand) = match shadow(project, program) {
        Ok(shadow) => {
            let errand = Errand::Watch {
                shadow: Image::from_words(own.way(), &shadow.program).map_err(unsent)?,
                own: own.clone(),
                time: PINS,
            };
            let said = Said::Pins {
                used: shadow.used,
                levels: Levels::default(),
            };
            (Twin::new(project, &shadow.program), said, Some(errand))
        }
        Err(NoShadow::Serial) => {
            let said = Said::Words {
                lines: Lines::default(),
                first: None,
                is_asked: false,
            };
            (Twin::new(project, program), said, None)
        }
        Err(why) => return Err(Halt::NoShadow(why)),
    };
    let race = Race {
        twin: twin.ok_or(Halt::Halted)?,
        said,
        is_out: false,
        real: None,
    };
    Ok((Does::Twin(Box::new(race)), errand))
}

impl Came {
    /// What came of it, in a sentence.
    fn title(&self) -> String {
        let title = match &self.what {
            Ok(Told::Wiring { verdict, .. }) => {
                if verdict.is_blind(&self.project) {
                    tr(
                        "The board feels nothing of this yet.",
                        "A placa ainda não sente nada disto.",
                    )
                } else if matches!(verdict, Verdict::Right { .. }) {
                    tr(
                        "All that the board can feel is wired as the project says.",
                        "Tudo o que a placa consegue sentir está montado como no projeto.",
                    )
                } else {
                    tr(
                        "The board is not wired as the project says.",
                        "A placa não está montada como no projeto.",
                    )
                }
            }
            Ok(Told::Pins { likely, .. } | Told::Words { likely, .. }) => return likely.words(tr),
            Err(Halt::Refused(_)) => tr(
                "This circuit is not tested.",
                "Este circuito não dá para testar.",
            ),
            Err(Halt::NoShadow(_)) => tr(
                "These two cannot be compared.",
                "Não dá para comparar as duas.",
            ),
            Err(Halt::Halted) => tr("The simulated board stopped.", "A placa simulada parou."),
            Err(Halt::Mute) => tr(
                "The board told nothing of its pins.",
                "A placa não disse nada dos pinos.",
            ),
            Err(Halt::Unheard(_)) => tr("The test stopped half way.", "O teste parou no meio."),
            Err(Halt::Trouble(trouble)) => return format!("{}.", title(trouble)),
        };
        title.to_owned()
    }

    /// Whether it says nothing, right or wrong, of what is on the table.
    fn is_blind(&self) -> bool {
        match &self.what {
            Ok(Told::Wiring { verdict, .. }) => verdict.is_blind(&self.project),
            _ => false,
        }
    }

    /// Whether the real board is as it should be.
    fn is_right(&self) -> bool {
        match &self.what {
            Ok(Told::Wiring { verdict, .. }) => matches!(verdict, Verdict::Right { .. }),
            Ok(Told::Pins { likely, .. } | Told::Words { likely, .. }) => *likely == Likely::Same,
            Err(_) => false,
        }
    }

    /// Each place of the project where the real board is not as it should be,
    /// and what is told of it.
    pub(super) fn places(&self) -> Vec<(Vec<Spot>, String)> {
        match &self.what {
            Ok(Told::Wiring {
                verdict: Verdict::Wrong { found, unexplained },
                ..
            }) => {
                let found = found.iter().filter_map(|found| {
                    let first = found.may_be.first()?;
                    Some((spots(first), first.words(&self.project, tr, name)))
                });
                let words = tr(
                    "Something is not right at {pin}.",
                    "Há alguma coisa errada em {pin}.",
                );
                let others = unexplained.iter().map(|pin| {
                    let words = words.replace("{pin}", &pin.to_string());
                    (vec![Spot::At(*pin)], words)
                });
                found.chain(others).collect()
            }
            Ok(Told::Pins { pins, .. }) => {
                let apart = pins.iter().filter(|pin| pin.parting != Parting::Same);
                let apart = apart.map(|pin| {
                    let words = format!("{}: {}.", pin.pin, parting(pin.parting, tr));
                    (vec![Spot::At(pin.pin)], words)
                });
                apart.collect()
            }
            _ => Vec::new(),
        }
    }

    /// All that the real board did, for who makes Protobench. Nothing where no
    /// board was asked.
    fn letter(&self) -> Option<String> {
        Some(match &self.what {
            Ok(Told::Wiring { verdict, heard, .. }) => {
                letter::wiring(&self.project, verdict, heard)
            }
            Ok(Told::Pins {
                likely, pins, went, ..
            }) => letter::pins(*likely, pins, &went[0], &went[1]),
            Ok(Told::Words { likely, said, .. }) => letter::words(*likely, &said[0], &said[1]),
            Err(Halt::Mute) => letter::halted("the board told nothing of its pins"),
            Err(Halt::Unheard(failure)) => letter::halted(&format!("{failure:?}")),
            Err(Halt::Trouble(trouble)) => letter::trouble(trouble),
            Err(Halt::Refused(_) | Halt::NoShadow(_) | Halt::Halted) => return None,
        })
    }

    /// Answers the place that is asked to be shown on the bench.
    fn draw(&self, ui: &mut Ui, t: Tokens) -> Option<Vec<Spot>> {
        let mut asked = None;
        if let Err(Halt::Trouble(trouble)) = &self.what {
            trouble_said(ui, t, trouble);
        } else {
            verdict(ui, &self.title(), t.ink, |painter, at| {
                if self.is_blind() {
                    let dash = [at - vec2(5.0, 0.0), at + vec2(5.0, 0.0)];
                    painter.line_segment(dash, Stroke::new(2.0, t.ink_dim));
                } else if self.is_right() {
                    tick(painter, at, t.ok);
                } else {
                    let ink = if self.what.is_ok() { t.warn } else { t.danger };
                    let center = Align2::CENTER_CENTER;
                    painter.text(at, center, icon::WARNING, theme::icons(16.0), ink);
                }
            });
        }
        match &self.what {
            Ok(Told::Wiring { verdict, left, .. }) => {
                asked = self.wiring(ui, t, verdict);
                for (pin, why) in left {
                    let half = tr(
                        "{pin} is only half tested.",
                        "{pin} é testado só pela metade.",
                    );
                    let half = half.replace("{pin}", &pin.to_string());
                    aside(ui, t, &format!("{half} {}", why.words(tr)));
                }
                let limit = tr(
                    "A board feels only what gets to its pins: a wire between two holes that no \
                     pin reaches is not tested.",
                    "A placa só sente o que chega nos pinos dela: um fio entre dois furos que \
                     nenhum pino alcança não é testado.",
                );
                aside(ui, t, limit);
            }
            Ok(Told::Pins { pins, .. }) => {
                let apart = pins.iter().filter(|pin| pin.parting != Parting::Same);
                for pin in apart {
                    let at = vec![Spot::At(pin.pin)];
                    let is_asked = row(ui, t, &named(&at, &self.project), |ui| {
                        ui.label(theme::figure(pin.pin.to_string(), 12.0, t.ink));
                        aside(ui, t, &parting(pin.parting, tr));
                    });
                    if is_asked {
                        asked = Some(at);
                    }
                }
            }
            Ok(Told::Words { apart, .. }) => {
                if let Some(apart) = apart {
                    lines(ui, t, apart);
                }
            }
            Err(halt) => {
                if let Some(cure) = self.cure(halt) {
                    ui.label(RichText::new(cure).color(t.ink_dim));
                }
            }
        }
        self.left(ui, t);
        asked
    }

    /// What to do about it, when there is no telling.
    fn cure(&self, halt: &Halt) -> Option<String> {
        Some(match halt {
            Halt::Refused(why) => why.words(&self.project, tr, name),
            Halt::NoShadow(why) => why.words(tr).to_owned(),
            Halt::Halted => tr(
                "Run the project on the bench, and see to what is wrong there first.",
                "Rode o projeto na bancada e resolva primeiro o que está errado lá.",
            )
            .to_owned(),
            Halt::Mute => tr(
                "See that nothing is on pins 0 and 1, and compare again.",
                "Veja se não há nada nos pinos 0 e 1 e compare de novo.",
            )
            .to_owned(),
            Halt::Unheard(why) => why.words(tr).to_owned(),
            // It was said with its cure.
            Halt::Trouble(_) => return None,
        })
    }

    /// What is wrong on the table, or what cannot be told of it. Answers the
    /// place that is asked to be shown on the bench.
    fn wiring(&self, ui: &mut Ui, t: Tokens, verdict: &Verdict) -> Option<Vec<Spot>> {
        let project = &self.project;
        let mut asked = None;
        match verdict {
            _ if verdict.is_blind(project) => aside(
                ui,
                t,
                tr(
                    "What is wired does not change what gets to its pins. With more of it built, \
                     ask again.",
                    "O que está ligado não muda o que chega nos pinos dela. Com mais coisas \
                     montadas, pergunte de novo.",
                ),
            ),
            Verdict::Right {
                unfelt_parts,
                unfelt_wires,
            } => {
                let parts = unfelt_parts.iter().filter_map(|n| project.parts.get(*n));
                let parts = parts.map(|part| name(part).to_owned());
                let wires = unfelt_wires.iter().filter_map(|n| project.wires.get(*n));
                let wires = wires.map(|wire| {
                    tr("the wire from {from} to {to}", "o fio de {from} para {to}")
                        .replace("{from}", &wire.from.to_string())
                        .replace("{to}", &wire.to.to_string())
                });
                let unfelt: Vec<String> = parts.chain(wires).collect();
                if !unfelt.is_empty() {
                    let words = tr(
                        "It cannot tell whether these are there:",
                        "Ela não consegue dizer se estes estão lá:",
                    );
                    aside(ui, t, &format!("{words} {}.", unfelt.join(", ")));
                }
            }
            Verdict::Wrong { found, unexplained } => {
                for found in found {
                    let [first, others @ ..] = &found.may_be[..] else {
                        continue;
                    };
                    let at = spots(first);
                    let is_asked = row(ui, t, &named(&at, project), |ui| {
                        let first = first.words(project, tr, name);
                        ui.label(RichText::new(first).color(t.ink));
                        if others.is_empty() {
                            return;
                        }
                        ui.add_space(2.0);
                        let or = tr("Or, which feels the same:", "Ou, que dá na mesma:");
                        aside(ui, t, or);
                        for other in others.iter().take(MOST - 1) {
                            aside(ui, t, &format!("· {}", other.words(project, tr, name)));
                        }
                        let more = others.len().saturating_sub(MOST - 1);
                        if more > 0 {
                            let words = tr("· and {n} more", "· e mais {n}");
                            aside(ui, t, &words.replace("{n}", &more.to_string()));
                        }
                    });
                    if is_asked {
                        asked = Some(at);
                    }
                }
                if !unexplained.is_empty() {
                    let pins: Vec<String> = unexplained.iter().map(ToString::to_string).collect();
                    let words = tr(
                        "Something else is not right at {pins}. Look at what is wired there, or \
                         put the rest right and test again.",
                        "Há mais alguma coisa errada em {pins}. Veja o que está ligado ali, ou \
                         arrume o resto e teste de novo.",
                    );
                    let words = words.replace("{pins}", &pins.join(", "));
                    ui.label(RichText::new(words).color(t.ink_dim));
                }
            }
            _ => {}
        }
        asked
    }

    /// What the board was left with.
    fn left(&self, ui: &mut Ui, t: Tokens) {
        let Some(after) = &self.after else {
            return;
        };
        let (words, ink) = match after {
            After::Untouched => (
                tr(
                    "The board was left as it was.",
                    "A placa ficou como estava.",
                ),
                t.ink_dim,
            ),
            After::Returned => (
                tr(
                    "The program of the project is on the board, and running.",
                    "O programa do projeto está na placa, e rodando.",
                ),
                t.ink_dim,
            ),
            _ => (
                tr(
                    "The program of the project did not get back to the board. Send it again.",
                    "O programa do projeto não voltou para a placa. Envie de novo.",
                ),
                t.warn,
            ),
        };
        ui.label(RichText::new(words).font(theme::regular(11.5)).color(ink));
    }
}

/// Something smaller to know.
fn aside(ui: &mut Ui, t: Tokens, words: &str) {
    let words = RichText::new(words).font(theme::regular(11.5));
    ui.add(Label::new(words.color(t.ink_dim)).wrap());
}

/// One thing of a few, apart from the others.
fn card(ui: &mut Ui, t: Tokens, add: impl FnOnce(&mut Ui)) {
    let frame = egui::Frame::new()
        .fill(t.inset)
        .corner_radius(8)
        .inner_margin(10);
    frame.show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.spacing_mut().item_spacing.y = 3.0;
        add(ui);
    });
}

/// The button that tells of it: what is right on the table and said to be
/// wrong is for us to mend.
fn tells(ui: &mut Ui, t: Tokens) -> bool {
    ui.add_space(4.0);
    let name = tr("Report this", "Relatar isto");
    let tell = theme::button_as_tall(ui, theme::FINGER, name, t.ink, |painter, at, ink| {
        let center = Align2::CENTER_CENTER;
        painter.text(at, center, icon::INFO, theme::icons(15.0), ink);
    });
    let about = tr(
        "If all is right on the table, the fault may be ours. You see what goes before it does",
        "Se está tudo certo na mesa, a falha pode ser nossa. Você vê o que vai antes de ir",
    );
    tell.on_hover_text(about).clicked()
}

/// The button that takes the marks off the bench, once all was put right.
fn forget(ui: &mut Ui, t: Tokens) -> bool {
    let name = tr("Clear the marks", "Limpar as marcas");
    let clear = theme::button_as_tall(ui, theme::FINGER, name, t.ink_dim, |painter, at, ink| {
        let center = Align2::CENTER_CENTER;
        painter.text(at, center, icon::CLOSE, theme::icons(15.0), ink);
    });
    let about = tr(
        "Forgets what the board said, and takes the marks off the bench",
        "Esquece o que a placa disse e tira as marcas da bancada",
    );
    clear.on_hover_text(about).clicked()
}

/// The line where the two part, as each has it.
fn lines(ui: &mut Ui, t: Tokens, apart: &[Option<String>; 2]) {
    let names = [tr("Real", "De verdade"), tr("Simulated", "Simulada")];
    card(ui, t, |ui| {
        for (name, line) in names.into_iter().zip(apart) {
            aside(ui, t, name);
            let text = line.as_deref().unwrap_or(tr("(nothing)", "(nada)"));
            let ink = if line.is_some() { t.ink } else { t.ink_dim };
            let text = theme::figure(text, 12.0, ink);
            ui.add(Label::new(text).truncate());
        }
    });
}

impl App {
    /// Goes on with what is asked of the real board, whatever shows.
    pub(crate) fn selftest_frame(&mut self, ctx: &egui::Context) {
        let Some(mut job) = self.states.get_mut::<Selftest>().job.take() else {
            return;
        };
        ctx.request_repaint();
        let what = job.go(self.states.get_mut::<Board>(), ctx);
        let Some(what) = what else {
            self.states.get_mut::<Selftest>().job = Some(job);
            return;
        };
        let came = Came {
            project: job.project,
            after: job.after,
            what,
        };
        if !self.shows_board() && !self.is_checking() {
            self.tell(&came.title());
        }
        let state = self.states.get_mut::<Selftest>();
        (state.came, state.is_fresh) = (Some(came), true);
    }

    /// Asks this of the board on a port.
    fn selftest_ask(&mut self, ctx: &egui::Context, asked: Asked, port: &str) {
        let opened = self.sim.opened.clone();
        self.selftest_begin(ctx, asked, &opened, port);
    }

    fn selftest_begin(&mut self, ctx: &egui::Context, asked: Asked, opened: &Opened, port: &str) {
        let begun = Job::new(asked, &opened.project, &opened.program, port);
        let state = self.states.get_mut::<Selftest>();
        state.is_fresh = true;
        match begun {
            Ok(job) => (state.job, state.came) = (Some(job), None),
            Err(halt) => {
                state.came = Some(Came {
                    project: opened.project.clone(),
                    after: None,
                    what: Err(halt),
                });
            }
        }
        ctx.request_repaint();
    }

    /// In the panel of the real board: what can be asked of the one on this
    /// port, and what came of it.
    pub(crate) fn selftest_section(&mut self, ui: &mut Ui, t: Tokens, port: &str) {
        theme::rule(ui);
        let title = tr("Is it built like this one?", "Está montada como esta?");
        ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.ink));
        let words = tr(
            "Another program runs on the board for some seconds, and then the one of this project \
             stays there.",
            "Outro programa roda na placa por alguns segundos, e depois o deste projeto fica nela.",
        );
        aside(ui, t, words);
        if self.states.get::<Selftest>().job.is_none() {
            ui.add_space(2.0);
            let name = tr("Test the wiring", "Testar a montagem");
            let about = tr(
                "Feels what is wired to each pin, and tells what is not as in the project",
                "Sente o que está ligado em cada pino e diz o que não está como no projeto",
            );
            let test = theme::button_as_tall(ui, theme::FINGER, name, t.ink, |painter, at, ink| {
                let center = Align2::CENTER_CENTER;
                painter.text(at, center, icon::WIRE, theme::icons(15.0), ink);
            });
            if test.on_hover_text(about).clicked() {
                self.selftest_ask(ui.ctx(), Asked::Wiring, port);
            }
            let name = tr("Compare with the simulated one", "Comparar com a simulada");
            let about = tr(
                "Runs the program on both boards, and tells where they part",
                "Roda o programa nas duas placas e diz onde elas se separam",
            );
            let compare = theme::button_as_tall(ui, theme::FINGER, name, t.ink, waves);
            if compare.on_hover_text(about).clicked() {
                self.selftest_ask(ui.ctx(), Asked::Twin, port);
            }
        }
        self.selftest_shown(ui, t, None);
    }

    /// What the real board did the last time it was asked something, for a
    /// report. Nothing if it was not.
    pub(crate) fn selftest_letter(&self) -> Option<String> {
        let came = self.states.get::<Selftest>().came.as_ref();
        came.and_then(Came::letter)
    }

    /// For a circuit that is only built up to here: whether that much of it is
    /// right on the board of this port. The program is the one that is left
    /// there. Answers whether it is being asked now.
    pub(crate) fn selftest_so_far(&mut self, ui: &mut Ui, so_far: &Opened, port: &str) {
        let t = theme::of(ui);
        let state = self.states.get_mut::<Selftest>();
        if state.job.is_none() {
            let came = state.came.as_ref();
            if came.is_some_and(|came| came.project != so_far.project) {
                // It was of less of it, or of another.
                state.came = None;
            }
            let name = if state.came.is_some() {
                tr("Test again", "Testar de novo")
            } else {
                tr("Test the wiring", "Testar a montagem")
            };
            let wide = ui.available_width();
            if theme::main_button_as_wide(ui, icon::WIRE, name, wide).clicked() {
                self.selftest_begin(ui.ctx(), Asked::Wiring, so_far, port);
            }
        }
        self.selftest_shown(ui, t, Some(&so_far.project));
    }

    /// How far it is, or what came of it. It is about `project`, or else about
    /// what is on the bench.
    pub(crate) fn selftest_shown(&mut self, ui: &mut Ui, t: Tokens, project: Option<&Project>) {
        let state = self.states.get_mut::<Selftest>();
        if state.job.is_none() && state.came.is_none() {
            return;
        }
        ui.add_space(4.0);
        if std::mem::take(&mut state.is_fresh) {
            // It may be under what shows of the panel, on a phone.
            ui.scroll_to_cursor(Some(Align::Min));
        }
        if let Some(job) = &state.job {
            let (part, doing, words) = job.way();
            ui.label(RichText::new(doing).font(theme::medium(13.0)).color(t.ink));
            way(ui, t, part, words);
        } else if let Some(came) = &state.came {
            let asked = came.draw(ui, t);
            let is_told = !came.is_right() && came.letter().is_some();
            if is_told && tells(ui, t) {
                self.ask_to_tell_of_board();
                return;
            }
            let whole = &self.sim.opened.project;
            if came.project == *project.unwrap_or(whole) {
                let is_marked = !came.places().is_empty();
                if let Some(at) = asked.map(|at| among(&at, &came.project, whole)) {
                    self.selftest_go_to(&at);
                }
                if is_marked && forget(ui, t) {
                    self.states.get_mut::<Selftest>().came = None;
                }
            } else {
                let words = tr(
                    "The project changed after that.",
                    "O projeto mudou depois disso.",
                );
                let words = RichText::new(words).font(theme::regular(11.5));
                ui.label(words.color(t.warn));
            }
        }
    }
}

#[cfg(test)]
pub(crate) mod tests;

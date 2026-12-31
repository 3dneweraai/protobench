//! What most likely makes a real board and the simulated one part, from how
//! they do.

use std::time::Duration;

use protobench_project::{Pick, Terminal};

use super::{
    Levels, Like, Lines, Pair, Parting, Used,
    text::{Line, numbers},
};
use crate::protocol::pin_of;

/// Lines, or numbers, that are enough to tell a rule from chance.
const ENOUGH: usize = 3;

/// What makes two boards part.
#[derive(Debug, Clone, Copy, PartialEq)]
#[non_exhaustive]
pub enum Likely {
    /// Nothing: they do the same.
    Same,
    /// There is not enough to go by yet.
    Early,
    /// The real one says nothing.
    Quiet,
    /// What the real one says is no text: its speed is not that of the port.
    Garbled,
    /// They do the same, and the real one takes longer, or less long.
    Timing {
        /// How much longer: 0.1 is a tenth.
        by: f64,
    },
    /// A pin the program reads is not the same.
    Input {
        /// Which.
        pin: Terminal,
    },
    /// A pin the program drives does not follow it.
    Stuck {
        /// Which.
        pin: Terminal,
        /// Where it stays.
        high: bool,
    },
    /// The numbers of the real one are all off by as much.
    Offset {
        /// By how much.
        by: f64,
    },
    /// They are all off by the same share.
    Scale {
        /// How much more: 0.1 is a tenth.
        by: f64,
    },
    /// The words are the same, and the numbers are others, with no rule.
    Measured,
    /// They do the same until a moment, and then not.
    Unlike {
        /// Since the start.
        at: Duration,
    },
}

/// A pin the program uses, and how the real one parts from the simulated one.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pin {
    /// Which.
    pub pin: Terminal,
    /// Its number, as [`Levels`] takes it.
    pub number: u8,
    /// Whether the program drives it.
    pub is_driven: bool,
    /// How they part.
    pub parting: Parting,
}

/// How each pin a program uses parts, of those both boards told of.
pub fn pins(real: &Levels, simulated: &Levels, used: &[Used]) -> Vec<Pin> {
    let one = |used: &Used| {
        let parting = real.against(simulated, used.number)?;
        Some(Pin {
            pin: pin_of(used.number),
            number: used.number,
            is_driven: used.is_driven,
            parting,
        })
    };
    used.iter().filter_map(one).collect()
}

/// What the levels of the pins tell.
pub fn by_levels(pins: &[Pin]) -> Likely {
    let apart = || pins.iter().filter(|pin| pin.parting != Parting::Same);
    if pins.is_empty() {
        return Likely::Early;
    }
    // What a program does comes of what it reads: that is told first.
    if let Some(input) = apart().find(|pin| !pin.is_driven && !is_timing(pin)) {
        return Likely::Input { pin: input.pin };
    }
    let stuck = apart().find_map(|pin| match pin.parting {
        Parting::Still { high } | Parting::Level { high } => Some((pin.pin, high)),
        _ => None,
    });
    if let Some((pin, high)) = stuck {
        return Likely::Stuck { pin, high };
    }
    let first = apart().filter_map(|pin| match pin.parting {
        Parting::Unlike { at } => Some(at),
        Parting::Restless | Parting::Share { .. } => Some(Duration::ZERO),
        _ => None,
    });
    if let Some(at) = first.min() {
        return Likely::Unlike { at };
    }
    let by = apart().find_map(|pin| match pin.parting {
        Parting::Timing { by } => Some(by),
        _ => None,
    });
    by.map_or(Likely::Same, |by| Likely::Timing { by })
}

fn is_timing(pin: &Pin) -> bool {
    matches!(pin.parting, Parting::Timing { .. })
}

/// What the text tells.
pub fn by_text(real: &Lines, simulated: &Lines, pairs: &[Pair]) -> Likely {
    if real.is_quiet() && !simulated.is_quiet() {
        return Likely::Quiet;
    }
    if real.is_garbled() && !simulated.is_garbled() {
        return Likely::Garbled;
    }
    let lines = |pair: &Pair| -> Option<(&Line, &Line)> {
        let line = real.all().get(pair.real?)?;
        Some((line, simulated.all().get(pair.simulated?)?))
    };
    if pairs.is_empty() {
        return Likely::Early;
    }
    if let Some(pair) = pairs.iter().find(|pair| pair.like == Like::Unlike) {
        let real = pair.real.and_then(|n| real.all().get(n));
        let line = real.or_else(|| simulated.all().get(pair.simulated?));
        return Likely::Unlike {
            at: line.map_or(Duration::ZERO, |line| line.at),
        };
    }
    let both: Vec<(&Line, &Line)> = pairs.iter().filter_map(lines).collect();
    if pairs.iter().any(|pair| pair.like == Like::Numbers) {
        let all = both.iter().flat_map(|(a, b)| numbers(&a.text, &b.text));
        return by_numbers(&all.collect::<Vec<_>>());
    }
    let ((Some(first), Some(last)), true) = ((both.first(), both.last()), both.len() > ENOUGH)
    else {
        return Likely::Same;
    };
    let took = |from: &Line, to: &Line| to.at.saturating_sub(from.at).as_secs_f64();
    let (real, simulated) = (took(first.0, last.0), took(first.1, last.1));
    // The cable hands things over up to some hundredths of a second late.
    if simulated > 0.0 && (real - simulated).abs() > 0.05 + simulated * 0.01 {
        return Likely::Timing {
            by: real / simulated - 1.0,
        };
    }
    Likely::Same
}

/// What rule the numbers follow, those of the real board first.
fn by_numbers(both: &[(f64, f64)]) -> Likely {
    // One that never moves is a label, and no measure.
    let moved: Vec<(f64, f64)> = both
        .iter()
        .copied()
        .filter(|(a, b)| a.total_cmp(b).is_ne())
        .collect();
    if moved.len() < ENOUGH {
        return Likely::Measured;
    }
    let middle = |all: &mut Vec<f64>| {
        all.sort_by(f64::total_cmp);
        all.get(all.len() / 2).copied().unwrap_or_default()
    };
    let by = middle(&mut moved.iter().map(|(a, b)| a - b).collect());
    let share = middle(
        &mut moved
            .iter()
            .filter(|(_, b)| *b != 0.0)
            .map(|(a, b)| a / b)
            .collect(),
    );
    let worst = |off: &dyn Fn(f64, f64) -> f64| {
        let all = moved.iter().map(|(a, b)| (a - off(*a, *b)).abs());
        all.fold(0.0, f64::max)
    };
    let most = moved.iter().map(|(_, b)| b.abs()).fold(0.0, f64::max);
    let (offset, scale) = (worst(&|_, b| b + by), worst(&|_, b| b * share));
    // Within a hundredth of the most there is, and a tenth of what it is off.
    let is_rule = |worst: f64, off: f64| worst <= most * 0.01 + off.abs() * 0.1;
    if offset <= scale && is_rule(offset, by) {
        Likely::Offset { by }
    } else if is_rule(scale, (share - 1.0) * most) {
        Likely::Scale { by: share - 1.0 }
    } else {
        Likely::Measured
    }
}

/// A number with all the digits that may say something, and more.
fn plain(by: f64) -> String {
    format!("{:.4}", by.abs())
}

impl Likely {
    /// The same for a person, and what to look at, in the words that `pick`
    /// chooses.
    pub fn words(self, pick: Pick) -> String {
        let more = |by: f64| {
            if by > 0.0 {
                pick("more", "maiores")
            } else {
                pick("less", "menores")
            }
        };
        let percent = |by: f64| format!("{:.1}", by.abs() * 100.0);
        match self {
            Self::Same => pick("The two do the same.", "As duas fazem a mesma coisa.").to_owned(),
            Self::Early => {
                pick("Nothing to compare yet.", "Ainda não há o que comparar.").to_owned()
            }
            Self::Quiet => pick(
                "The real board says nothing. See that this program is the one on it, and that \
                 nothing is on pins 0 and 1.",
                "A placa de verdade não diz nada. Veja se é este o programa que está nela e se não \
                 há nada nos pinos 0 e 1.",
            )
            .to_owned(),
            Self::Garbled => pick(
                "What the real board says is no text: it talks at another speed than the port.",
                "O que a placa de verdade diz não é texto: ela fala em outra velocidade.",
            )
            .to_owned(),
            Self::Timing { by } => {
                let text = if by > 0.0 {
                    pick(
                        "They do the same, and the real board takes {n}% longer.",
                        "Fazem a mesma coisa, e a placa de verdade leva {n}% mais tempo.",
                    )
                } else {
                    pick(
                        "They do the same, and the real board takes {n}% less time.",
                        "Fazem a mesma coisa, e a placa de verdade leva {n}% menos tempo.",
                    )
                };
                text.replace("{n}", &percent(by))
            }
            Self::Input { pin } => pick(
                "{pin} does not read the same: see what is wired to it, and that a button or a \
                 sensor is as it is on the bench. With no resistor to hold it, it reads anything.",
                "{pin} não lê a mesma coisa: veja o que está ligado nele e se o botão ou o sensor \
                 está como na bancada. Sem um resistor que o segure, ele lê qualquer coisa.",
            )
            .replace("{pin}", &pin.to_string()),
            Self::Stuck { pin, high } => {
                let text = if high {
                    pick(
                        "{pin} stays high whatever the program does: see if it touches 5V.",
                        "{pin} fica em nível alto, faça o programa o que fizer: veja se encosta no \
                         5V.",
                    )
                } else {
                    pick(
                        "{pin} stays low whatever the program does: see if it touches GND, or if \
                         too much is wired to it.",
                        "{pin} fica em nível baixo, faça o programa o que fizer: veja se encosta \
                         no GND ou se há coisa demais ligada nele.",
                    )
                };
                text.replace("{pin}", &pin.to_string())
            }
            Self::Offset { by } => pick(
                "The numbers of the real board are all about {n} {more} than the simulated ones.",
                "Os números da placa de verdade são todos cerca de {n} {more} que os simulados.",
            )
            .replace("{n}", plain(by).trim_end_matches('0').trim_end_matches('.'))
            .replace("{more}", more(by)),
            Self::Scale { by } => pick(
                "The numbers of the real board are all about {n}% {more} than the simulated ones: \
                 the value of a resistor, or the 5V of the cable, may be another.",
                "Os números da placa de verdade são todos cerca de {n}% {more} que os simulados: o \
                 valor de um resistor, ou o 5V do cabo, pode ser outro.",
            )
            .replace("{n}", &percent(by))
            .replace("{more}", more(by)),
            Self::Measured => pick(
                "They say the same with other numbers: what the sensors feel is not what is set \
                 on the bench.",
                "Dizem a mesma coisa com outros números: o que os sensores sentem não é o que está \
                 ajustado na bancada.",
            )
            .to_owned(),
            Self::Unlike { at } => pick(
                "They part {n} s after the start.",
                "Elas se separam {n} s depois do início.",
            )
            .replace("{n}", &format!("{:.2}", at.as_secs_f64())),
        }
    }
}

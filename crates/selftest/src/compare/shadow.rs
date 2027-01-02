//! Putting `firmware/shadow.S` behind a person's program.

use protobench_contracts::{Span, Time};
use protobench_engine_avr::{AnyAvr, parse_hex, pb, pc, pd};
use protobench_project::{Chip, Pick, Project, Reads, build};

use crate::{
    OURS,
    protocol::{ANALOG, PINS},
    ways::Ways,
};

const TIMER_1: &str = include_str!("../../firmware/shadow1.hex");
const TIMER_2: &str = include_str!("../../firmware/shadow2.hex");

/// The instruction every vector of a program of avr-gcc is, before the word it
/// leads to.
const JMP: u16 = 0x940c;
/// How such a program starts, `clr r1` and `out SREG, r1`, which would stop
/// the interrupts, and `sei`.
const START: [u16; 2] = [0x2411, 0xbe1f];
const SEI: u16 = 0x9478;

/// Where the registers are that tell what a program uses.
const UCSR0B: u16 = 0xc1;
const GENERAL: [u16; 3] = [0x3e, 0x4a, 0x4b];

/// A timer, by its registers, and the vector of its compare match A.
struct Timer {
    /// The first of its two control registers.
    control: u16,
    /// What the core of Arduino leaves in them, whether a sketch uses the
    /// timer or not.
    idle: [u8; 2],
    interrupts: u16,
    vector: usize,
    shadow: &'static str,
}

/// The one a sketch uses least comes first.
const TIMERS: [Timer; 2] = [
    Timer {
        control: 0xb0,
        idle: [0x01, 0x04],
        interrupts: 0x70,
        vector: 7,
        shadow: TIMER_2,
    },
    Timer {
        control: 0x80,
        idle: [0x01, 0x03],
        interrupts: 0x6f,
        vector: 11,
        shadow: TIMER_1,
    },
];

/// A pin a program uses, by its number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Used {
    /// 2 to 13, then 14 for A0.
    pub number: u8,
    /// Whether the program drives it.
    pub is_driven: bool,
}

/// A program whose pins can be told of.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shadow {
    /// The program with the shadow behind it: it does what it did, and the
    /// levels of the pins go out by the cable.
    pub program: Vec<u16>,
    /// The pins it uses.
    pub used: Vec<Used>,
}

/// Why the pins of a program cannot be told of.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[non_exhaustive]
pub enum NoShadow {
    /// It uses the serial port itself: what it says is compared instead.
    Serial,
    /// Something is wired to pins 0 and 1, which the levels go out by.
    Cable,
    /// It uses the timers there are.
    Timers,
    /// There is no room left in the flash.
    Full,
    /// It is for a chip that there is no shadow for.
    Chip,
    /// It is not made as those of avr-gcc are, or makes no circuit.
    Odd,
}

impl NoShadow {
    /// The same for a person, in the words that `pick` chooses.
    pub fn words(self, pick: Pick) -> &'static str {
        match self {
            Self::Serial => pick(
                "Your program talks over the cable, so what it says is compared, and not its pins.",
                "Seu programa conversa pelo cabo: o que ele diz é comparado, e não os pinos.",
            ),
            Self::Cable => pick(
                "Pins 0 and 1 are in use, and the levels of the others go out by them.",
                "Os pinos 0 e 1 estão em uso, e é por eles que saem os níveis dos outros.",
            ),
            Self::Timers => pick(
                "Your program uses all the timers, and one has to be free to look at the pins.",
                "Seu programa usa todos os timers, e um precisa estar livre para olhar os pinos.",
            ),
            Self::Full => pick(
                "Your program fills the flash: there is no room to look at the pins.",
                "Seu programa enche a memória: não há espaço para olhar os pinos.",
            ),
            Self::Chip => pick(
                "The pins of a board can only be looked at on an Uno or on a Nano. On this one, a \
                 program that prints to the serial port can be compared.",
                "Os pinos só podem ser olhados em um Uno ou em um Nano. Nesta placa, dá para \
                 comparar um programa que escreve na porta serial.",
            ),
            Self::Odd => pick(
                "This program is not one the pins can be looked at behind.",
                "Neste programa não dá para olhar os pinos por trás.",
            ),
        }
    }
}

/// Puts the shadow behind a program. What the program uses is seen by running
/// it for a second of simulated time.
pub fn shadow(project: &Project, program: &[u16]) -> Result<Shadow, NoShadow> {
    let ways = Ways::new(project);
    if ways.is_used(0) || ways.is_used(1) {
        return Err(NoShadow::Cable);
    }
    let mut built = build(project, program).map_err(|_| NoShadow::Odd)?;
    // What a program says is heard of any chip.
    let is_ours = project.board.chip() == Chip::Avr(OURS);
    let mut is_free = [true; TIMERS.len()];
    for ms in 1..=1_000 {
        let until = Time::ZERO + Span::from_ms(ms);
        built.run_until(until).map_err(|_| NoShadow::Odd)?;
        let chip = built.avr().ok_or(NoShadow::Odd)?;
        let byte = |at: u16| chip.data(at).unwrap_or_default();
        if byte(UCSR0B) != 0 {
            return Err(NoShadow::Serial);
        }
        if !is_ours {
            continue;
        }
        if GENERAL.iter().any(|at| byte(*at) != 0) {
            return Err(NoShadow::Odd);
        }
        for (is_free, timer) in is_free.iter_mut().zip(&TIMERS) {
            let control = [byte(timer.control), byte(timer.control + 1)];
            let is_idle = control == [0, 0] || control == timer.idle;
            *is_free &= is_idle && byte(timer.interrupts) == 0;
        }
    }
    if !is_ours {
        return Err(NoShadow::Chip);
    }
    let free = is_free.iter().zip(&TIMERS).find(|(is_free, _)| **is_free);
    let (_, timer) = free.ok_or(NoShadow::Timers)?;
    let chip = built.avr().ok_or(NoShadow::Odd)?;
    let used = (2..PINS).filter_map(|number| used(chip, number, ways.is_used(number)));
    Ok(Shadow {
        program: behind(program, timer, project.board.flash() / 2)?,
        used: used.collect(),
    })
}

/// What a program did with a pin, if anything. One it may have looked at with
/// the rest of its port counts when something is wired to it. Those of a bus
/// go up and down with every bit, and say nothing by their level.
fn used(chip: &AnyAvr, number: u8, is_wired: bool) -> Option<Used> {
    let pin = match number {
        0..8 => pd(number.into()),
        8..ANALOG => pb((number - 8).into()),
        _ => pc((number - ANALOG).into()),
    };
    let pin = chip.pin_use(pin);
    let is_read = match pin.reads {
        Reads::Yes => true,
        Reads::Perhaps => is_wired,
        Reads::No => false,
    };
    let is_used = pin.was_output || pin.was_raised || pin.is_measured || is_read;
    (is_used && !pin.is_on_bus).then_some(Used {
        number,
        is_driven: pin.was_output,
    })
}

/// The shadow of a timer behind a program, in a board that takes `most` words.
fn behind(program: &[u16], timer: &Timer, most: usize) -> Result<Vec<u16>, NoShadow> {
    let mut shadow = parse_hex(timer.shadow).map_err(|_| NoShadow::Odd)?;
    let base = program.len();
    if base + shadow.len() > most {
        return Err(NoShadow::Full);
    }
    let mut all = program.to_vec();
    // The jump to the program is the last thing before what the timer runs.
    let jump = shadow.array_windows().position(|pair| *pair == [JMP, 0]);
    let jump = jump.ok_or(NoShadow::Odd)?;
    let start = lead(&mut all, 0, base)?;
    lead(&mut all, timer.vector * 2, base + jump + 2)?;
    lead(&mut shadow, jump, usize::from(start))?;
    let first = usize::from(start);
    if let Some(words) = all.get_mut(first..first + START.len())
        && *words == START
    {
        words[1] = SEI;
    }
    all.extend(shadow);
    Ok(all)
}

/// Makes the jump at a word lead somewhere else, and answers where it led.
fn lead(program: &mut [u16], at: usize, to: usize) -> Result<u16, NoShadow> {
    let to = u16::try_from(to).map_err(|_| NoShadow::Full)?;
    match program.get_mut(at..at + 2) {
        Some([jump, led]) if *jump == JMP => Ok(std::mem::replace(led, to)),
        _ => Err(NoShadow::Odd),
    }
}

//! What the real board did, written down for who makes Protobench: the person
//! reads it in the window of a report, and it goes only if they say so. It is
//! in English, like the rest of a report.

use std::fmt::Write;

use protobench_project::{Part, Pick, Project, Terminal};
use protobench_selftest::{
    Answer, Heard, Step, Verdict,
    compare::{Levels, Likely, Line, Pin},
    pin_of,
};

use super::{name, parting};
use crate::board::Trouble;

const ENGLISH: Pick = |english, _| english;
/// How many times a pin is told to have changed, and how many lines of what is
/// printed: what comes after says the same again.
const CHANGES: usize = 16;
const LINES: usize = 40;

/// The pins of a set, which has a bit for each.
fn set(pins: u32) -> String {
    let names = (0..32).filter(|n| pins >> n & 1 == 1);
    let names: Vec<String> = names.map(|n| pin_of(n).to_string()).collect();
    if names.is_empty() {
        "none".to_owned()
    } else {
        names.join(" ")
    }
}

fn step(step: Step) -> String {
    match step {
        Step::Rest => "all let go".to_owned(),
        Step::Pull(n) => format!("{} pulled up", pin_of(n)),
        Step::Hold(n) => format!("{} held low", pin_of(n)),
        Step::Shine(n) => format!("{} driven high", pin_of(n)),
    }
}

fn answer(answer: &Answer) -> String {
    match answer {
        Answer::Rest(up) => format!("a way to 5V: {}", set(*up)),
        Answer::Strong(up) => format!("let go of, too strong; a way to 5V: {}", set(*up)),
        Answer::Seen(seen) => {
            let took = seen.took.map_or_else(
                || "did not go up".to_owned(),
                |halves| format!("up in {} us", f64::from(halves) / 2.0),
            );
            let counts = seen.counts.map(|count| count.to_string()).join(" ");
            format!("high: {}; {took}; A0 to A5: {counts}", set(seen.high))
        }
        Answer::Hello(_) | Answer::Set | Answer::Wrong => "nothing of use".to_owned(),
    }
}

/// What the test of the wiring felt, and what was made of it.
pub(super) fn wiring(project: &Project, verdict: &Verdict, heard: &Heard) -> String {
    let mut text = String::from("The wiring of a real Uno, felt from its pins.\n");
    // Writing to a text does not fail.
    match verdict {
        Verdict::Wrong { found, unexplained } => {
            for found in found {
                let mut may_be = found.may_be.iter();
                for (n, fault) in may_be.by_ref().take(4).enumerate() {
                    let or = if n == 0 { "-" } else { "  or:" };
                    let words = fault.words(project, ENGLISH, |part: &Part| name(part));
                    let _ = writeln!(text, "{or} {words}");
                }
                let more = may_be.count();
                if more > 0 {
                    let _ = writeln!(text, "  and {more} more");
                }
            }
            if !unexplained.is_empty() {
                let pins: Vec<String> = unexplained.iter().map(Terminal::to_string).collect();
                let _ = writeln!(text, "- Not explained: {}", pins.join(" "));
            }
        }
        _ => text.push_str("- As the project says.\n"),
    }
    text.push_str("\nWhat the board said:\n");
    for (asked, said) in heard.answers() {
        let _ = writeln!(text, "{}: {}", step(*asked), answer(said));
    }
    text
}

/// How a pin went, from the start.
fn went(levels: &Levels, pin: u8) -> String {
    let all = levels.of(pin);
    let told = all.iter().take(CHANGES).map(|(at, high)| {
        let level = if *high { "high" } else { "low" };
        format!("{:.3} s {level}", at.as_secs_f64())
    });
    let mut told: Vec<String> = told.collect();
    if all.len() > CHANGES {
        told.push(format!("and {} more", all.len() - CHANGES));
    }
    told.join(", ")
}

/// How each pin the program uses went on both boards.
pub(super) fn pins(likely: Likely, pins: &[Pin], real: &Levels, simulated: &Levels) -> String {
    let mut text = format!(
        "A real Uno and the simulated one, by their pins.\n- {}\n",
        likely.words(ENGLISH)
    );
    for pin in pins {
        let _ = write!(
            text,
            "\n{} ({}): {}\n  real: {}\n  simulated: {}\n",
            pin.pin,
            if pin.is_driven { "driven" } else { "read" },
            parting(pin.parting, ENGLISH),
            went(real, pin.number),
            went(simulated, pin.number),
        );
    }
    text
}

/// What both printed, from the start.
pub(super) fn words(likely: Likely, real: &[Line], simulated: &[Line]) -> String {
    let mut text = format!(
        "A real Uno and the simulated one, by what they print.\n- {}\n",
        likely.words(ENGLISH)
    );
    for (whose, lines) in [("real", real), ("simulated", simulated)] {
        let _ = writeln!(text, "\n{whose}, {} lines:", lines.len());
        for line in lines.iter().take(LINES) {
            let at = line.at.as_secs_f64();
            let _ = writeln!(text, "{at:.3} s  {}", line.text.trim_end());
        }
    }
    text
}

/// Why there is nothing the board said. What the system says of a port stays
/// out: it may name an account.
pub(super) fn trouble(trouble: &Trouble) -> String {
    let why = match trouble {
        Trouble::NotAllowed(_) => "the person may not use the port".to_owned(),
        Trouble::Busy => "another program has the port".to_owned(),
        Trouble::Gone => "the port is not there any more".to_owned(),
        Trouble::Unopened(_) => "the port did not open".to_owned(),
        Trouble::Refused { .. } => "the browser did not open the port".to_owned(),
        Trouble::Failed(failure) => format!("{failure:?}"),
    };
    format!("A real Uno was asked, and it did not work.\n- {why}\n")
}

/// Another reason, in a few words.
pub(super) fn halted(why: &str) -> String {
    format!("A real Uno was asked, and it did not work.\n- {why}\n")
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use protobench_selftest::Seen;

    use super::*;

    #[test]
    fn what_a_board_said_is_told_by_the_names_of_its_pins() {
        assert_eq!(set(0), "none");
        assert_eq!(set(1 << 2 | 1 << 13), "D2 D13");
        assert_eq!(step(Step::Pull(8)), "D8 pulled up");
        let seen = Seen {
            up: 0,
            took: Some(25),
            high: 1 << 8,
            counts: [1023, 0, 0, 0, 0, 512],
        };
        assert_eq!(
            answer(&Answer::Seen(seen)),
            "high: D8; up in 12.5 us; A0 to A5: 1023 0 0 0 0 512"
        );
    }

    #[test]
    fn what_a_program_prints_for_long_is_cut() {
        let line = |n: u64| Line {
            at: Duration::from_millis(n * 100),
            text: format!("t={n}\r"),
        };
        let real: Vec<Line> = (0..100).map(line).collect();
        let text = words(Likely::Quiet, &real, &[]);
        assert!(text.contains("real, 100 lines:"), "{text}");
        assert!(text.contains("0.300 s  t=3\n"), "{text}");
        assert!(text.contains("t=39") && !text.contains("t=40"), "{text}");
        assert!(text.contains("simulated, 0 lines:"), "{text}");
    }

    #[test]
    fn what_the_system_says_of_a_port_stays_out() {
        let said = Trouble::Unopened("/home/ada/port: denied".to_owned());
        assert!(!trouble(&said).contains("ada"));
        assert!(!trouble(&Trouble::NotAllowed(Some("ada".to_owned()))).contains("ada"));
        assert!(trouble(&Trouble::Busy).contains("another program"));
    }
}

//! What the pins did in a scenario, as a logic analyser has it.

use protobench_contracts::{Span, Time};
use protobench_instruments::Capture;
use protobench_project::{Project, Terminal};

use crate::{Outcome, Table};

/// Does again what was done in a scenario, at the same instants, and records
/// every pin of the board from when it was turned on to when it ended.
pub fn waves(project: &Project, program: &[u16], outcome: &Outcome) -> Result<Capture, String> {
    let mut table = Table::new(project.clone(), program).map_err(|e| e.to_string())?;
    let digital = (0..14).map(Terminal::Digital);
    let pins = digital.chain((0..6).map(Terminal::Analog));
    let (mut names, mut probes) = (Vec::new(), Vec::new());
    for pin in pins {
        if let Some(probe) = table.watch(pin) {
            names.push(pin.to_string());
            probes.push(probe);
        }
    }
    let mut capture = Capture::new(names, Time::ZERO);
    let mut done = outcome.done.iter().peekable();
    for ms in 0..=outcome.ms {
        let mut is_broken = false;
        while let Some((_, act)) = done.next_if(|(at, _)| *at <= ms) {
            is_broken |= table.act(act).is_err();
        }
        // One that broke ended there: what came before it is what is wanted.
        if is_broken || ms == outcome.ms || table.pass().is_err() {
            break;
        }
        let seen: Vec<_> = probes.iter().map(|probe| table.seen(*probe)).collect();
        capture.take(&seen, Time::ZERO + Span::from_ms(ms + 1));
    }
    Ok(capture)
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use protobench_engine_avr::parse_hex;
    use protobench_instruments::Level;

    use super::*;
    use crate::{read, run};

    const PS: u64 = 1_000_000_000;

    #[test]
    fn the_pins_are_recorded_as_they_were_when_it_was_tried() {
        let project = include_str!("../../../examples/blink/blink.json");
        let project = Project::read(project).unwrap();
        let hex = parse_hex(include_str!("../../../examples/blink/blink.hex")).unwrap();
        let text = "steps:\n  - wait: 40 ms\n  - press: S1\n  - wait: 30 ms\n  \
                    - expect: { D1: dark }\n";
        let scene = read(text, "held", &project, |english, _| english).unwrap();
        let scene = Arc::new(scene.into_iter().next().unwrap());
        let outcome = run(&project, &hex, &scene, |english, _| english, None);
        assert!(!outcome.is_passed());
        let capture = waves(&project, &hex, &outcome).unwrap();
        assert_eq!(capture.names().len(), 20);
        assert_eq!(capture.range(), (0, outcome.ms * PS));
        // The button is on D2, which its pull-up holds high until it is
        // pressed, and not a moment before.
        let line = |name: &str| {
            let place = capture.names().iter().position(|n| n == name).unwrap();
            &capture.lines()[place]
        };
        let button = line("D2");
        assert_eq!(button.level(39 * PS), Level::High);
        assert_eq!(button.level(41 * PS), Level::Low);
        // The light of the board shows it.
        let light = line("D13");
        assert_eq!(light.level(39 * PS), Level::Low);
        assert_eq!(light.level(outcome.ms * PS - 1), Level::High);
    }
}

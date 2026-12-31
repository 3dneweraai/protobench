//! `spectrum`: what a signal is made of; and `sweep`: what a filter does to
//! each frequency.

use std::fmt::Write as _;
use std::time::Instant;

use protobench_contracts::Span;
use protobench_instruments::{Response, Spectrum, hertz};
use protobench_project::{Sweep, Sweeping, Terminal, quantity};
use serde_json::Value;

use crate::{
    Opened,
    analyzer::{ms, run, too_long},
    mcp::tool::{Call, Done, Effect, Given, PATH_TOO, Takes, Tool, say, terminal},
    sim::Sim,
};

/// What an assistant can ask of it.
pub(super) const TOOLS: &[Tool] = &[
    Tool::new(
        "spectrum",
        "Tell what a signal is made of",
        "Runs a project, or `example:<name>`, from power-on, and tells what the voltage of a \
         point is made of: its average, how often it repeats (its fundamental), its harmonics, \
         and how much of it they are (its distortion). For a signal that does not repeat, the \
         frequencies that stand out.",
        Effect::Reads,
        |call| say(spectrum(call)),
    )
    .at(76)
    .takes(&[
        PATH_TOO,
        Takes::new(
            "at",
            Given::Text,
            "The point: a pin as \"D9\", a leg as \"R1.1\", or a hole as \"c10\".",
        )
        .needed(),
        Takes::new(
            "ms",
            Given::Whole,
            "How long to look at it: 100 when it is left out, and 10000 at most. It has to \
             repeat five times or more in it.",
        ),
        Takes::new(
            "after_ms",
            Given::Whole,
            "How long to let it run before: 100 when it is left out, and 10000 at most.",
        ),
    ])
    .for_strangers()
    .doing(["looking at a signal…", "olhando um sinal…"])
    .did(Done::Said(["looked at a signal", "olhou um sinal"])),
    Tool::new(
        "sweep",
        "Measure what a filter does to each frequency",
        "Measures a filter of a project, or of `example:<name>`, as on a table: a generator puts \
         a sine on one point, goes through the frequencies, and what is at another point is \
         compared with it. Answers the gain in dB and the phase in degrees at each, and the \
         corners, where the gain is 3 dB below the top, which for a resistor and a capacitor is \
         at 1/(2πRC). The program does not run meanwhile, its pins let go of everything, and \
         nothing is written.",
        Effect::Reads,
        |call| say(sweep(call)),
    )
    .at(78)
    .takes(&[
        PATH_TOO,
        Takes::new(
            "into",
            Given::Text,
            "Where the sine goes in, such as \"D9\" or \"R1.1\".",
        )
        .needed(),
        Takes::new(
            "out",
            Given::Text,
            "Where it comes out, such as \"A1\" or \"C1.1\".",
        )
        .needed(),
        Takes::new(
            "from",
            Given::Number,
            "The lowest frequency, in hertz: 1 when it is left out, and 0.1 at least.",
        ),
        Takes::new(
            "to",
            Given::Number,
            "The highest, in hertz: 100000 when it is left out, and 1000000 at most.",
        ),
    ])
    .for_strangers()
    .doing(["measuring a filter…", "medindo um filtro…"])
    .did(Done::Said(["measured a filter", "mediu um filtro"])),
];

/// How many tones are told at most.
const TOLD: usize = 20;
/// How many frequencies a spectrum has.
const FINE: usize = 8_192;

fn point(args: &Value, key: &str) -> Result<String, String> {
    let name = args[key].as_str().filter(|name| !name.is_empty());
    let name = name.ok_or_else(|| format!("`{key}` is a point, such as \"D9\""))?;
    Ok(name.to_owned())
}

fn spectrum(call: &Call) -> Result<String, String> {
    let args = call.args;
    let opened = call.opened()?;
    let name = point(args, "at")?;
    let at = terminal(&opened.project, &name)?;
    let long = ms(args, "ms", 100, 1)?;
    let after = ms(args, "after_ms", 100, 0)?;
    let spectrum = call.in_turn(|until| look(opened, at, [after, long], until))?;
    let spectrum = spectrum.ok_or_else(|| format!("nothing was seen at {name}"))?;
    let volts = |volts: f64| quantity(volts, "V");
    let mut told = format!(
        "{name}, for {long} ms: {} on average.\n",
        volts(spectrum.mean())
    );
    if let Some(tones) = spectrum.tones() {
        let first = tones.fundamental;
        let _ = writeln!(
            told,
            "It repeats at {}, its fundamental, of {}. Distortion: {:.1}% of that is in its \
             harmonics.",
            hertz(first.hertz),
            volts(first.volts),
            tones.distortion() * 100.0
        );
        for (times, tone) in tones.harmonics.iter().take(TOLD) {
            let _ = writeln!(
                told,
                "  {times} times that, {}: {}",
                hertz(tone.hertz),
                volts(tone.volts)
            );
        }
        return Ok(told);
    }
    let strongest = spectrum.strongest();
    if strongest.is_empty() {
        told += "Nothing in it moves.\n";
        return Ok(told);
    }
    told += "It does not repeat five times in that. What stands out in it:\n";
    for tone in strongest.iter().take(TOLD) {
        let _ = writeln!(told, "  {}: {}", hertz(tone.hertz), volts(tone.volts));
    }
    Ok(told)
}

/// Lets a circuit run for so many milliseconds, and looks at a point of it for
/// as many others.
fn look(
    opened: Opened,
    at: Terminal,
    [after, long]: [u64; 2],
    until: Instant,
) -> Result<Option<Spectrum>, String> {
    let mut sim = Sim::new(opened)?;
    let is_ready = run(&mut sim, after, until, |_| true)?;
    let probe = sim.built.watch(at);
    let probe = probe.ok_or_else(|| format!("nothing is plugged in at {at}"))?;
    let from = sim.built.bench.now();
    let mut seen = Vec::new();
    let is_whole = is_ready
        && run(&mut sim, long, until, |sim| {
            seen.extend(sim.built.bench.seen(probe));
            true
        })?;
    if !is_whole {
        return Err(too_long(&sim));
    }
    let to = from + Span::from_ms(long);
    Ok(Spectrum::of(&seen, from.as_ps(), to.as_ps(), FINE))
}

fn sweep(call: &Call) -> Result<String, String> {
    let args = call.args;
    let opened = call.opened()?;
    let project = &opened.project;
    let (into, out) = (point(args, "into")?, point(args, "out")?);
    let sweep = Sweep {
        from: args["from"].as_f64().unwrap_or(1.0),
        to: args["to"].as_f64().unwrap_or(100_000.0),
        ..Sweep::new(terminal(project, &into)?, terminal(project, &out)?)
    };
    let (response, is_whole) = call.in_turn(|until| {
        let mut sweeping = Sweeping::new(project, &sweep).map_err(|e| e.to_string())?;
        while sweeping.step().map_err(|e| e.to_string())? {
            if Instant::now() > until {
                return Ok((sweeping.response().clone(), false));
            }
        }
        Ok((sweeping.response().clone(), true))
    })?;
    let mut told = format!("From {into} to {out}:\n");
    told += &corners(&response);
    for point in response.points() {
        let _ = writeln!(
            told,
            "  {}: {:.2} dB, {:.1}°",
            hertz(point.hertz),
            point.decibels(),
            point.phase
        );
    }
    if !is_whole {
        told += "STOPPED early: it took as long as a call may take. Low frequencies take the \
                 longest: ask for a higher `from`.\n";
    }
    Ok(told)
}

/// Where it holds back, in words.
fn corners(response: &Response) -> String {
    let corners = response.corners();
    if corners.is_empty() {
        return "There is no corner in these frequencies: what gets through does not fall by 3 dB \
                from a top that is among them. Ask for others with `from` and `to`.\n"
            .to_owned();
    }
    let mut told = String::new();
    for corner in corners {
        let side = if corner.is_upper { "above" } else { "below" };
        let _ = writeln!(
            told,
            "Corner at {}: {side} it, less than half of the power gets through ({:.2} dB, \
             {:.1}°).",
            hertz(corner.at.hertz),
            corner.at.decibels(),
            corner.at.phase
        );
    }
    told
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use crate::mcp::tests::call;

    #[test]
    fn anybody_may_look_at_a_signal_and_measure_a_filter() {
        crate::mcp::tool::tests::has("spectrum", true);
        crate::mcp::tool::tests::has("sweep", true);
    }

    #[test]
    fn a_pin_is_told_by_its_fundamental_and_its_harmonics() {
        let args = json!({"path": "example:filter", "at": "D9"});
        let (told, wrong) = call("spectrum", &args);
        assert!(!wrong, "{told}");
        assert!(
            told.contains("It repeats at 1 kHz, its fundamental"),
            "{told}"
        );
        assert!(told.contains("  2 times that, 2 kHz: "), "{told}");
        let args = json!({"path": "example:filter", "at": "5V"});
        let (told, wrong) = call("spectrum", &args);
        assert!(!wrong && told.contains("Nothing in it moves"), "{told}");
    }

    #[test]
    fn the_filter_of_the_example_is_measured() {
        let args =
            json!({"path": "example:filter", "into": "D9", "out": "C1.+", "from": 0.1, "to": 100});
        let (told, wrong) = call("sweep", &args);
        assert!(!wrong, "{told}");
        // 10 kΩ and 10 µF.
        let corner = told.split("Corner at ").nth(1).expect(&told);
        let (at, rest) = corner.split_once(" Hz: ").expect(&told);
        let at: f64 = at.parse().unwrap();
        assert!((at - 1.5915).abs() < 0.016, "{told}");
        assert!(rest.starts_with("above it"), "{told}");
        assert!(told.contains(" dB, "), "{told}");
    }

    #[test]
    fn what_can_not_be_measured_is_said() {
        for (tool, args, why) in [
            ("spectrum", json!({}), "`at` is a point"),
            ("spectrum", json!({"at": "j1"}), "nothing is plugged in"),
            ("sweep", json!({"into": "D9"}), "`out` is a point"),
            (
                "sweep",
                json!({"into": "D9", "out": "A1", "from": 100, "to": 10}),
                "up to another",
            ),
        ] {
            let mut args = args;
            args["path"] = json!("example:filter");
            let (told, wrong) = call(tool, &args);
            assert!(wrong && told.contains(why), "{args}: {told}");
        }
    }
}

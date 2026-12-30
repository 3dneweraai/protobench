//! What an assistant can ask of a real board on a table. No port is opened
//! but the one that was named, and only once there is something to do there.

use std::{fmt::Write as _, time::Duration};

use pollster::block_on;
use protobench_flash::{BAUD, Image, Lost, Transport};
use protobench_project::{Part, Pick};
use protobench_selftest::{
    Judge, Plan, Verdict,
    compare::{
        Levels, Like, Line, Lines, NoShadow, Pair, Parting, Shadow, Twin, by_levels, by_text,
        first_apart, pairs, pins, shadow,
    },
    visit::{After, Stopped, feel, watch},
};
use serde_json::Value;

use crate::{
    Opened,
    board::{Port, start_over},
    mcp::{
        real::{PORT, Reach, Usb, told, uno},
        tool::{Done, Effect, Given, PATH, Takes, Tool, say},
    },
    monitor::USUAL,
};

/// What a real board on a table adds to the server.
pub(super) const TOOLS: &[Tool] = &[
    Tool::new(
        "selftest",
        "Test the wiring of a real Uno",
        "Feels what is wired to the pins of the real Arduino Uno at a port, and tells where it \
         is not what a project, or `example:<name>`, says: a part the wrong way round, a leg or \
         a wire one row over, one that is missing, two rows that touch. Only when the person \
         asks for it: a test program takes the place of the one on the board for some seconds, \
         and then the program of the project goes there. It refuses a circuit that is not safe \
         to test, and says why.",
        Effect::Replaces,
        |call| {
            let opened = call.opened()?;
            say(selftest(&Usb, &opened, call.args))
        },
    )
    .at(140)
    .takes(&[PATH, PORT])
    .same_again()
    .doing(["testing the wiring…", "testando a montagem…"])
    .did(Done::Said([
        "tested the wiring of the real board",
        "testou a montagem da placa de verdade",
    ])),
    Tool::new(
        "compare",
        "Compare a real Uno with the simulated one",
        "Runs the program of a project, or of `example:<name>`, on the real Arduino Uno at a \
         port and on the simulated one, and tells where they part and what most likely makes \
         them: by what they print, when the program talks on its serial port, and by the levels \
         of its pins when it does not. Only when the person asks for it: the program the board \
         had is gone. `selftest` the wiring first.",
        Effect::Replaces,
        |call| {
            let opened = call.opened()?;
            say(compare(&Usb, &opened, call.args))
        },
    )
    .at(150)
    .takes(&[
        PATH,
        PORT,
        Takes::new(
            "ms",
            Given::Whole,
            "For how long they are compared, 10000 at most. Left out, 5000.",
        ),
        Takes::new(
            "baud",
            Given::Whole,
            "The number the program gives to Serial.begin(). Left out, the one the simulated \
             board talks at.",
        ),
    ])
    .same_again()
    .doing([
        "comparing the real board…",
        "comparando a placa de verdade…",
    ])
    .did(Done::Said([
        "compared the real board with the simulated one",
        "comparou a placa de verdade com a simulada",
    ])),
];

const ENGLISH: Pick = |english, _| english;

/// How long the two are compared for, in milliseconds: as it comes, and at
/// most.
const USUALLY: u64 = 5_000;
const LONGEST: u64 = 10_000;
/// What a board may take to say its first word, on top of that: its bootloader
/// waits for a program first.
const STARTS: Duration = Duration::from_secs(3);
/// How often the simulated board is asked what it said.
const HANDFUL: Duration = Duration::from_millis(16);
/// Of what may be wrong at one place, how many are told.
const MOST: usize = 5;
/// The lines that are shown before the one where the two part, and from it on.
const BEFORE: usize = 2;
const AFTER: usize = 6;
/// The letters of a line that are shown.
const LETTERS: usize = 100;

fn name(part: &Part) -> &str {
    &part.id
}

/// The program of a project as it goes to a board.
fn image(opened: &Opened) -> Result<Image, String> {
    Image::from_words(&opened.program).map_err(|problem| problem.to_string())
}

/// What the board was left with, as the end of an answer.
fn left(after: &After) -> String {
    match after {
        After::Untouched => "The board was left as it was.".to_owned(),
        After::Returned => "The program of the project is on the board, and running.".to_owned(),
        After::Unreturned(failure) => format!(
            "The program of the project did not get to the board after that: {failure}. `send` it."
        ),
        _ => "The test program is still on the board.".to_owned(),
    }
}

fn stopped(why: Stopped, after: &After) -> String {
    let why = match why {
        Stopped::Unsent(failure) => failure.to_string(),
        Stopped::Unheard(failure) => failure.words(ENGLISH).to_owned(),
        _ => "it stopped half way".to_owned(),
    };
    format!("{} {}", ended(&why), left(after))
}

/// A sentence with its end.
fn ended(text: &str) -> String {
    if text.ends_with('.') {
        text.to_owned()
    } else {
        format!("{text}.")
    }
}

/// Feels what is wired to the board on the port that was named.
fn selftest(reach: &impl Reach, opened: &Opened, args: &Value) -> Result<String, String> {
    let project = &opened.project;
    let port = uno(reach, args)?;
    let plan = Plan::new(project).map_err(|refusal| {
        let why = refusal.words(project, ENGLISH, name);
        format!("this circuit is not tested. {}", ended(&why))
    })?;
    let own = image(opened)?;
    let visit = {
        let cable = reach.open(&port.name, BAUD);
        let mut cable = cable.map_err(|trouble| told(&port, trouble))?;
        block_on(feel(&mut cable, &plan, Some(&own), |_| {}))
    };
    let heard = visit.heard.map_err(|why| stopped(why, &visit.left))?;
    let judge = Judge::new(project, &plan, heard);
    let verdict = judge.ok_or("this project makes no circuit")?.finish();
    let mut answer = judged(opened, &verdict);
    for (pin, why) in plan.left() {
        let _ = writeln!(answer, "{pin} is only half tested. {}", why.words(ENGLISH));
    }
    let _ = write!(
        answer,
        "A board feels only what gets to its pins: a wire between two holes that no pin reaches \
         is not tested. {}",
        left(&visit.left)
    );
    Ok(answer)
}

fn judged(opened: &Opened, verdict: &Verdict) -> String {
    let project = &opened.project;
    let mut answer = String::new();
    match verdict {
        Verdict::Right {
            unfelt_parts,
            unfelt_wires,
        } => {
            answer += "All that the board can feel is wired as the project says.\n";
            let parts = unfelt_parts.iter().filter_map(|n| project.parts.get(*n));
            let parts = parts.map(|part| part.id.clone());
            let wires = unfelt_wires.iter().filter_map(|n| project.wires.get(*n));
            let wires = wires.map(|wire| format!("the wire from {} to {}", wire.from, wire.to));
            let unfelt: Vec<String> = parts.chain(wires).collect();
            if !unfelt.is_empty() {
                let _ = writeln!(
                    answer,
                    "It cannot tell whether these are there, for nothing it reads would change: \
                     {}.",
                    unfelt.join(", ")
                );
            }
        }
        Verdict::Wrong { found, unexplained } => {
            answer += "The board is not wired as the project says.\n";
            for (n, found) in (1..).zip(found) {
                let mut may_be = found.may_be.iter();
                if let Some(first) = may_be.next() {
                    let _ = writeln!(answer, "{n}. {}", first.words(project, ENGLISH, name));
                }
                for other in may_be.by_ref().take(MOST - 1) {
                    let other = other.words(project, ENGLISH, name);
                    let _ = writeln!(answer, "   Or, which feels the same: {other}");
                }
                let more = may_be.count();
                if more > 0 {
                    let _ = writeln!(answer, "   Or {more} other things that feel the same.");
                }
            }
            if !unexplained.is_empty() {
                let pins: Vec<String> = unexplained.iter().map(ToString::to_string).collect();
                let _ = writeln!(
                    answer,
                    "What is felt at {} is not explained{}: cure what is told and test again, or \
                     look at what is wired there.",
                    pins.join(", "),
                    if found.is_empty() { "" } else { " by that" }
                );
            }
        }
        _ => {}
    }
    answer
}

/// Runs a program on the board on the port that was named and on the simulated
/// one, and tells where they part.
fn compare(reach: &impl Reach, opened: &Opened, args: &Value) -> Result<String, String> {
    let number = |key: &str, most: u64| match &args[key] {
        Value::Null => Ok(None),
        given => {
            let given = given.as_u64().filter(|given| (1..=most).contains(given));
            let wrong = || format!("`{key}` is a whole number from 1 to {most}");
            given.map(Some).ok_or_else(wrong)
        }
    };
    let time = Duration::from_millis(number("ms", LONGEST)?.unwrap_or(USUALLY));
    let baud = number("baud", 2_000_000)?.and_then(|baud| u32::try_from(baud).ok());
    let port = uno(reach, args)?;
    let own = image(opened)?;
    match shadow(&opened.project, &opened.program) {
        Ok(shadow) => by_pins(reach, &port, opened, &own, &shadow, time),
        Err(NoShadow::Serial) => by_words(reach, &port, opened, &own, baud, time),
        Err(why) => Err(format!(
            "the two cannot be compared. {}",
            why.words(ENGLISH)
        )),
    }
}

fn by_pins(
    reach: &impl Reach,
    port: &Port,
    opened: &Opened,
    own: &Image,
    shadow: &Shadow,
    time: Duration,
) -> Result<String, String> {
    let with_shadow = Image::from_words(&shadow.program).map_err(|problem| problem.to_string())?;
    let mut twin = Twin::new(&opened.project, &shadow.program);
    let said = twin.as_mut().and_then(|twin| twin.go(time));
    let mut simulated = Levels::default();
    simulated.hear(&said.ok_or("the simulated board stopped: `run` the project first")?);
    let visit = {
        let cable = reach.open(&port.name, BAUD);
        let mut cable = cable.map_err(|trouble| told(port, trouble))?;
        // One that tells nothing is not waited for without an end: this is
        // asked ten times a second.
        let mut left = (time + STARTS).as_millis() / 100;
        let goes_on = |levels: &Levels| {
            left = left.saturating_sub(1);
            left > 0 && levels.time() < time
        };
        block_on(watch(&mut cable, &with_shadow, Some(own), |_| {}, goes_on))
    };
    let after = left(&visit.left);
    let real = visit.heard.map_err(|why| stopped(why, &visit.left))?;
    if real.time().is_zero() {
        return Err(format!(
            "the board took the program and told nothing of its pins: see that nothing is on pins \
             0 and 1. {after}"
        ));
    }
    let pins = pins(&real, &simulated, &shadow.used);
    let mut answer = format!(
        "The pins of the two boards were compared for {:.1} s. {}\n",
        real.time().min(simulated.time()).as_secs_f64(),
        by_levels(&pins).words(ENGLISH)
    );
    for pin in &pins {
        let does = if pin.is_driven { "driven" } else { "read" };
        let _ = writeln!(answer, "{}, {does}: {}", pin.pin, parts(pin.parting));
    }
    answer += "What goes up and down between two looks, 0.8 ms apart, is not seen, nor is any \
               voltage. ";
    Ok(answer + &after)
}

/// How a pin of the real board is not as the simulated one.
fn parts(parting: Parting) -> String {
    let level = |high: bool| if high { "high" } else { "low" };
    match parting {
        Parting::Same => "the same".to_owned(),
        Parting::Level { high } => format!(
            "always {} on the real board, and always {} on the simulated one",
            level(high),
            level(!high)
        ),
        Parting::Still { high } => format!(
            "always {} on the real board, and it changes on the simulated one",
            level(high)
        ),
        Parting::Restless => "changes on the real board, and never on the simulated one".to_owned(),
        Parting::Share { by } => format!(
            "goes up and down fast on both, and is high for {:.0}% {} of the time on the real one",
            by.abs() * 100.0,
            if by > 0.0 { "more" } else { "less" }
        ),
        Parting::Timing { by } => format!(
            "does the same, {:.1}% {} on the real board",
            by.abs() * 100.0,
            if by > 0.0 { "slower" } else { "faster" }
        ),
        Parting::Unlike { at } => format!("the same until {:.2} s", at.as_secs_f64()),
        _ => "not the same".to_owned(),
    }
}

fn by_words(
    reach: &impl Reach,
    port: &Port,
    opened: &Opened,
    own: &Image,
    baud: Option<u32>,
    time: Duration,
) -> Result<String, String> {
    let twin = Twin::new(&opened.project, &opened.program);
    let mut twin = twin.ok_or("this project makes no circuit")?;
    let simulated = said(&mut twin, time).ok_or("the simulated board stopped: `run` it first")?;
    let baud = baud.unwrap_or_else(|| usual(twin.built().serial.framing().baud()));
    {
        let cable = reach.open(&port.name, BAUD);
        let mut cable = cable.map_err(|trouble| told(port, trouble))?;
        let sent = block_on(protobench_flash::send(&mut cable, own, |_| {}));
        sent.map_err(|failure| failure.to_string())?;
    }
    let cable = reach.open(&port.name, baud);
    let mut cable = cable.map_err(|trouble| told(port, trouble))?;
    let real = block_on(hear(&mut cable, time));
    let real = real.map_err(|Lost| {
        "the board was unplugged. The program of the project is on it.".to_owned()
    })?;
    let pairs = pairs(real.all(), simulated.all());
    let mut answer = format!(
        "What the two boards print was compared for {:.1} s from the first word of each, at \
         {baud} baud. {}\n",
        time.as_secs_f64(),
        by_text(&real, &simulated, &pairs).words(ENGLISH)
    );
    answer += &beside(&real, &simulated, &pairs);
    answer += "The program of the project is on the board, and running.";
    Ok(answer)
}

/// The rate people give for one a chip makes, which is never quite it.
// No chip goes faster than two million.
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn usual(baud: f64) -> u32 {
    let near = |usual: &&f64| (baud / **usual - 1.0).abs() < 0.025;
    let baud = USUAL.iter().find(near).copied().unwrap_or(baud);
    baud.round().clamp(1.0, 2e6) as u32
}

/// What the simulated board prints, for so long from its first word on.
fn said(twin: &mut Twin, time: Duration) -> Option<Lines> {
    let mut lines = Lines::default();
    let mut first = None;
    while twin.clock() < first.unwrap_or(STARTS) + time {
        let bytes = twin.go(HANDFUL)?;
        if !bytes.is_empty() {
            let now = twin.clock();
            let since = now.saturating_sub(*first.get_or_insert(now));
            lines.hear(since, &bytes);
        }
    }
    Some(lines)
}

/// The same of the real one, which is started over.
async fn hear(port: &mut impl Transport, time: Duration) -> Result<Lines, Lost> {
    start_over(port).await?;
    let start = port.clock();
    let mut lines = Lines::default();
    let mut first = None;
    let mut bytes = [0; 1024];
    loop {
        let left = (first.unwrap_or(start + STARTS) + time).saturating_sub(port.clock());
        if left.is_zero() {
            return Ok(lines);
        }
        let count = port.read(&mut bytes, left.min(HANDFUL)).await?;
        if count > 0 {
            let now = port.clock();
            let since = now.saturating_sub(*first.get_or_insert(now));
            lines.hear(since, bytes.get(..count).unwrap_or_default());
        }
    }
}

/// The lines of the two side by side, about where they part.
fn beside(real: &Lines, simulated: &Lines, pairs: &[Pair]) -> String {
    let mut answer = String::new();
    let apart = first_apart(pairs);
    let from = apart.unwrap_or_default().saturating_sub(BEFORE);
    let some = pairs.iter().enumerate().skip(from).take(BEFORE + AFTER);
    let text = |line: Option<&Line>| {
        let some = line.map(|line| line.text.chars().take(LETTERS).collect());
        some.unwrap_or_else(|| "(nothing)".to_owned())
    };
    for (n, pair) in some {
        let ours = text(pair.simulated.and_then(|n| simulated.all().get(n)));
        let theirs = text(pair.real.and_then(|n| real.all().get(n)));
        let mark = if apart == Some(n) { "→" } else { " " };
        let _ = if pair.like == Like::Same && ours == theirs {
            writeln!(answer, "{mark} both: {theirs}")
        } else {
            writeln!(answer, "{mark} real: {theirs}\n  simulated: {ours}")
        };
    }
    answer
}

#[cfg(test)]
mod tests {
    use std::{cell::RefCell, rc::Rc};

    use protobench_flash::fake::Fake;
    use protobench_project::{Kind, Project, Terminal};
    use protobench_selftest::Table;
    use serde_json::json;

    use super::*;
    use crate::board::{Trouble, What};

    type Home = Rc<RefCell<Option<Table>>>;

    /// A board on a table, on the only port there is.
    struct Desk {
        board: Home,
        opened: RefCell<Vec<u32>>,
    }

    /// The board, while its port is open.
    struct Cable {
        board: Table,
        home: Home,
    }

    impl Desk {
        fn new(there: Project) -> Self {
            let board = Table::new(there, Fake::new());
            Self {
                board: Rc::new(RefCell::new(Some(board))),
                opened: RefCell::default(),
            }
        }

        fn has(&self, opened: &Opened) -> bool {
            let board = self.board.borrow();
            let own = image(opened).unwrap();
            board
                .as_ref()
                .is_some_and(|board| board.flash().starts_with(own.bytes()))
        }
    }

    impl Drop for Cable {
        fn drop(&mut self) {
            let blank = Table::new(blink().project, Fake::new());
            *self.home.borrow_mut() = Some(std::mem::replace(&mut self.board, blank));
        }
    }

    impl Transport for Cable {
        async fn write(&mut self, bytes: &[u8]) -> Result<(), Lost> {
            self.board.write(bytes).await
        }

        async fn read(&mut self, into: &mut [u8], wait: Duration) -> Result<usize, Lost> {
            self.board.read(into, wait).await
        }

        async fn lines(&mut self, on: bool) -> Result<(), Lost> {
            self.board.lines(on).await
        }

        fn clock(&self) -> Duration {
            self.board.clock()
        }

        async fn pause(&mut self, time: Duration) {
            self.board.pause(time).await;
        }
    }

    fn port() -> Port {
        Port {
            name: "/dev/ttyACM0".to_owned(),
            what: What::Uno,
        }
    }

    impl Reach for Desk {
        type Cable = Cable;

        fn list(&self) -> Vec<Port> {
            vec![port()]
        }

        fn open(&self, _: &str, baud: u32) -> Result<Cable, Trouble> {
            self.opened.borrow_mut().push(baud);
            let board = self.board.borrow_mut().take().ok_or(Trouble::Busy)?;
            Ok(Cable {
                board,
                home: Rc::clone(&self.board),
            })
        }
    }

    /// A board that takes a program, which then does nothing.
    struct Mute;

    impl Reach for Mute {
        type Cable = Fake;

        fn list(&self) -> Vec<Port> {
            vec![port()]
        }

        fn open(&self, _: &str, _: u32) -> Result<Fake, Trouble> {
            Ok(Fake::new())
        }
    }

    fn blink() -> Opened {
        let hex = include_str!("../../../../examples/blink/blink.hex");
        let project = include_str!("../../../../examples/blink/blink.json");
        Opened::read(project, |_| Ok(hex.to_owned())).unwrap()
    }

    fn weather() -> Opened {
        let hex = include_str!("../../../../examples/weather/weather.hex");
        let project = include_str!("../../../../examples/weather/weather.json");
        Opened::read(project, |_| Ok(hex.to_owned())).unwrap()
    }

    fn at(name: &str) -> Terminal {
        Terminal::parse(name).unwrap()
    }

    fn here() -> Value {
        json!({"port": "/dev/ttyACM0"})
    }

    #[test]
    fn what_is_wrong_on_the_table_is_told_and_the_program_goes_back() {
        let opened = blink();
        let mut there = opened.project.clone();
        let led = there.parts.iter_mut().find(|part| part.id == "D1").unwrap();
        led.legs.swap(0, 1);
        let desk = Desk::new(there);
        let told = selftest(&desk, &opened, &here()).unwrap();
        let first = "The board is not wired as the project says.\n1. D1 is the wrong way round";
        assert!(told.starts_with(first), "{told}");
        assert!(told.ends_with("is on the board, and running."), "{told}");
        assert!(desk.has(&opened));
    }

    #[test]
    fn a_right_board_is_told_so_with_what_it_cannot_feel() {
        let opened = blink();
        let desk = Desk::new(opened.project.clone());
        let told = selftest(&desk, &opened, &here()).unwrap();
        assert!(told.starts_with("All that the board can feel"), "{told}");
        assert!(told.contains("would change: S1"), "{told}");
        assert!(desk.has(&opened));
    }

    #[test]
    fn nothing_is_opened_with_no_port_or_for_a_circuit_that_is_not_safe() {
        let mut opened = blink();
        let desk = Desk::new(opened.project.clone());
        for args in [json!({}), json!({"port": "/dev/sda"})] {
            assert!(selftest(&desk, &opened, &args).is_err());
            assert!(compare(&desk, &opened, &args).is_err());
        }
        let long = json!({"port": "/dev/ttyACM0", "ms": 60_000});
        let error = compare(&desk, &opened, &long).unwrap_err();
        assert!(error.contains("`ms` is a whole number"), "{error}");
        opened.project.add_wire(at("5V"), at("GND2"));
        let error = selftest(&desk, &opened, &here()).unwrap_err();
        assert!(error.contains("joins 5V straight to GND"), "{error}");
        assert_eq!(desk.opened.borrow().len(), 0);
    }

    #[test]
    fn a_pin_that_does_not_follow_the_program_is_told() {
        let opened = blink();
        let mut there = opened.project.clone();
        there.add_wire(at("D8"), at("GND2"));
        let desk = Desk::new(there);
        let mut args = here();
        args["ms"] = json!(2_000);
        let told = compare(&desk, &opened, &args).unwrap();
        assert!(told.contains("D8 stays low whatever"), "{told}");
        assert!(told.contains("D8, driven: always low on"), "{told}");
        assert!(told.contains("D2, read: the same"), "{told}");
        // The program with nothing behind it.
        assert!(desk.has(&opened));
    }

    #[test]
    fn what_two_boards_print_is_compared_at_the_speed_of_the_program() {
        let opened = weather();
        let mut args = here();
        args["ms"] = json!(7_000);
        let desk = Desk::new(opened.project.clone());
        let told = compare(&desk, &opened, &args).unwrap();
        assert!(
            told.contains("at 9600 baud. The two do the same."),
            "{told}"
        );
        assert!(told.contains("  both: "), "{told}");
        assert_eq!(*desk.opened.borrow(), [BAUD, 9_600]);

        let mut there = opened.project.clone();
        for part in &mut there.parts {
            if let Kind::Dht11 { celsius, humidity } = &mut part.kind {
                (*celsius, *humidity) = (27.0, 60.0);
            }
        }
        let told = compare(&Desk::new(there), &opened, &args).unwrap();
        assert!(told.contains("with other numbers"), "{told}");
        assert!(told.contains("→ real: "), "{told}");
    }

    #[test]
    fn a_board_that_tells_nothing_is_not_waited_for_without_an_end() {
        let error = compare(&Mute, &blink(), &here()).unwrap_err();
        assert!(error.contains("told nothing of its pins"), "{error}");
        let error = selftest(&Mute, &blink(), &here()).unwrap_err();
        assert!(error.contains("stopped answering"), "{error}");
        let told = compare(&Mute, &weather(), &here()).unwrap();
        assert!(told.contains("The real board says nothing"), "{told}");
    }

    #[test]
    fn a_board_on_a_table_is_for_no_stranger() {
        use crate::mcp::tool::tests::has;
        has("selftest", false);
        has("compare", false);
    }
}

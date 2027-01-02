//! A real Uno, for an assistant: which ports there are, sending a program to
//! the board on one, and hearing what it says. No port is opened but the one
//! that was named, and only if a board may be on it: opening the port of an
//! Uno starts its program over, and of something else who knows what.

use std::{fmt::Write as _, time::Duration};

use pollster::block_on;
use protobench_flash::{BAUD, Image, Lost, Transport, Way};
use protobench_project::Board;
use serde_json::Value;

use super::tool::{Done, Effect, Given, PATH, Takes, Tool, say, words};
use crate::{
    board::{Port, Trouble, What, start_over, way_to},
    ports,
};

/// The port of the board.
pub(crate) const PORT: Takes = Takes::new(
    "port",
    Given::Text,
    "The port of the board, as `ports` names it, such as /dev/ttyACM0 or \
                        COM3. No other is touched.",
)
.needed();

/// What the real board adds to the server.
pub(crate) const TOOLS: &[Tool] = &[
    Tool::new(
        "ports",
        "See which boards are plugged in",
        "The USB serial ports of this computer, with what is on each: an \
                Arduino Uno, a clone by its chip, or something else. It opens none of them.",
        Effect::Reads,
        |_| Ok(vec![words(&list(&Usb))]),
    )
    .at(110),
    Tool::new(
        "send",
        "Send a project's program to a real board",
        "Puts the program of a project, or of `example:<name>`, on the real \
                board at a port, an Arduino Uno or Nano, in place of the one it has, and reads \
                it back to be sure. A Nano may have either of two bootloaders, and both are \
                tried. Only when the person asks for it: the program it had is gone, and the \
                wiring on their desk is not seen from here. `run` the project first.",
        Effect::Replaces,
        |call| {
            let opened = call.opened()?;
            say(send(&Usb, opened.project.board, &opened.program, call.args))
        },
    )
    .at(120)
    .takes(&[PATH, PORT])
    .same_again()
    .doing(["sending it to the board…", "enviando para a placa…"])
    .did(Done::Said([
        "sent it to the real board",
        "enviou para a placa de verdade",
    ])),
    Tool::new(
        "hear",
        "Hear what a real board prints",
        "Starts the program of the real board at a port over, and tells what \
                it prints on its serial port for a while. The port is given back at the end.",
        Effect::Adds,
        |call| say(hear(&Usb, call.args)),
    )
    .at(130)
    .takes(&[
        PORT,
        Takes::new(
            "ms",
            Given::Whole,
            "For how long, 30000 at most. Left out, 3000. The \
                            bootloader takes the first second or two.",
        ),
        Takes::new(
            "baud",
            Given::Whole,
            "The number the program gives to Serial.begin(). Left \
                            out, 9600.",
        ),
        Takes::new(
            "type",
            Given::Text,
            "A line to type to it, 2 seconds after it starts over.",
        ),
    ])
    .same_again(),
];

/// How long the board is heard for, in milliseconds: as it comes, and at most.
const USUAL: u64 = 3_000;
const LONGEST: u64 = 30_000;
/// When a line is typed: optiboot is done by then, and the program listens.
const TYPES: Duration = Duration::from_secs(2);
/// How much of what it said is answered, in bytes: the last of it.
const KEPT: usize = 8_000;

/// The ports of this computer, or those of a test.
pub(crate) trait Reach {
    type Cable: Transport;
    fn list(&self) -> Vec<Port>;
    fn open(&self, port: &str, baud: u32) -> Result<Self::Cable, Trouble>;
}

/// Those of this computer.
pub(crate) struct Usb;

impl Reach for Usb {
    type Cable = ports::Cable;

    fn list(&self) -> Vec<Port> {
        ports::usb_ports()
    }

    fn open(&self, port: &str, baud: u32) -> Result<ports::Cable, Trouble> {
        ports::Cable::open(port, baud)
    }
}

/// What is on a port, in the language of an assistant.
fn what(port: &Port) -> String {
    match &port.what {
        What::Uno => "an Arduino Uno".to_owned(),
        What::Mega => "an Arduino Mega 2560".to_owned(),
        What::Other(name) => format!("an {name}, which no program can be sent to from here"),
        What::Bridge(chip) => {
            format!(
                "a {chip} chip, as a Nano and the clones of an Uno or a Mega have, and other things too"
            )
        }
        What::Unknown(Some(name)) => format!("{name:?}, by its own name"),
        What::Unknown(None) => "something with no name".to_owned(),
    }
}

/// What is plugged in. It opens nothing.
pub(super) fn list(reach: &impl Reach) -> String {
    let ports = reach.list();
    if ports.is_empty() {
        return "No board is plugged into this computer by USB. If the person says one is: the \
                cable may only carry power, or on Windows and macOS a clone may need the driver \
                of its CH340 chip."
            .to_owned();
    }
    let mut told = "Plugged into this computer by USB:\n".to_owned();
    for port in &ports {
        let _ = writeln!(told, "  {}: {}", port.name, what(port));
    }
    told
}

/// The port that was named, if there is one: any other name could lead to any
/// file of the computer.
fn named(reach: &impl Reach, args: &Value) -> Result<Port, String> {
    let name = args["port"].as_str().filter(|name| !name.is_empty());
    let name = name.ok_or("`port` names the port of the board: `ports` lists them")?;
    let ports = reach.list();
    let port = ports.iter().find(|port| port.name == name);
    port.cloned()
        .ok_or_else(|| format!("there is no port {name:?}. {}", list(reach)))
}

/// Why a port did not serve, and what to do about it.
pub(crate) fn told(port: &Port, trouble: Trouble) -> String {
    let name = &port.name;
    match trouble {
        Trouble::NotAllowed(Some(group)) => format!(
            "this account may not use {name}: the person has to run `sudo usermod -aG {group} \
             $USER` once in a terminal, and then log out and back in"
        ),
        Trouble::NotAllowed(None) => format!("the system does not let this account open {name}"),
        Trouble::Busy => format!(
            "another program has {name}: the serial monitor of the Arduino IDE, or the one of \
             the Protobench window, which gives it back when it is closed"
        ),
        Trouble::Gone => format!("{name} is not there any more: the board was unplugged"),
        Trouble::Unopened(said) => format!("{name} did not open: {said}"),
        Trouble::Refused { .. } => format!("{name} did not open"),
        Trouble::Failed(failure) => failure.to_string(),
    }
}

/// How a program gets to this board.
pub(crate) fn way(board: Board) -> Result<Way, String> {
    way_to(board).ok_or_else(|| {
        let [name, _] = board.called();
        format!(
            "no program is sent from here to a real {name} yet, and nothing was done to what is \
             on the port. The Arduino IDE sends one"
        )
    })
}

/// The same, when the program of a project on this board can be sent to what is
/// there.
pub(crate) fn uno(reach: &impl Reach, board: Board, args: &Value) -> Result<Port, String> {
    way(board)?;
    let port = named(reach, args)?;
    if let What::Other(name) = port.what {
        return Err(format!(
            "{} is an {name}, and a program can only be sent to an Arduino Uno, Nano or Mega",
            port.name
        ));
    }
    if port.what.has_another_chip(board) {
        let [name, _] = board.called();
        return Err(format!(
            "{} is {}, and the project is on an {name}: its program is for another chip, and \
             nothing was sent. `build` with another `board` takes the circuit there, with its \
             `code`",
            port.name,
            what(&port)
        ));
    }
    Ok(port)
}

/// Sends a program to the board on the port that was named.
pub(super) fn send(
    reach: &impl Reach,
    board: Board,
    program: &[u16],
    args: &Value,
) -> Result<String, String> {
    let port = uno(reach, board, args)?;
    let image = Image::from_words(way(board)?, program).map_err(|problem| problem.to_string())?;
    let mut cable = reach
        .open(&port.name, BAUD)
        .map_err(|trouble| told(&port, trouble))?;
    let sent = block_on(protobench_flash::send(&mut cable, &image, |_| {}));
    let sent = sent.map_err(|failure| failure.to_string())?;
    Ok(format!(
        "Sent {} bytes to the {} on {}, and read all of them back equal. The board is running \
         the program. `hear` tells what it prints; what it does with its pins only the person \
         sees.",
        sent.bytes, sent.board.chip, port.name
    ))
}

/// Starts the board on the port that was named over, and tells what it prints
/// for a while.
pub(super) fn hear(reach: &impl Reach, args: &Value) -> Result<String, String> {
    let number = |key: &str, usual: u64, most: u64| match &args[key] {
        Value::Null => Ok(usual),
        given => given
            .as_u64()
            .filter(|given| (1..=most).contains(given))
            .ok_or_else(|| format!("`{key}` is a whole number from 1 to {most}, not {given}")),
    };
    let line = args["type"].as_str();
    let usual = if line.is_some() { USUAL + 2_000 } else { USUAL };
    let time = Duration::from_millis(number("ms", usual, LONGEST)?);
    let baud = number("baud", 9_600, 2_000_000)?;
    let baud = u32::try_from(baud).unwrap_or(9_600);
    if line.is_some() && time <= TYPES {
        return Err(
            "a line is typed 2 seconds after the board starts over: give `ms` more than 2000"
                .to_owned(),
        );
    }
    let port = named(reach, args)?;
    let mut cable = reach
        .open(&port.name, baud)
        .map_err(|trouble| told(&port, trouble))?;
    let (said, is_gone) = block_on(listen(&mut cable, time, line));
    let mut answer = String::new();
    #[allow(clippy::cast_precision_loss)]
    let seconds = time.as_millis() as f64 / 1e3;
    if said.is_empty() {
        let _ = write!(
            answer,
            "It printed nothing in {seconds:.1} s at {baud} baud."
        );
    } else {
        let left = said.len().saturating_sub(KEPT);
        let text = String::from_utf8_lossy(&said[left..]);
        let _ = write!(
            answer,
            "In {seconds:.1} s from its reset, at {baud} baud, it printed{}:\n{}",
            if left > 0 {
                format!(" {} bytes, of which these are the last", said.len())
            } else {
                String::new()
            },
            text.trim_end()
        );
        let odd = |c: &char| {
            *c == char::REPLACEMENT_CHARACTER || c.is_control() && !" \t\r\n".contains(*c)
        };
        if text.chars().filter(odd).count() * 4 > text.chars().count() {
            answer += "\nMost of that is no text: `baud` is probably not the number the program \
                       gives to Serial.begin().";
        }
    }
    if is_gone {
        answer += "\nThen the board was unplugged.";
    }
    Ok(answer)
}

/// What comes for so long after a reset, and whether the port was gone before
/// the end.
async fn listen(port: &mut impl Transport, time: Duration, line: Option<&str>) -> (Vec<u8>, bool) {
    let mut said = Vec::new();
    let is_gone = take_in(port, time, line, &mut said).await.is_err();
    (said, is_gone)
}

async fn take_in(
    port: &mut impl Transport,
    time: Duration,
    mut line: Option<&str>,
    said: &mut Vec<u8>,
) -> Result<(), Lost> {
    start_over(port).await?;
    let start = port.clock();
    let mut bytes = [0; 4096];
    loop {
        let gone = port.clock().saturating_sub(start);
        if gone >= time {
            return Ok(());
        }
        if gone >= TYPES
            && let Some(line) = line.take()
        {
            port.write(format!("{line}\n").as_bytes()).await?;
        }
        let wait = time.saturating_sub(gone).min(Duration::from_millis(50));
        let count = port.read(&mut bytes, wait).await?;
        said.extend_from_slice(&bytes[..count]);
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use protobench_flash::fake::{Fake, Trouble as Wrong};
    use serde_json::json;

    use super::*;

    /// An Uno, a Leonardo and a printer, and which ports were opened.
    struct Bench {
        board: Fake,
        trouble: Option<Trouble>,
        opened: RefCell<Vec<(String, u32)>>,
    }

    fn bench(board: Fake) -> Bench {
        Bench {
            board,
            trouble: None,
            opened: RefCell::default(),
        }
    }

    impl Reach for Bench {
        type Cable = Fake;

        fn list(&self) -> Vec<Port> {
            let port = |name: &str, what| Port {
                name: name.to_owned(),
                what,
            };
            vec![
                port("/dev/ttyACM0", What::Uno),
                port("/dev/ttyACM1", What::Other("Arduino Leonardo")),
                port("/dev/ttyUSB0", What::Bridge("CH340")),
                port("/dev/ttyACM2", What::Mega),
            ]
        }

        fn open(&self, port: &str, baud: u32) -> Result<Fake, Trouble> {
            self.opened.borrow_mut().push((port.to_owned(), baud));
            self.trouble.clone().map_or(Ok(self.board.clone()), Err)
        }
    }

    #[test]
    fn no_port_is_opened_but_the_one_that_is_named() {
        let bench = bench(Fake::new());
        let told = list(&bench);
        assert!(told.contains("/dev/ttyACM0: an Arduino Uno"), "{told}");
        for args in [
            json!({}),
            json!({"port": ""}),
            json!({"port": "/dev/sda"}),
            json!({"port": "ttyACM0"}),
        ] {
            let error = send(&bench, Board::default(), &[0x1234; 200], &args).unwrap_err();
            assert!(error.contains("port"), "{error}");
            hear(&bench, &args).unwrap_err();
        }
        // One that is no Uno is refused by what it is, before it is touched.
        let error = send(
            &bench,
            Board::default(),
            &[0x1234; 200],
            &json!({"port": "/dev/ttyACM1"}),
        )
        .unwrap_err();
        assert!(error.contains("Arduino Leonardo"), "{error}");
        // And so is a Mega, for a program that is made for an Uno.
        let asked = json!({"port": "/dev/ttyACM2"});
        let error = send(&bench, Board::default(), &[0x1234; 200], &asked).unwrap_err();
        assert!(error.contains("an Arduino Mega 2560, and the project is on an Arduino Uno"));
        assert_eq!(bench.opened.borrow().len(), 0);

        let told = send(
            &bench,
            Board::default(),
            &[0x1234; 200],
            &json!({"port": "/dev/ttyUSB0"}),
        )
        .unwrap();
        assert!(told.starts_with("Sent 400 bytes to the ATmega328P on /dev/ttyUSB0"));
        let opened = [("/dev/ttyUSB0".to_owned(), 115_200)];
        assert_eq!(*bench.opened.borrow(), opened);
    }

    #[test]
    fn what_goes_wrong_is_said_with_what_the_person_can_do() {
        let mut bench = bench(Fake::new().with(Wrong::Silent));
        let args = json!({"port": "/dev/ttyACM0"});
        let error = send(&bench, Board::default(), &[0x1234; 200], &args).unwrap_err();
        assert!(
            error.starts_with("nothing answered on this port"),
            "{error}"
        );
        bench.trouble = Some(Trouble::NotAllowed(Some("dialout".to_owned())));
        let error = send(&bench, Board::default(), &[0x1234; 200], &args).unwrap_err();
        assert!(error.contains("sudo usermod -aG dialout $USER"), "{error}");
        bench.trouble = Some(Trouble::Busy);
        let error = hear(&bench, &args).unwrap_err();
        assert!(
            error.contains("another program has /dev/ttyACM0"),
            "{error}"
        );
    }

    #[test]
    fn what_the_board_prints_is_told_for_as_long_as_was_asked() {
        let board = bench(Fake::new().with(Wrong::Chatty));
        let asked = json!({"port": "/dev/ttyACM0", "ms": 100, "baud": 57_600});
        let told = hear(&board, &asked).unwrap();
        assert!(told.starts_with("In 0.1 s from its reset, at 57600 baud"));
        assert!(told.contains("\nhello\nhello\n"), "{told}");
        // Of a board that never stops, the last of it.
        let told = hear(&board, &json!({"port": "/dev/ttyACM0"})).unwrap();
        assert!(told.contains("of which these are the last"), "{told}");
        assert!(told.len() < KEPT + 200);

        let quiet = bench(Fake::new());
        let told = hear(&quiet, &json!({"port": "/dev/ttyACM0"})).unwrap();
        assert_eq!(told, "It printed nothing in 3.0 s at 9600 baud.");
        // The two bytes of a line get there, and then the cable is pulled.
        let pulled = bench(Fake::new().with(Wrong::Unplugged(2)));
        let asked = json!({"port": "/dev/ttyACM0", "type": "on"});
        let told = hear(&pulled, &asked).unwrap();
        assert!(told.ends_with("Then the board was unplugged."), "{told}");

        for (key, value) in [
            ("ms", json!(0)),
            ("ms", json!(60_000)),
            ("baud", json!(1.5)),
        ] {
            let mut asked = json!({"port": "/dev/ttyACM0"});
            asked[key] = value;
            let error = hear(&quiet, &asked).unwrap_err();
            assert!(error.contains(key), "{error}");
        }
        let hasty = json!({"port": "/dev/ttyACM0", "ms": 500, "type": "on"});
        assert!(hear(&quiet, &hasty).unwrap_err().contains("2000"));
        assert_eq!(quiet.opened.borrow().len(), 1);
    }

    #[test]
    fn what_is_plugged_in_is_for_no_stranger() {
        use super::super::tool::tests::has;
        has("ports", false);
        has("send", false);
        has("hear", false);
    }
}

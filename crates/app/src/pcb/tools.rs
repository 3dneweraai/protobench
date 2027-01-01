//! `board`: the circuit board of a project, with the files to have it made.

use protobench_pcb::{Board, Making, Open, Packed};
use serde_json::{Value, json};
use web_time::Instant;

use super::{EMPTY, refusal};
use crate::mcp::tool::{Answer, Call, Done, Effect, Given, PATH_TOO, Takes, Tool, words};

/// What an assistant can ask of it.
pub(super) const TOOLS: &[Tool] = &[Tool::new(
    "board",
    "Make the circuit board of a project",
    "Makes a circuit board of a project, or of `example:<name>`, that stands on a real Arduino \
     Uno as a shield: places the parts, lays the copper on two layers and checks it. Answers \
     whether every connection is made, the size, what the person has to know before ordering it, \
     and what is missing when there was no room for all. One file is written beside the project, \
     `<name>-board.zip`, over none that is there: the Gerber files in a ZIP of their own, to send \
     to a factory as it is, lists of parts, pictures of both sides, and the project of KiCad. A \
     board with something missing has no Gerber files, and is ended by hand in KiCad. Nothing is \
     ordered and nothing is sent anywhere: that is for the person.",
    Effect::Adds,
    |call| board(call),
)
.at(102)
.takes(&[
    PATH_TOO,
    Takes::new(
        "files",
        Given::OneOf(&["gerbers", "kicad"]),
        "Also answers the text of these files, one after another, in the order of `files`: what \
         a factory takes, or the project of KiCad. They are long, some 300 kB.",
    ),
])
.for_strangers_as(
    "Make the circuit board of a project",
    "Makes a circuit board of a project, or of `example:<name>`, that stands on a real Arduino \
     Uno as a shield: places the parts, lays the copper on two layers and checks it. Answers \
     whether every connection is made, the size, what the person has to know before ordering it, \
     and what is missing when there was no room for all. The person saves the files in the page, \
     at the link it answers: `Circuit board`, in the bar at the top. Nothing is ordered and \
     nothing is sent anywhere: that is for the person.",
)
.doing(["making a circuit board…", "fazendo uma placa de circuito…"])
.did(Done::Said([
    "made a circuit board",
    "fez uma placa de circuito",
]))];

fn board(call: &Call) -> Answer {
    let opened = call.opened()?;
    let [refusal, _] = refusal(&opened.project).unwrap_or(EMPTY);
    let making = Making::new(&opened.project).ok_or(refusal)?;
    let board = call.in_turn(|until| made(making, until))?;
    let is_example = call.args["path"]
        .as_str()
        .is_some_and(|path| path.starts_with("example:"));
    let link = call.link();
    let mut told = about(&board);
    let mut said = String::new();
    if let Some(link) = link {
        said = link;
    } else if is_example {
        "Nothing was written: an example has no folder. `build` a copy of it to have the file."
            .clone_into(&mut said);
    } else if call.is_here() {
        let zip = board.zip().ok_or("the board is too large for a ZIP")?;
        let path = call.put_beside("-board", "zip", &zip)?;
        told["saved"] = json!(path.display().to_string());
    }
    let asked = match call.args["files"].as_str() {
        None => Vec::new(),
        Some("gerbers") => board.gerbers().ok_or(
            "a board with a connection missing has no Gerber files: ask for `kicad`, or leave \
             `files` out",
        )?,
        Some("kicad") => {
            let all = board.files().into_iter();
            all.filter(|file| file.name.starts_with("kicad/")).collect()
        }
        Some(other) => {
            return Err(format!(
                "`files` is \"gerbers\" or \"kicad\", not {other:?}"
            ));
        }
    };
    if !asked.is_empty() {
        told["files"] = asked.iter().map(|file| file.name.as_str()).collect();
    }
    let mut answer = vec![words(&told.to_string())];
    if !said.is_empty() {
        answer.push(words(&said));
    }
    let text = |file: &Packed| words(&String::from_utf8_lossy(&file.bytes));
    answer.extend(asked.iter().map(text));
    Ok(answer)
}

/// Makes it, for as long as somebody waits.
fn made(mut making: Making, until: Instant) -> Result<Board, String> {
    loop {
        if let Some(board) = making.step() {
            return Ok(board);
        }
        if Instant::now() > until {
            return Err("this circuit takes too long to be made a board of here".to_owned());
        }
    }
}

/// What there is to know of it, as data.
fn about(board: &Board) -> Value {
    let (wide, high) = board.size();
    let open = |open: &Open| {
        let ((from, one), (to, other)) = (&open.from, &open.to);
        json!({"net": open.net, "from": format!("{from}.{one}"), "to": format!("{to}.{other}")})
    };
    let notes = board.notes.iter().map(|note| note.words()[0]);
    json!({
        "every_connection_is_made": board.is_done(),
        "missing": board.open.iter().map(open).collect::<Vec<Value>>(),
        "width_mm": (wide * 10.0).round() / 10.0,
        "height_mm": (high * 10.0).round() / 10.0,
        "layers": 2,
        "parts_to_solder": board.placed.len().saturating_sub(1),
        "before_ordering": notes.collect::<Vec<&str>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mcp::tool::tests::has;

    #[test]
    fn anybody_may_have_a_board_made() {
        has("board", true);
    }

    #[test]
    fn a_project_on_another_board_is_told_why_it_has_none() {
        let text = include_str!("../../../../examples/blink/blink.json");
        let mut project = protobench_project::Project::read(text).unwrap();
        assert_eq!(refusal(&project), None);
        project.board = protobench_project::Board::named("nano").unwrap();
        let [english, portuguese] = refusal(&project).unwrap();
        assert!(english.contains("Uno") && portuguese.contains("Uno"));
        project.parts.clear();
        assert_eq!(refusal(&project), Some(EMPTY));
    }

    #[test]
    fn a_board_that_takes_too_long_is_given_up() {
        let text = include_str!("../../../../examples/blink/blink.json");
        let project = protobench_project::Project::read(text).unwrap();
        let making = Making::new(&project).unwrap();
        let late = Instant::now()
            .checked_sub(std::time::Duration::from_millis(1))
            .unwrap();
        assert!(made(making, late).unwrap_err().contains("too long"));
    }
}

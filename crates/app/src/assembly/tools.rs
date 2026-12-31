//! `assembly`: the steps that build a project on a real table, as data, for an
//! assistant to lead somebody through them.

use protobench_assembly::{Assembly, What};
use serde_json::{Value, json};

use crate::mcp::tool::{Call, Effect, Given, PATH_TOO, Takes, Tool, say};

/// What the guided assembly adds to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "assembly",
    "Build it on a real table, step by step",
    "The steps that build the circuit on a real breadboard, in the order a careful person does \
     them: the boards, the parts, the signal wires, ground, 5V, and the USB cable the last. Each \
     step is one part or one wire: `take` is what to take in hand, `where` the hole or the pin of \
     each leg or end, `care` what breaks or does not work when it is not minded, and `also` what \
     helps. Lead the person one step at a time, and wait for each to be done. The window shows \
     the same with the key M, with a page to print. Some things are not as on the bench, for a \
     real button has four legs and a display takes a wire for each pin: go by the holes told here. \
     Also takes `example:<name>`.",
    Effect::Reads,
    |call| say(steps(call)),
)
.at(95)
.takes(&[
    PATH_TOO,
    Takes::new(
        "language",
        Given::OneOf(&["en", "pt-BR"]),
        "What the words of the steps are in: `en`, when it is left out, or `pt-BR`.",
    ),
])
.for_strangers()];

fn steps(call: &Call) -> Result<String, String> {
    let opened = call.opened()?;
    let language = match call.args["language"].as_str().unwrap_or("en") {
        "en" => 0,
        "pt-BR" => 1,
        other => return Err(format!("`language` is \"en\" or \"pt-BR\", not {other:?}")),
    };
    if opened.project.parts.is_empty() && opened.project.wires.is_empty() {
        return Err("There is nothing on the bench to build.".to_owned());
    }
    let assembly = Assembly::new(&opened.project);
    Ok(told(&assembly, language).to_string())
}

/// All of the steps, in one of the two languages.
fn told(assembly: &Assembly, language: usize) -> Value {
    let all = assembly.steps().iter().enumerate().map(|(n, step)| {
        let words = assembly.words(*step);
        let mut told = json!({
            "step": n + 1,
            "stage": step.stage.title()[language],
            "take": words.title[language],
        });
        if let Some(name) = &words.name {
            told["name"] = json!(name);
        }
        let project = assembly.project();
        match step.what {
            What::Part(n) => told["id"] = json!(project.parts[n].id),
            What::Wire(n) => told["color"] = json!(project.wires[n].color),
            _ => {}
        }
        let places = words.spots.iter().map(|spot| {
            let mut place = json!({"at": spot.at.to_string(), "words": spot.words[language]});
            if let Some(leg) = &spot.leg {
                place["leg"] = json!(leg[language]);
            }
            place
        });
        let places: Vec<Value> = places.collect();
        if !places.is_empty() {
            told["where"] = json!(places);
        }
        for (key, is_care) in [("care", true), ("also", false)] {
            let notes = words.notes.iter().filter(|note| note.is_care == is_care);
            let notes: Vec<&String> = notes.map(|note| &note.text[language]).collect();
            if !notes.is_empty() {
                told[key] = json!(notes);
            }
        }
        told
    });
    let all: Vec<Value> = all.collect();
    json!({"count": all.len(), "steps": all})
}

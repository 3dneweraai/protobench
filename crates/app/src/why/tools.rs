//! Why a part does not do what was expected of it, told to an assistant as
//! data: each thing on the way to it, with what was measured there.

use protobench_project::{Deed, Pick, Project, State, Step, Unit, Wish};
use serde_json::{Value, json};

use crate::{
    cures,
    mcp::{
        run,
        tool::{Call, Done, Effect, Given, PATH_TOO, Takes, Tool, say},
    },
    sim::Sim,
};

/// What it adds to the server.
pub(super) const TOOLS: &[Tool] = &[Tool::new(
    "why",
    "Find out why a part does not work",
    "For a part that does not do what was expected of it: follows what it needs, from what \
     drives it to what it shows, and answers the first thing that is missing. It is read from \
     the chip as it runs and from what was measured, and not from the text of the program: \
     whether the pin was made an output, whether it went high, what current went through. \
     Answers `works` and `steps`, in order: `what` was looked at, its `state` (`passed`; \
     `broken`, and nothing after it can work; `untried`: nobody pressed or changed what tells), \
     `measured`, which proves it, the `parts` and the points, `at`, it is about, and for the one \
     that is broken the `cure`. `fix` is there when a change surely cures it: give its `id` to \
     the tool `fix`. It runs from power-on, for some 3 seconds. A button that matters is pressed \
     twice meanwhile; with `steps` you say what is done. Also takes `example:<name>`.",
    Effect::Reads,
    |call| say(why(call)),
)
.at(55)
.takes(&[
    PATH_TOO,
    Takes::new(
        "part",
        Given::Text,
        "The part, by its `id`, such as \"D1\".",
    )
    .needed(),
    Takes::new(
        "expected",
        Given::OneOf(&DEEDS),
        "What it should do. Left out, it is what such a part is for: an LED lights, a motor \
         turns, a button is noticed by the program (`is-heard`).",
    ),
    Takes::new(
        "when",
        Given::Text,
        "The part, by its `id`, that should make it happen, such as the button that turns the \
         LED on.",
    ),
    Takes::new(
        "steps",
        Given::Objects,
        "What is done meanwhile, as in `run`: {\"ms\": 500}, {\"press\": \"S1\"}, {\"release\": \
         \"S1\"}, {\"set\": \"R1\", \"turn\": 0.8}, {\"type\": \"on\"}. The last 10 seconds \
         count. The last step is an `ms`.",
    )
    .at_most(STEPS),
])
.for_strangers()
.doing(["looking for what stops it…", "procurando o que impede…"])
.did(Done::Said([
    "looked for why a part does not work",
    "procurou por que uma peça não funciona",
]))];

/// How many steps a stranger may ask for.
const STEPS: usize = 64;

/// What can be expected of a part, by [`Deed::tag`].
const DEEDS: [&str; 10] = [
    "lights",
    "blinks",
    "sounds",
    "turns",
    "pulls",
    "shows",
    "is-heard",
    "lets-through",
    "charges",
    "outputs",
];

/// An assistant is told in English.
const ENGLISH: Pick = |english, _| english;

fn why(call: &mut Call) -> Result<String, String> {
    let args = call.args;
    let opened = call.opened()?;
    let wish = wish(&opened.project, args)?;
    let own;
    let steps = match &args["steps"] {
        Value::Array(steps) if !steps.is_empty() => steps.as_slice(),
        _ => {
            own = usual(&opened.project, wish);
            &own
        }
    };
    let sim = run::after(call, opened, steps)?;
    let answer = sim
        .why(wish)
        .ok_or("nothing is known of what that part needs for that")?;
    let project = &sim.opened.project;
    let id = |part: usize| project.parts.get(part).map(|part| part.id.as_str());
    let asked: u64 = steps.iter().filter_map(|step| step["ms"].as_u64()).sum();
    let ran = call.act.ran.unwrap_or(asked);
    let stopped = sim.error.clone().or_else(|| {
        let is_short = ran < asked;
        is_short.then(|| format!("it takes long to simulate: {ran} ms of the {asked} were run"))
    });
    let told: Vec<Value> = answer.steps.iter().map(|step| told(&sim, step)).collect();
    let all = json!({
        "part": id(wish.part),
        "expected": wish.deed.tag(),
        "when": wish.when.and_then(id),
        "works": answer.works(),
        "steps": told,
        "looked_at_s": (answer.seconds * 10.0).round() / 10.0,
        "stopped": stopped,
    });
    serde_json::to_string_pretty(&all).map_err(|e| e.to_string())
}

/// What is asked about, or what is wrong with asking that.
fn wish(project: &Project, args: &Value) -> Result<Wish, String> {
    let find = |id: &str| {
        let mut parts = project.parts.iter();
        parts.position(|part| part.id == id).ok_or_else(|| {
            let all: Vec<&str> = project.parts.iter().map(|part| part.id.as_str()).collect();
            format!(
                "there is no part called {id:?}: there is {}",
                all.join(", ")
            )
        })
    };
    let part = find(args["part"].as_str().unwrap_or_default())?;
    let kind = project.parts[part].kind;
    let id = &project.parts[part].id;
    let usual = Wish::usual(project, part).ok_or_else(|| format!("{id} does nothing"))?;
    let deed = match args["expected"].as_str() {
        None => usual.deed,
        Some(asked) => {
            let mut deeds = kind.deeds().iter().map(|(deed, _)| *deed);
            deeds.find(|deed| deed.tag() == asked).ok_or_else(|| {
                let does = kind.deeds().iter().map(|(deed, _)| deed.tag());
                let does: Vec<&str> = does.collect();
                format!(
                    "{id} is not a part that does {asked:?}: it {}",
                    does.join(", or ")
                )
            })?
        }
    };
    let when = match args["when"].as_str() {
        None => None,
        Some(other) => {
            let when = find(other)?;
            if when == part {
                return Err(format!(
                    "{id} is what should make {id} do it: name another part"
                ));
            }
            if project.parts[when].kind.needs(Deed::IsHeard).is_none() {
                return Err(format!(
                    "{other} is nothing the program hears: name a button or a sensor"
                ));
            }
            Some(when)
        }
    };
    Ok(Wish { part, deed, when })
}

/// What is done to a circuit when nobody says: nothing, for 3 seconds, or the
/// button that matters pressed twice.
fn usual(project: &Project, wish: Wish) -> Vec<Value> {
    let own = (wish.deed == Deed::IsHeard).then_some(wish.part);
    let touched = wish.when.or(own).and_then(|part| project.parts.get(part));
    let twice = |on: Value, off: Value| {
        vec![
            json!({"ms": 1000}),
            on.clone(),
            json!({"ms": 600}),
            off.clone(),
            json!({"ms": 600}),
            on,
            json!({"ms": 600}),
            off,
            json!({"ms": 600}),
        ]
    };
    let Some(part) = touched else {
        return vec![json!({"ms": 3100})];
    };
    let (id, package) = (&part.id, part.kind.package());
    // Turned by a few clicks, or flipped, as a hand does.
    let mut settings = package.settings.iter().zip(part.kind.settings());
    let turned = settings.find_map(|(range, (name, at))| {
        let (on, off) = match range.unit? {
            #[allow(clippy::cast_possible_truncation)]
            Unit::Clicks => (json!(at as i64 + 4), json!(at as i64)),
            Unit::YesOrNo if range.hand.as_ref()?.by_click => (json!(at == 0.0), json!(at != 0.0)),
            _ => return None,
        };
        Some((json!({"set": id, name: on}), json!({"set": id, name: off})))
    });
    if let Some((on, off)) = turned {
        twice(on, off)
    } else if !package.keys.is_empty() {
        let key = package.keys.any();
        twice(
            json!({"press": id, "key": key}),
            json!({"release": id, "key": key}),
        )
    } else if package.presses.is_some() {
        twice(json!({"press": id}), json!({"release": id}))
    } else {
        vec![json!({"ms": 3100})]
    }
}

/// A step of the way, as data.
fn told(sim: &Sim, step: &Step) -> Value {
    let project = &sim.opened.project;
    let words = step.words(project, ENGLISH, |part| &part.id);
    let parts = step.parts.iter().filter_map(|n| project.parts.get(*n));
    let parts: Vec<&str> = parts.map(|part| part.id.as_str()).collect();
    let mut told = json!({
        "check": step.check.tag(),
        "state": match step.state {
            State::Passed => "passed",
            State::Broken => "broken",
            State::Untried => "untried",
        },
        "what": words.what,
        "measured": words.proof,
        "parts": parts,
        "at": step.at,
    });
    if let Some(cure) = words.cure {
        told["cure"] = json!(cure);
    }
    let fix = step.finding.as_ref().and_then(|finding| {
        let bodies = cures::in_the_way(project, &sim.scene);
        let fix = cures::fix(project, &bodies, sim.facts(), finding)?;
        Some(json!({"id": finding.id(project), "does": fix.cure.name(ENGLISH)}))
    });
    if let Some(fix) = fix {
        told["fix"] = fix;
    }
    told
}

#[cfg(test)]
mod tests {
    use protobench_contracts::Span;

    use super::*;
    use crate::{Opened, mcp::tests::call};

    fn ask(args: &Value) -> Value {
        let (text, is_wrong) = call("why", args);
        assert!(!is_wrong, "{text}");
        serde_json::from_str(&text).unwrap()
    }

    fn states(answer: &Value) -> Vec<&str> {
        let steps = answer["steps"].as_array().unwrap().iter();
        steps.map(|step| step["state"].as_str().unwrap()).collect()
    }

    #[test]
    fn anybody_may_ask_why_and_every_deed_can_be_named() {
        crate::mcp::tool::tests::has("why", true);
        assert_eq!(DEEDS, Deed::ALL.map(Deed::tag));
    }

    #[test]
    fn a_light_that_works_is_told_so_with_a_measure_for_each_step() {
        let answer = ask(
            &json!({"path": "example:blink-with-a-button", "part": "D1", "expected": "blinks"}),
        );
        assert_eq!(answer["works"], true, "{answer:#}");
        assert_eq!(answer["part"], "D1");
        assert!(states(&answer).iter().all(|state| *state == "passed"));
        let steps = answer["steps"].as_array().unwrap();
        let measured = steps.iter().filter(|step| !step["measured"].is_null());
        assert!(measured.count() >= 3, "{answer:#}");
        assert!(steps.iter().all(|step| step.get("cure").is_none()));
    }

    #[test]
    fn a_button_is_pressed_by_itself_to_know_whether_the_program_hears_it() {
        let heard = ask(&json!({"path": "example:blink-with-a-button", "part": "S1"}));
        assert_eq!(heard["expected"], "is-heard");
        assert_eq!(heard["works"], true, "{heard:#}");
        // With nobody at it there is nothing to tell by.
        let alone =
            json!({"path": "example:blink-with-a-button", "part": "S1", "steps": [{"ms": 1000}]});
        let alone = ask(&alone);
        assert_eq!(alone["works"], false);
        assert_eq!(states(&alone).last(), Some(&"untried"));
    }

    #[test]
    fn what_makes_no_sense_to_ask_is_refused_with_what_does() {
        for (args, says) in [
            (json!({"part": "D9"}), "there is R1, D1, S1"),
            (
                json!({"part": "D1", "expected": "turns"}),
                "it lights, or blinks",
            ),
            (json!({"part": "D1", "when": "D1"}), "name another part"),
            (
                json!({"part": "D1", "when": "R1"}),
                "nothing the program hears",
            ),
            (
                json!({"part": "D1", "steps": [{"read": "x"}]}),
                "`run` looks inside",
            ),
        ] {
            let mut args = args;
            args["path"] = json!("example:blink-with-a-button");
            let (text, is_wrong) = call("why", &args);
            assert!(is_wrong && text.contains(says), "{args}: {text}");
        }
    }

    #[test]
    fn the_step_that_is_broken_says_what_to_do_and_names_what_fixes_it() {
        let mut opened = Opened::blink().unwrap();
        opened.project.parts[1].legs.reverse();
        let mut sim = Sim::new(opened).unwrap();
        sim.run_for(Span::from_ms(2_000));
        let wish = Wish::usual(&sim.opened.project, 1).unwrap();
        let answer = sim.why(wish).unwrap();
        let told = told(&sim, answer.stop().unwrap());
        assert_eq!(told["state"], "broken", "{told:#}");
        assert!(told["cure"].as_str().is_some_and(|cure| !cure.is_empty()));
        assert_eq!(told["fix"]["does"], "Turn it around");
        assert_eq!(told["fix"]["id"], "backwards:D1");
    }
}

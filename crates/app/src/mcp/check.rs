//! What is wrong with a circuit, told to an assistant as data, and what surely
//! cures it, done by the name of what is wrong.

use std::fmt::Write as _;
use std::time::Instant;

use protobench_contracts::Span;
use protobench_project::{Facts, Finding, Pick, Project, Severity, findings};
use serde_json::{Value, json};

use super::{
    PATIENCE, circuit, files,
    hosted::Place,
    open, past, run, shared, there,
    tool::{Done, Effect, Given, PATH, PATH_TOO, Takes, Tool, say},
};
use crate::{
    Opened,
    cures::{self, Fix},
    follow,
    live::{self, Act},
    sim::Sim,
    text::tr,
};

/// What the problems add to the server.
pub(crate) const TOOLS: &[Tool] = &[
    Tool::new(
        "check",
        "Look for what is wrong with a circuit",
        "Everything that is wrong with the circuit of a project, or will not \
                work, the worst first: an LED with no resistor, a part the wrong way around, a \
                short, a leg that is loose, a button with nothing that holds its pin, a pin that \
                gives too much, one the program never touches. It looks at the wiring, and at \
                what 3 seconds of the program do, with nobody touching anything. Answers \
                `problems`, each with its `id`, its `severity` (`breaks`: on a real table \
                something is damaged; `fails`: it does not work; `note`: worth knowing, and it \
                may be meant), `what` is wrong, `why`, the `cure`, and the `parts`, the `wires` \
                and the points, `at`, it is about. `fix` is there when a change surely cures it, \
                and `fix` does it; with none, the cure is yours to `build`. No problems means \
                the circuit looks right, and not that the program does what was asked: `run` \
                shows that.",
        Effect::Reads,
        |call| say(check(call.place, call.args, call.act)),
    )
    .at(50)
    .takes(&[PATH_TOO])
    .for_strangers()
    .doing(["looking for problems…", "procurando problemas…"])
    .did(Done::By(looked)),
    Tool::new(
        "fix",
        "Cure what is wrong with a circuit",
        "Does what surely cures one problem of a project and writes it: turns \
                a part around, puts 220 Ω in line with an LED, or 10 kΩ that hold the pin of a \
                button. Only for a problem that `check` told with a `fix`. All else stays where \
                it is, but for the wires that have to go to the new part. Answers how the \
                circuit is after it, and what is left.",
        Effect::Adds,
        |call| say(fix(call.place, call.args, call.act)),
    )
    .at(60)
    .takes(&[
        PATH,
        Takes::new(
            "id",
            Given::Text,
            "The `id` of the problem, as `check` tells it, such as \
                            \"no-resistor:D1\".",
        )
        .needed(),
    ])
    .for_strangers()
    .doing(["fixing it…", "consertando…"])
    .did(Done::Changed),
];

/// What the window says of a look at the circuit.
fn looked(act: &Act) -> (String, bool) {
    let told = if act.danger {
        tr(
            "found something that would burn",
            "achou algo que queimaria",
        )
    } else {
        tr("looked for problems", "procurou problemas")
    };
    (told.to_owned(), act.danger)
}

/// How long the circuit runs to be looked at, in simulated milliseconds: a
/// little more than it takes to say that a program leaves a pin alone.
const LOOKED: u64 = 3_100;
/// How often what would burn is looked for meanwhile, in milliseconds.
const EACH: u64 = 10;

/// An assistant is told in English.
const ENGLISH: Pick = |english, _| english;

/// A circuit that ran for a while, and what is wrong with it.
struct Looked {
    sim: Sim,
    found: Vec<Finding>,
    ran: u64,
}

impl Looked {
    /// Runs a project from power-on, with nobody touching it.
    fn at(opened: Opened) -> Result<Self, String> {
        let mut sim = Sim::new(opened)?;
        let until = Instant::now() + PATIENCE;
        let mut burnt = Vec::new();
        let mut ran = 0;
        while ran < LOOKED && sim.error.is_none() && Instant::now() < until {
            sim.run_for(Span::from_ms(EACH));
            ran += EACH;
            for danger in sim.dangers() {
                run::worst(&mut burnt, danger);
            }
        }
        // What burnt at the start and is quiet by now burnt all the same.
        let mut found = burnt;
        for finding in sim.findings() {
            if !found.iter().any(|known| known.is_same(finding)) {
                found.push(finding.clone());
            }
        }
        found.sort_by_key(|finding| finding.severity);
        Ok(Self { sim, found, ran })
    }

    fn project(&self) -> &Project {
        &self.sim.opened.project
    }

    fn fix(&self, finding: &Finding) -> Option<Fix> {
        let project = self.project();
        let bodies = cures::in_the_way(project, &self.sim.scene);
        cures::fix(project, &bodies, self.sim.facts(), finding)
    }

    fn burns(&self) -> bool {
        let mut found = self.found.iter();
        found.any(|finding| finding.severity == Severity::Breaks)
    }
}

/// Something that is wrong, as data.
fn told(project: &Project, finding: &Finding, fix: Option<&Fix>) -> Value {
    let words = finding.words(project, ENGLISH, |part| &part.id);
    let parts = finding.parts.iter().filter_map(|n| project.parts.get(*n));
    let parts: Vec<&str> = parts.map(|part| part.id.as_str()).collect();
    let wires = finding.wires.iter().filter_map(|n| project.wires.get(*n));
    let wires: Vec<Value> = wires.map(|wire| json!([wire.from, wire.to])).collect();
    json!({
        "id": finding.id(project),
        "severity": match finding.severity {
            Severity::Breaks => "breaks",
            Severity::Fails => "fails",
            Severity::Note => "note",
        },
        "what": words.what,
        "why": words.why,
        "cure": words.cure,
        "parts": parts,
        "wires": wires,
        "at": finding.at,
        "fix": fix.map(|fix| fix.cure.name(ENGLISH)),
    })
}

/// Everything that is wrong with a project, the worst first.
pub(super) fn check(place: Place, args: &Value, act: &mut Act) -> Result<String, String> {
    let (opened, _) = open(place, args)?;
    let _turn = place.turn()?;
    let looked = Looked::at(opened)?;
    act.ran = Some(looked.ran);
    act.danger = looked.burns();
    let project = looked.project();
    let found = looked.found.iter();
    let problems: Vec<Value> = found
        .map(|finding| told(project, finding, looked.fix(finding).as_ref()))
        .collect();
    let all = json!({
        "problems": problems,
        "ran_ms": looked.ran,
        "stopped": looked.sim.error,
    });
    serde_json::to_string_pretty(&all).map_err(|e| e.to_string())
}

/// Does what surely cures something `check` told of, and writes the project.
pub(super) fn fix(place: Place, args: &Value, act: &mut Act) -> Result<String, String> {
    fix_while(place, args, act, || {})
}

/// The same, with what someone else does between the look at the project and
/// the writing of it.
pub(super) fn fix_while(
    place: Place,
    args: &Value,
    act: &mut Act,
    meanwhile: impl FnOnce(),
) -> Result<String, String> {
    let files = files(place, args)?;
    let asked = args["id"].as_str().filter(|id| !id.is_empty());
    let asked = asked.ok_or("`id` is that of a problem, as `check` tells it")?;
    let before = there(&files.project)?;
    let (opened, _) = open(place, args)?;
    let looked = {
        let _turn = place.turn()?;
        Looked::at(opened)?
    };
    let project = looked.project();
    let mut found = looked.found.iter();
    let Some(finding) = found.find(|finding| finding.id(project) == asked) else {
        let ids: Vec<String> = looked.found.iter().map(|f| f.id(project)).collect();
        let there_is = if ids.is_empty() {
            "nothing looks wrong with it now".to_owned()
        } else {
            format!("what is wrong now is {}", ids.join(", "))
        };
        return Err(format!("there is no problem {asked:?} here: {there_is}"));
    };
    let Some(fix) = looked.fix(finding) else {
        let words = finding.words(project, ENGLISH, |part| &part.id);
        return Err(format!(
            "nothing that can be done here is certain to cure {asked}, so nothing was changed. \
             What to do: {} `build` it so",
            words.cure
        ));
    };
    let program = &looked.sim.opened.program;
    protobench_project::build(&fix.project, program).map_err(|e| e.to_string())?;
    let text = fix.project.write().map_err(|e| e.to_string())?;

    meanwhile();
    // That took a while: from here on nobody else writes the project.
    let _alone = place.is_here().then(|| live::hold(&files.project));
    let beside = follow::ENDINGS.map(|ending| files.project.with_extension(ending));
    let beside = beside.iter().chain([&files.firmware]);
    let beside = beside.filter_map(|path| Some(path.metadata().ok()?.len()));
    let _held = place.room(&files, text.len() as u64 + beside.sum::<u64>())?;
    if there(&files.project)? != before {
        return Err(
            "the project was changed while it was looked at, so nothing was written: `check` it \
             again"
                .to_owned(),
        );
    }
    // As with `build`, how it was and how it is now are versions to go back to.
    past::keep(place, args);
    follow::stage(&files.project, &text)?.put()?;
    past::keep(place, args);
    place.built();
    let mut news = None;
    if place.is_here() {
        news = shared::news(&files.project, project);
        if news.is_none() {
            // It knew all of it, and is told the rest here. Otherwise what the
            // person did stays theirs until it is read.
            shared::built(&files.project, Some(fix.project.clone()), None);
        }
    }
    act.changes = project.changes(&fix.project);

    let mut said = format!(
        "{asked}: {}\nWrote {}.\n",
        fix.cure.done(ENGLISH),
        files.project.display()
    );
    if let Some(news) = news {
        let _ = writeln!(said, "{news}");
    }
    said += &circuit::joined(&fix.project);
    said += &left(&fix.project, looked.sim.facts());
    Ok(said)
}

/// What is still wrong after a fix, by its name, from how it is joined: what
/// was measured before it is no longer so.
fn left(project: &Project, facts: &Facts) -> String {
    let found = findings(project, Some(&facts.of_the_program()));
    let mut said = String::from(if found.is_empty() {
        "Nothing else looks wrong with how it is joined.\n"
    } else {
        "What is left:\n"
    });
    for finding in found {
        let words = finding.words(project, ENGLISH, |part| &part.id);
        let _ = writeln!(said, "  {}: {}", finding.id(project), words.what);
    }
    said += "The currents were not measured again: `check` it for that.\n";
    said
}

#[cfg(test)]
mod tests {
    #[test]
    fn anybody_may_look_for_what_is_wrong_and_cure_it() {
        use super::super::tool::tests::has;
        has("check", true);
        has("fix", true);
    }
}

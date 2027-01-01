//! `duplicate`: copies of some parts of a project, beside them.

use std::fmt::Write as _;

use protobench_project::Part;
use protobench_view::Scene;
use serde_json::Value;

use super::{
    circuit, files,
    hosted::{PARTS, Place},
    past, shared, there,
    tool::{Done, Effect, Given, PATH, Takes, Tool, say},
};
use crate::{
    copies::Copies,
    follow,
    live::{self, Act},
};

/// What copying adds to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "duplicate",
    "Copy parts of a circuit",
    "Puts a copy of some parts beside them, in the nearest free place of \
                the breadboard or of the desk: with their values, their sides and the wires \
                among them, and joined to nothing else but the rails they were in. Each copy \
                gets an `id` of its own, which the answer tells, and nothing that is there \
                moves. To join the copies to the rest, `read` the project and `build` it with \
                more nets.",
    Effect::Adds,
    |call| say(duplicate(call.place, call.args, call.act)),
)
.at(40)
.takes(&[
    PATH,
    Takes::new(
        "parts",
        Given::Texts,
        "The `id` of each part to copy, such as [\"R1\", \"D1\"].",
    )
    .needed()
    .at_most(PARTS),
])
.for_strangers()
.doing(["copying parts…", "copiando componentes…"])
.did(Done::Changed)];

/// Puts copies of some parts of a project beside them. All else, the program
/// too, is as it was.
fn duplicate(place: Place, args: &Value, act: &mut Act) -> Result<String, String> {
    let files = files(place, args)?;
    let asked = args["parts"].as_array().filter(|asked| !asked.is_empty());
    let asked = asked
        .ok_or("`parts` is a list with the `id` of each part to copy, such as [\"R1\", \"D1\"]")?;
    // The person may be changing it: nobody else writes it meanwhile.
    let _alone = place.is_here().then(|| live::hold(&files.project));
    let was = there(&files.project)?.ok_or_else(|| {
        format!(
            "there is no project at {} to copy parts of: `build` it first",
            files.project.display()
        )
    })?;
    let mut parts = Vec::new();
    for id in asked {
        let id = id.as_str().unwrap_or_default();
        let found = was.parts.iter().position(|part| part.id == id);
        parts.push(found.ok_or_else(|| circuit::no_part(&was, id))?);
    }
    parts.sort_unstable();
    parts.dedup();
    let scene = Scene::new(&was);
    let copied = was.copied(&parts, |part| scene.stand(part));
    let laid = copied.and_then(|copied| Copies::new(copied, was.board).beside(&was, &scene));
    let laid = laid.ok_or(
        "there is no free place where copies of them fit as they are: `build` the circuit with \
         more parts, and all of it is laid again",
    )?;
    let project = laid.project;
    place.takes(project.parts.len())?;
    project.check()?;
    let text = project.write().map_err(|e| e.to_string())?;
    // What is beside it stays, and counts where room is counted.
    let sources = follow::ENDINGS.map(|ending| files.project.with_extension(ending));
    let beside = sources.iter().chain([&files.firmware]);
    let beside = beside.filter_map(|path| path.metadata().ok());
    let beside: u64 = beside.map(|file| file.len()).sum();
    let _held = place.room(&files, text.len() as u64 + beside)?;
    // As with `build`, how it was and how it is now are versions to go back to.
    past::keep(place, args);
    follow::stage(&files.project, &text)?.put()?;
    past::keep(place, args);
    place.built();
    act.changes = was.changes(&project);
    let mut told = format!("Wrote {}.\n", files.project.display());
    if place.is_here() {
        if let Some(news) = shared::news(&files.project, &was) {
            let _ = writeln!(told, "{news}");
        }
        let new = |n: &usize| project.parts.get(*n).cloned();
        let new: Vec<Part> = laid.parts.iter().filter_map(new).collect();
        let wires = laid.wires.iter().filter_map(|n| project.wires.get(*n));
        shared::added(&files.project, new, wires.cloned().collect());
    }
    for (from, to) in parts.iter().zip(&laid.parts) {
        if let (Some(from), Some(to)) = (was.parts.get(*from), project.parts.get(*to)) {
            let _ = writeln!(told, "{} is a copy of {}.", to.id, from.id);
        }
    }
    told += &circuit::joined(&project);
    Ok(told)
}

#[cfg(test)]
mod tests {
    #[test]
    fn anybody_may_copy_parts() {
        use super::super::tool::tests::has;
        has("duplicate", true);
    }
}

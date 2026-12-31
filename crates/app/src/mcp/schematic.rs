//! `schematic`: the circuit of a project as data and as a drawing.

use protobench_project::Project;
use protobench_schematic::kicad;
use serde_json::{Value, json};

use super::{
    circuit,
    tool::{Answer, Call, Effect, Given, PATH_OR_EXAMPLE, Takes, Tool, words},
};

/// What the schematic adds to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "schematic",
    "Draw the schematic of a project",
    "The circuit of a project as data and as a drawing: first its \
                netlist, in JSON, with every net, the pins of the board and the legs on it, and \
                then its schematic as an SVG, laid out by itself with the symbols of the IEC. \
                The window shows the same drawing with the key S. With the format `kicad`, a \
                project of KiCad comes in place of the SVG, to make a real board: the name of its \
                folder and of its files, in JSON, and then the text of each file in that order.",
    Effect::Reads,
    |call| schematic(call),
)
.at(100)
.takes(&[
    PATH_OR_EXAMPLE,
    Takes::new(
        "svg",
        Given::YesOrNo,
        "Give `false` for the netlist alone, which is shorter.",
    ),
    Takes::new(
        "format",
        Given::OneOf(&["svg", "kicad"]),
        "What the drawing is: `svg`, when it is left out, or `kicad` for the files of KiCad 8 or \
         later, which are long: some 50 kB.",
    ),
])
.for_strangers()];

/// The netlist of a project as data, and its schematic as an SVG.
fn schematic(call: &Call) -> Answer {
    let opened = call.opened()?;
    let netlist = circuit::netlist(&opened.project);
    let mut told = vec![words(&netlist.to_string())];
    let format = call.args["format"].as_str().unwrap_or("svg");
    if !matches!(format, "svg" | "kicad") {
        return Err(format!("`format` is \"svg\" or \"kicad\", not {format:?}"));
    }
    if format == "kicad" {
        told.extend(for_kicad(&opened.project));
    } else if call.args["svg"] != json!(false) {
        let drawing = protobench_schematic::Schematic::of(&opened.project);
        told.push(match drawing {
            Some(drawing) => words(&drawing.svg()),
            None => words("There is nothing on the bench to draw."),
        });
    }
    Ok(told)
}

/// The project as one of KiCad: what its files are called, and each of them.
fn for_kicad(project: &Project) -> Vec<Value> {
    let Some(export) = kicad::export(project) else {
        return vec![words("There is nothing on the bench to export.")];
    };
    let names: Vec<&str> = export.files.iter().map(|file| file.name.as_str()).collect();
    let told = json!({"folder": export.folder(), "files": names});
    let texts = export.files.iter().map(|file| words(&file.text));
    std::iter::once(words(&told.to_string()))
        .chain(texts)
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn anybody_may_see_the_schematic() {
        use super::super::tool::tests::has;
        has("schematic", true);
    }
}

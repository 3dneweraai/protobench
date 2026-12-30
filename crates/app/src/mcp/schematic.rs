//! `schematic`: the circuit of a project as data and as a drawing.

use serde_json::json;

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
                The window shows the same drawing with the key S.",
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
])
.for_strangers()];

/// The netlist of a project as data, and its schematic as an SVG.
fn schematic(call: &Call) -> Answer {
    let opened = call.opened()?;
    let netlist = circuit::netlist(&opened.project);
    let mut told = vec![words(&netlist.to_string())];
    if call.args["svg"] != json!(false) {
        let drawing = protobench_schematic::Schematic::of(&opened.project);
        told.push(match drawing {
            Some(drawing) => words(&drawing.svg()),
            None => words("There is nothing on the bench to draw."),
        });
    }
    Ok(told)
}

#[cfg(test)]
mod tests {
    #[test]
    fn anybody_may_see_the_schematic() {
        use super::super::tool::tests::has;
        has("schematic", true);
    }
}

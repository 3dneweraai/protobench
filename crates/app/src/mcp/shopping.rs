//! What there is to buy and how to wire it by hand, as data. No shop is named
//! here and no link goes out: those are on a page a person opens.

use protobench_project::{End, Project, WIRE_NAMES, wire_color};
use serde_json::{Map, Value, json};

use super::{
    circuit::leg_name,
    tool::{Call, Effect, PATH_TOO, Tool, say},
};

/// What the shopping list adds to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "shopping",
    "What to buy, and how to wire it by hand",
    "For someone who wants the circuit on a real table: what there is to \
                buy (`buy`: the board, the breadboard, each kind of part with its value and how \
                many, and the jumper wires by their ends and colors), and how it is wired \
                (`wiring`: the hole each leg goes in and what that joins it to, and each wire \
                from end to end). It names no shop: the person has `Where to buy` for that, in the \
                shopping list of the window. Also takes `example:<name>`.",
    Effect::Reads,
    |call| say(shop(call)),
)
.at(90)
.takes(&[PATH_TOO])
.for_strangers()];

/// What to buy for a project, and how to wire it by hand.
fn shop(call: &Call) -> Result<String, String> {
    let opened = call.opened()?;
    serde_json::to_string(&tables(&opened.project)).map_err(|e| e.to_string())
}

/// The two tables of a project: what to buy, and where each leg and each wire
/// goes.
pub(super) fn tables(project: &Project) -> Value {
    let id = |part: &usize| project.parts.get(*part).map(|part| part.id.as_str());
    let buy = project.shopping().into_iter().map(|buy| {
        let [name, _] = buy.good.name();
        let mut told = json!({"kind": buy.good.key(), "count": buy.count, "name": name});
        if let Some(value) = buy.good.value() {
            told["value"] = json!(value);
        }
        if !buy.parts.is_empty() {
            told["for"] = buy.parts.iter().filter_map(id).collect();
        }
        if !buy.colors.is_empty() {
            let colors = buy.colors.iter().filter_map(|(color, count)| {
                let (_, [name, _]) = WIRE_NAMES.get(*color)?;
                Some(((*name).to_owned(), json!(count)))
            });
            told["colors"] = Value::Object(colors.collect::<Map<_, _>>());
        }
        told
    });
    let leg_of = |part: usize, leg: usize| {
        let part = project.parts.get(part)?;
        Some(leg_name(part, leg))
    };
    let legs = project.wiring().into_iter().map(|row| {
        let joined = row.joined.iter().filter_map(|end| match *end {
            End::Pin(pin) => Some(pin.to_string()),
            End::Leg { part, leg } => leg_of(part, leg),
        });
        json!({
            "leg": leg_of(row.part, row.leg),
            "in": row.at.to_string(),
            "joined_to": joined.collect::<Vec<_>>(),
        })
    });
    let wires = project.wires.iter().map(|wire| {
        let color = wire_color(&wire.color).and_then(|n| WIRE_NAMES.get(n));
        json!({
            "from": wire.from.to_string(),
            "to": wire.to.to_string(),
            "color": color.map(|(_, [name, _])| *name),
        })
    });
    json!({
        "buy": buy.collect::<Vec<_>>(),
        "wiring": {"legs": legs.collect::<Vec<_>>(), "wires": wires.collect::<Vec<_>>()},
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn anybody_may_ask_what_to_buy() {
        use super::super::tool::tests::has;
        has("shopping", true);
    }
}

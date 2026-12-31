//! What there is to buy and how to wire it by hand, as data. No shop is named
//! here and no link to one goes out: those are on a page of ours that a person
//! opens, whose address is the only one there is.

use protobench_project::{Buy, End, Project, WIRE_NAMES, wire_color};
use protobench_publish::shop as page;
use serde_json::{Map, Value, json};

use super::{
    circuit::leg_name,
    tool::{Call, Effect, Given, PATH_TOO, Takes, Tool, say},
};

/// What the shopping list adds to the server.
pub(crate) const TOOLS: &[Tool] = &[Tool::new(
    "shopping",
    "What to buy, and how to wire it by hand",
    "For someone who wants the circuit on a real table: what there is to \
                buy (`buy`: the board, the breadboard, each kind of part with its value and how \
                many, and the jumper wires by their ends and colors), and how it is wired \
                (`wiring`: the hole each leg goes in and what that joins it to, and each wire \
                from end to end). `kit` is the address of a page with the whole list, where the person \
                picks a store and one click fills its cart, or opens what the store has: give \
                them that link, and name no store and no price yourself. Say in `have` what they \
                already have. Also takes `example:<name>`.",
    Effect::Reads,
    |call| say(shop(call)),
)
.at(90)
.takes(&[
    PATH_TOO,
    Takes::new(
        "have",
        Given::Texts,
        "What the person already has, and is not to be bought: each by its `kind` in `buy`, with \
         its `value` after a colon where it has one, such as [\"uno\", \"resistor:220 Ω\"].",
    )
    .at_most(HAVE),
])
.for_strangers()];

/// How many things a stranger may say they have.
const HAVE: usize = 100;

/// What to buy for a project, and how to wire it by hand.
fn shop(call: &Call) -> Result<String, String> {
    let opened = call.opened()?;
    let project = &opened.project;
    let have = has(&project.shopping(), &call.args["have"])?;
    serde_json::to_string(&tables(project, &have)).map_err(|e| e.to_string())
}

/// What the person has of a list. What is not in it is told, with what is.
fn has(list: &[Buy], told: &Value) -> Result<Vec<String>, String> {
    let there: Vec<String> = list.iter().map(|buy| buy.good.id()).collect();
    let told = told.as_array().map(Vec::as_slice).unwrap_or_default();
    let read = |one: &Value| match one.as_str() {
        Some(id) if there.iter().any(|known| known == id) => Ok(id.to_owned()),
        _ => {
            let one: String = one.to_string().chars().take(80).collect();
            let there = there.join(", ");
            Err(format!("`have` says {one}, and the list has only: {there}"))
        }
    };
    told.iter().map(read).collect()
}

/// The two tables of a project: what to buy, and where each leg and each wire
/// goes. What the person has is out of the first.
fn tables(project: &Project, have: &[String]) -> Value {
    let id = |part: &usize| project.parts.get(*part).map(|part| part.id.as_str());
    let mut list = project.shopping();
    list.retain(|buy| !have.contains(&buy.good.id()));
    let kit = (!list.is_empty()).then(|| page(&list));
    let buy = list.into_iter().map(|buy| {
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
        "kit": kit,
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

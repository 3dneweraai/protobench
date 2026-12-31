//! What the public page of a project, `web/p/`, shows of its `project.json`:
//! what it is, what there is to buy, how it is wired, its schematic and the steps
//! that build it.
//!
//! The page is plain HTML and JavaScript, and opens long before the bench
//! would. This is the little of the bench it cannot do without: the file is
//! read by what reads it everywhere else, so a page never shows a project the
//! bench would refuse, and its tables are the ones of the window, in the same
//! words. It goes to the page as JSON, with every text in English and in
//! Portuguese, and the page writes it as text.

use protobench_assembly::Assembly;
use protobench_project::{Both, Good, Project, ReadError, WIRE_NAMES, wire_color};
use protobench_publish::shop;
use protobench_schematic::Schematic;
use serde::Serialize;

/// The most letters of what is wrong with a file that are told.
const TOLD: usize = 300;

/// What the page is told of a file.
#[derive(Debug, Serialize)]
#[serde(untagged)]
enum Told {
    Sheet(Box<Sheet>),
    Wrong {
        /// `license`, `newer` or `invalid`.
        wrong: &'static str,
        why: String,
    },
}

/// A project, as its page shows it.
#[derive(Debug, Serialize)]
struct Sheet {
    name: String,
    author: Option<String>,
    license: &'static str,
    firmware: String,
    source: Option<String>,
    /// How many parts it has.
    parts: usize,
    /// The list of the page where parts are bought, as it goes in its address.
    list: String,
    buy: Vec<Line>,
    legs: Vec<Placed>,
    wires: Vec<Wire>,
}

/// One thing to buy.
#[derive(Debug, Serialize)]
struct Line {
    /// What the table of the stores calls it: `resistor:220 Ω`.
    id: String,
    name: Both,
    count: usize,
    /// The parts of the project it is.
    purpose: Both,
}

/// One leg of a part, and where it goes.
#[derive(Debug, Serialize)]
struct Placed {
    /// The part, by its place in the project.
    part: usize,
    /// What the part is called there.
    title: String,
    /// And what it is.
    what: Both,
    leg: Both,
    at: Both,
    joined: Both,
}

/// One wire.
#[derive(Debug, Serialize)]
struct Wire {
    from: Both,
    to: Both,
    /// The name of its color, and the color.
    color: Option<(Both, String)>,
}

/// What the page shows of a `project.json`, as JSON. A file that is not a
/// project says so instead: `{"wrong": "license", "why": "…"}`.
pub fn sheet(text: &str) -> String {
    let told = match Project::read(text) {
        Ok(project) => Told::Sheet(Box::new(Sheet::of(&project))),
        Err(error) => {
            let wrong = match error {
                ReadError::NoLicense => "license",
                ReadError::Newer(_) => "newer",
                ReadError::Invalid(_) => "invalid",
            };
            let why = error.to_string().chars().take(TOLD).collect();
            Told::Wrong { wrong, why }
        }
    };
    serde_json::to_string(&told).unwrap_or_default()
}

/// The circuit of a `project.json` as an electrical diagram, in SVG. `None`
/// when it is not a project, or has nothing on its bench.
///
/// It is drawn again here, and the one kept beside the project is not used:
/// that file is whatever somebody put there.
pub fn schematic(text: &str) -> Option<String> {
    let project = Project::read(text).ok()?;
    Some(Schematic::of(&project)?.svg())
}

/// The most steps there is a page of. A project a person builds by hand has
/// fewer, and each has a picture with all that is before it.
const MOST: usize = 250;

/// How the project is built on a real table, one step at a time: a page in
/// English and one in Portuguese, each a whole HTML file. `None` when there is
/// nothing to build, or too much.
///
/// A project of a stranger is only text in it. It has no script, and its style
/// is the one that the policy of `web/p/index.html` lets in, by its hash.
pub fn steps(text: &str) -> Option<Vec<String>> {
    let project = Project::read(text).ok()?;
    if project.parts.is_empty() && project.wires.is_empty() {
        return None;
    }
    if project.parts.len() + project.wires.len() > MOST {
        return None;
    }
    let assembly = Assembly::new(&project);
    if assembly.steps().len() > MOST {
        return None;
    }
    let pages = (0..2).map(|language| assembly.page(&project, language));
    Some(pages.collect())
}

impl Sheet {
    fn of(project: &Project) -> Self {
        let list = project.shopping();
        let address = shop(&list);
        let line = |buy| Line::of(project, buy);
        Self {
            name: project.name.clone(),
            author: project.author.clone(),
            license: project.license.spdx(),
            firmware: project.firmware.clone(),
            source: project.source.clone(),
            parts: project.parts.len(),
            list: address
                .split_once('#')
                .map(|(_, list)| list.to_owned())
                .unwrap_or_default(),
            buy: list.iter().map(line).collect(),
            legs: Placed::all(project),
            wires: Wire::all(project),
        }
    }
}

impl Line {
    fn of(project: &Project, buy: &protobench_project::Buy) -> Self {
        let kind = buy.good.key();
        Self {
            id: match buy.good.value() {
                Some(value) => format!("{kind}:{value}"),
                None => kind,
            },
            name: buy.good.name(),
            count: buy.count,
            purpose: project.purpose_words(buy),
        }
    }
}

impl Placed {
    fn all(project: &Project) -> Vec<Self> {
        let rows = project.wiring();
        let told = rows.iter().filter_map(|row| {
            let part = project.parts.get(row.part)?;
            Some(Self {
                part: row.part,
                title: part.titled(),
                what: Good::Part(part.kind).name(),
                leg: part.kind.leg_words(row.leg),
                at: project.plugged_words(row.at),
                joined: project.joined_words(row),
            })
        });
        told.collect()
    }
}

impl Wire {
    fn all(project: &Project) -> Vec<Self> {
        let named = |text: &str| {
            let ([red, green, blue], names) = WIRE_NAMES.get(wire_color(text)?)?;
            let color = format!("#{red:02x}{green:02x}{blue:02x}");
            Some((names.map(str::to_owned), color))
        };
        let told = project.wires.iter().map(|wire| Self {
            from: project.place_words(wire.from),
            to: project.place_words(wire.to),
            color: named(&wire.color),
        });
        told.collect()
    }
}

#[cfg(target_arch = "wasm32")]
mod web {
    use wasm_bindgen::prelude::*;

    /// See [`crate::sheet`].
    #[wasm_bindgen]
    #[allow(unreachable_pub)] // The page calls it, by way of the macro.
    pub fn sheet(text: &str) -> String {
        crate::sheet(text)
    }

    /// See [`crate::schematic`].
    #[wasm_bindgen]
    #[allow(unreachable_pub)]
    pub fn schematic(text: &str) -> Option<String> {
        crate::schematic(text)
    }

    /// See [`crate::steps`].
    #[wasm_bindgen]
    #[allow(unreachable_pub)]
    pub fn steps(text: &str) -> Option<Vec<String>> {
        crate::steps(text)
    }
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};

    use super::*;

    const BLINK: &str = include_str!("../../../examples/blink/blink.json");

    fn told(text: &str) -> Value {
        serde_json::from_str(&sheet(text)).unwrap()
    }

    #[test]
    fn a_page_is_told_what_the_window_shows_of_a_project() {
        let page = told(BLINK);
        assert_eq!(page["name"], "Blink with a button");
        assert_eq!(page["author"], "3D New Era AI");
        assert_eq!(page["license"], "CERN-OHL-P-2.0");
        assert_eq!(page["firmware"], "blink.hex");
        assert_eq!(page["source"], Value::Null);
        assert_eq!(page["parts"], 3);
        let ids: Vec<&str> = page["buy"]
            .as_array()
            .unwrap()
            .iter()
            .map(|line| line["id"].as_str().unwrap())
            .collect();
        let all = [
            "uno",
            "breadboard",
            "resistor:220 Ω",
            "led:red",
            "button",
            "jumper:male-male",
        ];
        assert_eq!(ids, all);
        assert_eq!(page["buy"][3]["purpose"], json!(["D1", "D1"]));
        let list =
            "uno=1&breadboard=1&resistor:220%20%CE%A9=1&led:red=1&button=1&jumper:male-male=6";
        assert_eq!(page["list"], list);
    }

    #[test]
    fn every_leg_and_every_wire_is_told_in_both_languages() {
        let project = Project::read(BLINK).unwrap();
        let page = told(BLINK);
        let legs = page["legs"].as_array().unwrap();
        let there: usize = project.parts.iter().map(|part| part.legs.len()).sum();
        assert_eq!(legs.len(), there);
        // The long leg of the LED, in the fourth row.
        let long = json!({
            "part": 1, "title": "D1", "what": ["Red LED, 5 mm", "LED vermelho de 5 mm"],
            "leg": ["+ (long leg)", "+ (perna comprida)"], "at": ["hole d12", "furo d12"],
            "joined": ["R1 leg 2", "R1 perna 2"],
        });
        assert_eq!(legs[2], long);
        let wires = page["wires"].as_array().unwrap();
        assert_eq!(wires.len(), project.wires.len());
        let first = json!({
            "from": ["pin D8", "pino D8"], "to": ["hole a8", "furo a8"],
            "color": [["yellow", "amarelo"], "#e0a526"],
        });
        assert_eq!(wires[0], first);
    }

    #[test]
    fn what_is_not_a_project_says_what_is_wrong_and_draws_nothing() {
        let mut file: Value = serde_json::from_str(BLINK).unwrap();
        file["format"] = json!(99);
        let newer = file.to_string();
        file["format"] = json!(2);
        file.as_object_mut().unwrap().remove("license");
        let bare = file.to_string();
        for (text, wrong) in [
            ("", "invalid"),
            ("<script>alert(1)</script>", "invalid"),
            ("[]", "license"),
            (newer.as_str(), "newer"),
            (bare.as_str(), "license"),
        ] {
            let page = told(text);
            assert_eq!(page["wrong"], wrong, "{text}");
            assert!(page["why"].as_str().unwrap().chars().count() <= TOLD);
            assert_eq!(schematic(text), None, "{text}");
            assert_eq!(steps(text), None, "{text}");
        }
    }

    #[test]
    fn the_schematic_is_drawn_from_the_project() {
        let drawing = schematic(BLINK).unwrap();
        assert!(drawing.starts_with("<svg "), "{drawing}");
        assert!(drawing.contains(">D1</text>"), "{drawing}");
        let mut file: Value = serde_json::from_str(BLINK).unwrap();
        (file["parts"], file["wires"]) = (json!([]), json!([]));
        assert_eq!(schematic(&file.to_string()), None);
        assert_eq!(steps(&file.to_string()), None);
    }

    #[test]
    fn the_steps_are_a_page_in_each_language_and_none_of_what_nobody_builds() {
        let pages = steps(BLINK).unwrap();
        assert_eq!(pages.len(), 2);
        assert!(pages[0].contains("Yellow wire"), "{}", pages[0]);
        assert!(pages[1].contains("Fio amarelo"), "{}", pages[1]);
        let mut file: Value = serde_json::from_str(BLINK).unwrap();
        let wire = file["wires"][0].clone();
        file["wires"] = json!(vec![wire; 2_000]);
        assert_eq!(steps(&file.to_string()), None);
    }
}

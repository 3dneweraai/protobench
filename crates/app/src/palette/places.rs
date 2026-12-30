//! What the palette finds besides actions and the parts of the catalog: the
//! parts on the bench, the examples, the projects of who is connected, and
//! how each part is wired.

use protobench_project::{Kind, Part};

use super::{Choice, Item, find::Called, find::Wanted, parts_found};
use crate::{
    EXAMPLES, Example,
    app::App,
    gallery::{Sort, Whose},
    library,
    select::row_name,
    text::{describe, tr},
};

/// Words that ask how something is wired, with no accents.
const WIRING: [&str; 20] = [
    "wire",
    "wiring",
    "connect",
    "connection",
    "guide",
    "help",
    "pinout",
    "use",
    "ligar",
    "ligo",
    "liga",
    "ligacao",
    "conectar",
    "conecto",
    "conexao",
    "guia",
    "ajuda",
    "pinagem",
    "usar",
    "uso",
];

/// The examples, for as long as the window runs.
pub(super) fn examples() -> &'static [Example] {
    &EXAMPLES
}

/// What a part is called with no value and no color, for its guide is of all
/// of them.
fn title(kind: Kind) -> String {
    match kind {
        Kind::Led { .. } => "LED".to_owned(),
        kind => library::title(kind),
    }
}

/// What a guide is called: what comes first is the name of its part.
pub(super) fn guide_name(kind: Kind) -> String {
    let how = tr("how to wire it", "como ligar");
    format!("{}: {how}", title(kind))
}

/// What a part on the bench is called here. An `id` alone does not tell what
/// it is of.
pub(super) fn bench_name(part: &Part) -> String {
    match part.name {
        Some(_) => row_name(part),
        None => format!("{} · {}", describe(part.kind), part.id),
    }
}

/// The parts on the bench that were typed: by the name a person gave, by
/// `id`, or by what they are.
pub(super) fn bench_found(app: &App, query: &str, wanted: &Wanted) -> Vec<(i32, Item)> {
    let near = |part: &Part| {
        let name = bench_name(part);
        let near = wanted.near(Called {
            name: &name,
            other: &library::title(part.kind),
            more: library::words(part.kind),
            hint: "",
            about: "",
        })?;
        // Nothing else is called what this one is, by itself.
        let is_it = part.id.eq_ignore_ascii_case(query);
        let score = if is_it { 101 } else { near.score };
        let item = Item {
            choice: Choice::See(part.id.clone()),
            name,
            marks: near.marks,
        };
        Some((score, item))
    };
    let parts = &app.sim.opened.project.parts;
    parts.iter().filter_map(near).collect()
}

/// The examples that were typed, by name and by what they show.
pub(super) fn examples_found(wanted: &Wanted) -> Vec<(i32, Item)> {
    let near = |example: &'static Example| {
        let [english, portuguese] = example.name;
        let name = tr(english, portuguese);
        let near = wanted.near(Called {
            name,
            other: tr(portuguese, english),
            more: "example sample exemplo project projeto",
            hint: &example.about.join(" "),
            about: "",
        })?;
        let item = Item {
            choice: Choice::Open(example),
            name: name.to_owned(),
            marks: near.marks,
        };
        Some((near.score, item))
    };
    examples().iter().filter_map(near).collect()
}

/// The projects of who is connected, as far as GitHub told of them.
pub(super) fn projects_found(app: &App, wanted: &Wanted) -> Vec<(i32, Item)> {
    let mine = app.github.shelf.view(Whose::Mine, "", Sort::Recent);
    let near = |card: crate::gallery::Card| {
        let name = card.sheet?.name;
        let at = card.found.repository;
        let near = wanted.near(Called {
            name: &name,
            other: &at.name,
            more: "project mine projeto meu meus",
            hint: "",
            about: "",
        })?;
        let item = Item {
            choice: Choice::Visit(at),
            name,
            marks: near.marks,
        };
        Some((near.score, item))
    };
    mine.cards.into_iter().filter_map(near).collect()
}

/// The guides that were asked for: how a part is wired, when a word asks for
/// that and the others name the part.
pub(super) fn guides_found(query: &str) -> Vec<(i32, Item)> {
    let plain = crate::gallery::plain(query);
    let asks = |word: &&str| WIRING.contains(word);
    if !plain.split_whitespace().any(|word| asks(&word)) {
        return Vec::new();
    }
    let rest: Vec<&str> = plain
        .split_whitespace()
        .filter(|word| !asks(word) && !super::find::is_light(word))
        .collect();
    let rest = rest.join(" ");
    let wanted = Wanted::of(&rest);
    if wanted.is_empty() {
        return Vec::new();
    }
    let mut parts = parts_found(&rest, &wanted);
    parts.sort_by_key(|(score, _)| -score);
    let mut guides: Vec<(i32, Item)> = Vec::new();
    for (score, part) in parts {
        let Choice::Take(kind) = part.choice else {
            continue;
        };
        // One guide is of every value and color of a part.
        let guide = guide_of(kind, &wanted);
        if !guides.iter().any(|(_, other)| other.name == guide.name) {
            guides.push((score, guide));
        }
    }
    guides
}

/// The line of a guide, with the letters of the part that were typed.
pub(super) fn guide_of(kind: Kind, wanted: &Wanted) -> Item {
    let near = wanted.near(Called {
        name: &title(kind),
        other: "",
        more: "",
        hint: "",
        about: "",
    });
    Item {
        choice: Choice::Read(kind),
        name: guide_name(kind),
        marks: near.map(|near| near.marks).unwrap_or_default(),
    }
}

//! The symbols of KiCad's own libraries that are used here, and the few it
//! has none for, as its files have them.

use super::{parts::OWN, sx::Sx};
use crate::{Area, Point, size::Spot};

/// Those of KiCad, taken from its libraries as they are: see `README.md` beside
/// them.
const KICAD: &str = include_str!("symbols.kicad_sym");
/// Those of modules it has none for. A project that uses one takes this file
/// with it.
pub(crate) const PROTOBENCH: &str = include_str!("protobench.kicad_sym");

/// The grid of KiCad, in millimeters: one here is one there.
pub(crate) const GRID: f64 = 1.27;

/// A pin of a symbol, as its library has it, with `y` down.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct LibraryPin {
    pub(crate) number: String,
    /// What it is called, or nothing.
    pub(crate) name: String,
    /// What KiCad checks it by: `passive`, `power_in`, `output`.
    pub(crate) role: String,
    pub(crate) at: Spot,
    /// Which way it faces: away from the body.
    pub(crate) face: Spot,
}

/// A symbol of a library.
#[derive(Debug, Clone)]
pub(crate) struct Drawing {
    /// Its lines in the file.
    pub(crate) text: &'static str,
    pub(crate) pins: Vec<LibraryPin>,
    /// What is drawn of it, without its pins.
    pub(crate) body: Area,
    /// Where it is told of, and what it is.
    pub(crate) datasheet: String,
    pub(crate) description: String,
}

/// A symbol, by its library and its name.
pub(crate) fn find(library: &str, name: &str) -> Option<Drawing> {
    let file = if library == OWN { PROTOBENCH } else { KICAD };
    let start = file.find(&format!("\t(symbol \"{name}\"\n"))?;
    let text = file.get(start..)?;
    let end = text.find("\n\t)\n")? + "\n\t)".len();
    read(text.get(..end)?)
}

/// What the lines of a symbol say.
pub(super) fn read(text: &'static str) -> Option<Drawing> {
    let all = Sx::read(text)?;
    let pins = all.all("symbol").flat_map(|unit| unit.all("pin"));
    let pins: Option<Vec<LibraryPin>> = pins.map(pin).collect();
    let property = |name: &str| {
        let own = all.all("property").find(|one| one.text(1) == Some(name));
        own.and_then(|one| one.text(2)).unwrap_or("").to_owned()
    };
    Some(Drawing {
        text,
        pins: pins?,
        body: body(&all)?,
        datasheet: property("Datasheet"),
        description: property("Description"),
    })
}

/// A length of a file, on the grid.
fn on_grid(length: f64) -> f64 {
    length / GRID
}

fn pin(pin: &Sx) -> Option<LibraryPin> {
    let at = pin.get("at")?;
    let (x, y) = at.pair()?;
    // It is told by the way it goes to the body.
    let face = match at.text(3)? {
        "0" => (-1, 0),
        "90" => (0, 1),
        "180" => (1, 0),
        "270" => (0, -1),
        _ => return None,
    };
    let name = pin.get("name")?.text(1)?;
    Some(LibraryPin {
        number: pin.get("number")?.text(1)?.to_owned(),
        name: if name == "~" { "" } else { name }.to_owned(),
        role: pin.text(1)?.to_owned(),
        at: (nearest(on_grid(x)), nearest(on_grid(-y))),
        face,
    })
}

/// The whole number nearest to one.
pub(crate) fn nearest(value: f64) -> i32 {
    crate::size::down(value + 0.5)
}

/// The room of all that is drawn of a symbol, but for its pins and its words.
fn body(symbol: &Sx) -> Option<Area> {
    let mut points: Vec<(f64, f64)> = Vec::new();
    let units = symbol.all("symbol").flat_map(Sx::within);
    for shape in units {
        match shape.head() {
            Some("xy" | "start" | "mid" | "end") => points.push(shape.pair()?),
            Some("circle") => {
                let (x, y) = shape.get("center")?.pair()?;
                let radius = shape.get("radius")?.number(1)?;
                points.extend([(x - radius, y - radius), (x + radius, y + radius)]);
            }
            _ => {}
        }
    }
    let points = points.into_iter().map(|(x, y)| {
        let at = Point::new(on_grid(x), on_grid(-y));
        Area::between(at, at)
    });
    points.reduce(Area::with)
}

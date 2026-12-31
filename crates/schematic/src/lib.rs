//! The circuit of a project drawn as an electrical diagram.
//!
//! Nobody arranges anything by hand. The board is in the middle, with only
//! the pins that are used: what tells it something is on its left, and what it
//! drives on its right. A chain of parts goes along a line, what hangs between
//! a line and the supply stands over or under it, `5V` is always up and `GND`
//! down, and a wire that would be long or in the way is told by a name at each
//! of its ends.
//!
//! It is made in four steps, each in a module of its own:
//!
//! 1. `draft` says what each end of each part is: joined by a wire, or marked
//!    with a sign, such as that of ground.
//! 2. `cluster` takes the parts wires hold together, puts them in columns by
//!    how far they are from the board, and in rows, as many of them straight
//!    as there can be.
//! 3. `sheet` puts the clusters around the board and draws every symbol.
//! 4. `route` draws the wires around them, at right angles. A net it finds no
//!    good way for is marked by its name, and it all starts again.
//!
//! Everything is worked out in whole numbers on a grid, in an order the
//! project alone decides: the same project always gives the same drawing, on
//! any computer.

mod cluster;
mod draft;
pub mod kicad;
mod look;
mod notes;
mod route;
mod rows;
mod sheet;
mod size;
mod svg;
mod symbols;
#[cfg(test)]
mod tests;

use std::collections::BTreeSet;

use protobench_project::{Kind, LedColor, Netlist, Project, Terminal};

use look::Look;
pub use notes::{NOTE, Notes};
pub use size::width;

/// Somewhere on the drawing. One is the side of a square of the grid, which is
/// about as high as a line of text, and `y` grows down.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Point {
    /// To the right.
    pub x: f64,
    /// Down.
    pub y: f64,
}

/// A rectangle.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct Area {
    /// Its corner at the top, on the left.
    pub from: Point,
    /// Its corner at the bottom, on the right.
    pub to: Point,
}

/// What a closed shape is filled with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Fill {
    /// Nothing: what is behind it shows.
    Empty,
    /// The color of the page.
    Page,
    /// The body of a part.
    Body,
    /// The body of the board.
    Board,
    /// The sign that carries the name of a net.
    Name,
    /// The color of the lines.
    Ink,
    /// The color an LED shines in.
    Light(LedColor),
}

/// The line a stroke follows.
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// From point to point.
    Line {
        /// Where it goes by.
        points: Vec<Point>,
        /// Whether it comes back to where it started.
        closed: bool,
    },
    /// A circle.
    Circle {
        /// Its middle.
        center: Point,
        /// From its middle to its line.
        radius: f64,
    },
}

/// A line drawn with a pen.
#[derive(Debug, Clone, PartialEq)]
pub struct Stroke {
    /// The way it goes.
    pub shape: Shape,
    /// What is inside it.
    pub fill: Fill,
    /// How wide the pen is.
    pub width: f64,
    /// The net it is part of, when it is the metal of a leg.
    pub net: Option<usize>,
}

/// Which end of a text is where it was put.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Anchor {
    /// Its start.
    Start,
    /// Its middle.
    Middle,
    /// Its end.
    End,
}

/// How much a text stands out.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Tone {
    /// What something is called.
    Strong,
    /// The name of a pin.
    Plain,
    /// What something is or measures.
    Faint,
}

/// A line of text.
#[derive(Debug, Clone, PartialEq)]
pub struct Text {
    /// Where it is: its height is around this point.
    pub at: Point,
    /// Which end of it is there.
    pub anchor: Anchor,
    /// How high its letters are.
    pub size: f64,
    /// How much it stands out.
    pub tone: Tone,
    /// What it says.
    pub text: String,
}

/// What a symbol stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The board.
    Board,
    /// A part of the project, by index.
    Part(usize),
}

/// What a pin of a symbol is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum PinOf {
    /// A pin of the board.
    Board(Terminal),
    /// A leg of a part, in the order of [`Kind::legs`].
    Leg(usize),
}

/// Where a wire is joined to a symbol.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pin {
    /// Which one it is.
    pub of: PinOf,
    /// Its net.
    pub net: usize,
    /// Where its end is.
    pub at: Point,
}

/// The board, or a part.
#[derive(Debug, Clone, PartialEq)]
pub struct Symbol {
    /// What it stands for.
    pub what: What,
    /// All it takes, with its name and its pins.
    pub area: Area,
    /// What of that is taken: nothing else is drawn there.
    pub room: Vec<Area>,
    /// Its pins, in the order of its legs. One for each.
    pub pins: Vec<Pin>,
    /// How it is drawn, from back to front.
    pub strokes: Vec<Stroke>,
    /// What is written on it.
    pub texts: Vec<Text>,
}

/// What stands at the end of a pin no wire goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Sign {
    /// Ground.
    Ground,
    /// The supply.
    Supply,
    /// The name of a net: all that have the same are joined.
    Name,
    /// Nothing is joined there.
    Open,
}

/// A sign at a pin.
#[derive(Debug, Clone, PartialEq)]
pub struct Flag {
    /// Its net.
    pub net: usize,
    /// Which one it is.
    pub sign: Sign,
    /// The end of the pin it is at.
    pub at: Point,
    /// What it takes.
    pub area: Area,
    /// How it is drawn, from back to front.
    pub strokes: Vec<Stroke>,
    /// What is written on it.
    pub texts: Vec<Text>,
}

/// A wire.
#[derive(Debug, Clone, PartialEq)]
pub struct Wire {
    /// Its net.
    pub net: usize,
    /// Its two ends, and its corners between them.
    pub points: Vec<Point>,
}

/// Where three ends or more of the same net meet. Two wires that cross with
/// no dot are not joined.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Dot {
    /// Its net.
    pub net: usize,
    /// Where it is.
    pub at: Point,
}

/// The diagram of a project.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Schematic {
    /// The board first, and then the parts, in no order to count on.
    pub symbols: Vec<Symbol>,
    /// The signs at the pins that are not joined by wires.
    pub flags: Vec<Flag>,
    /// The wires.
    pub wires: Vec<Wire>,
    /// Where they meet.
    pub dots: Vec<Dot>,
    /// All of it.
    pub area: Area,
}

/// How wide a dot is, from its middle.
pub const DOT: f64 = 0.28;
/// How wide the pen of a wire is.
pub const PEN: f64 = 0.16;

impl Schematic {
    /// Draws a project as it is, with each value as [`value`] writes it.
    /// `None` for one with nothing on the bench, and for one that is not
    /// sound: see [`Project::check`].
    pub fn of(project: &Project) -> Option<Self> {
        if project.parts.is_empty() || project.check().is_err() {
            return None;
        }
        Some(Self::new(project, &Netlist::new(project), &value))
    }

    /// Draws a project. `value` says what each part is or measures, such as
    /// `220 Ω`, in the language of whoever reads it; it may be nothing.
    ///
    /// With a netlist that is not of this project, one with no net for a leg
    /// that is in it, there is nothing on the drawing.
    pub fn new(project: &Project, netlist: &Netlist, value: &dyn Fn(Kind) -> String) -> Self {
        Self::with(project, netlist, value, Look::Own)
    }

    /// The same, with the symbols it is told to use.
    fn with(
        project: &Project,
        netlist: &Netlist,
        value: &dyn Fn(Kind) -> String,
        look: Look,
    ) -> Self {
        let legs = |part: usize| project.parts[part].kind.legs().len();
        let is_whole = |part| (0..legs(part)).all(|leg| netlist.of_leg(part, leg).is_some());
        if !(0..project.parts.len()).all(is_whole) {
            return Self::default();
        }
        // The nets told by name. Each time around there are more of them, and
        // with all of them there is no wire left to draw.
        let mut named: BTreeSet<usize> = BTreeSet::new();
        loop {
            let draft = draft::Draft::new(project, netlist, &named, value, look);
            let sheet = sheet::Sheet::new(&draft);
            let routed = route::route(&sheet, &draft);
            if routed.failed.iter().all(|net| named.contains(net)) {
                return sheet.finish(routed);
            }
            named.extend(routed.failed);
        }
    }

    /// The symbol under a point, if there is one: the smallest, where there
    /// are more.
    pub fn symbol_at(&self, point: Point) -> Option<&Symbol> {
        let under = |symbol: &&Symbol| symbol.room.iter().any(|area| area.contains(point));
        let under = self.symbols.iter().filter(under);
        under.min_by(|one, other| one.area.size().total_cmp(&other.area.size()))
    }

    /// The net drawn within `reach` of a point, if there is one.
    pub fn net_at(&self, point: Point, reach: f64) -> Option<usize> {
        let near = self.nearest(point).filter(|(_, far)| *far <= reach);
        near.map(|(net, _)| net)
    }

    /// The net drawn nearest to a point, and how far from it.
    fn nearest(&self, point: Point) -> Option<(usize, f64)> {
        let far = |(net, points): (usize, &[Point])| {
            let each = points.array_windows();
            let each = each.map(|[one, other]| point.far_from_line(*one, *other));
            (net, each.fold(f64::INFINITY, f64::min))
        };
        let all = self.lines().map(far);
        all.min_by(|one, other| one.1.total_cmp(&other.1))
    }

    /// Every line that is part of a net: the wires, and the metal of the legs
    /// and of the signs.
    fn lines(&self) -> impl Iterator<Item = (usize, &[Point])> {
        let wires = self.wires.iter().map(|wire| (wire.net, &wire.points[..]));
        let symbols = self.symbols.iter().flat_map(|symbol| &symbol.strokes);
        let flags = self.flags.iter().flat_map(|flag| &flag.strokes);
        let legs = symbols.chain(flags).filter_map(|stroke| {
            let Shape::Line { points, .. } = &stroke.shape else {
                return None;
            };
            Some((stroke.net?, &points[..]))
        });
        wires.chain(legs)
    }
}

impl Point {
    /// The point at these coordinates.
    pub fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }

    /// How far it is from a line between two points.
    fn far_from_line(self, start: Self, end: Self) -> f64 {
        let (dx, dy) = (end.x - start.x, end.y - start.y);
        let long = dx * dx + dy * dy;
        let along = ((self.x - start.x) * dx + (self.y - start.y) * dy) / long.max(1e-9);
        let along = along.clamp(0.0, 1.0);
        let (x, y) = (start.x + dx * along, start.y + dy * along);
        (self.x - x).hypot(self.y - y)
    }
}

impl Area {
    /// The one between two corners, whichever they are.
    pub fn between(one: Point, other: Point) -> Self {
        Self {
            from: Point::new(one.x.min(other.x), one.y.min(other.y)),
            to: Point::new(one.x.max(other.x), one.y.max(other.y)),
        }
    }

    /// The smallest that holds both.
    #[must_use]
    pub fn with(self, other: Self) -> Self {
        Self {
            from: Point::new(self.from.x.min(other.from.x), self.from.y.min(other.from.y)),
            to: Point::new(self.to.x.max(other.to.x), self.to.y.max(other.to.y)),
        }
    }

    /// Whether a point is in it.
    pub fn contains(self, point: Point) -> bool {
        (self.from.x..=self.to.x).contains(&point.x) && (self.from.y..=self.to.y).contains(&point.y)
    }

    /// Whether the two share more than an edge.
    pub fn meets(self, other: Self) -> bool {
        let wide = self.to.x.min(other.to.x) - self.from.x.max(other.from.x);
        let high = self.to.y.min(other.to.y) - self.from.y.max(other.from.y);
        wide > 1e-6 && high > 1e-6
    }

    /// How wide it is.
    pub fn width(self) -> f64 {
        self.to.x - self.from.x
    }

    /// How high it is.
    pub fn height(self) -> f64 {
        self.to.y - self.from.y
    }

    fn size(self) -> f64 {
        self.width() * self.height()
    }
}

/// What a part is or measures, in English: `220 Ω`, `red`, `HC-SR04`. Nothing
/// for what its symbol already tells.
pub fn value(kind: Kind) -> String {
    let text = match kind {
        Kind::Resistor { ohms } | Kind::Potentiometer { ohms, .. } => return size::ohms(ohms),
        Kind::Capacitor { farads } | Kind::Electrolytic { farads } => return size::farads(farads),
        Kind::Led { color } => match color {
            LedColor::Red => "red",
            LedColor::Yellow => "yellow",
            LedColor::Green => "green",
            LedColor::Blue => "blue",
            LedColor::White => "white",
        },
        Kind::Diode => "1N4148",
        Kind::Transistor => "2N2222",
        Kind::LightSensor { .. } => "LDR",
        Kind::TemperatureSensor { .. } => "NTC 10 kΩ",
        Kind::DistanceSensor { .. } => "HC-SR04",
        Kind::MotionSensor { .. } => "HC-SR501",
        Kind::RgbLed => "RGB LED",
        Kind::SevenSegment => "7 segments",
        Kind::Servo => "Servo",
        Kind::Relay => "5 V",
        Kind::Lcd => "LCD 16 × 2",
        Kind::ShiftRegister => "74HC595",
        Kind::Oled => "OLED 128 × 64",
        Kind::Dht11 { .. } => "DHT11",
        Kind::Dht22 { .. } => "DHT22",
        Kind::Encoder { .. } => "KY-040",
        Kind::Keypad => "Keypad 4 × 4",
        Kind::Ws2812 => "8 × WS2812B",
        Kind::Button | Kind::Switch { .. } | Kind::Buzzer | Kind::PassiveBuzzer | Kind::Motor => "",
    };
    text.to_owned()
}

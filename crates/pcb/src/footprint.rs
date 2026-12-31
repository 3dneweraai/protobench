//! What is read of a footprint of KiCad: its pads, its lines and its room.

use protobench_schematic::kicad::Sx;

use crate::shape::{Area, At, Blob, Length, length, mm};

/// How a pad is cut.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Form {
    /// Round, or a line with round ends when it is not as wide as it is high.
    Oval,
    /// A rectangle.
    Rect,
    /// One with round corners: how round, as a part of its smaller side.
    RoundRect(f64),
}

/// A pad, with its hole.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct Pad {
    pub(crate) number: String,
    pub(crate) form: Form,
    pub(crate) at: At,
    /// Quarters of a turn to the left, in the footprint.
    pub(crate) quarters: u8,
    /// How wide and high it is before that turn.
    pub(crate) size: At,
    /// The hole, as wide and high.
    pub(crate) hole: At,
    /// Whether there is copper in it.
    pub(crate) is_plated: bool,
}

/// A line of the drawing that is printed.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) enum Mark {
    /// From one place to another.
    Line(At, At),
    /// A part of a circle: where it starts, one place on it, where it ends.
    Arc(At, At, At),
    /// All of one: its middle, and how far it is from it.
    Circle(At, Length),
}

/// A line that is printed, and how thick it is.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Stroke {
    pub(crate) mark: Mark,
    pub(crate) width: Length,
}

/// A footprint, as its file has it: `y` down, and its first pad where the
/// drawing starts.
#[derive(Debug, Clone)]
pub(crate) struct Footprint {
    pub(crate) file: Sx,
    pub(crate) pads: Vec<Pad>,
    pub(crate) printed: Vec<Stroke>,
    pub(crate) letters: Vec<Letter>,
    /// Areas that are printed full.
    pub(crate) filled: Vec<Vec<At>>,
    /// Where nothing else may be.
    pub(crate) rooms: Vec<Area>,
}

/// A line of a letter, by how far its ends are from the middle.
type Dash = [(Length, Length); 2];

/// A letter that is printed beside a pad, such as the sign of a leg.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Letter {
    pub(crate) at: At,
    pub(crate) quarters: u8,
    pub(crate) width: Length,
    pub(crate) lines: &'static [Dash],
}

/// The letters there are in the footprints that are used, as KiCad draws them
/// at their size.
const LETTERS: &[(&str, &[Dash])] = &[
    (
        "+",
        &[[(-3_810, 738), (3_810, 738)], [(0, -3_072), (0, 4_548)]],
    ),
    (
        "K",
        &[
            [(-2_620, 5_000), (-2_620, -5_000)],
            [(3_095, 5_000), (-1_190, -714)],
            [(3_095, -5_000), (-2_620, 714)],
        ],
    ),
];

impl Letter {
    /// The place it takes, however its part is turned.
    pub(crate) fn room(self) -> Area {
        Area::between(self.at, self.at).grown(7_000)
    }

    /// Its lines where it is on a board. It is never head down, as KiCad has
    /// it.
    pub(crate) fn placed(self, by: At, quarters: u8) -> impl Iterator<Item = Stroke> {
        let middle = self.at.turned(quarters).plus(by);
        let up = (self.quarters + quarters) % 2;
        self.lines.iter().map(move |ends| {
            let [one, other] = ends.map(|(x, y)| At::new(x, y).turned(up).plus(middle));
            Stroke {
                mark: Mark::Line(one, other),
                width: self.width,
            }
        })
    }
}

fn letter(text: &Sx) -> Option<Letter> {
    let (_, lines) = LETTERS.iter().find(|(own, _)| text.text(2) == Some(own))?;
    let place = text.get("at")?;
    let font = text.get("effects")?.get("font")?;
    if font.get("size")?.pair()? != (1.0, 1.0) {
        return None;
    }
    Some(Letter {
        at: at(place)?,
        quarters: quarters(place.number(3).unwrap_or(0.0))?,
        width: length(font.get("thickness")?.number(1)?),
        lines,
    })
}

const PRINTED: &str = "F.SilkS";
const ROOM: &str = "F.CrtYd";

impl Footprint {
    /// Reads one. `None` for what has something that is not known here, which
    /// is better told than left out.
    pub(crate) fn read(text: &str) -> Option<Self> {
        let file = Sx::read(text)?;
        let pads: Option<Vec<Pad>> = file.all("pad").map(pad).collect();
        let mut own = Self {
            pads: pads?,
            printed: Vec::new(),
            letters: Vec::new(),
            filled: Vec::new(),
            rooms: Vec::new(),
            file: Sx::List(Vec::new()),
        };
        let mut around: Option<Area> = None;
        for shape in file.items() {
            let layer = shape.get("layer").and_then(|layer| layer.text(1));
            if !matches!(layer, Some(PRINTED | ROOM)) || shape.head() == Some("property") {
                continue;
            }
            let is_room = layer == Some(ROOM);
            let width = shape.get("stroke").and_then(|s| s.get("width")?.number(1));
            let width = length(width.unwrap_or(0.0));
            let place = |name: &str| shape.get(name).and_then(at);
            let mut marks = Vec::new();
            match shape.head()? {
                "fp_text" => {
                    own.letters.push(letter(shape)?);
                    continue;
                }
                "fp_line" => marks.push(Mark::Line(place("start")?, place("end")?)),
                "fp_arc" => marks.push(Mark::Arc(place("start")?, place("mid")?, place("end")?)),
                "fp_circle" => {
                    let (middle, end) = (place("center")?, place("end")?);
                    marks.push(Mark::Circle(middle, length(middle.far_from(end))));
                }
                "fp_rect" => {
                    let area = Area::between(place("start")?, place("end")?);
                    if is_room {
                        own.rooms.push(area);
                        continue;
                    }
                    marks.extend(sides(&corners(area)));
                }
                "fp_poly" => {
                    let points: Option<Vec<At>> = shape.get("pts")?.all("xy").map(at).collect();
                    let points = points?;
                    marks.extend(sides(&points));
                    let is_full = shape.get("fill").and_then(|f| f.text(1)) != Some("no");
                    if is_full && !is_room {
                        own.filled.push(points);
                    }
                }
                _ => return None,
            }
            if is_room {
                for mark in marks {
                    let room = limits(mark);
                    around = Some(around.map_or(room, |all| all.with(room)));
                }
            } else {
                own.printed
                    .extend(marks.into_iter().map(|mark| Stroke { mark, width }));
            }
        }
        own.rooms.extend(around);
        own.file = file;
        Some(own)
    }
}

/// The corners of an area, around it.
fn corners(area: Area) -> [At; 4] {
    let (one, other) = (area.from, area.to);
    [one, At::new(other.x, one.y), other, At::new(one.x, other.y)]
}

fn sides(points: &[At]) -> Vec<Mark> {
    let next = points.iter().cycle().skip(1);
    points
        .iter()
        .zip(next)
        .map(|(one, other)| Mark::Line(*one, *other))
        .collect()
}

/// The room of a mark: more than enough for an arc.
fn limits(mark: Mark) -> Area {
    match mark {
        Mark::Line(one, other) => Area::between(one, other),
        Mark::Arc(one, mid, other) => Area::between(one, other).with(Area::between(mid, mid)),
        Mark::Circle(middle, radius) => Area::between(middle, middle).grown(radius),
    }
}

/// The circle an arc is of: its middle, how large it is, the angle it starts
/// at, and how far it goes from there, to the right of a clock where it is
/// more than zero. `None` for one that is a line.
pub(crate) fn circle(one: At, mid: At, other: At) -> Option<((f64, f64), f64, f64, f64)> {
    let [(ax, ay), (bx, by), (cx, cy)] = [one, mid, other].map(At::point);
    let ((bx, by), (cx, cy)) = ((bx - ax, by - ay), (cx - ax, cy - ay));
    let twice = 2.0 * (bx * cy - by * cx);
    if twice.abs() < 1e-9 {
        return None;
    }
    let (long, far) = (bx * bx + by * by, cx * cx + cy * cy);
    let middle = (
        (cy * long - by * far) / twice,
        (bx * far - cx * long) / twice,
    );
    let radius = middle.0.hypot(middle.1);
    let angle = |x: f64, y: f64| (y - middle.1).atan2(x - middle.0);
    let start = angle(0.0, 0.0);
    let whole = std::f64::consts::TAU;
    let mut sweep = (angle(cx, cy) - start).rem_euclid(whole);
    if twice < 0.0 {
        sweep -= whole;
    }
    Some(((middle.0 + ax, middle.1 + ay), radius, start, sweep))
}

impl Mark {
    pub(crate) fn placed(self, by: At, quarters: u8) -> Self {
        let on = |at: At| at.turned(quarters).plus(by);
        match self {
            Self::Line(one, other) => Self::Line(on(one), on(other)),
            Self::Arc(one, mid, other) => Self::Arc(on(one), on(mid), on(other)),
            Self::Circle(middle, radius) => Self::Circle(on(middle), radius),
        }
    }

    /// The points of it, near enough to each other to be drawn as lines.
    pub(crate) fn points(self) -> Vec<(f64, f64)> {
        const STEPS: u8 = 24;
        let on = |(x, y): (f64, f64), radius: f64, from: f64, sweep: f64| {
            let step = move |n| {
                let angle = from + sweep * f64::from(n) / f64::from(STEPS);
                (x + radius * angle.cos(), y + radius * angle.sin())
            };
            (0..=STEPS).map(step).collect()
        };
        match self {
            Self::Line(one, other) => vec![one.point(), other.point()],
            Self::Circle(middle, radius) => {
                on(middle.point(), mm(radius), 0.0, std::f64::consts::TAU)
            }
            Self::Arc(one, mid, other) => match circle(one, mid, other) {
                Some((middle, radius, from, sweep)) => on(middle, radius, from, sweep),
                None => vec![one.point(), other.point()],
            },
        }
    }
}

impl Stroke {
    /// The lines it is made of, as shapes.
    pub(crate) fn blobs(&self) -> Vec<Blob> {
        let points = self.mark.points();
        let line = |[one, other]: &[(f64, f64); 2]| Blob {
            points: vec![*one, *other],
            around: mm(self.width) / 2.0,
        };
        points.array_windows().map(line).collect()
    }
}

impl Pad {
    /// Its shape where it is on a board.
    pub(crate) fn blob(&self, at: At, quarters: u8) -> Blob {
        let size = if quarters.is_multiple_of(2) {
            self.size
        } else {
            At::new(self.size.y, self.size.x)
        };
        blob(at, size, self.form)
    }

    /// The shape of its hole there.
    pub(crate) fn hole_blob(&self, at: At, quarters: u8) -> Blob {
        let size = if quarters.is_multiple_of(2) {
            self.hole
        } else {
            At::new(self.hole.y, self.hole.x)
        };
        blob(at, size, Form::Oval)
    }
}

/// A pad or a hole as wide and as high as `size`, around a place.
pub(crate) fn blob(at: At, size: At, form: Form) -> Blob {
    let least = size.x.min(size.y);
    let around = match form {
        Form::Oval => mm(least) / 2.0,
        Form::Rect => 0.0,
        Form::RoundRect(ratio) => mm(least) * ratio,
    };
    let (x, y) = at.point();
    let (wide, high) = (mm(size.x) / 2.0 - around, mm(size.y) / 2.0 - around);
    let points = match form {
        Form::Oval if size.x == size.y => vec![(x, y)],
        Form::Oval => vec![(x - wide, y - high), (x + wide, y + high)],
        _ => vec![
            (x - wide, y - high),
            (x + wide, y - high),
            (x + wide, y + high),
            (x - wide, y + high),
        ],
    };
    Blob { points, around }
}

fn at(place: &Sx) -> Option<At> {
    let (x, y) = place.pair()?;
    Some(At::new(length(x), length(y)))
}

/// The quarters of a turn an angle is. `None` for any other.
fn quarters(angle: f64) -> Option<u8> {
    let turned = angle.rem_euclid(360.0);
    (0..4).find(|n| (turned - f64::from(*n) * 90.0).abs() < 1e-6)
}

fn pad(pad: &Sx) -> Option<Pad> {
    let form = match pad.text(3)? {
        "circle" | "oval" => Form::Oval,
        "rect" => Form::Rect,
        "roundrect" => Form::RoundRect(pad.get("roundrect_rratio")?.number(1)?),
        _ => return None,
    };
    let is_plated = match pad.text(2)? {
        "thru_hole" => true,
        "np_thru_hole" => false,
        _ => return None,
    };
    let place = pad.get("at")?;
    let drill = pad.get("drill")?;
    let hole = if drill.text(1)? == "oval" {
        At::new(length(drill.number(2)?), length(drill.number(3)?))
    } else {
        let wide = length(drill.number(1)?);
        At::new(wide, wide)
    };
    if drill.get("offset").is_some() {
        return None;
    }
    Some(Pad {
        number: pad.text(1)?.to_owned(),
        form,
        at: at(place)?,
        quarters: quarters(place.number(3).unwrap_or(0.0))?,
        size: at(pad.get("size")?)?,
        hole,
        is_plated,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_footprint_of_the_shelf_is_read() {
        let folder = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../schematic/src/kicad/footprints"
        );
        let mut seen = 0;
        for kind in ["kicad", "protobench"] {
            for file in std::fs::read_dir(format!("{folder}/{kind}")).unwrap() {
                let path = file.unwrap().path();
                let text = std::fs::read_to_string(&path).unwrap();
                let read = Footprint::read(&text);
                let read = read.unwrap_or_else(|| panic!("{}", path.display()));
                assert!(!read.pads.is_empty() && !read.rooms.is_empty());
                seen += 1;
            }
        }
        assert!(seen > 20, "{seen}");
    }

    #[test]
    fn a_footprint_is_read_whole() {
        let text = protobench_schematic::kicad::footprint("LED_THT:LED_D5.0mm").unwrap();
        let led = Footprint::read(text).unwrap();
        let numbers: Vec<&str> = led.pads.iter().map(|pad| &pad.number[..]).collect();
        assert_eq!(numbers, ["1", "2"]);
        assert_eq!(led.pads[1].at, At::new(length(2.54), 0));
        assert_eq!(led.pads[0].form, Form::Rect);
        assert_eq!(led.printed.len(), 4);
        let room = Area::between(
            At::new(length(-1.94), length(-3.21)),
            At::new(length(4.49), length(3.21)),
        );
        assert_eq!(led.rooms, [room]);
    }

    #[test]
    fn an_arc_goes_through_its_middle() {
        let at = |x: f64, y: f64| At::new(length(x), length(y));
        // Half a circle over, and the same one under.
        for up in [-1.0, 1.0] {
            let points = Mark::Arc(at(-1.0, 0.0), at(0.0, up), at(1.0, 0.0)).points();
            let (x, y) = points[points.len() / 2];
            assert!(x.abs() < 1e-6 && (y - up).abs() < 1e-6, "{x} {y}");
            let (x, y) = points[points.len() - 1];
            assert!((x - 1.0).abs() < 1e-6 && y.abs() < 1e-6, "{x} {y}");
        }
    }
}

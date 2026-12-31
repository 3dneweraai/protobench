//! The table from straight above, step by step, as a drawing that stays sharp
//! on paper and on a phone. All is in millimeters, as large as it is.

use std::{collections::BTreeMap, fmt::Write as _};

use protobench_project::{COLUMNS, Kind, LedColor, Part, Terminal, bands};

use crate::{Assembly, What};

/// Between one hole and the next.
const PITCH: f64 = 2.54;
/// The board, how wide and how deep.
const BOARD: [f64; 2] = [68.6, 53.3];
/// The corner of the breadboard, and its size.
const BREADBOARD: [f64; 2] = [84.0, -0.6];
const BREADBOARD_SIZE: [f64; 2] = [83.5, 54.5];
/// Where what lies on the desk begins, under the boards.
const DESK: f64 = 68.0;
/// How far to the right the desk goes.
const EDGE: f64 = BREADBOARD[0] + BREADBOARD_SIZE[0];
/// How deep something that lies on the desk is drawn.
const DEEP: f64 = 15.0;
/// The least of the table a picture shows, across. Letters are of a size to be
/// read in that.
const LEAST: f64 = 76.0;
/// How wide a picture is for its height.
const ASPECT: f64 = 1.6;

const INK: &str = "#1d1d1f";
const FAINT: &str = "#6b6b72";
/// What marks what goes in now.
const NOW: &str = "#0a7d86";

/// The colors of the bands of a resistor, as the names in `BANDS`.
const BANDS: [&str; 12] = [
    "#16161a", "#6b3f22", "#c62f2b", "#e8772e", "#efc62f", "#2f8f4e", "#2f63b8", "#7b4bab",
    "#85868b", "#f4f4f2", "#c9a13b", "#b9bcc2",
];

type Point = [f64; 2];

/// From one corner to the other.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Area {
    from: Point,
    to: Point,
}

impl Area {
    fn around(points: impl IntoIterator<Item = Point>) -> Option<Self> {
        let mut points = points.into_iter();
        let first = points.next()?;
        let one = Self {
            from: first,
            to: first,
        };
        Some(points.fold(one, Self::with))
    }

    fn with(self, [x, y]: Point) -> Self {
        Self {
            from: [self.from[0].min(x), self.from[1].min(y)],
            to: [self.to[0].max(x), self.to[1].max(y)],
        }
    }

    fn and(self, other: Self) -> Self {
        self.with(other.from).with(other.to)
    }

    fn grown(self, by: f64) -> Self {
        Self {
            from: self.from.map(|side| side - by),
            to: self.to.map(|side| side + by),
        }
    }

    fn size(self) -> Point {
        [self.to[0] - self.from[0], self.to[1] - self.from[1]]
    }

    fn middle(self) -> Point {
        [
            f64::midpoint(self.from[0], self.to[0]),
            f64::midpoint(self.from[1], self.to[1]),
        ]
    }

    /// As wide for its height as every picture, and no smaller than the least,
    /// around the same middle.
    fn framed(self) -> Self {
        let [wide, high] = self.size();
        let wide = wide.max(high * ASPECT).max(LEAST);
        let half = [wide / 2.0, wide / ASPECT / 2.0];
        let [x, y] = self.middle();
        Self {
            from: [x - half[0], y - half[1]],
            to: [x + half[0], y + half[1]],
        }
    }
}

/// A number with two decimals at most.
fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// What a person wrote, with nothing in it that is a mark of the file.
pub(crate) fn escaped(text: &str) -> String {
    let mut out = String::new();
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            letter if letter.is_control() => out.push(' '),
            // What turns the letters around it, for one name to look like another.
            '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}' => {}
            letter => out.push(letter),
        }
    }
    out
}

/// The color of a wire, when it is one: a file may say anything there.
pub(crate) fn ink(color: &str) -> &str {
    let is_color = color.strip_prefix('#').is_some_and(|digits| {
        digits.len() == 6 && digits.bytes().all(|digit| digit.is_ascii_hexdigit())
    });
    if is_color { color } else { INK }
}

fn column(column: u8) -> f64 {
    BREADBOARD[0] + 4.92 + f64::from(column.saturating_sub(1)) * PITCH
}

/// How deep a row is: `a` is on the side of the person.
fn row(row: u8) -> f64 {
    let from_gap = if row < 5 {
        3.81 + f64::from(4 - row) * PITCH
    } else {
        -3.81 - f64::from(row - 5) * PITCH
    };
    BREADBOARD[1] + BREADBOARD_SIZE[1] / 2.0 + from_gap
}

fn rail(top: bool, plus: bool) -> f64 {
    let from_edge = if plus == top { 3.2 } else { 3.2 + PITCH };
    BREADBOARD[1]
        + if top {
            from_edge
        } else {
            BREADBOARD_SIZE[1] - from_edge
        }
}

/// A pin of the board from its drawing, in mils from the corner in front.
fn pin(x: f64, y: f64) -> Point {
    [x * 0.0254, BOARD[1] - y * 0.0254]
}

/// Where a pin of the board is.
fn on_board(at: Terminal) -> Point {
    match at {
        Terminal::Digital(n @ 0..8) => pin(2500.0 - f64::from(n) * 100.0, 2000.0),
        Terminal::Digital(n) => pin(1640.0 - f64::from(n.saturating_sub(8)) * 100.0, 2000.0),
        Terminal::Analog(n) => pin(2000.0 + f64::from(n) * 100.0, 100.0),
        Terminal::Five => pin(1500.0, 100.0),
        Terminal::Three => pin(1400.0, 100.0),
        Terminal::Ground => pin(1600.0, 100.0),
        Terminal::GroundAlso(3) => pin(1040.0, 2000.0),
        _ => pin(1700.0, 100.0),
    }
}

/// The pins that have a name on the board, and how it is printed.
fn pins() -> impl Iterator<Item = (Terminal, String)> {
    let digital = (0..=13).map(|n| (Terminal::Digital(n), n.to_string()));
    let analog = (0..=5).map(|n| (Terminal::Analog(n), format!("A{n}")));
    let power = [
        (Terminal::Five, "5V"),
        (Terminal::Ground, "GND"),
        (Terminal::GroundAlso(2), "GND"),
        (Terminal::GroundAlso(3), "GND"),
    ];
    let power = power.map(|(pin, name)| (pin, name.to_owned()));
    digital.chain(analog).chain(power)
}

/// The color of the light of an LED.
fn light(color: LedColor) -> &'static str {
    match color {
        LedColor::Red => "#e5484d",
        LedColor::Yellow => "#f0b429",
        LedColor::Green => "#3aa861",
        LedColor::Blue => "#3f7fd9",
        LedColor::White => "#ffffff",
    }
}

/// How a kind that is a case with pins looks: its color, that of what is
/// written on it, and what that is.
fn case(kind: Kind) -> (&'static str, &'static str, &'static str) {
    match kind {
        Kind::Lcd => ("#2f6b3c", "#ffffff", "LCD 16×2"),
        Kind::Oled => ("#1f3a78", "#ffffff", "OLED"),
        Kind::Servo => ("#2b5fae", "#ffffff", "SERVO"),
        Kind::DistanceSensor { .. } => ("#2a6fb0", "#ffffff", "HC-SR04"),
        Kind::MotionSensor { .. } => ("#2f7a45", "#ffffff", "PIR"),
        Kind::Dht11 { .. } => ("#3f8fc4", "#ffffff", "DHT11"),
        Kind::Dht22 { .. } => ("#f3f3f0", INK, "DHT22"),
        Kind::Relay => ("#2b6cb8", "#ffffff", "RELAY"),
        Kind::Encoder { .. } => ("#25262b", "#ffffff", "KY-040"),
        Kind::Keypad => ("#2a2b30", "#ffffff", "4×4"),
        Kind::Ws2812 => ("#f3f3f0", INK, "WS2812B"),
        Kind::ShiftRegister => ("#25262b", "#ffffff", "74HC595"),
        Kind::Motor => ("#b9bcc2", INK, "DC"),
        _ => ("#e9e7e1", INK, ""),
    }
}

/// An SVG being written.
#[derive(Debug, Default)]
struct Pen {
    text: String,
}

// Writing to a string never fails.
impl Pen {
    fn put(&mut self, text: &str) {
        self.text.push_str(text);
    }

    fn rect(&mut self, area: Area, round: f64, fill: &str, edge: &str) {
        let [x, y] = area.from.map(number);
        let [wide, high] = area.size().map(number);
        let round = number(round);
        let _ = write!(
            self.text,
            "<rect x=\"{x}\" y=\"{y}\" width=\"{wide}\" height=\"{high}\" rx=\"{round}\" \
             fill=\"{fill}\" stroke=\"{edge}\" stroke-width=\".3\"/>"
        );
    }

    fn circle(&mut self, [x, y]: Point, radius: f64, fill: &str, edge: &str, wide: f64) {
        let [x, y, radius, wide] = [x, y, radius, wide].map(number);
        let _ = write!(
            self.text,
            "<circle cx=\"{x}\" cy=\"{y}\" r=\"{radius}\" fill=\"{fill}\" stroke=\"{edge}\" \
             stroke-width=\"{wide}\"/>"
        );
    }

    fn line(&mut self, a: Point, b: Point, ink: &str, wide: f64) {
        let [ax, ay, bx, by, wide] = [a[0], a[1], b[0], b[1], wide].map(number);
        let _ = write!(
            self.text,
            "<path d=\"M{ax} {ay}L{bx} {by}\" stroke=\"{ink}\" stroke-width=\"{wide}\" \
             stroke-linecap=\"round\"/>"
        );
    }

    fn path(&mut self, path: &str, ink: &str, wide: f64) {
        let wide = number(wide);
        let _ = write!(
            self.text,
            "<path d=\"{path}\" fill=\"none\" stroke=\"{ink}\" stroke-width=\"{wide}\" \
             stroke-linecap=\"round\"/>"
        );
    }

    /// Words around a point.
    fn words(&mut self, [x, y]: Point, size: f64, ink: &str, is_bold: bool, words: &str) {
        // Letters stand on a line a little under their middle.
        let [x, y, size] = [x, y + size * 0.36, size].map(number);
        let weight = if is_bold { 700 } else { 400 };
        let words = escaped(words);
        let _ = write!(
            self.text,
            "<text x=\"{x}\" y=\"{y}\" font-size=\"{size}\" font-weight=\"{weight}\" \
             text-anchor=\"middle\" fill=\"{ink}\">{words}</text>"
        );
    }
}

/// Where everything of a project is on the drawing.
#[derive(Debug)]
struct Table<'a> {
    assembly: &'a Assembly,
    /// The loose ends, by their number.
    ends: BTreeMap<Terminal, Point>,
    /// The case of each part that lies on the desk.
    cases: Vec<Option<Area>>,
}

impl<'a> Table<'a> {
    /// What lies on the desk goes in rows under the boards.
    fn new(assembly: &'a Assembly) -> Self {
        const APART: f64 = 6.0;
        let mut ends = BTreeMap::new();
        let mut cases = Vec::new();
        let [mut x, mut y] = [0.0, DESK];
        for part in &assembly.project().parts {
            if !part.is_loose() {
                cases.push(None);
                continue;
            }
            // Each pin has room for its name.
            let apart = PITCH * 2.4;
            let count = u32::try_from(part.legs.len()).unwrap_or(1);
            let wide = (f64::from(count) * apart + 3.0).max(24.0);
            if x > 0.0 && x + wide > EDGE {
                (x, y) = (0.0, y + DEEP + 12.0);
            }
            let first = x + (wide - f64::from(count.saturating_sub(1)) * apart) / 2.0;
            let mut at = first;
            for leg in &part.legs {
                ends.insert(*leg, [at, y - 2.5]);
                at += apart;
            }
            cases.push(Some(Area {
                from: [x, y],
                to: [x + wide, y + DEEP],
            }));
            x += wide + APART;
        }
        Self {
            assembly,
            ends,
            cases,
        }
    }

    fn at(&self, terminal: Terminal) -> Point {
        match terminal {
            Terminal::Hole { row: r, column: c } => [column(c), row(r)],
            Terminal::Rail {
                top,
                plus,
                column: c,
            } => [column(c), rail(top, plus)],
            loose @ Terminal::Loose(_) => self.ends.get(&loose).copied().unwrap_or([0.0, DESK]),
            pin => on_board(pin),
        }
    }

    /// Every hole a part takes.
    fn legs(&self, n: usize) -> Vec<Point> {
        let part = self.assembly.project().parts.get(n);
        let legs = part.into_iter().flat_map(|part| &part.legs);
        let legs = legs.chain(self.assembly.spare(n));
        legs.map(|leg| self.at(*leg)).collect()
    }

    fn whole(&self) -> Area {
        let board = Area {
            from: [-7.0, -5.0],
            to: [BOARD[0], BOARD[1] + 5.0],
        };
        let breadboard = Area {
            from: BREADBOARD,
            to: [EDGE, BREADBOARD[1] + BREADBOARD_SIZE[1]],
        };
        let mut all = board;
        if self.assembly.project().breadboard {
            all = all.and(breadboard);
        }
        let cases = self.cases.iter().flatten();
        cases.fold(all, |all, case| all.and(*case)).grown(3.0)
    }

    /// What a step puts there, with no room around it.
    fn area(&self, what: What) -> Option<Area> {
        match what {
            What::Part(n) => {
                let legs = Area::around(self.legs(n))?;
                Some(match self.cases.get(n).copied().flatten() {
                    Some(case) => case.and(legs),
                    None => legs.grown(self.reach(n)),
                })
            }
            What::Wire(n) => {
                let wire = self.assembly.project().wires.get(n)?;
                Area::around([self.at(wire.from), self.at(wire.to)])
            }
            _ => None,
        }
    }

    /// How far the body of a part goes past its legs.
    fn reach(&self, n: usize) -> f64 {
        match self.assembly.project().parts.get(n).map(|part| part.kind) {
            Some(Kind::Buzzer | Kind::PassiveBuzzer) => 3.0,
            Some(Kind::Potentiometer { .. } | Kind::SevenSegment | Kind::Relay) => 3.5,
            _ => 2.0,
        }
    }

    fn board(pen: &mut Pen) {
        let area = |x: f64, y: f64, wide: f64, high: f64| Area {
            from: [x, y],
            to: [x + wide, y + high],
        };
        pen.rect(
            area(0.0, 0.0, BOARD[0], BOARD[1]),
            2.0,
            "#17808a",
            "#0d5a61",
        );
        pen.rect(area(-6.3, 9.4, 16.0, 12.0), 0.6, "#c6c8cc", "#8a8c91");
        pen.rect(area(-1.8, 41.0, 14.0, 9.0), 0.6, "#26272b", "#111113");
        pen.rect(area(30.0, 34.0, 35.0, 7.4), 0.6, "#26272b", "#111113");
        pen.words([48.0, 24.0], 5.4, "#e6f4f5", true, "UNO");
        pen.words([1.8, 15.4], 2.4, "#5b5d62", true, "USB");
        // The sockets, behind and in front.
        let digital = [pin(740.0, 2000.0), pin(1640.0, 2000.0)];
        let last = [pin(1800.0, 2000.0), pin(2500.0, 2000.0)];
        let power = [pin(1100.0, 100.0), pin(1800.0, 100.0)];
        let analog = [pin(2000.0, 100.0), pin(2500.0, 100.0)];
        for [from, to] in [digital, last, power, analog] {
            let socket = Area { from, to }.grown(PITCH / 2.0);
            pen.rect(socket, 0.3, "#1c1d20", "#1c1d20");
        }
        for (pin, name) in pins() {
            let [x, y] = on_board(pin);
            let hole = area(x - 0.45, y - 0.45, 0.9, 0.9);
            pen.rect(hole, 0.0, "#55575d", "none");
            let inward = if y < BOARD[1] / 2.0 { 3.0 } else { -3.0 };
            // Two that are side by side share the one word.
            let is_told = !matches!(pin, Terminal::GroundAlso(2));
            if is_told {
                let to = if pin == Terminal::Ground {
                    PITCH / 2.0
                } else {
                    0.0
                };
                pen.words(
                    [x + to, y + inward],
                    if name.len() > 2 { 1.2 } else { 1.5 },
                    "#ffffff",
                    true,
                    &name,
                );
            }
        }
    }

    fn breadboard(pen: &mut Pen) {
        let whole = Area {
            from: BREADBOARD,
            to: [EDGE, BREADBOARD[1] + BREADBOARD_SIZE[1]],
        };
        pen.rect(whole, 1.2, "#f7f6f2", "#c4c2ba");
        let gap = Area {
            from: [BREADBOARD[0], row(5) + 2.4],
            to: [EDGE, row(4) - 2.4],
        };
        pen.rect(gap, 0.0, "#e4e2da", "none");
        let (left, right) = (column(1) - 2.0, column(COLUMNS) + 2.0);
        for top in [true, false] {
            let middle = f64::midpoint(rail(top, true), rail(top, false));
            for plus in [true, false] {
                let y = rail(top, plus);
                let ink = if plus { "#d83a34" } else { "#2f63b8" };
                // The line of each is on the side away from the other.
                let line = y + (y - middle).signum() * 1.4;
                pen.line([left, line], [right, line], ink, 0.35);
                let sign = if plus { "+" } else { "−" };
                for x in [left - 1.2, right + 1.2] {
                    pen.words([x, y], 2.6, ink, true, sign);
                }
            }
        }
        let rows = (0..10).map(row);
        let rails = [(true, true), (true, false), (false, true), (false, false)];
        let rows = rows.chain(rails.map(|(top, plus)| rail(top, plus)));
        let mut holes = String::new();
        for y in rows {
            for c in 1..=COLUMNS {
                let [x, y] = [column(c) - 0.45, y - 0.45].map(number);
                let _ = write!(holes, "M{x} {y}h.9v.9h-.9z");
            }
        }
        let _ = write!(pen.text, "<path d=\"{holes}\" fill=\"#4a4b50\"/>");
        for r in 0..10 {
            let letter = char::from(b'a' + r).to_string();
            for x in [left - 0.7, right + 0.7] {
                pen.words([x, row(r)], 1.9, FAINT, false, &letter);
            }
        }
        for c in (1..=COLUMNS).filter(|c| *c == 1 || c % 5 == 0) {
            for y in [row(9) - 2.3, row(0) + 2.3] {
                pen.words([column(c), y], 1.8, FAINT, false, &c.to_string());
            }
        }
    }

    fn part(&self, pen: &mut Pen, n: usize) {
        let Some(part) = self.assembly.project().parts.get(n) else {
            return;
        };
        if let Some(case) = self.cases.get(n).copied().flatten() {
            self.on_the_desk(pen, part, case);
            return;
        }
        let legs = self.legs(n);
        let Some(around) = Area::around(legs.iter().copied()) else {
            return;
        };
        for leg in &legs {
            pen.line(*leg, around.middle(), "#9a9ca1", 0.7);
        }
        match (part.kind, &legs[..]) {
            (Kind::Resistor { ohms }, [a, b, ..]) => Self::resistor(pen, *a, *b, ohms),
            (Kind::Diode, [a, b, ..]) => {
                Self::along(pen, *a, *b, |pen| {
                    let body = Area {
                        from: [-2.6, -1.25],
                        to: [2.6, 1.25],
                    };
                    pen.rect(body, 0.3, "#26272b", "#111113");
                    let band = Area {
                        from: [1.3, -1.25],
                        to: [2.0, 1.25],
                    };
                    pen.rect(band, 0.0, "#d5d7da", "none");
                });
            }
            (Kind::Capacitor { .. }, [a, b, ..]) => Self::along(pen, *a, *b, |pen| {
                let body = Area {
                    from: [-2.7, -1.3],
                    to: [2.7, 1.3],
                };
                pen.rect(body, 1.3, "#dd9a3c", "#a86d1e");
            }),
            (kind, _) => Self::standing(pen, kind, around, &legs),
        }
        Self::polarity(pen, part.kind, &legs);
    }

    /// Draws around the middle between two legs, with the first on the left.
    fn along(pen: &mut Pen, a: Point, b: Point, draw: impl FnOnce(&mut Pen)) {
        let turn = libm::atan2(b[1] - a[1], b[0] - a[0]).to_degrees();
        let [x, y] = [f64::midpoint(a[0], b[0]), f64::midpoint(a[1], b[1])].map(number);
        let turn = number(turn);
        let _ = write!(
            pen.text,
            "<g transform=\"translate({x} {y}) rotate({turn})\">"
        );
        draw(pen);
        pen.put("</g>");
    }

    fn resistor(pen: &mut Pen, a: Point, b: Point, ohms: f64) {
        /// The last band says how exact it is.
        const GOLD: usize = 10;
        Self::along(pen, a, b, |pen| {
            let body = Area {
                from: [-3.3, -1.25],
                to: [3.3, 1.25],
            };
            pen.rect(body, 1.0, "#e4cea6", "#b59c6d");
            let ([one, two], times) = bands::<2>(ohms);
            for (x, band) in [(-2.2, one), (-1.2, two), (-0.2, times), (1.9, GOLD)] {
                let band = BANDS.get(band).copied().unwrap_or(INK);
                let area = Area {
                    from: [x, -1.25],
                    to: [x + 0.6, 1.25],
                };
                pen.rect(area, 0.0, band, "none");
            }
        });
    }

    /// What stands over its legs.
    fn standing(pen: &mut Pen, kind: Kind, around: Area, legs: &[Point]) {
        let middle = around.middle();
        match kind {
            Kind::Led { color } => {
                pen.circle(middle, 2.5, light(color), "#55565b", 0.3);
                pen.circle(
                    [middle[0] - 0.8, middle[1] - 0.8],
                    0.6,
                    "#ffffff",
                    "none",
                    0.0,
                );
            }
            Kind::RgbLed => {
                pen.circle(middle, 2.5, "#fbfbfb", "#55565b", 0.3);
                for (x, color) in [(-1.0, "#e5484d"), (0.0, "#3aa861"), (1.0, "#3f7fd9")] {
                    pen.circle([middle[0] + x, middle[1]], 0.5, color, "none", 0.0);
                }
            }
            Kind::Button => {
                let body = Area {
                    from: [middle[0] - 3.0, middle[1] - 3.0],
                    to: [middle[0] + 3.0, middle[1] + 3.0],
                };
                pen.rect(body, 0.5, "#3b3d42", "#1c1d20");
                pen.circle(middle, 1.75, "#d9dadd", "#85868b", 0.3);
            }
            Kind::Switch { .. } => {
                let body = around.grown(1.6);
                pen.rect(body, 0.4, "#5a5c62", "#2b2c30");
                let slide = Area {
                    from: [middle[0] - 1.6, middle[1] - 0.9],
                    to: [middle[0] + 0.4, middle[1] + 0.9],
                };
                pen.rect(slide, 0.3, "#e9e9ea", "#85868b");
            }
            Kind::LightSensor { .. } => {
                pen.circle(middle, 2.5, "#efc49a", "#a8764a", 0.3);
                let [x, y] = middle;
                let mut zigzag = format!("M{} {}", number(x - 1.5), number(y - 1.0));
                for (n, dx) in [(0, -0.75), (1, 0.0), (0, 0.75), (1, 1.5)] {
                    let dy = if n == 0 { 1.0 } else { -1.0 };
                    let _ = write!(zigzag, "L{} {}", number(x + dx), number(y + dy));
                }
                pen.path(&zigzag, "#8a4a2a", 0.4);
            }
            Kind::TemperatureSensor { .. } => pen.circle(middle, 1.7, "#26272b", "#111113", 0.3),
            Kind::Electrolytic { .. } => {
                pen.circle(middle, 2.6, "#2b3350", "#161b2c", 0.3);
                pen.circle(middle, 1.7, "#c9cbd0", "none", 0.0);
            }
            Kind::Buzzer | Kind::PassiveBuzzer => {
                pen.circle(middle, 6.0, "#26272b", "#111113", 0.3);
                pen.circle(middle, 1.0, "#77797f", "none", 0.0);
            }
            Kind::Potentiometer { .. } => {
                let body = Area {
                    from: [middle[0] - 4.8, middle[1] - 4.8],
                    to: [middle[0] + 4.8, middle[1] + 4.8],
                };
                pen.rect(body, 0.6, "#2f63b8", "#1d4585");
                pen.circle(middle, 3.1, "#eceded", "#85868b", 0.3);
                pen.line(middle, [middle[0], middle[1] - 2.6], "#55565b", 0.6);
            }
            Kind::Transistor => {
                // Its flat side goes by the maker, as its legs do.
                pen.circle(middle, 2.4, "#26272b", "#111113", 0.3);
            }
            kind => {
                let (fill, ink, name) = case(kind);
                let body = around.grown(match kind {
                    Kind::ShiftRegister => 0.4,
                    Kind::SevenSegment | Kind::Relay => 1.8,
                    _ => 2.2,
                });
                pen.rect(body, 0.6, fill, "#55565b");
                if kind == Kind::SevenSegment {
                    pen.words(middle, 12.0, "#e5484d", true, "8");
                } else if !name.is_empty() {
                    let across = body.size()[0] / 5.0;
                    pen.words(middle, across.clamp(1.6, 2.8), ink, true, name);
                }
                if let (Kind::ShiftRegister, Some(first)) = (kind, legs.first()) {
                    // The notch is on the side of leg 1.
                    let side = if first[0] < middle[0] {
                        body.from[0]
                    } else {
                        body.to[0]
                    };
                    pen.circle([side, middle[1]], 1.0, "#8a8c91", "none", 0.0);
                }
            }
        }
    }

    /// A + by the leg that is the positive one, for what has a side.
    fn polarity(pen: &mut Pen, kind: Kind, legs: &[Point]) {
        let has_sides = matches!(
            kind,
            Kind::Led { .. }
                | Kind::Diode
                | Kind::Electrolytic { .. }
                | Kind::Buzzer
                | Kind::PassiveBuzzer
        );
        let [plus, minus, ..] = legs else {
            return;
        };
        if !has_sides {
            return;
        }
        let across = [plus[0] - minus[0], plus[1] - minus[1]];
        let long = libm::hypot(across[0], across[1]).max(0.1);
        // Past what covers the leg.
        let middle = [
            f64::midpoint(plus[0], minus[0]),
            f64::midpoint(plus[1], minus[1]),
        ];
        let out = match kind {
            Kind::Buzzer | Kind::PassiveBuzzer => 4.4,
            _ => (long / 2.0 + 1.6).max(3.7),
        };
        let at = [0, 1].map(|side| middle[side] + across[side] / long * out);
        let ink = if out > 4.3 && long > 6.0 {
            "#ffffff"
        } else {
            "#c62f2b"
        };
        pen.words(at, 2.4, ink, true, "+");
    }

    /// What lies on the desk, with its pins on the side of the boards.
    fn on_the_desk(&self, pen: &mut Pen, part: &Part, area: Area) {
        let (fill, ink, name) = case(part.kind);
        pen.rect(area, 1.0, fill, "#55565b");
        let names = part.kind.legs();
        for (n, leg) in part.legs.iter().enumerate() {
            let [x, y] = self.at(*leg);
            pen.line([x, y], [x, area.from[1]], "#9a9ca1", 1.0);
            let own = names.get(n).copied().unwrap_or_default();
            let own = if own.is_empty() {
                (n + 1).to_string()
            } else {
                own.replace('-', "−")
            };
            pen.words([x, area.from[1] + 2.2], 1.9, ink, true, &own);
        }
        let [x, _] = area.middle();
        let bottom = area.to[1];
        let what = if name.is_empty() {
            part.titled()
        } else {
            name.to_owned()
        };
        match part.kind {
            Kind::Resistor { ohms } => {
                Self::resistor(pen, [x - 4.0, bottom - 6.4], [x + 4.0, bottom - 6.4], ohms);
                pen.words([x, bottom - 2.6], 2.2, ink, true, &what);
            }
            Kind::Led { color } => {
                pen.circle([x, bottom - 7.0], 2.2, light(color), "#55565b", 0.3);
                pen.words([x, bottom - 2.6], 2.2, ink, true, &what);
            }
            _ => {
                let room = area.size()[0] / 0.6;
                let letters = u32::try_from(what.chars().count()).unwrap_or(1).max(1);
                let size = (room / f64::from(letters)).min(3.0);
                pen.words([x, bottom - 5.6], size, ink, true, &what);
            }
        }
    }

    fn wire(&self, pen: &mut Pen, n: usize, is_now: bool) {
        let Some(wire) = self.assembly.project().wires.get(n) else {
            return;
        };
        let (a, b) = (self.at(wire.from), self.at(wire.to));
        let [dx, dy] = [b[0] - a[0], b[1] - a[1]];
        // Bent up a little, for two that go the same way not to be one, and
        // less the longer it is.
        let bend = (libm::hypot(dx, dy) * 0.16).min(9.0);
        let bend = if dx.abs() < 1.0 {
            [bend, 0.0]
        } else {
            [0.0, -bend]
        };
        let control = [
            f64::midpoint(a[0], b[0]) + bend[0],
            f64::midpoint(a[1], b[1]) + bend[1],
        ];
        let [ax, ay, cx, cy, bx, by] = [a[0], a[1], control[0], control[1], b[0], b[1]].map(number);
        let path = format!("M{ax} {ay}Q{cx} {cy} {bx} {by}");
        if is_now {
            pen.path(&path, "#0a7d8640", 3.4);
        }
        pen.path(&path, "#ffffff", 1.7);
        pen.path(&path, ink(&wire.color), 1.15);
    }

    /// The cable, in its socket.
    fn cable(pen: &mut Pen) {
        let plug = Area {
            from: [-13.0, 11.0],
            to: [-5.0, 19.8],
        };
        pen.path("M-13 15.4H-24", "#3b3d42", 3.0);
        pen.rect(plug, 0.8, "#3b3d42", "#1c1d20");
    }

    /// What of the table a step is drawn with around it.
    fn seen(&self, what: Option<What>) -> Area {
        let whole = self.whole();
        let near = what.and_then(|what| self.area(what));
        near.map_or_else(
            || match what {
                Some(What::Cable) => whole.with([-22.0, 0.0]).framed(),
                _ => whole.framed(),
            },
            // The names around it have to fit.
            |near| near.grown(13.0).framed(),
        )
    }

    /// The name of each place that something goes in now, apart from each
    /// other, with a line to it.
    fn names(&self, pen: &mut Pen, what: What, seen: Area) {
        let Some(area) = self.area(what) else {
            return;
        };
        let size = 2.7 * (seen.size()[0] / LEAST).powf(0.75);
        let mut places: Vec<(Point, String)> = Vec::new();
        match what {
            What::Part(n) => {
                let part = self.assembly.project().parts.get(n);
                let part = part.filter(|part| !part.is_loose());
                let legs = part.into_iter().flat_map(|part| &part.legs);
                for leg in legs.chain(self.assembly.spare(n)) {
                    places.push((self.at(*leg), short(*leg)));
                }
            }
            What::Wire(n) => {
                if let Some(wire) = self.assembly.project().wires.get(n) {
                    for end in [wire.from, wire.to] {
                        places.push((self.at(end), self.end_name(end)));
                    }
                }
            }
            _ => {}
        }
        places.sort_by(|(a, _), (b, _)| a[0].total_cmp(&b[0]));
        let middle = area.middle()[1];
        let is_wire = matches!(what, What::Wire(_));
        // What each label takes, not to go over another.
        let mut taken: Vec<Area> = Vec::new();
        let mut labels: Vec<(Point, Area, String)> = Vec::new();
        for (at, name) in places {
            let is_up = if is_wire {
                // Away from the middle of the boards, where there is less.
                at[1] < BOARD[1] / 2.0 || at[1] > DESK - 6.0
            } else if area.size()[1] < 6.5 {
                at[1] < BOARD[1] / 2.0
            } else {
                at[1] < middle
            };
            let letters = u32::try_from(name.chars().count()).unwrap_or(1);
            let half = [f64::from(letters) * size * 0.31 + 0.9, size * 0.68];
            let edge = match (is_wire, is_up) {
                (true, _) => at[1],
                (false, true) => area.from[1],
                (false, false) => area.to[1],
            };
            let away = if is_up { -1.0 } else { 1.0 };
            let mut label = [at[0], edge + away * (half[1] + 2.4)];
            let place = |[x, y]: Point| Area {
                from: [x - half[0], y - half[1]],
                to: [x + half[0], y + half[1]],
            };
            let meets = |one: &Area, other: &Area| {
                one.from[0] < other.to[0]
                    && other.from[0] < one.to[0]
                    && one.from[1] < other.to[1]
                    && other.from[1] < one.to[1]
            };
            while taken.iter().any(|other| meets(&place(label), other)) {
                label[1] += away * (half[1] * 2.0 + 0.4);
            }
            let own = place(label);
            taken.push(own);
            pen.line(at, label, "#ffffff", 0.9);
            pen.line(at, label, NOW, 0.4);
            pen.circle(at, 1.35, "none", "#ffffff", 1.1);
            pen.circle(at, 1.35, "none", NOW, 0.6);
            labels.push((label, own, name));
        }
        // Over the lines of all of them.
        for (label, own, name) in labels {
            pen.rect(own, 0.9, "#ffffff", NOW);
            pen.words(label, size, INK, true, &name);
        }
    }

    /// How an end of a wire is told on the drawing: that of something on the
    /// desk by the name of the leg.
    fn end_name(&self, end: Terminal) -> String {
        if !matches!(end, Terminal::Loose(_)) {
            return short(end);
        }
        let mut parts = self.assembly.project().parts.iter();
        let own = parts.find_map(|part| {
            let leg = part.legs.iter().position(|leg| *leg == end)?;
            let name = part.kind.legs().get(leg).copied().unwrap_or_default();
            Some(if name.is_empty() {
                (leg + 1).to_string()
            } else {
                name.replace('-', "−")
            })
        });
        own.unwrap_or_default()
    }
}

/// A place in the letters it is found by.
fn short(at: Terminal) -> String {
    match at {
        Terminal::Digital(n) => n.to_string(),
        Terminal::Ground | Terminal::GroundAlso(_) => "GND".to_owned(),
        Terminal::Rail { plus, .. } => if plus { "+" } else { "−" }.to_owned(),
        at => at.to_string(),
    }
}

/// The marks that every picture has the boards from, for a page with many of
/// them to have each only once.
pub(crate) fn boards() -> String {
    let mut pen = Pen::default();
    pen.put("<g id=\"uno\">");
    Table::board(&mut pen);
    pen.put("</g><g id=\"breadboard\">");
    Table::breadboard(&mut pen);
    pen.put("</g>");
    pen.text
}

impl Assembly {
    /// The table from straight above at the step of that number, from 0, as an
    /// SVG that needs nothing else: what was there before it is faint, and
    /// what goes in now is whole, with the name of each place it goes to. Past
    /// the last step, it is all of it.
    pub fn drawing(&self, at: usize) -> String {
        self.picture(at, &boards())
    }

    /// The same, with the boards from `boards`, or from elsewhere on the page
    /// that it is in when that is empty.
    pub(crate) fn picture(&self, at: usize, boards: &str) -> String {
        let table = Table::new(self);
        let now = self.steps().get(at).map(|step| step.what);
        let seen = table.seen(now);
        let mut pen = Pen::default();
        let [x, y] = seen.from.map(number);
        let [wide, high] = seen.size().map(number);
        let _ = write!(
            pen.text,
            "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"{x} {y} {wide} {high}\" \
             font-family=\"Inter, Helvetica, Arial, sans-serif\">"
        );
        if !boards.is_empty() {
            let _ = write!(pen.text, "<defs>{boards}</defs>");
        }
        let _ = write!(
            pen.text,
            "<rect x=\"{x}\" y=\"{y}\" width=\"{wide}\" height=\"{high}\" fill=\"#ffffff\"/>"
        );
        let before = self.steps().iter().take(at).map(|step| step.what);
        let before: Vec<What> = before.collect();
        // The boards are what all else is found by, and never faint.
        for what in before.iter().copied().chain(now) {
            match what {
                What::Board => pen.put("<use href=\"#uno\"/>"),
                What::Breadboard => pen.put("<use href=\"#breadboard\"/>"),
                _ => {}
            }
        }
        let is_near = matches!(now, Some(What::Part(_) | What::Wire(_)));
        if is_near {
            pen.put("<g opacity=\".42\">");
        }
        // Wires go over the parts.
        for what in &before {
            if let What::Part(n) = what {
                table.part(&mut pen, *n);
            }
        }
        for what in &before {
            if let What::Wire(n) = what {
                table.wire(&mut pen, *n, false);
            }
        }
        if is_near {
            pen.put("</g>");
        }
        match now {
            Some(What::Part(n)) => table.part(&mut pen, n),
            Some(What::Wire(n)) => table.wire(&mut pen, n, true),
            Some(What::Cable) | None => Table::cable(&mut pen),
            _ => {}
        }
        if let Some(what) = now {
            table.names(&mut pen, what, seen);
        }
        pen.put("</svg>");
        pen.text
    }
}

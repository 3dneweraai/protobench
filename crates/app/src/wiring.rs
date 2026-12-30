//! How each part is wired to an Arduino Uno, as a small drawing: the pins on
//! the left, the legs on the right, and between them the wires, with what has
//! to be in line with them or across them.
//!
//! What goes where is said once, in [`scheme`], and one routine draws them
//! all, so that they are read the same way.

use eframe::egui::{
    self, Align2, Color32, Pos2, Rect, Response, Sense, Shape, Stroke, StrokeKind, TextureId, Ui,
    Vec2, pos2, vec2,
};
use protobench_project::Kind;

use crate::{
    guide::Words,
    panels::portrait,
    text::tr,
    theme::{self, Tokens},
};

/// Between two wires.
const PITCH: f32 = 24.0;
/// The same where something goes across them.
const ACROSS: f32 = 46.0;
/// How wide the board and the part are drawn.
const BLOCK: f32 = 72.0;
/// Around the drawing.
const EDGE: f32 = 8.0;
/// What is over the first wire, in the board and in the part.
const HEAD: f32 = 52.0;
/// How far the coil of a motor needs over its wire, for the diode.
const OVER: f32 = 14.0;

/// Where a wire comes from on the Uno.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Pin {
    Five,
    Ground,
    Digital(u8),
    Pwm(u8),
    Analog(u8),
    Sda,
    Scl,
}

impl Pin {
    /// What is written beside it on the board.
    fn label(self) -> String {
        match self {
            Self::Five => "5V".to_owned(),
            Self::Ground => "GND".to_owned(),
            Self::Digital(n) => n.to_string(),
            Self::Pwm(n) => format!("~{n}"),
            Self::Analog(n) => format!("A{n}"),
            Self::Sda => "A4".to_owned(),
            Self::Scl => "A5".to_owned(),
        }
    }

    /// Which sort of pin it is, when that matters.
    fn sort(self) -> &'static str {
        match self {
            Self::Five | Self::Ground => "",
            Self::Digital(_) => "digital",
            Self::Pwm(_) => "PWM",
            Self::Analog(_) => tr("analog", "analógico"),
            Self::Sda => "SDA",
            Self::Scl => "SCL",
        }
    }

    fn ink(self, t: Tokens) -> Color32 {
        match self {
            Self::Five => t.danger,
            Self::Ground => t.ink_dim,
            _ => t.accent,
        }
    }
}

/// What a wire goes through, or what joins two of them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Bit {
    /// A resistor, and its value.
    Resistor(&'static str),
    /// A light, the current going to the left: to the board.
    Led,
    /// A motor with its diode around it, the band to the left.
    Load,
    /// A motor alone.
    Motor,
    /// A diode, the band up.
    Diode,
    /// Nothing: a wire.
    Wire,
}

impl Bit {
    /// The room it takes along the wire.
    fn long(self) -> f32 {
        match self {
            Self::Resistor(_) => 26.0,
            Self::Led | Self::Diode => 12.0,
            Self::Load | Self::Motor => 20.0,
            Self::Wire => 0.0,
        }
    }

    fn told(self) -> String {
        match self {
            Self::Resistor(value) => format!("{} {value}", tr("resistor of", "resistor de")),
            Self::Led => "LED".to_owned(),
            Self::Load => tr("motor with a diode across it", "motor com um diodo junto").to_owned(),
            Self::Motor => "motor".to_owned(),
            Self::Diode => tr("diode", "diodo").to_owned(),
            Self::Wire => tr("wire", "fio").to_owned(),
        }
    }
}

/// Which way a row goes from the board to the part.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    /// From a pin to a leg.
    Straight,
    /// From the collector of a transistor to a leg.
    Collector,
    /// From a pin to the base of that transistor.
    Base,
    /// From its emitter back to the board.
    Emitter,
}

/// One wire.
#[derive(Debug, Clone, Copy)]
struct Row {
    way: Way,
    pin: Option<Pin>,
    through: &'static [Bit],
    /// The legs it goes to. None when it only goes to what joins it to the
    /// row by it.
    legs: &'static [&'static str],
}

/// How a part is wired.
#[derive(Debug, Clone)]
struct Scheme {
    rows: Vec<Row>,
    /// What joins a row to the next one.
    across: Vec<(usize, Bit)>,
    note: Option<Words>,
}

fn row(pin: Pin, legs: &'static [&'static str]) -> Row {
    through(pin, &[], legs)
}

fn through(pin: Pin, through: &'static [Bit], legs: &'static [&'static str]) -> Row {
    Row {
        way: Way::Straight,
        pin: Some(pin),
        through,
        legs,
    }
}

/// The three rows of a transistor that lets pin 3 turn on what is between
/// 5 V and that leg.
fn driven(leg: &'static [&'static str]) -> [Row; 3] {
    let row = |way, pin, through, legs| Row {
        way,
        pin,
        through,
        legs,
    };
    [
        row(Way::Collector, None, &[], leg),
        row(
            Way::Base,
            Some(Pin::Digital(3)),
            &[Bit::Resistor("1 kΩ")],
            &[],
        ),
        row(Way::Emitter, Some(Pin::Ground), &[], &[]),
    ]
}

/// The two wires of power and the two of I²C.
fn bus() -> Vec<Row> {
    vec![
        row(Pin::Five, &["VCC"]),
        row(Pin::Ground, &["GND"]),
        row(Pin::Sda, &["SDA"]),
        row(Pin::Scl, &["SCL"]),
    ]
}

/// A resistor in line with each of the colors, or of the bars.
const EACH: &[Bit] = &[Bit::Resistor("220 Ω")];

/// How each part is wired, for the sketch that `guide` has of it.
fn scheme(kind: Kind) -> Scheme {
    use Pin::{Analog, Digital, Five, Ground, Pwm};
    let plain = |rows: Vec<Row>| Scheme {
        rows,
        across: Vec::new(),
        note: None,
    };
    match kind {
        Kind::Resistor { .. } => Scheme {
            note: Some([
                "In line with the LED: the current that goes through one goes through the other.",
                "Em série com o LED: a corrente que passa num passa no outro.",
            ]),
            ..plain(vec![
                row(Digital(8), &["1"]),
                through(Ground, &[Bit::Led], &["2"]),
            ])
        },
        Kind::Led { .. } => Scheme {
            note: Some(["The longer leg is the +.", "A perna mais comprida é o +."]),
            ..plain(vec![through(Digital(8), EACH, &["+"]), row(Ground, &["-"])])
        },
        Kind::Button | Kind::Switch { .. } => Scheme {
            note: Some([
                "With INPUT_PULLUP, the resistor it needs is inside the chip.",
                "Com INPUT_PULLUP, o resistor necessário já está dentro do chip.",
            ]),
            ..plain(vec![row(Digital(2), &["1"]), row(Ground, &["2"])])
        },
        Kind::Potentiometer { .. } => plain(vec![
            row(Five, &["2"]),
            row(Analog(0), &["OUT"]),
            row(Ground, &["1"]),
        ]),
        Kind::Capacitor { .. } => Scheme {
            rows: vec![
                through(Digital(8), &[Bit::Resistor("10 kΩ")], &["1"]),
                row(Analog(0), &[]),
                row(Ground, &["2"]),
            ],
            across: vec![(0, Bit::Wire)],
            note: Some([
                "To absorb noise, it goes from 5 V to GND, close to the chip, with no resistor.",
                "Pra absorver ruído, vai do 5 V ao GND, perto do chip, sem resistor.",
            ]),
        },
        Kind::Electrolytic { .. } => Scheme {
            rows: vec![
                through(Pwm(9), &[Bit::Resistor("10 kΩ")], &["+"]),
                row(Analog(1), &[]),
                row(Ground, &["-"]),
            ],
            across: vec![(0, Bit::Wire)],
            note: Some([
                "The stripe marks the −. To steady a supply, + goes to 5 V and − to GND.",
                "A faixa marca o −. Pra firmar a alimentação, o + vai no 5 V e o − no GND.",
            ]),
        },
        Kind::Diode => {
            let [collector, base, emitter] = driven(&["+"]);
            Scheme {
                rows: vec![row(Five, &["-"]), collector, base, emitter],
                across: vec![(0, Bit::Motor)],
                note: Some([
                    "Across the motor, with the band on the side of the 5 V.",
                    "Junto do motor, com a faixa do lado do 5 V.",
                ]),
            }
        }
        Kind::Transistor => Scheme {
            note: Some([
                "What it controls goes between 5 V and C. Here, a motor with its diode.",
                "O que ele controla vai entre o 5 V e o C. Aqui, um motor com o diodo dele.",
            ]),
            ..plain(vec![
                through(Five, &[Bit::Load], &["C"]),
                through(Digital(3), &[Bit::Resistor("1 kΩ")], &["B"]),
                row(Ground, &["E"]),
            ])
        },
        Kind::Motor => {
            let [collector, base, emitter] = driven(&["2"]);
            Scheme {
                rows: vec![row(Five, &["1"]), collector, base, emitter],
                across: vec![(0, Bit::Diode)],
                note: Some([
                    "The pin controls the transistor (NPN), and the transistor feeds the motor.",
                    "O pino controla o transistor (NPN), e o transistor alimenta o motor.",
                ]),
            }
        }
        Kind::Relay => {
            let [collector, base, emitter] = driven(&["S2"]);
            Scheme {
                rows: vec![
                    row(Five, &["S1"]),
                    collector,
                    base,
                    emitter,
                    row(Five, &["COM"]),
                    through(Ground, &[Bit::Resistor("220 Ω"), Bit::Led], &["NO"]),
                ],
                across: vec![(0, Bit::Diode)],
                note: Some([
                    "S1 and S2 are the coil. COM and NO are the circuit it turns on: here, an LED.",
                    "S1 e S2 são a bobina. COM e NO são o circuito que ela liga: aqui, um LED.",
                ]),
            }
        }
        Kind::LightSensor { .. } | Kind::TemperatureSensor { .. } => Scheme {
            rows: vec![row(Five, &["1"]), row(Analog(0), &["2"]), row(Ground, &[])],
            across: vec![(1, Bit::Resistor("10 kΩ"))],
            note: None,
        },
        Kind::DistanceSensor { .. } => plain(vec![
            row(Five, &["VCC"]),
            row(Digital(2), &["TRIG"]),
            row(Digital(3), &["ECHO"]),
            row(Ground, &["GND"]),
        ]),
        Kind::MotionSensor { .. } => plain(vec![
            row(Five, &["VCC"]),
            row(Digital(2), &["OUT"]),
            row(Ground, &["GND"]),
        ]),
        Kind::Dht11 { .. } | Kind::Dht22 { .. } => Scheme {
            rows: vec![
                row(Five, &["VCC"]),
                row(Digital(2), &["DATA"]),
                row(Ground, &["GND"]),
            ],
            across: vec![(0, Bit::Resistor("10 kΩ"))],
            note: Some([
                "The resistor keeps DATA high while nobody talks: a pull-up.",
                "O resistor segura o DATA em 5 V enquanto ninguém fala: é um pull-up.",
            ]),
        },
        Kind::RgbLed => plain(vec![
            through(Pwm(9), EACH, &["R"]),
            through(Pwm(10), EACH, &["G"]),
            through(Pwm(11), EACH, &["B"]),
            row(Ground, &["-"]),
        ]),
        Kind::SevenSegment => plain(vec![
            through(Digital(2), EACH, &["A"]),
            through(Digital(3), EACH, &["B"]),
            through(Digital(4), EACH, &["C"]),
            through(Digital(5), EACH, &["D"]),
            through(Digital(6), EACH, &["E"]),
            through(Digital(7), EACH, &["F"]),
            through(Digital(8), EACH, &["G"]),
            row(Ground, &["-"]),
        ]),
        Kind::Lcd | Kind::Oled => Scheme {
            note: Some([
                "No resistors: the module has its own on SDA and SCL.",
                "Sem resistores: o módulo já tem os dele no SDA e no SCL.",
            ]),
            ..plain(bus())
        },
        Kind::Ws2812 => plain(vec![
            row(Five, &["VCC"]),
            through(Digital(6), &[Bit::Resistor("470 Ω")], &["DIN"]),
            row(Ground, &["GND"]),
        ]),
        Kind::Buzzer => plain(vec![row(Digital(4), &["+"]), row(Ground, &["-"])]),
        Kind::PassiveBuzzer => plain(vec![
            through(Digital(9), &[Bit::Resistor("100 Ω")], &["+"]),
            row(Ground, &["-"]),
        ]),
        Kind::Servo => plain(vec![
            row(Five, &["VCC"]),
            row(Digital(9), &["SIG"]),
            row(Ground, &["GND"]),
        ]),
        Kind::Encoder { .. } => Scheme {
            note: Some([
                "SW is the push button: set its pin as INPUT_PULLUP.",
                "O SW é o botão de apertar: configure o pino dele como INPUT_PULLUP.",
            ]),
            ..plain(vec![
                row(Five, &["+"]),
                row(Digital(2), &["CLK"]),
                row(Digital(3), &["DT"]),
                row(Digital(4), &["SW"]),
                row(Ground, &["GND"]),
            ])
        },
        Kind::Keypad => Scheme {
            note: Some([
                "R are the rows and C the columns. No resistors: the pins have theirs.",
                "R são as linhas e C as colunas. Sem resistores: os pinos têm os deles.",
            ]),
            ..plain(vec![
                row(Digital(9), &["R1"]),
                row(Digital(8), &["R2"]),
                row(Digital(7), &["R3"]),
                row(Digital(6), &["R4"]),
                row(Digital(5), &["C1"]),
                row(Digital(4), &["C2"]),
                row(Digital(3), &["C3"]),
                row(Digital(2), &["C4"]),
            ])
        },
        Kind::ShiftRegister => Scheme {
            note: Some([
                "The last wire is eight: each output has an LED and a resistor of its own.",
                "O último fio são oito: cada saída tem o seu LED e o seu resistor.",
            ]),
            ..plain(vec![
                row(Digital(11), &["DS"]),
                row(Digital(13), &["SHCP"]),
                row(Digital(10), &["STCP"]),
                row(Five, &["VCC", "MR"]),
                row(Ground, &["GND", "OE"]),
                through(
                    Ground,
                    &[Bit::Resistor("470 Ω"), Bit::Led],
                    &["Q0", "Q1", "Q2", "Q3", "Q4", "Q5", "Q6", "Q7"],
                ),
            ])
        },
    }
}

/// A leg as it is written: a hyphen is a minus there.
fn leg(name: &str) -> &str {
    if name == "-" { "−" } else { name }
}

/// The legs one wire goes to, in the room there is for them.
fn legs(names: &[&str]) -> String {
    match names {
        [] => String::new(),
        [one] => leg(one).to_owned(),
        [one, other] => format!("{} {}", leg(one), leg(other)),
        [first, .., last] => format!("{}–{}", leg(first), leg(last)),
    }
}

/// The legs that nothing goes to.
pub(crate) fn free(kind: Kind) -> Vec<&'static str> {
    let rows = scheme(kind).rows;
    let used = |name: &str| rows.iter().any(|row| row.legs.contains(&name));
    let mut free = Vec::new();
    for &name in kind.legs() {
        if !name.is_empty() && !used(name) && !free.contains(&name) {
            free.push(name);
        }
    }
    free
}

/// What there is to say of the drawing.
pub(crate) fn note(kind: Kind) -> Option<Words> {
    scheme(kind).note
}

/// The whole drawing in words, for who does not see it.
pub(crate) fn told(kind: Kind) -> String {
    let scheme = scheme(kind);
    let mut told = Vec::new();
    for (n, row) in scheme.rows.iter().enumerate() {
        let from = match (row.way, row.pin) {
            (Way::Collector, _) => {
                tr("collector of a transistor", "coletor de um transistor").to_owned()
            }
            (_, Some(pin)) => pin.label(),
            (_, None) => continue,
        };
        let mut line = vec![from];
        line.extend(row.through.iter().copied().map(Bit::told));
        match row.way {
            Way::Base => line.push(tr("base of the transistor", "base do transistor").to_owned()),
            Way::Emitter => {
                line.push(tr("emitter of the transistor", "emissor do transistor").to_owned());
            }
            Way::Straight | Way::Collector if !row.legs.is_empty() => line.push(legs(row.legs)),
            Way::Straight | Way::Collector => {}
        }
        let mut line = line.join(" → ");
        for (_, bit) in scheme.across.iter().filter(|(at, _)| *at == n) {
            let across = tr("and to the next one", "e ao próximo");
            line = format!("{line}, {across}: {}", bit.told());
        }
        told.push(line);
    }
    format!("{} {}", tr("Wiring:", "Ligação:"), told.join("; "))
}

/// A resistor along a wire, or across two of them.
fn draw_resistor(painter: &egui::Painter, middle: Pos2, along: Vec2, stroke: Stroke) {
    let side = along.rot90();
    let mut points = vec![middle - along * 13.0];
    let steps = [-10.0, -6.0, -2.0, 2.0, 6.0, 10.0];
    for (n, at) in steps.into_iter().enumerate() {
        let out = if n % 2 == 0 { 4.5 } else { -4.5 };
        points.push(middle + along * at + side * out);
    }
    points.push(middle + along * 13.0);
    painter.add(Shape::line(points, stroke));
}

/// A diode, the current going `along`.
fn draw_diode(painter: &egui::Painter, middle: Pos2, along: Vec2, stroke: Stroke) {
    let side = along.rot90() * 5.5;
    let (back, front) = (middle - along * 6.0, middle + along * 6.0);
    let points = vec![back + side, back - side, front];
    painter.add(Shape::convex_polygon(points, stroke.color, Stroke::NONE));
    painter.line_segment([front + side, front - side], stroke);
}

/// The same with two rays that leave it: a light.
fn draw_led(painter: &egui::Painter, t: Tokens, middle: Pos2, along: Vec2) {
    let stroke = Stroke::new(1.5, t.warn);
    draw_diode(painter, middle, along, stroke);
    for by in [-1.0, 4.0] {
        let from = middle + vec2(by, -7.0);
        painter.line_segment([from, from + vec2(3.0, -4.0)], Stroke::new(1.2, t.warn));
    }
}

fn draw_motor(painter: &egui::Painter, t: Tokens, middle: Pos2) {
    let stroke = Stroke::new(1.5, t.ink);
    painter.circle(middle, 10.0, t.surface, stroke);
    let center = Align2::CENTER_CENTER;
    painter.text(middle, center, "M", theme::bold(10.5), t.ink);
}

/// What is written by a resistor.
fn value(painter: &egui::Painter, t: Tokens, at: Pos2, align: Align2, text: &str) {
    painter.text(at, align, text, theme::medium(9.5), t.ink);
}

/// Something in line with a wire.
fn draw_in_line(painter: &egui::Painter, t: Tokens, middle: Pos2, bit: Bit, wire: Stroke) {
    let right = vec2(1.0, 0.0);
    match bit {
        Bit::Resistor(ohms) => {
            draw_resistor(painter, middle, right, Stroke::new(1.5, t.ink));
            let at = middle - vec2(0.0, 6.0);
            value(painter, t, at, Align2::CENTER_BOTTOM, ohms);
        }
        Bit::Led => draw_led(painter, t, middle, -right),
        Bit::Diode => draw_diode(painter, middle, right, Stroke::new(1.5, t.ink)),
        Bit::Motor => draw_motor(painter, t, middle),
        Bit::Load => {
            let over = middle - vec2(0.0, OVER + 4.0);
            let points = [
                middle + vec2(-16.0, 0.0),
                over + vec2(-16.0, 0.0),
                over + vec2(16.0, 0.0),
                middle + vec2(16.0, 0.0),
            ];
            painter.add(Shape::line(points.to_vec(), wire));
            draw_diode(painter, over, -right, Stroke::new(1.5, t.ink));
            draw_motor(painter, t, middle);
        }
        Bit::Wire => {}
    }
}

/// Something that joins a wire to the one under it.
fn draw_across(painter: &egui::Painter, t: Tokens, (top, bottom): (Pos2, Pos2), bit: Bit) {
    let middle = top + (bottom - top) / 2.0;
    let down = vec2(0.0, 1.0);
    let half = down * bit.long() / 2.0;
    let wire = Stroke::new(1.5, t.ink_dim);
    painter.line_segment([top, middle - half], wire);
    painter.line_segment([middle + half, bottom], wire);
    match bit {
        Bit::Resistor(ohms) => {
            draw_resistor(painter, middle, down, Stroke::new(1.5, t.ink));
            let at = middle + vec2(8.0, 0.0);
            value(painter, t, at, Align2::LEFT_CENTER, ohms);
        }
        Bit::Motor | Bit::Load => draw_motor(painter, t, middle),
        Bit::Diode => draw_diode(painter, middle, -down, Stroke::new(1.5, t.ink)),
        Bit::Led => draw_led(painter, t, middle, down),
        Bit::Wire => {}
    }
}

/// The transistor that three rows go to: up to the first of them, at the
/// second, and down to the third. Answers where its legs go up and down.
fn draw_transistor(painter: &egui::Painter, t: Tokens, middle: Pos2) -> f32 {
    let stroke = Stroke::new(1.5, t.ink);
    painter.circle(middle, 11.0, t.surface, stroke);
    let bar = middle.x - 4.0;
    let legs = middle.x + 4.0;
    let y = middle.y;
    painter.line_segment([pos2(bar, y - 6.0), pos2(bar, y + 6.0)], stroke);
    painter.line_segment([pos2(middle.x - 11.0, y), pos2(bar, y)], stroke);
    painter.line_segment([pos2(bar, y - 2.0), pos2(legs, y - 10.0)], stroke);
    let (from, to) = (pos2(bar, y + 2.0), pos2(legs, y + 10.0));
    painter.line_segment([from, to], stroke);
    // The arrow of the emitter, which points where the current goes.
    let along = (to - from).normalized();
    let side = along.rot90() * 2.6;
    let back = to - along * 5.5;
    let arrow = vec![to, back + side, back - side];
    painter.add(Shape::convex_polygon(arrow, t.ink, Stroke::NONE));
    legs
}

/// How far down each wire is, and how tall it all is.
fn heights(scheme: &Scheme) -> (Vec<f32>, f32) {
    let mut at = HEAD;
    let mut all = Vec::new();
    for (n, row) in scheme.rows.iter().enumerate() {
        if row.through.contains(&Bit::Load) {
            at += OVER;
        }
        all.push(at);
        let joined = |(from, bit): &(usize, Bit)| *from == n && *bit != Bit::Wire;
        at += if scheme.across.iter().any(joined) {
            ACROSS
        } else {
            PITCH
        };
    }
    (all, at - PITCH + 20.0)
}

/// The pin a wire leaves from, and the leg it goes to.
fn draw_ends(painter: &egui::Painter, t: Tokens, (from, to): (Pos2, Pos2), row: &Row) {
    let ink = row.pin.map_or(t.ink_dim, |pin| pin.ink(t));
    let font = egui::FontId::monospace(11.0);
    if let Some(pin) = row.pin {
        let at = from - vec2(9.0, 0.0);
        let label = painter.text(at, Align2::RIGHT_CENTER, pin.label(), font.clone(), t.ink);
        let at = pos2(label.left() - 4.0, from.y);
        let small = theme::regular(8.5);
        painter.text(at, Align2::RIGHT_CENTER, pin.sort(), small, t.ink_faint);
        painter.circle_filled(from, 3.0, ink);
    }
    if !row.legs.is_empty() {
        let at = to + vec2(9.0, 0.0);
        painter.text(at, Align2::LEFT_CENTER, legs(row.legs), font, t.ink);
        painter.circle_filled(to, 3.0, ink);
    }
}

/// The board and the part, each a block with what it is at the top.
fn draw_blocks(painter: &egui::Painter, t: Tokens, [board, part]: [Rect; 2], picture: TextureId) {
    let edge = Stroke::new(1.0, t.rule_strong);
    for block in [board, part] {
        painter.rect_filled(block, 8.0, t.surface);
        painter.rect_stroke(block, 8.0, edge, StrokeKind::Inside);
    }
    let center = Align2::CENTER_CENTER;
    let head = board.center_top() + vec2(0.0, 17.0);
    painter.text(head, center, "Arduino Uno", theme::bold(9.5), t.ink_dim);
    let head = Rect::from_center_size(part.center_top() + vec2(0.0, 18.0), Vec2::splat(30.0));
    portrait(painter, picture, head, Color32::WHITE);
}

/// Draws how a part is wired, as wide as there is room for.
pub(crate) fn draw(ui: &mut Ui, kind: Kind, picture: TextureId) -> Response {
    let t = theme::of(ui);
    let scheme = scheme(kind);
    let (rows, tall) = heights(&scheme);
    let size = vec2(ui.available_width().min(420.0), tall);
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    let painter = ui.painter().with_clip_rect(ui.clip_rect().intersect(rect));
    painter.rect_filled(rect, 12.0, t.inset);

    let inside = rect.shrink(EDGE);
    let block = vec2(BLOCK, inside.height());
    let board = Rect::from_min_size(inside.min, block);
    let part = Rect::from_min_size(pos2(inside.right() - BLOCK, inside.top()), block);
    draw_blocks(&painter, t, [board, part], picture);

    let (left, right) = (board.right(), part.left());
    let wide = right - left;
    // Where what goes across is: a resistor has its value beside it.
    let across = |bit: Bit| match bit {
        Bit::Resistor(_) => left + wide * 0.56,
        Bit::Wire => left + wide * 0.8,
        _ => right - 18.0,
    };
    let line = |n: usize| rect.top() + rows[n];
    let base = scheme.rows.iter().position(|row| row.way == Way::Base);
    let legs_of = base.map(|n| {
        let middle = pos2(left + wide * 0.56, line(n));
        draw_transistor(&painter, t, middle)
    });

    for (n, row) in scheme.rows.iter().enumerate() {
        let y = line(n);
        let ink = row.pin.map_or(t.ink_dim, |pin| pin.ink(t));
        let wire = Stroke::new(1.8, ink);
        let joins = |(at, _): &&(usize, Bit)| *at == n || at + 1 == n;
        let joined = scheme.across.iter().find(joins).map(|(_, bit)| *bit);
        let turn = legs_of.unwrap_or(right);
        let (from, to) = match row.way {
            Way::Straight if row.legs.is_empty() => (left, joined.map_or(right, across)),
            Way::Straight => (left, right),
            Way::Collector => (turn, right),
            Way::Base => (left, turn - 15.0),
            Way::Emitter => (left, turn),
        };
        // The wire, but where something is in line with it.
        let end = if joined == Some(Bit::Wire) && !row.through.is_empty() {
            across(Bit::Wire)
        } else {
            to
        };
        let mut x = from;
        let mut place = 0.0;
        for bit in row.through {
            place += 1.0;
            let many = f32::from(u8::try_from(row.through.len()).unwrap_or(u8::MAX));
            let middle = pos2(from + (end - from) * place / (many + 1.0), y);
            painter.hline(x..=middle.x - bit.long() / 2.0, y, wire);
            draw_in_line(&painter, t, middle, *bit, wire);
            x = middle.x + bit.long() / 2.0;
        }
        painter.hline(x..=to, y, wire);
        match (row.way, base) {
            (Way::Collector, Some(base)) => {
                painter.vline(turn, y..=line(base) - 10.0, wire);
            }
            (Way::Emitter, Some(base)) => {
                painter.vline(turn, line(base) + 10.0..=y, wire);
            }
            _ => {}
        }
        draw_ends(&painter, t, (pos2(left, y), pos2(right, y)), row);
    }
    for (n, bit) in &scheme.across {
        let x = across(*bit);
        let ends = (pos2(x, line(*n)), pos2(x, line(n + 1)));
        draw_across(&painter, t, ends, *bit);
        painter.circle_filled(ends.0, 2.6, t.ink_dim);
        painter.circle_filled(ends.1, 2.6, t.ink_dim);
    }
    response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, true, told(kind)));
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{guide, library};

    #[test]
    fn every_wire_goes_to_a_leg_the_part_has() {
        for kind in library::kinds() {
            let has = kind.legs();
            let scheme = scheme(kind);
            assert!(scheme.rows.len() > 1, "{kind:?}");
            for name in scheme.rows.iter().flat_map(|row| row.legs) {
                // One with no name goes by its place.
                let place = name.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
                let unnamed = place.and_then(|n| has.get(n)) == Some(&"");
                assert!(has.contains(name) || unnamed, "{kind:?} has no {name}");
            }
            for (at, _) in &scheme.across {
                assert!(at + 1 < scheme.rows.len(), "{kind:?}");
            }
        }
    }

    #[test]
    fn the_only_legs_left_free_are_the_ones_that_may_be() {
        for kind in library::kinds() {
            let expected: &[&str] = match kind {
                Kind::Dht11 { .. } | Kind::Dht22 { .. } | Kind::Relay => &["NC"],
                Kind::SevenSegment => &["DP"],
                Kind::ShiftRegister => &["Q7S"],
                _ => &[],
            };
            assert_eq!(free(kind), expected, "{kind:?}");
        }
    }

    #[test]
    fn no_pin_has_two_wires_and_only_some_have_pwm() {
        for kind in library::kinds() {
            let mut seen = Vec::new();
            for pin in scheme(kind).rows.iter().filter_map(|row| row.pin) {
                if let Pin::Pwm(n) = pin {
                    assert!([3, 5, 6, 9, 10, 11].contains(&n), "{kind:?}");
                }
                if !matches!(pin, Pin::Five | Pin::Ground) {
                    assert!(!seen.contains(&pin), "{kind:?}: {pin:?}");
                    seen.push(pin);
                }
            }
        }
    }

    #[test]
    fn a_sketch_reads_the_analog_pin_that_the_drawing_shows() {
        for kind in library::kinds() {
            let code = guide::practice(kind).code;
            for pin in scheme(kind).rows.iter().filter_map(|row| row.pin) {
                if let Pin::Analog(_) = pin {
                    assert!(code.contains(&pin.label()), "{kind:?}");
                }
            }
            assert!(told(kind).contains(" → "), "{kind:?}");
        }
    }
}

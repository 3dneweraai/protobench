//! What is printed: the board's white ink and copper, the breadboard's holes
//! and letters. One picture, painted here once.

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use glam::{Vec2, Vec3};
use protobench_project::{COLUMNS, Terminal};

use crate::place::{BOARD, BREADBOARD_SIZE, PITCH, column, rail, row, terminal};

/// Its side, in pixels.
pub(crate) const SIZE: u16 = 2048;
/// Pixels in a millimeter.
const SCALE: f32 = 18.0;

type Rgb = [u8; 3];
const BOARD_INK: Rgb = [0xe9, 0xee, 0xee];
const MASK: Rgb = [0x10, 0x3f, 0x4b];
const MASK_LIGHT: Rgb = [0x16, 0x4d, 0x5b];
const GOLD: Rgb = [0xd2, 0xa8, 0x55];
const DARK: Rgb = [0x14, 0x15, 0x17];
const PLASTIC: Rgb = [0xec, 0xe9, 0xe2];
const LETTER: Rgb = [0x8a, 0x87, 0x7f];
const RED: Rgb = [0xc9, 0x4a, 0x3f];
const BLUE: Rgb = [0x3f, 0x68, 0xb8];

/// A sheet of the picture, measured in millimeters from its top left corner.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sheet {
    top: f32,
}

pub(crate) const BOARD_SHEET: Sheet = Sheet { top: 0.0 };
pub(crate) const BREADBOARD_SHEET: Sheet = Sheet { top: 55.0 };

impl Sheet {
    pub(crate) fn uv(self, at: Vec2) -> [f32; 2] {
        let pixel = (at + Vec2::new(0.0, self.top)) * SCALE;
        (pixel / f32::from(SIZE)).into()
    }
}

struct Canvas {
    pixels: Vec<u8>,
    sheet: Sheet,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
impl Canvas {
    fn blend(&mut self, x: i32, y: i32, color: Rgb, cover: f32) {
        let side = i32::from(SIZE);
        if !(0..side).contains(&x) || !(0..side).contains(&y) || cover <= 0.0 {
            return;
        }
        let at = (y * side + x) as usize * 4;
        for (old, new) in self.pixels[at..at + 3].iter_mut().zip(color) {
            let mixed = f32::from(*old) + (f32::from(new) - f32::from(*old)) * cover.min(1.0);
            *old = mixed.round() as u8;
        }
    }

    /// Paints where `inside`, a signed distance in millimeters, is negative.
    fn shape(&mut self, center: Vec2, reach: f32, color: Rgb, inside: impl Fn(Vec2) -> f32) {
        let middle = (center + Vec2::new(0.0, self.sheet.top)) * SCALE;
        let reach = (reach * SCALE).ceil() + 1.0;
        let (low, high) = (middle - reach, middle + reach);
        for y in low.y as i32..=high.y as i32 {
            for x in low.x as i32..=high.x as i32 {
                #[allow(clippy::cast_precision_loss)]
                let pixel = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let distance = inside((pixel - middle) / SCALE) * SCALE;
                self.blend(x, y, color, 0.5 - distance);
            }
        }
    }

    fn disc(&mut self, center: Vec2, radius: f32, color: Rgb) {
        self.shape(center, radius, color, |p| p.length() - radius);
    }

    /// A rectangle with round corners.
    fn plate(&mut self, center: Vec2, half: Vec2, round: f32, color: Rgb) {
        self.shape(center, half.max_element(), color, |p| {
            let outside = p.abs() - half + round;
            outside.max(Vec2::ZERO).length() + outside.max_element().min(0.0) - round
        });
    }

    fn line(&mut self, from: Vec2, to: Vec2, width: f32, color: Rgb) {
        let (middle, half) = ((from + to) / 2.0, (to - from) / 2.0);
        self.shape(middle, half.length() + width, color, |p| {
            let along = (p.dot(half) / half.length_squared()).clamp(-1.0, 1.0);
            (p - half * along).length() - width / 2.0
        });
    }

    /// The outline of a rectangle.
    fn frame(&mut self, center: Vec2, half: Vec2, width: f32, color: Rgb) {
        self.shape(center, half.max_element() + width, color, |p| {
            (p.abs() - half).max_element().abs() - width / 2.0
        });
    }

    /// Text centered on a point, `height` millimeters tall, turned a quarter
    /// to the left when `up`.
    fn text(&mut self, text: &str, center: Vec2, height: f32, up: bool, color: Rgb) {
        let Ok(font) = FontRef::try_from_slice(epaint_default_fonts::HACK_REGULAR) else {
            return;
        };
        let scale = PxScale::from(height * SCALE * 1.35);
        let font = font.into_scaled(scale);
        let width: f32 = text.chars().map(|c| font.h_advance(font.glyph_id(c))).sum();
        let middle = (center + Vec2::new(0.0, self.sheet.top)) * SCALE;
        let mut pen = -width / 2.0;
        for letter in text.chars() {
            let id = font.glyph_id(letter);
            let glyph = id.with_scale_and_position(scale, ab_glyph::point(0.0, 0.0));
            let start = pen;
            pen += font.h_advance(id);
            let Some(outline) = font.font.outline_glyph(glyph) else {
                continue;
            };
            let bounds = outline.px_bounds();
            // Digits and capitals are about 0.73 of the scale tall.
            let base = height * SCALE * 0.5;
            outline.draw(|x, y, cover| {
                #[allow(clippy::cast_precision_loss)]
                let flat = Vec2::new(
                    start + bounds.min.x + x as f32,
                    base + bounds.min.y + y as f32,
                );
                let turned = if up { Vec2::new(flat.y, -flat.x) } else { flat };
                let at = (middle + turned).floor();
                self.blend(at.x as i32, at.y as i32, color, cover);
            });
        }
    }
}

/// Paints it: RGBA, from the top left.
pub(crate) fn paint() -> Vec<u8> {
    let side = usize::from(SIZE);
    let mut canvas = Canvas {
        pixels: vec![0xff; side * side * 4],
        sheet: BOARD_SHEET,
    };
    board(&mut canvas);
    canvas.sheet = BREADBOARD_SHEET;
    breadboard(&mut canvas);
    canvas.pixels
}

fn flat(at: Vec3) -> Vec2 {
    Vec2::new(at.x, at.z)
}

/// A point of the board from its drawing, in mils from the bottom left.
fn mils(x: f32, y: f32) -> Vec2 {
    flat(crate::place::board(x, y))
}

fn board(c: &mut Canvas) {
    let size = Vec2::from(BOARD);
    c.plate(size / 2.0, size / 2.0 + 0.5, 0.0, MASK);

    // Copper under the mask: runs from the chip to the headers.
    let track = |c: &mut Canvas, from: Vec2, to: Vec2| {
        let bend = Vec2::new(
            to.x,
            from.y + (to.y - from.y).signum() * (to.x - from.x).abs(),
        );
        let straight = (to.y - from.y).abs() > (to.x - from.x).abs();
        let bend = if straight { bend } else { to };
        c.line(from, bend, 0.35, MASK_LIGHT);
        c.line(bend, to, 0.35, MASK_LIGHT);
    };
    for n in 0..14_u8 {
        let x = 1_180.0 + f32::from(n) * 100.0;
        let pin = Terminal::Digital(13 - n);
        track(c, mils(x, 880.0), flat(terminal(pin)));
    }
    for n in 0..6_u8 {
        let x = 1_980.0 + f32::from(n) * 100.0;
        track(c, mils(x, 580.0), flat(terminal(Terminal::Analog(n))));
    }

    // Holes for screws, with their rings.
    for (x, y) in [
        (550.0, 100.0),
        (600.0, 2_000.0),
        (2_600.0, 1_400.0),
        (2_600.0, 300.0),
    ] {
        c.disc(mils(x, y), 2.6, MASK_LIGHT);
        c.disc(mils(x, y), 1.6, DARK);
    }
    // Vias, here and there.
    for (x, y) in [
        (900.0, 1_050.0),
        (1_010.0, 760.0),
        (1_320.0, 1_260.0),
        (1_720.0, 1_190.0),
        (2_210.0, 1_240.0),
        (2_380.0, 1_020.0),
        (880.0, 1_480.0),
    ] {
        c.disc(mils(x, y), 0.45, GOLD);
        c.disc(mils(x, y), 0.2, DARK);
    }

    // The names of the pins, inside the headers.
    let digital = |n: u8| flat(terminal(Terminal::Digital(n)));
    for n in 0..14 {
        let below = Vec2::new(0.0, 3.2);
        c.text(&n.to_string(), digital(n) + below, 1.25, true, BOARD_INK);
    }
    for (x, name) in [
        (1_040.0, "GND"),
        (940.0, "AREF"),
        (840.0, "SDA"),
        (740.0, "SCL"),
    ] {
        c.text(
            name,
            mils(x, 2_000.0) + Vec2::new(0.0, 3.6),
            1.1,
            true,
            BOARD_INK,
        );
    }
    c.text("DIGITAL", mils(1_900.0, 1_745.0), 1.5, false, BOARD_INK);
    for n in 0..6 {
        let at = flat(terminal(Terminal::Analog(n)));
        c.text(
            &format!("A{n}"),
            at - Vec2::new(0.0, 3.2),
            1.25,
            true,
            BOARD_INK,
        );
    }
    for (x, name) in [
        (1_200.0, "IOREF"),
        (1_300.0, "RST"),
        (1_400.0, "3V3"),
        (1_500.0, "5V"),
        (1_600.0, "GND"),
        (1_700.0, "GND"),
        (1_800.0, "VIN"),
    ] {
        c.text(
            name,
            mils(x, 100.0) - Vec2::new(0.0, 3.8),
            1.1,
            true,
            BOARD_INK,
        );
    }
    c.text("POWER", mils(1_450.0, 345.0), 1.2, false, BOARD_INK);
    c.text("ANALOG IN", mils(2_250.0, 320.0), 1.2, false, BOARD_INK);

    // Its own name, and that it is open.
    c.text("PROTOBENCH", mils(1_830.0, 1_420.0), 2.9, false, BOARD_INK);
    c.text(
        "R3 PINOUT  OPEN HARDWARE",
        mils(1_760.0, 1_275.0),
        1.0,
        false,
        BOARD_INK,
    );

    // Around the parts.
    c.frame(mils(1_830.0, 730.0), Vec2::new(18.6, 5.0), 0.2, BOARD_INK);
    c.text("L", mils(1_010.0, 1_660.0), 1.3, false, BOARD_INK);
    c.text("ON", mils(2_560.0, 1_640.0), 1.2, false, BOARD_INK);
    c.text("RESET", mils(410.0, 1_790.0), 1.0, false, BOARD_INK);
}

fn breadboard(c: &mut Canvas) {
    let size = Vec2::from(BREADBOARD_SIZE);
    c.plate(size / 2.0, size / 2.0 + 0.5, 0.0, PLASTIC);

    let hole = |c: &mut Canvas, at: Vec2| {
        c.plate(at, Vec2::splat(0.82), 0.25, [0xc9, 0xc5, 0xbb]);
        c.plate(at + 0.06, Vec2::splat(0.62), 0.12, [0x2b, 0x2a, 0x28]);
    };
    let edges = [column(1), column(COLUMNS)];
    for n in 1..=COLUMNS {
        let x = column(n);
        for r in 0..10 {
            hole(c, Vec2::new(x, row(r)));
        }
        for (top, plus) in [(true, true), (true, false), (false, true), (false, false)] {
            hole(c, Vec2::new(x, rail(top, plus)));
        }
        if n == 1 || n % 5 == 0 {
            for y in [row(9) - 2.1, row(0) + 2.1] {
                c.text(&n.to_string(), Vec2::new(x, y), 1.25, true, LETTER);
            }
        }
    }
    for r in 0..10_u8 {
        let letter = char::from(b'a' + r).to_string();
        for (x, way) in [(edges[0], -1.0), (edges[1], 1.0)] {
            c.text(&letter, Vec2::new(x + way * 2.6, row(r)), 1.4, true, LETTER);
        }
    }
    // A line along the outside of each rail, and its sign.
    for (top, plus, color, sign) in [
        (true, true, RED, "+"),
        (true, false, BLUE, "−"),
        (false, true, RED, "+"),
        (false, false, BLUE, "−"),
    ] {
        let y = rail(top, plus);
        let outward = if plus == top { -1.0 } else { 1.0 };
        let line = y + outward * PITCH * 0.62;
        c.line(
            Vec2::new(edges[0], line),
            Vec2::new(edges[1], line),
            0.3,
            color,
        );
        for (x, way) in [(edges[0], -1.0), (edges[1], 1.0)] {
            c.text(sign, Vec2::new(x + way * 2.7, y), 2.0, false, color);
        }
    }
    // The gap down the middle.
    let shade = [0xd2, 0xce, 0xc4];
    c.plate(size / 2.0, Vec2::new(size.x / 2.0 - 1.5, 1.3), 0.4, shade);
}

/// The picture and its smaller versions, each half the size of the last.
pub(crate) fn halves(full: Vec<u8>) -> Vec<Vec<u8>> {
    let mut levels = vec![full];
    let mut side = usize::from(SIZE);
    while side > 1 {
        let old = &levels[levels.len() - 1];
        let half = side / 2;
        let mut new = Vec::with_capacity(half * half * 4);
        for y in 0..half {
            for x in 0..half {
                for channel in 0..4 {
                    let at = |dx: usize, dy: usize| {
                        u32::from(old[((y * 2 + dy) * side + x * 2 + dx) * 4 + channel])
                    };
                    let sum = at(0, 0) + at(1, 0) + at(0, 1) + at(1, 1);
                    new.push(u8::try_from((sum + 2) / 4).unwrap_or(u8::MAX));
                }
            }
        }
        levels.push(new);
        side = half;
    }
    levels
}

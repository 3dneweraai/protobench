//! What is printed: the board's white ink and copper, the breadboard's holes
//! and letters. One picture, painted here once.

use std::{collections::BTreeMap, sync::LazyLock};

use ab_glyph::{Font, FontRef, PxScale, ScaleFont};
use glam::{Vec2, Vec3};
use protobench_library::{
    Board, OnDesk,
    drawing::{Drawing, Label, Mark, Rgb},
    our_boards, ours,
};
use protobench_project::{COLUMNS, Terminal};

use crate::place::{BOARD, BREADBOARD_SIZE, PITCH, column, rail, row, terminal};

/// Its side, in pixels.
pub(crate) const SIZE: u16 = 2048;
/// Pixels in a millimeter.
pub(crate) const SCALE: f32 = 18.0;

const BOARD_INK: Rgb = [0xe9, 0xee, 0xee];
const MASK: Rgb = [0x10, 0x3f, 0x4b];
const MASK_LIGHT: Rgb = [0x14, 0x48, 0x55];
const MASK_BRIGHT: Rgb = [0x1c, 0x5b, 0x6a];
const GOLD: Rgb = [0xd2, 0xa8, 0x55];
const DARK: Rgb = [0x14, 0x15, 0x17];
const PLASTIC: Rgb = [0xec, 0xe9, 0xe2];
const LETTER: Rgb = [0x8a, 0x87, 0x7f];
const RED: Rgb = [0xc9, 0x4a, 0x3f];
const BLUE: Rgb = [0x3f, 0x68, 0xb8];

/// A sheet of the picture, measured in millimeters from its top left corner.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Sheet {
    left: f32,
    top: f32,
}

pub(crate) const BOARD_SHEET: Sheet = Sheet {
    left: 0.0,
    top: 0.0,
};
pub(crate) const BREADBOARD_SHEET: Sheet = Sheet {
    left: 0.0,
    top: 55.0,
};

/// What is printed on the things on the board, each on a sheet of its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tag {
    Chip,
    Can,
    Crystal,
    UsbChip,
    Regulator,
    UsbTop,
    PowerNames,
    AnalogNames,
    HighNames,
    LowNames,
}

impl Tag {
    const ALL: [Self; 10] = [
        Self::Chip,
        Self::Can,
        Self::Crystal,
        Self::UsbChip,
        Self::Regulator,
        Self::UsbTop,
        Self::PowerNames,
        Self::AnalogNames,
        Self::HighNames,
        Self::LowNames,
    ];

    /// Its left, top, width and height in the picture, beside the board.
    fn place(self) -> [f32; 4] {
        match self {
            Self::Chip => [72.0, 0.5, 34.2, 6.0],
            Self::Can => [72.0, 8.0, 5.5, 5.5],
            Self::Crystal => [79.0, 8.0, 7.2, 2.2],
            Self::UsbChip => [88.0, 8.0, 4.6, 4.6],
            Self::Regulator => [94.0, 8.0, 6.0, 3.0],
            Self::PowerNames => [72.0, 15.0, 20.32, 8.2],
            Self::AnalogNames => [94.0, 15.0, 15.24, 8.2],
            Self::HighNames => [72.0, 38.0, 25.4, 8.2],
            Self::LowNames => [72.0, 46.4, 20.32, 8.2],
            Self::UsbTop => [72.0, 25.0, 15.3, 12.0],
        }
    }

    /// The same corners of one pin's part of a row of names.
    pub(crate) fn pin(self, n: u16) -> [[f32; 2]; 4] {
        let [left, top, _, tall] = self.place();
        let sheet = Sheet {
            left: left + f32::from(n) * PITCH,
            top,
        };
        [(0.0, 0.0), (0.0, tall), (PITCH, tall), (PITCH, 0.0)].map(|p| sheet.uv(Vec2::from(p)))
    }

    /// Its corners: top left, bottom left, bottom right, top right.
    pub(crate) fn uvs(self) -> [[f32; 2]; 4] {
        let [left, top, wide, tall] = self.place();
        let sheet = Sheet { left, top };
        [(0.0, 0.0), (0.0, tall), (wide, tall), (wide, 0.0)].map(|p| sheet.uv(Vec2::from(p)))
    }
}

/// The tiny resistors and capacitors: where, in mils, and whether it is a
/// resistor. In the order of `Thing::Tiny`.
pub(crate) const TINY: [(f32, f32, bool); 9] = [
    // For the LEDs L, TX and RX.
    (1_010.0, 1_660.0, true),
    (1_010.0, 1_540.0, true),
    (1_010.0, 1_470.0, true),
    // Beside the microcontroller: its supply, and its reset.
    (1_050.0, 980.0, false),
    (1_050.0, 1_060.0, true),
    // For the LED ON, and the 5 V.
    (2_285.0, 1_640.0, true),
    (2_285.0, 1_570.0, false),
    // Beside the crystal.
    (580.0, 1_180.0, false),
    (580.0, 1_110.0, false),
];

impl Sheet {
    pub(crate) fn at(corner: Vec2) -> Self {
        let [left, top] = corner.into();
        Self { left, top }
    }

    fn corner(self) -> Vec2 {
        Vec2::new(self.left, self.top)
    }

    /// The corners of a label that is here, in a picture with this side, so
    /// much inside its edges: top left, bottom left, bottom right, top right.
    pub(crate) fn corners(self, label: &Label, inset: f32, side: u16) -> [[f32; 2]; 4] {
        let [right, low] = label.size.map(|side| near(side) - inset);
        [(inset, inset), (inset, low), (right, low), (right, inset)].map(|at| {
            let pixel = (Vec2::from(at) + self.corner()) * SCALE;
            (pixel / f32::from(side)).into()
        })
    }

    pub(crate) fn uv(self, at: Vec2) -> [f32; 2] {
        let pixel = (at + self.corner()) * SCALE;
        (pixel / f32::from(SIZE)).into()
    }
}

pub(crate) struct Canvas {
    pixels: Vec<u8>,
    /// How many of them there are in a row, and how many rows.
    side: u16,
    sheet: Sheet,
}

#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
impl Canvas {
    /// A white one.
    pub(crate) fn new(side: u16) -> Self {
        Self {
            pixels: vec![0xff; usize::from(side) * usize::from(side) * 4],
            side,
            sheet: BOARD_SHEET,
        }
    }

    /// What is painted next is measured from this corner.
    pub(crate) fn turn_to(&mut self, corner: Vec2) {
        self.sheet = Sheet::at(corner);
    }

    /// RGBA, from the top left.
    pub(crate) fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    fn blend(&mut self, x: i32, y: i32, color: Rgb, cover: f32) {
        let side = i32::from(self.side);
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
        let middle = (center + self.sheet.corner()) * SCALE;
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

    /// Cuts away what is outside a circle, up to the square around it.
    fn keep(&mut self, center: Vec2, radius: f32) {
        self.carve(center, radius, radius + 0.4, |out| out);
    }

    /// Cuts a round hole through the board.
    fn cut(&mut self, center: Vec2, radius: f32) {
        self.carve(center, radius, radius + 0.1, |out| -out);
    }

    /// Cuts where `gone`, given how far a point is out of the circle, is
    /// positive.
    fn carve(&mut self, center: Vec2, radius: f32, reach: f32, gone: impl Fn(f32) -> f32) {
        let middle = (center + self.sheet.corner()) * SCALE;
        let reach = reach * SCALE;
        let side = usize::from(self.side);
        for y in (middle.y - reach) as usize..=(middle.y + reach) as usize {
            for x in (middle.x - reach) as usize..=(middle.x + reach) as usize {
                #[allow(clippy::cast_precision_loss)]
                let pixel = Vec2::new(x as f32 + 0.5, y as f32 + 0.5);
                let out = gone(pixel.distance(middle) - radius * SCALE);
                let cover = (0.5 - out).clamp(0.0, 1.0);
                self.pixels[(y * side + x) * 4 + 3] = (cover * 255.0) as u8;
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
        let middle = (center + self.sheet.corner()) * SCALE;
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
    let mut canvas = Canvas::new(SIZE);
    board(&mut canvas);
    for tag in Tag::ALL {
        let [left, top, wide, tall] = tag.place();
        canvas.sheet = Sheet { left, top };
        print(&mut canvas, tag, Vec2::new(wide, tall));
    }
    for (label, left, top) in PLACES.values().flat_map(BTreeMap::values) {
        canvas.sheet = Sheet {
            left: *left,
            top: *top,
        };
        printed(&mut canvas, label);
    }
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

const PLATED: Rgb = [0xc9, 0xcb, 0xcc];
const PLASTIC_BLACK: Rgb = [0x2a, 0x2b, 0x2e];
const LASER: Rgb = [0x9c, 0x9e, 0xa2];
const HOUSING: Rgb = [0x1d, 0x1e, 0x20];

/// Where the labels of parts go in the picture, beside the breadboard and
/// between what the board has: left, top, right and bottom.
const FREE: [[f32; 4]; 4] = [
    [85.0, 57.0, 113.0, 113.0],
    [88.5, 24.5, 113.0, 37.5],
    [93.0, 47.5, 113.0, 54.5],
    [98.5, 38.0, 113.0, 46.5],
];
/// Between two of them: each is painted a little past its edges.
pub(crate) const APART: f32 = 1.0;

/// The parts and the boards whose labels were the first in the picture. They
/// stay where they are, so that what is drawn with them looks the same when
/// others come: those take what room is left, and then go on a sheet.
const FIRST: [&str; 8] = [
    "distance_sensor",
    "encoder",
    "keypad",
    "nano",
    "oled",
    "relay",
    "shift_register",
    "transistor",
];

/// Each part of ours by its name, and each board of ours that stands on the
/// breadboard, with what they look like. What is printed on one that is beside
/// it takes a sheet of its own: see `sheets`.
fn drawings() -> impl Iterator<Item = (&'static String, &'static Drawing)> {
    let parts = ours().iter().map(|part| (&part.id, &part.drawing));
    let is_small = |board: &&Board| matches!(board.stands, OnDesk::Breadboard(_));
    let boards = our_boards().iter().filter(is_small);
    parts.chain(boards.filter_map(|board| Some((&board.id, board.drawing.as_ref()?))))
}

/// A label of a part, and where its top left corner is in the picture.
type Placed = (&'static Label, f32, f32);

/// Where each label of our parts and boards is that there is room for, by the
/// name of the part or the board and by its own.
static PLACES: LazyLock<BTreeMap<&str, BTreeMap<&str, Placed>>> = LazyLock::new(|| {
    let labels = |(id, drawing): (&'static String, &'static Drawing)| {
        let labels = drawing.labels.iter();
        labels.map(|(name, label)| (id.as_str(), name.as_str(), label))
    };
    let mut all: Vec<_> = drawings().flat_map(labels).collect();
    // Those that were there, and then the tallest: each row is as tall as its
    // first.
    all.sort_by(|a, b| {
        let [came_later, other] = [a.0, b.0].map(|id| !FIRST.contains(&id));
        let taller = b.2.size[1].total_cmp(&a.2.size[1]);
        came_later.cmp(&other).then(taller)
    });
    let mut places: BTreeMap<&str, BTreeMap<&str, Placed>> = BTreeMap::new();
    let mut free = FREE.iter();
    let mut room = [0.0; 4];
    let (mut pen, mut next) = (Vec2::ZERO, 0.0);
    for (part, name, label) in all {
        // Whole half millimeters are whole pixels.
        let [wide, tall] = label.size.map(|side| (near(side) * 2.0).ceil() / 2.0);
        loop {
            let [left, _, right, bottom] = room;
            if pen.x + wide <= right && pen.y + tall <= bottom {
                break;
            }
            if pen.x > left && next + tall <= bottom {
                pen = Vec2::new(left, next);
                continue;
            }
            let Some(another) = free.next() else {
                return places;
            };
            room = *another;
            (pen, next) = (Vec2::new(room[0], room[1]), room[1]);
        }
        places
            .entry(part)
            .or_default()
            .insert(name, (label, pen.x, pen.y));
        next = next.max(pen.y + tall + APART);
        pen.x += wide + APART;
    }
    places
});

#[allow(clippy::cast_possible_truncation)]
pub(crate) fn near(number: f64) -> f32 {
    number as f32
}

/// The corners of a label of ours, by the name of its part or its board and by
/// its own, so much inside its edges: top left, bottom left, bottom right, top
/// right. None when there was no room for it: it goes on a sheet.
pub(crate) fn label(id: &str, name: &str, inset: f32) -> Option<[[f32; 2]; 4]> {
    let (label, left, top) = PLACES.get(id)?.get(name)?;
    let sheet = Sheet {
        left: *left,
        top: *top,
    };
    Some(sheet.corners(label, inset, SIZE))
}

/// What is printed on a part.
pub(crate) fn printed(c: &mut Canvas, label: &Label) {
    let point = |at: &[f64; 2]| Vec2::from(at.map(near));
    let middle = point(&label.size) / 2.0;
    c.plate(middle, middle + 0.4, 0.0, label.ground);
    for mark in &label.marks {
        match mark {
            Mark::Text {
                text,
                at,
                tall,
                color,
            } => c.text(text, point(at), near(*tall), false, *color),
            Mark::Disc { at, radius, color } => c.disc(point(at), near(*radius), *color),
            Mark::Frame {
                at,
                half,
                width,
                color,
            } => c.frame(point(at), point(half), near(*width), *color),
        }
    }
}

/// What is printed on one of the things on the board.
fn print(c: &mut Canvas, tag: Tag, size: Vec2) {
    let middle = size / 2.0;
    let ground = match tag {
        Tag::Chip => PLASTIC_BLACK,
        Tag::UsbChip | Tag::Regulator => [0x26, 0x27, 0x2a],
        Tag::Can | Tag::Crystal | Tag::UsbTop => [0xd4, 0xd6, 0xd9],
        Tag::PowerNames | Tag::AnalogNames | Tag::HighNames | Tag::LowNames => HOUSING,
    };
    c.plate(middle, middle + 0.4, 0.0, ground);
    match tag {
        Tag::Chip => {
            // The notch at the end of pin 1, and the dot beside it.
            c.disc(Vec2::new(0.0, 3.0), 1.3, [0x16, 0x17, 0x19]);
            c.disc(Vec2::new(1.9, 5.0), 0.45, [0x18, 0x19, 0x1b]);
            c.text("ATMEGA328P-PU", Vec2::new(17.6, 2.0), 1.5, false, LASER);
            c.text(
                "8-BIT  16 MHz  32 KB",
                Vec2::new(17.6, 4.2),
                1.05,
                false,
                LASER,
            );
        }
        Tag::Can => {
            c.plate(middle, middle + 0.4, 0.0, [0xd9, 0xdb, 0xdd]);
            // The negative side is marked.
            c.shape(middle, 2.8, [0x2c, 0x2d, 0x30], |p| {
                (p.length() - 2.75).max(p.x + 1.15)
            });
            c.text("47", middle + Vec2::new(0.75, -0.75), 1.1, false, DARK);
            c.text("25V", middle + Vec2::new(0.75, 0.8), 0.9, false, DARK);
            c.keep(middle, 2.75);
        }
        Tag::Crystal => c.text("16.000", middle, 1.15, false, [0x4a, 0x4c, 0x50]),
        Tag::UsbChip => {
            c.disc(Vec2::new(0.6, 0.6), 0.22, LASER);
            c.text("USB", middle - Vec2::new(0.0, 0.55), 0.95, false, LASER);
            c.text("SERIAL", middle + Vec2::new(0.0, 0.8), 0.7, false, LASER);
        }
        Tag::Regulator => {
            c.text("5.0 V", middle - Vec2::new(0.0, 0.5), 0.9, false, LASER);
            c.text("REG", middle + Vec2::new(0.0, 0.8), 0.7, false, LASER);
        }
        Tag::UsbTop => {
            // A seam down the middle, and two springs.
            c.line(
                Vec2::new(0.0, middle.y),
                Vec2::new(size.x, middle.y),
                0.12,
                [0x70, 0x73, 0x77],
            );
            for z in [3.0, 9.0] {
                let spring = Vec2::new(6.8, z);
                c.plate(spring, Vec2::new(2.6, 0.85), 0.2, [0x35, 0x37, 0x3a]);
                c.plate(
                    spring + Vec2::new(0.25, 0.0),
                    Vec2::new(2.2, 0.55),
                    0.2,
                    [0xc2, 0xc5, 0xc8],
                );
            }
        }
        Tag::PowerNames | Tag::AnalogNames | Tag::HighNames | Tag::LowNames => {
            let names: &[&str] = match tag {
                Tag::PowerNames => &["", "IOREF", "RESET", "3.3V", "5V", "GND", "GND", "VIN"],
                Tag::AnalogNames => &["A0", "A1", "A2", "A3", "A4", "A5"],
                Tag::HighNames => &[
                    "SCL", "SDA", "AREF", "GND", "13", "12", "~11", "~10", "~9", "8",
                ],
                _ => &["7", "~6", "~5", "4", "~3", "2", "1", "0"],
            };
            for (n, name) in (0_u8..).zip(names) {
                let x = 1.27 + f32::from(n) * PITCH;
                if n > 0 {
                    let edge = x - PITCH / 2.0;
                    c.line(
                        Vec2::new(edge, 0.0),
                        Vec2::new(edge, size.y),
                        0.14,
                        [0x0c, 0x0c, 0x0d],
                    );
                }
                c.text(name, Vec2::new(x, middle.y), 1.55, true, BOARD_INK);
            }
        }
    }
}

fn board(c: &mut Canvas) {
    let size = Vec2::from(BOARD);
    c.plate(size / 2.0, size / 2.0 + 0.5, 0.0, MASK);

    // Copper shows through the mask a little lighter. First the ground plane,
    // then the runs, each with a dark gap around it.
    c.plate(
        mils(1_350.0, 1_050.0),
        Vec2::new(33.0, 25.4),
        0.6,
        MASK_LIGHT,
    );
    let run = |c: &mut Canvas, points: &[Vec2], width: f32| {
        for (wide, color) in [(width + 0.34, MASK), (width, MASK_BRIGHT)] {
            for pair in points.windows(2) {
                c.line(pair[0], pair[1], wide, color);
            }
        }
    };
    let digital = |n: u8| flat(terminal(Terminal::Digital(n)));
    let analog = |n: u8| flat(terminal(Terminal::Analog(n)));
    // From each leg of the chip up to its pin: straight, a bend at 45°, and
    // straight again, the bends in steps so the runs stay apart.
    for n in 0..14_u8 {
        let from = mils(1_180.0 + f32::from(n) * 100.0, 880.0);
        let to = digital(13 - n);
        let across = (to.x - from.x).abs();
        let level = from.y - 9.6 - f32::from(n % 7) * 0.75;
        let bend = [Vec2::new(from.x, level), Vec2::new(to.x, level - across)];
        run(c, &[from, bend[0], bend[1], to], 0.36);
    }
    for n in 0..6_u8 {
        let from = mils(1_980.0 + f32::from(n) * 100.0, 580.0);
        let to = analog(n);
        let across = (to.x - from.x).abs();
        let level = from.y + 2.6;
        run(
            c,
            &[
                from,
                Vec2::new(from.x, level),
                Vec2::new(to.x, level + across),
                to,
            ],
            0.36,
        );
    }
    // Power, wide, and the USB pair, side by side.
    for (points, width) in [
        (&[(457.0, 380.0), (560.0, 380.0)][..], 1.4),
        (&[(545.0, 800.0), (780.0, 800.0), (890.0, 650.0)], 1.0),
        (&[(970.0, 510.0), (970.0, 575.0)], 1.0),
        (&[(1_100.0, 440.0), (1_500.0, 440.0), (1_500.0, 100.0)], 1.0),
        (&[(384.0, 1_540.0), (700.0, 1_540.0), (740.0, 1_580.0)], 0.3),
        (&[(384.0, 1_510.0), (712.0, 1_510.0), (740.0, 1_540.0)], 0.3),
        (&[(800.0, 1_480.0), (800.0, 1_310.0)], 0.3),
        (&[(880.0, 1_480.0), (880.0, 1_310.0)], 0.3),
        (&[(960.0, 1_640.0), (980.0, 1_660.0)], 0.3),
        (&[(960.0, 1_540.0), (980.0, 1_540.0)], 0.3),
    ] {
        let points: Vec<Vec2> = points.iter().map(|(x, y)| mils(*x, *y)).collect();
        run(c, &points, width);
    }
    // Vias, in the ground plane and at the ends of runs.
    for (x, y) in [
        (900.0, 1_020.0),
        (770.0, 960.0),
        (640.0, 960.0),
        (480.0, 960.0),
        (300.0, 900.0),
        (300.0, 1_080.0),
        (1_100.0, 780.0),
        (880.0, 1_400.0),
        (700.0, 1_400.0),
        (2_640.0, 820.0),
        (2_640.0, 620.0),
        (430.0, 1_800.0),
        (700.0, 1_800.0),
    ] {
        c.disc(mils(x, y), 0.42, GOLD);
        c.disc(mils(x, y), 0.18, DARK);
    }

    // Bare pads, tinned, under what is soldered on.
    let pad = |c: &mut Canvas, x: f32, y: f32, dx: f32, half: (f32, f32)| {
        for side in [-1.0, 1.0] {
            let at = mils(x, y) + Vec2::new(side * dx, 0.0);
            c.plate(at, Vec2::from(half), 0.15, PLATED);
        }
    };
    for (x, y, _) in TINY {
        pad(c, x, y, 0.85, (0.42, 0.56));
    }
    for (x, y) in [
        (1_100.0, 1_660.0),
        (1_100.0, 1_540.0),
        (1_100.0, 1_470.0),
        (2_480.0, 1_640.0),
    ] {
        pad(c, x, y, 0.9, (0.42, 0.56));
    }
    pad(c, 455.0, 800.0, 2.6, (0.6, 1.0));
    pad(c, 485.0, 1_290.0, 2.15, (0.5, 1.75));
    pad(c, 690.0, 600.0, 3.3, (0.9, 0.9));
    pad(c, 690.0, 340.0, 3.3, (0.9, 0.9));

    // Holes for screws, clear of copper.
    for (x, y) in crate::scene::SCREWS {
        c.disc(mils(x, y), 2.7, MASK);
        c.cut(mils(x, y), crate::board::SCREW);
    }

    // The names of the pins, inside the headers.
    for n in 0..14 {
        let below = Vec2::new(0.0, 3.2);
        let pwm = matches!(n, 3 | 5 | 6 | 9 | 10 | 11);
        let name = if pwm { format!("~{n}") } else { n.to_string() };
        c.text(&name, digital(n) + below, 1.25, true, BOARD_INK);
    }
    for (x, name) in [
        (1_040.0, "GND"),
        (940.0, "AREF"),
        (840.0, "SDA"),
        (740.0, "SCL"),
    ] {
        let at = mils(x, 2_000.0) + Vec2::new(0.0, 3.6);
        c.text(name, at, 1.1, true, BOARD_INK);
    }
    c.text(
        "DIGITAL (PWM ~)",
        mils(1_860.0, 1_735.0),
        1.35,
        false,
        BOARD_INK,
    );
    c.text("POWER", mils(1_450.0, 230.0), 1.2, false, BOARD_INK);
    c.text("ANALOG IN", mils(2_250.0, 230.0), 1.2, false, BOARD_INK);

    // Its own name, on a clear patch, and that it is open.
    c.plate(mils(1_800.0, 1_390.0), Vec2::new(13.6, 3.9), 0.8, MASK);
    c.text("PROTOBENCH", mils(1_800.0, 1_440.0), 2.9, false, BOARD_INK);
    c.text(
        "OPEN HARDWARE  R3 PINOUT",
        mils(1_800.0, 1_315.0),
        1.05,
        false,
        BOARD_INK,
    );

    // Around the parts, and beside them.
    c.frame(mils(1_830.0, 730.0), Vec2::new(18.6, 5.0), 0.2, BOARD_INK);
    c.frame(mils(840.0, 1_600.0), Vec2::new(3.35, 3.35), 0.15, BOARD_INK);
    for (x, y, name) in [
        (1_190.0, 1_660.0, "L"),
        (1_215.0, 1_540.0, "TX"),
        (1_215.0, 1_470.0, "RX"),
        (2_385.0, 1_640.0, "ON"),
    ] {
        c.text(name, mils(x, y), 1.15, false, BOARD_INK);
    }
    c.text("ICSP", mils(2_430.0, 1_100.0), 1.1, true, BOARD_INK);
    c.text("RESET", mils(440.0, 1_950.0), 1.0, true, BOARD_INK);
    c.disc(mils(2_440.0, 1_215.0), 0.35, BOARD_INK);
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
    // A line beside each rail, and its sign.
    for (top, plus, color, sign) in [
        (true, true, RED, "+"),
        (true, false, BLUE, "−"),
        (false, true, RED, "+"),
        (false, false, BLUE, "−"),
    ] {
        let y = rail(top, plus);
        let line = rail_line(top, plus);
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

/// Where the line of a rail is, from the breadboard's top edge. The two of a
/// side go around both, so each is beside its own holes, as on a real one.
fn rail_line(top: bool, plus: bool) -> f32 {
    let away = if plus { -0.62 } else { 0.62 };
    rail(top, plus) + away * PITCH
}

/// The picture and its smaller versions, each half the size of the last.
pub(crate) fn halves(full: Vec<u8>, side: u16) -> Vec<Vec<u8>> {
    let mut levels = vec![full];
    let mut side = usize::from(side);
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

#[cfg(test)]
mod tests {
    use super::*;

    /// Where a label of the first parts is in the picture.
    const WERE: [(&str, &str, f32, f32); 28] = [
        ("nano", "lights", 85.0, 57.0),
        ("relay", "name", 88.0, 57.0),
        ("shift_register", "name", 85.0, 66.5),
        ("keypad", "key_1", 105.0, 66.5),
        ("keypad", "key_10", 85.0, 73.5),
        ("keypad", "key_11", 92.0, 73.5),
        ("keypad", "key_12", 99.0, 73.5),
        ("keypad", "key_13", 106.0, 73.5),
        ("keypad", "key_14", 85.0, 79.5),
        ("keypad", "key_15", 92.0, 79.5),
        ("keypad", "key_16", 99.0, 79.5),
        ("keypad", "key_2", 106.0, 79.5),
        ("keypad", "key_3", 85.0, 85.5),
        ("keypad", "key_4", 92.0, 85.5),
        ("keypad", "key_5", 99.0, 85.5),
        ("keypad", "key_6", 106.0, 85.5),
        ("keypad", "key_7", 85.0, 91.5),
        ("keypad", "key_8", 92.0, 91.5),
        ("keypad", "key_9", 99.0, 91.5),
        ("transistor", "name", 106.0, 91.5),
        ("distance_sensor", "name", 85.0, 97.5),
        ("encoder", "names", 95.5, 97.5),
        ("oled", "names", 85.0, 101.0),
        ("nano", "name", 96.5, 101.0),
        ("nano", "back_left", 85.0, 104.0),
        ("nano", "back_right", 85.0, 106.5),
        ("nano", "front_left", 85.0, 109.0),
        ("nano", "front_right", 85.0, 111.5),
    ];

    #[test]
    fn every_label_of_ours_has_its_own_place_in_the_picture_or_on_a_sheet() {
        let is_over =
            |a: &[f32; 4], b: &[f32; 4]| a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3];
        let tags = Tag::ALL.map(Tag::place);
        let tags = tags.map(|[left, top, wide, tall]| [left, top, left + wide, top + tall]);
        let breadboard = [0.0, 0.0, 83.5, 109.5];
        let (mut all, mut on_sheets) = (Vec::new(), Vec::new());
        for (id, drawing) in drawings() {
            for (name, label) in &drawing.labels {
                let places = PLACES.get(id.as_str());
                let Some((_, left, top)) = places.and_then(|places| places.get(name.as_str()))
                else {
                    // Its top left and its bottom right, as it is drawn.
                    let corners = crate::sheets::label(label, 0.0);
                    let Some([[left, top], _, [right, bottom], _]) = corners else {
                        panic!("there is no room left for {id} {name}");
                    };
                    let own = [left, top, right, bottom];
                    assert!(right <= -1.0, "{id} {name}");
                    assert!(!on_sheets.iter().any(|b| is_over(&own, b)), "{id} {name}");
                    on_sheets.push(own);
                    continue;
                };
                let [wide, tall] = label.size.map(near);
                let own = [*left, *top, left + wide, top + tall];
                let mut taken = all.iter().chain(&tags);
                assert!(!taken.any(|b| is_over(&own, b)), "{id} {name}");
                assert!(*top < 55.0 || !is_over(&own, &breadboard), "{id} {name}");
                all.push(own);
            }
        }
        assert!(all.len() >= WERE.len());
    }

    /// A project that was there is drawn as it was.
    #[test]
    fn the_first_labels_are_where_they_were() {
        for (id, name, left, top) in WERE {
            let (_, now_left, now_top) = PLACES[id][name];
            assert_eq!([now_left, now_top], [left, top], "{id} {name}");
        }
        let first = drawings().filter(|(id, _)| FIRST.contains(&id.as_str()));
        let count: usize = first.map(|(_, drawing)| drawing.labels.len()).sum();
        assert_eq!(count, WERE.len());
    }

    #[test]
    fn what_is_printed_on_a_board_is_on_a_sheet_where_the_picture_has_no_room() {
        let drawn = our_boards().iter().filter(|board| board.drawing.is_some());
        let (on_it, beside): (Vec<_>, Vec<_>) =
            drawn.partition(|board| matches!(board.stands, OnDesk::Breadboard(_)));
        assert!(!on_it.is_empty() && !beside.is_empty());
        // One that came when there was no room left is on a sheet too.
        assert!(on_it.iter().any(|b| PLACES.contains_key(b.id.as_str())));
        assert!(beside.iter().all(|b| !PLACES.contains_key(b.id.as_str())));
        for board in on_it.into_iter().chain(beside) {
            let places = PLACES.get(board.id.as_str());
            let labels = board.drawing.iter().flat_map(|drawing| &drawing.labels);
            for (name, label) in labels {
                if places.is_some_and(|places| places.contains_key(name.as_str())) {
                    continue;
                }
                assert!(crate::sheets::label(label, 0.0).is_some(), "{}", board.id);
            }
        }
    }

    #[test]
    fn each_rail_has_its_own_line_beside_it() {
        for top in [true, false] {
            for plus in [true, false] {
                let line = rail_line(top, plus);
                let own = (line - rail(top, plus)).abs();
                let other = (line - rail(top, !plus)).abs();
                assert!(own < PITCH && other > PITCH, "{top} {plus}: {own} {other}");
            }
        }
    }
}

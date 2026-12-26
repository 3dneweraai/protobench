//! From a project to things on a desk.

use glam::{Quat, Vec2, Vec3};
use protobench_project::{Kind, LedColor, Project, Terminal};

use crate::{
    Ray,
    decal::{BOARD_SHEET, BREADBOARD_SHEET},
    mesh::{Mesh, Paint, bezier},
    place::{
        BOARD, BOARD_TOP, BREADBOARD, BREADBOARD_SIZE, BREADBOARD_TOP, HEADER_TOP, board, hole_at,
        terminal,
    },
};

/// Something that shines.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Lamp {
    /// Its middle.
    pub at: Vec3,
    /// Its light, linear, at full brightness.
    pub color: Vec3,
    /// How far its glow reaches, in millimeters.
    pub reach: f32,
}

/// Anything on the desk that can be pointed at.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Thing {
    /// A part of the project, by index.
    Part(usize),
    /// A wire of the project, by index.
    Wire(usize),
    /// A pin of the board a project can use.
    Pin(Terminal),
    /// One of its other pins, by the name printed beside it.
    OtherPin(&'static str),
    /// A hole of the breadboard.
    Hole(Terminal),
    /// The breadboard, away from its holes.
    Breadboard,
    /// The board, where it has nothing on it.
    Board,
    /// The USB socket.
    Usb,
    /// The power jack.
    PowerJack,
    /// The microcontroller.
    Chip,
    /// The crystal.
    Crystal,
    /// The large capacitors.
    Capacitor,
    /// The voltage regulator.
    Regulator,
    /// The chip that speaks USB.
    UsbChip,
    /// The tiny resistors and capacitors.
    Passive,
    /// The six programming pins.
    Programming,
    /// The reset button.
    Reset,
    /// The LED on pin 13.
    BoardLed,
    /// The LED that shows there is power.
    PowerLed,
}

/// The space a part takes, to point at it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Body {
    /// The lowest corner.
    pub min: Vec3,
    /// The highest corner.
    pub max: Vec3,
}

impl Body {
    /// How far along the ray it is, if the ray meets it.
    pub fn hit(&self, ray: &Ray) -> Option<f32> {
        let near = (self.min - ray.origin) / ray.direction;
        let far = (self.max - ray.origin) / ray.direction;
        let enter = near.min(far).max_element();
        let leave = near.max(far).min_element();
        (enter <= leave && leave > 0.0).then_some(enter)
    }
}

/// A project as a mesh, and where its parts are.
#[derive(Debug)]
pub struct Scene {
    pub(crate) mesh: Mesh,
    /// The board's own LED, on pin 13, then the LEDs of the project in order.
    pub lamps: Vec<Lamp>,
    /// Which lamp each part of the project is, if any.
    pub lamp_of: Vec<Option<usize>>,
    /// The space of each part of the project.
    pub bodies: Vec<Body>,
    /// The space of everything on the board.
    fixed: Vec<(Thing, Body)>,
    /// The path of each wire.
    wires: Vec<Vec<Vec3>>,
    /// How many buttons there are; they count from 0 in the project's order.
    pub buttons: usize,
}

/// Where screws go through the board, in mils.
pub(crate) const SCREWS: [(f32, f32); 4] = [
    (550.0, 100.0),
    (600.0, 2_000.0),
    (2_600.0, 1_400.0),
    (2_600.0, 300.0),
];

/// The board's LED is a lamp of every scene.
const BOARD_LED: usize = 0;

const LEAD: u32 = 0xc9_cb_cd;
const BLACK: u32 = 0x1d_1e_20;

impl Scene {
    /// Lays out a project.
    pub fn new(project: &Project) -> Self {
        let mut scene = Self {
            mesh: Mesh::default(),
            lamps: Vec::new(),
            lamp_of: Vec::new(),
            bodies: Vec::new(),
            fixed: fixed(),
            wires: Vec::new(),
            buttons: 0,
        };
        scene.board();
        scene.breadboard();
        for part in &project.parts {
            scene.part(part.kind, part.legs);
        }
        for (index, wire) in project.wires.iter().enumerate() {
            let color = wire.color.strip_prefix('#').unwrap_or(&wire.color);
            let color = u32::from_str_radix(color, 16).unwrap_or(0x88_88_88) & 0xff_ff_ff;
            scene.wire(index, terminal(wire.from), terminal(wire.to), color);
        }
        scene
    }

    /// What a ray meets first, and where.
    pub fn pick(&self, ray: &Ray) -> Option<(Thing, Vec3)> {
        let parts = self.bodies.iter().enumerate();
        let parts = parts.map(|(n, body)| (Thing::Part(n), body));
        let fixed = self.fixed.iter().map(|(thing, body)| (*thing, body));
        let solid = parts
            .chain(fixed)
            .filter_map(|(thing, body)| Some((thing, body.hit(ray)?)));
        let wires = self.wires.iter().enumerate().filter_map(|(n, path)| {
            // Points along it are close together: the nearest is good enough.
            let near = path.iter().filter_map(|point| {
                let along = (*point - ray.origin).dot(ray.direction);
                let aside = (*point - ray.origin - ray.direction * along).length();
                (aside < 0.95).then_some(along)
            });
            Some((Thing::Wire(n), near.min_by(f32::total_cmp)?))
        });
        let (thing, along) = solid.chain(wires).min_by(|a, b| a.1.total_cmp(&b.1))?;
        let point = ray.origin + ray.direction * along;
        let hole = (thing == Thing::Breadboard && point.y > BREADBOARD_TOP - 0.1)
            .then(|| hole_at(point))
            .flatten();
        Some((hole.map_or(thing, Thing::Hole), point))
    }

    /// The space something takes. `None` for a wire, which has a path instead.
    pub fn body(&self, thing: Thing) -> Option<Body> {
        match thing {
            Thing::Part(n) => self.bodies.get(n).copied(),
            Thing::Wire(_) => None,
            Thing::Hole(hole) => {
                let at = terminal(hole);
                Some(Body {
                    min: at - Vec3::new(1.0, 0.0, 1.0),
                    max: at + Vec3::new(1.0, 0.0, 1.0),
                })
            }
            _ => self
                .fixed
                .iter()
                .find(|(t, _)| *t == thing)
                .map(|(_, b)| *b),
        }
    }

    /// The path of a wire.
    pub fn wire_path(&self, wire: usize) -> Option<&[Vec3]> {
        self.wires.get(wire).map(Vec::as_slice)
    }

    /// The highest point of something, to hang its name from.
    pub fn top(&self, thing: Thing) -> Option<Vec3> {
        if let Thing::Wire(n) = thing {
            let path = self.wires.get(n)?.iter().copied();
            return path.max_by(|a, b| a.y.total_cmp(&b.y));
        }
        let body = self.body(thing)?;
        Some(((body.min + body.max) / 2.0).with_y(body.max.y))
    }

    /// A flat sheet of the decals, face up, over a rectangle of the desk.
    fn printed(&mut self, corner: Vec3, size: (f32, f32), breadboard: bool, rough: f32) {
        let sheet = if breadboard {
            BREADBOARD_SHEET
        } else {
            BOARD_SHEET
        };
        let flat = [
            Vec2::ZERO,
            Vec2::new(0.0, size.1),
            Vec2::new(size.0, size.1),
            Vec2::new(size.0, 0.0),
        ];
        let corners = flat.map(|p| corner + Vec3::new(p.x, 0.0, p.y));
        let paint = Paint::new(0xff_ff_ff, rough);
        self.mesh
            .face_with(&corners, &flat.map(|p| sheet.uv(p)), &paint);
    }

    fn board(&mut self) {
        let green = Paint::new(0x10_3f_4b, 0.45);
        let (w, d) = BOARD;
        let low = BOARD_TOP - 1.6;
        self.mesh.block(
            Vec3::new(0.0, low, 0.0),
            Vec3::new(w, BOARD_TOP - 0.02, d),
            0.12,
            &green,
        );
        self.printed(
            Vec3::new(0.1, BOARD_TOP, 0.1),
            (w - 0.2, d - 0.2),
            false,
            0.38,
        );
        // Feet.
        for (x, y) in SCREWS {
            let foot = board(x, y).with_y(0.0);
            self.mesh
                .post(foot, 2.6, low, 0.2, &Paint::new(0xd8_d6_d0, 0.6));
        }

        for (from, count) in [(740.0, 10), (1_800.0, 8)] {
            self.header(from, 2_000.0, count);
        }
        for (from, count) in [(1_100.0, 8), (2_000.0, 6)] {
            self.header(from, 100.0, count);
        }
        self.connectors();
        self.chip();
        self.small_parts();
    }

    /// A row of sockets, the first at `x`, `y` mils.
    fn header(&mut self, x: f32, y: f32, count: u16) {
        let half = 1.27;
        let first = board(x, y);
        let last = board(x + f32::from(count - 1) * 100.0, y);
        let black = Paint::new(BLACK, 0.55);
        self.mesh.block(
            first + Vec3::new(-half, 0.0, -half),
            (last + Vec3::new(half, 0.0, half)).with_y(HEADER_TOP),
            0.15,
            &black,
        );
        for n in 0..count {
            let at = board(x + f32::from(n) * 100.0, y).with_y(HEADER_TOP + 0.02);
            for (half, color, lift) in [(0.75, 0x0b_0b_0c, 0.0), (0.42, 0x6f_5a_30, 0.01)] {
                let h = Vec3::new(half, 0.0, half);
                let corners = [
                    at - h,
                    at + h * Vec3::new(-1.0, 0.0, 1.0),
                    at + h,
                    at + h * Vec3::new(1.0, 0.0, -1.0),
                ];
                let corners = corners.map(|p| p + Vec3::Y * lift);
                self.mesh.face(&corners, &Paint::new(color, 0.8));
            }
        }
    }

    fn connectors(&mut self) {
        // USB, hanging over the edge.
        let shell = Paint::metal(0xc4_c7_ca, 0.32);
        let usb = board(0.0, 1_500.0);
        let (min, max) = (Vec3::new(-6.3, 0.0, -6.0), Vec3::new(9.8, 10.9, 6.0));
        self.mesh.block(usb + min, usb + max, 0.5, &shell);
        let mouth = Paint::new(0x0c_0c_0d, 0.9);
        let front = usb.x - 6.32;
        let face = |x: f32, y0: f32, y1: f32, z: f32| {
            [
                Vec3::new(x, usb.y + y0, usb.z - z),
                Vec3::new(x, usb.y + y0, usb.z + z),
                Vec3::new(x, usb.y + y1, usb.z + z),
                Vec3::new(x, usb.y + y1, usb.z - z),
            ]
        };
        self.mesh.face(&face(front, 1.6, 9.3, 4.2), &mouth);
        self.mesh.face(
            &face(front - 0.02, 3.8, 7.0, 2.7),
            &Paint::new(0xe4_e2_dc, 0.6),
        );

        // Power jack.
        let jack = board(0.0, 300.0);
        let black = Paint::new(BLACK, 0.5);
        let (min, max) = (Vec3::new(-1.8, 0.0, -4.5), Vec3::new(11.6, 10.8, 4.5));
        self.mesh.block(jack + min, jack + max, 0.6, &black);
        let mouth = [(0.0, 3.3), (0.03, 3.3), (0.03, 0.0)];
        let at = jack + Vec3::new(-1.8, 6.3, 0.0);
        self.mesh
            .lathe(at, -Vec3::X, &mouth, 28, &Paint::new(0x05_05_06, 0.9));
        let pin = [(0.0, 0.0), (0.05, 1.0), (0.5, 0.9), (0.5, 0.0)];
        self.mesh.lathe(at, -Vec3::X, &pin, 20, &shell);
    }

    fn chip(&mut self) {
        let center = board(1_830.0, 730.0);
        let black = Paint::new(0x22_23_26, 0.5);
        let socket = Vec3::new(18.0, 2.0, 4.6);
        self.mesh
            .block_at(center + Vec3::Y * 2.0, socket, 0.2, Quat::IDENTITY, &black);
        let body = Vec3::new(17.4, 1.7, 3.4);
        let top = center + Vec3::Y * 6.0;
        self.mesh.block_at(
            top,
            body,
            0.35,
            Quat::IDENTITY,
            &Paint::new(0x2a_2b_2e, 0.62),
        );
        let lead = Paint::metal(LEAD, 0.35);
        for n in 0..14_u8 {
            let x = (f32::from(n) - 6.5) * 2.54;
            for side in [-1.0, 1.0] {
                let shoulder = top + Vec3::new(x, -0.4, side * 3.7);
                self.mesh.block_at(
                    shoulder,
                    Vec3::new(0.65, 0.15, 0.5),
                    0.05,
                    Quat::IDENTITY,
                    &lead,
                );
                let leg = shoulder + Vec3::new(0.0, -0.95, side * 0.4);
                self.mesh
                    .block_at(leg, Vec3::new(0.45, 1.0, 0.13), 0.05, Quat::IDENTITY, &lead);
            }
        }
        // The dot by pin 1.
        let dot = top + Vec3::new(-15.4, 1.7, 1.8);
        self.mesh.lathe(
            dot,
            Vec3::Y,
            &[(0.0, 0.8), (0.02, 0.0)],
            20,
            &Paint::new(0x15_16_18, 0.9),
        );
    }

    fn small_parts(&mut self) {
        let steel = Paint::metal(0xd0_d2_d4, 0.28);
        // The crystal.
        let crystal = board(850.0, 1_230.0);
        let half = Vec3::new(5.0, 1.7, 2.1);
        self.mesh
            .block_at(crystal + Vec3::Y * 1.7, half, 1.2, Quat::IDENTITY, &steel);
        // Two electrolytic capacitors.
        for y in [600.0, 340.0] {
            let at = board(690.0, y);
            let can = Paint::metal(0xc9_cb_ce, 0.4);
            self.mesh.block(
                at + Vec3::new(-3.2, 0.0, -3.2),
                at + Vec3::new(3.2, 0.8, 3.2),
                0.2,
                &Paint::new(BLACK, 0.6),
            );
            self.mesh.post(at + Vec3::Y * 0.8, 3.0, 5.0, 0.4, &can);
        }
        // The regulator, the USB chip.
        for (x, y, size) in [
            (970.0, 440.0, Vec3::new(3.2, 0.85, 1.8)),
            (840.0, 1_600.0, Vec3::new(3.0, 0.5, 3.0)),
        ] {
            let at = board(x, y) + Vec3::Y * size.y;
            let paint = Paint::new(0x26_27_2a, 0.6);
            self.mesh.block_at(at, size, 0.15, Quat::IDENTITY, &paint);
        }
        // Chip resistors and capacitors.
        for (n, (x, y)) in [
            (1_060.0, 1_560.0),
            (1_060.0, 1_500.0),
            (1_060.0, 1_440.0),
            (1_110.0, 980.0),
            (1_110.0, 1_060.0),
            (2_420.0, 1_640.0),
            (2_420.0, 1_570.0),
            (580.0, 1_180.0),
            (580.0, 1_110.0),
        ]
        .into_iter()
        .enumerate()
        {
            let at = board(x, y) + Vec3::Y * 0.3;
            let half = Vec3::new(0.8, 0.3, 0.42);
            self.mesh
                .block_at(at, half, 0.05, Quat::IDENTITY, &Paint::metal(LEAD, 0.4));
            let middle = if n % 3 == 0 { 0xa8_8a_62 } else { 0x20_21_23 };
            let half = Vec3::new(0.5, 0.32, 0.43);
            self.mesh
                .block_at(at, half, 0.02, Quat::IDENTITY, &Paint::new(middle, 0.6));
        }
        // The programming pins.
        for n in 0..6_u8 {
            let at = board(
                2_600.0 - f32::from(n % 2) * 100.0,
                1_200.0 - f32::from(n / 2) * 100.0,
            );
            self.mesh.block_at(
                at + Vec3::Y * 1.25,
                Vec3::new(1.27, 1.25, 1.27),
                0.25,
                Quat::IDENTITY,
                &Paint::new(BLACK, 0.55),
            );
            let gold = Paint::metal(0xdc_b4_5e, 0.3);
            let half = Vec3::new(0.32, 4.2, 0.32);
            self.mesh
                .block_at(at + Vec3::Y * 4.2, half, 0.1, Quat::IDENTITY, &gold);
        }
        // Reset.
        let reset = board(230.0, 1_950.0);
        let half = Vec3::new(3.0, 1.7, 3.0);
        self.mesh
            .block_at(reset + Vec3::Y * 1.7, half, 0.2, Quat::IDENTITY, &steel);
        self.mesh.post(
            reset + Vec3::Y * 3.4,
            1.7,
            1.0,
            0.2,
            &Paint::new(0xb4_3a_33, 0.5),
        );

        // The board's own LED, and the one that says it has power.
        let led = |x: f32, y: f32| board(x, y) + Vec3::Y * 0.4;
        let half = Vec3::new(0.8, 0.4, 0.5);
        let at = led(1_100.0, 1_660.0);
        let mut paint = Paint::new(0xe8_dc_a8, 0.35);
        paint.lamp = Some(BOARD_LED);
        self.mesh.block_at(at, half, 0.1, Quat::IDENTITY, &paint);
        self.lamps.push(Lamp {
            at: at + Vec3::Y * 0.4,
            color: light(LedColor::Yellow),
            reach: 4.0,
        });
        let power = Paint::new(0x7d_ff_9a, 0.35);
        let at = led(2_640.0, 1_640.0);
        self.mesh.block_at(at, half, 0.1, Quat::IDENTITY, &power);
    }

    fn breadboard(&mut self) {
        let (w, d) = BREADBOARD_SIZE;
        let plastic = Paint::new(0xec_e9_e2, 0.55);
        let top = BREADBOARD + Vec3::new(w, BREADBOARD_TOP - 0.02, d);
        self.mesh.block(BREADBOARD, top, 0.35, &plastic);
        let corner = BREADBOARD + Vec3::new(0.35, BREADBOARD_TOP, 0.35);
        self.printed(corner, (w - 0.7, d - 0.7), true, 0.55);
    }

    fn part(&mut self, kind: Kind, legs: [Terminal; 2]) {
        let [a, b] = legs.map(terminal);
        let mut lamp = None;
        let body = match kind {
            Kind::Resistor { ohms } => self.resistor(a, b, ohms),
            Kind::Led { color } => {
                lamp = Some(self.lamps.len());
                self.led(a, b, color)
            }
            Kind::Button => self.button(a, b),
        };
        self.lamp_of.push(lamp);
        self.bodies.push(body);
    }

    fn resistor(&mut self, a: Vec3, b: Vec3, ohms: f64) -> Body {
        let along = (b - a).normalize_or(Vec3::X);
        let center = (a + b) / 2.0 + Vec3::Y * 1.5;
        let lead = Paint::metal(LEAD, 0.35);
        for (end, way) in [(a, 1.0), (b, -1.0)] {
            let up = end.with_y(center.y);
            let path = [
                end - Vec3::Y * 2.0,
                end + Vec3::Y * 0.7,
                end + Vec3::Y * 1.2 + along * way * 0.12,
                up + along * way * 0.5,
                center - along * way * 2.9,
            ];
            self.mesh.tube(&path, 0.27, 10, &lead);
        }
        // Thicker at both ends, over the caps.
        let shape = [
            (0.0, 0.3),
            (0.15, 0.8),
            (0.6, 1.2),
            (1.4, 1.2),
            (1.9, 0.95),
            (4.4, 0.95),
            (4.9, 1.2),
            (5.7, 1.2),
            (6.15, 0.8),
            (6.3, 0.3),
        ];
        let base = center - along * 3.15;
        let clay = Paint::new(0xd9_c3_9a, 0.6);
        self.mesh.lathe(base, along, &shape, 24, &clay);
        let [first, second, times] = bands(ohms);
        for (at, wide, color) in [
            (1.0, 1.23, first),
            (2.25, 0.98, second),
            (3.15, 0.98, times),
            (5.3, 1.23, 0xc9_9a_3c),
        ] {
            let band = [
                (at - 0.27, 0.9),
                (at - 0.27, wide),
                (at + 0.27, wide),
                (at + 0.27, 0.9),
            ];
            self.mesh
                .lathe(base, along, &band, 24, &Paint::new(color, 0.5));
        }
        let reach = along.abs() * 3.2 + Vec3::splat(1.3);
        Body {
            min: center - reach,
            max: center + reach,
        }
    }

    fn led(&mut self, anode: Vec3, cathode: Vec3, color: LedColor) -> Body {
        let lead = Paint::metal(LEAD, 0.35);
        let along = (cathode - anode).normalize_or(Vec3::X);
        let base = (anode + cathode) / 2.0 + Vec3::Y * 4.2;
        for (end, way) in [(anode, -1.0), (cathode, 1.0)] {
            let top = base + along * way * 1.27;
            let path = [
                end - Vec3::Y * 2.0,
                end + Vec3::Y * 1.0,
                top - Vec3::Y * 1.2,
                top + Vec3::Y * 0.2,
            ];
            self.mesh.tube(&path, 0.27, 10, &lead);
        }
        let mut paint = Paint::new(
            match color {
                LedColor::Red => 0xb8_1f_1c,
                LedColor::Yellow => 0xc9_9a_1c,
                LedColor::Green => 0x2c_96_3e,
                LedColor::Blue => 0x2a_52_c4,
            },
            0.16,
        );
        paint.lamp = Some(self.lamps.len());
        let mut shape = vec![(0.0, 0.0), (0.0, 2.9), (1.0, 2.9), (1.0, 2.5), (5.6, 2.5)];
        for step in 1..=8_u8 {
            let angle = f32::from(step) / 8.0 * std::f32::consts::FRAC_PI_2;
            shape.push((5.6 + 2.5 * angle.sin(), 2.5 * angle.cos()));
        }
        self.mesh.lathe(base, Vec3::Y, &shape, 32, &paint);
        self.lamps.push(Lamp {
            at: base + Vec3::Y * 5.0,
            color: light(color),
            reach: 15.0,
        });
        Body {
            min: base - Vec3::new(2.9, 4.0, 2.9),
            max: base + Vec3::new(2.9, 8.2, 2.9),
        }
    }

    fn button(&mut self, a: Vec3, b: Vec3) -> Body {
        let center = (a + b) / 2.0;
        let along = (b - a).normalize_or(Vec3::Z);
        let across = along.cross(Vec3::Y);
        let black = Paint::new(BLACK, 0.5);
        let steel = Paint::metal(0xd0_d2_d4, 0.3);
        let turn = Quat::from_rotation_arc(Vec3::Z, along);
        let half = Vec3::new(3.0, 1.5, 3.0);
        self.mesh
            .block_at(center + Vec3::Y * 1.9, half, 0.2, turn, &black);
        let half = Vec3::new(2.95, 0.15, 2.95);
        self.mesh
            .block_at(center + Vec3::Y * 3.5, half, 0.1, turn, &steel);
        for (end, way) in [(a, 1.0), (b, -1.0)] {
            // Two legs a side, though only one hole is named.
            for side in [0.0, 2.0] {
                let foot = end + across * 2.54 * side;
                let shoulder = foot + along * way * 0.7 + Vec3::Y * 1.6;
                let path = [foot - Vec3::Y * 2.0, foot + Vec3::Y * 0.9, shoulder];
                if side == 0.0 {
                    self.mesh.tube(&path, 0.33, 8, &steel);
                }
            }
        }
        let mut cap = Paint::new(0x2c_2e_33, 0.35);
        cap.button = Some(self.buttons);
        self.buttons += 1;
        self.mesh
            .post(center + Vec3::Y * 3.0, 1.75, 2.3, 0.25, &cap);
        Body {
            min: center - Vec3::new(3.4, 0.0, 3.4),
            max: center + Vec3::new(3.4, 5.6, 3.4),
        }
    }

    fn wire(&mut self, index: usize, from: Vec3, to: Vec3, color: u32) {
        let paint = Paint::new(color, 0.42);
        let pin = Paint::metal(LEAD, 0.35);
        let plug = Paint::new(BLACK, 0.55);
        let span = from.distance(to);
        // Each a little higher than the last, so they pass over each other.
        let level = f32::from(u8::try_from(index % 5).unwrap_or(0));
        let short = span < 32.0;
        let rise = if short {
            span * 0.35 + 2.0
        } else {
            15.0 + span * 0.10 + level * 2.4
        };
        let start = if short { 0.8 } else { 7.0 };
        for end in [from, to] {
            let path = [end - Vec3::Y * 2.0, end + Vec3::Y * (start + 0.2)];
            self.mesh.tube(&path, 0.3, 8, &pin);
            if !short {
                self.mesh.post(end + Vec3::Y * 0.3, 1.12, 7.0, 0.3, &plug);
            }
        }
        let (a, b) = (from + Vec3::Y * start, to + Vec3::Y * start);
        let lean = (b - a).with_y(0.0) * 0.12;
        let curve = bezier(
            [a, a + Vec3::Y * rise + lean, b + Vec3::Y * rise - lean, b],
            44,
        );
        self.mesh.tube(&curve, 0.62, 12, &paint);
        // The plugs belong to it too.
        let ends = [from, to].map(|end| (0..=7_u8).map(move |n| end + Vec3::Y * f32::from(n)));
        let ends = ends.into_iter().flatten().filter(|_| !short);
        self.wires.push(curve.into_iter().chain(ends).collect());
    }
}

/// The space of everything on the board, and of the breadboard.
fn fixed() -> Vec<(Thing, Body)> {
    let around = |at: Vec3, half: Vec3| Body {
        min: at - half.with_y(0.0),
        max: at + half,
    };
    let mut all = vec![
        (
            Thing::Board,
            Body {
                min: Vec3::new(0.0, BOARD_TOP - 1.6, 0.0),
                max: Vec3::new(BOARD.0, BOARD_TOP, BOARD.1),
            },
        ),
        (
            Thing::Breadboard,
            Body {
                min: BREADBOARD,
                max: BREADBOARD + Vec3::new(BREADBOARD_SIZE.0, BREADBOARD_TOP, BREADBOARD_SIZE.1),
            },
        ),
    ];
    // Middle in mils, then half its width, its height and half its depth.
    for (thing, x, y, w, h, d) in [
        (Thing::Usb, 69.0, 1_500.0, 8.0, 10.9, 6.0),
        (Thing::PowerJack, 193.0, 300.0, 6.7, 10.8, 4.5),
        (Thing::Chip, 1_830.0, 730.0, 18.0, 7.7, 4.6),
        (Thing::Crystal, 850.0, 1_230.0, 5.0, 3.4, 2.1),
        (Thing::Capacitor, 690.0, 470.0, 3.3, 5.9, 6.5),
        (Thing::Regulator, 970.0, 440.0, 3.2, 1.7, 1.8),
        (Thing::UsbChip, 840.0, 1_600.0, 3.0, 1.0, 3.0),
        (Thing::Passive, 1_060.0, 1_500.0, 1.2, 0.8, 2.3),
        (Thing::Passive, 1_110.0, 1_020.0, 1.2, 0.8, 1.7),
        (Thing::Passive, 2_420.0, 1_605.0, 1.2, 0.8, 1.6),
        (Thing::Passive, 580.0, 1_145.0, 1.2, 0.8, 1.6),
        (Thing::Programming, 2_550.0, 1_100.0, 2.6, 8.4, 3.9),
        (Thing::Reset, 230.0, 1_950.0, 3.0, 4.4, 3.0),
        (Thing::BoardLed, 1_100.0, 1_660.0, 1.1, 1.0, 0.8),
        (Thing::PowerLed, 2_640.0, 1_640.0, 1.1, 1.0, 0.8),
    ] {
        all.push((thing, around(board(x, y), Vec3::new(w, h, d))));
    }
    let pin = Vec3::new(1.27, HEADER_TOP - BOARD_TOP, 1.27);
    for (x, y, name) in [
        (740.0, 2_000.0, "SCL"),
        (840.0, 2_000.0, "SDA"),
        (940.0, 2_000.0, "AREF"),
        (1_040.0, 2_000.0, "GND"),
        (1_100.0, 100.0, "NC"),
        (1_200.0, 100.0, "IOREF"),
        (1_300.0, 100.0, "RST"),
        (1_400.0, 100.0, "3V3"),
        (1_700.0, 100.0, "GND"),
        (1_800.0, 100.0, "VIN"),
    ] {
        all.push((Thing::OtherPin(name), around(board(x, y), pin)));
    }
    let digital = (0..14).map(Terminal::Digital);
    let analog = (0..6).map(Terminal::Analog);
    let power = [Terminal::Five, Terminal::Ground];
    for name in digital.chain(analog).chain(power) {
        let foot = terminal(name).with_y(BOARD_TOP);
        all.push((Thing::Pin(name), around(foot, pin)));
    }
    all
}

/// The light of an LED, linear.
fn light(color: LedColor) -> Vec3 {
    match color {
        LedColor::Red => Vec3::new(1.0, 0.05, 0.03),
        LedColor::Yellow => Vec3::new(1.0, 0.52, 0.05),
        LedColor::Green => Vec3::new(0.12, 1.0, 0.16),
        LedColor::Blue => Vec3::new(0.10, 0.26, 1.0),
    }
}

/// The first three color bands of a resistor: two digits and a power of ten.
fn bands(ohms: f64) -> [u32; 3] {
    const COLORS: [u32; 10] = [
        0x1a_1a_1a, 0x6b_3f_22, 0xc2_33_2b, 0xe0_7b_24, 0xe6_c6_2e, 0x3c_8d_40, 0x33_59_b5,
        0x7a_4a_a5, 0x85_87_8a, 0xef_ee_ea,
    ];
    const SILVER: u32 = 0xb9_bc_c0;
    const GOLD: u32 = 0xc9_9a_3c;
    let mut power = 0_usize;
    let mut value = ohms;
    while value >= 99.5 && power < 9 {
        value /= 10.0;
        power += 1;
    }
    let mut times = COLORS[power];
    if value < 9.95 {
        value *= 10.0;
        times = if power == 0 { GOLD } else { COLORS[power - 1] };
        if power == 0 && value < 9.95 {
            value *= 10.0;
            times = SILVER;
        }
    }
    let digits = value.round().clamp(0.0, 99.0);
    let digit = |wanted: f64| {
        (0..10_u8)
            .find(|n| (f64::from(*n) - wanted).abs() < 0.5)
            .map_or(COLORS[0], |n| COLORS[usize::from(n)])
    };
    [digit((digits / 10.0).floor()), digit(digits % 10.0), times]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn resistors_wear_their_colors() {
        const BLACK: u32 = 0x1a_1a_1a;
        const BROWN: u32 = 0x6b_3f_22;
        const RED: u32 = 0xc2_33_2b;
        const YELLOW: u32 = 0xe6_c6_2e;
        const VIOLET: u32 = 0x7a_4a_a5;
        const GOLD: u32 = 0xc9_9a_3c;
        assert_eq!(bands(220.0), [RED, RED, BROWN]);
        assert_eq!(bands(1_000.0), [BROWN, BLACK, RED]);
        assert_eq!(bands(47_000.0), [YELLOW, VIOLET, 0xe0_7b_24]);
        assert_eq!(bands(10.0), [BROWN, BLACK, BLACK]);
        assert_eq!(bands(4.7), [YELLOW, VIOLET, GOLD]);
    }

    #[test]
    fn nothing_on_the_board_is_inside_something_else() {
        let on_board: Vec<_> = fixed()
            .into_iter()
            .filter(|(thing, _)| !matches!(thing, Thing::Board | Thing::Breadboard))
            .collect();
        let mut clashes = Vec::new();
        for (n, (one, a)) in on_board.iter().enumerate() {
            for (other, b) in &on_board[n + 1..] {
                // Pins of a header touch, and rounding makes that a hair more.
                let shared = a.max.min(b.max) - a.min.max(b.min);
                if shared.min_element() > 0.01 {
                    clashes.push((*one, *other, shared));
                }
            }
            for screw in SCREWS {
                let at = board(screw.0, screw.1);
                let near = at.clamp(a.min.with_y(at.y), a.max.with_y(at.y));
                if near.distance(at) < 1.6 {
                    clashes.push((*one, Thing::Board, at));
                }
            }
        }
        assert!(clashes.is_empty(), "{clashes:#?}");
    }

    #[test]
    fn everything_can_be_pointed_at() {
        let project = include_str!("../../../examples/blink/blink.json");
        let scene = Scene::new(&Project::read(project).unwrap());
        let from_above = |at: Vec3| Ray {
            origin: at.with_y(100.0),
            direction: -Vec3::Y,
        };
        for (thing, body) in &scene.fixed {
            // The middle of the board has the chip on it, and of the
            // breadboard the gap; a wire hangs over some pins.
            if matches!(thing, Thing::Board) {
                continue;
            }
            let corner = body.min.lerp(body.max, 0.12);
            let (found, _) = scene.pick(&from_above(corner)).unwrap();
            assert!(
                found == *thing || matches!(found, Thing::Wire(_) | Thing::Hole(_)),
                "{found:?} instead of {thing:?}"
            );
        }
        let at = |name| terminal(Terminal::parse(name).unwrap());
        let hole = Terminal::parse("g27").unwrap();
        assert_eq!(
            scene.pick(&from_above(at("g27"))).unwrap().0,
            Thing::Hole(hole)
        );
        for part in 0..3 {
            let top = scene.top(Thing::Part(part)).unwrap();
            let found = scene.pick(&from_above(top)).unwrap().0;
            assert_eq!(found, Thing::Part(part));
        }
        let top = scene.top(Thing::Wire(1)).unwrap();
        assert_eq!(scene.pick(&from_above(top)).unwrap().0, Thing::Wire(1));
        let nowhere = from_above(Vec3::new(-50.0, 0.0, 0.0));
        assert_eq!(scene.pick(&nowhere), None);
    }

    #[test]
    fn a_ray_meets_a_body_or_not() {
        let body = Body {
            min: Vec3::ZERO,
            max: Vec3::ONE,
        };
        let down = |x| Ray {
            origin: Vec3::new(x, 5.0, 0.5),
            direction: -Vec3::Y,
        };
        assert_eq!(body.hit(&down(0.5)), Some(4.0));
        assert_eq!(body.hit(&down(1.5)), None);
    }
}

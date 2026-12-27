//! From a project to things on a desk.

use glam::{Quat, Vec2, Vec3};
use protobench_project::{Kind, LedColor, Paths, Project, Terminal};

use crate::{
    Ray,
    board::SCREW,
    decal::{BREADBOARD_SHEET, TINY},
    mesh::{Mesh, Paint},
    place::{
        BOARD, BOARD_TOP, BREADBOARD, BREADBOARD_SIZE, BREADBOARD_TOP, HEADER_TOP, board, hole_at,
        terminal,
    },
    route::{BARE, Ground, RADIUS, route},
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
    /// A large capacitor: the one before the regulator, or the one after.
    Capacitor {
        /// Before the regulator.
        input: bool,
    },
    /// The voltage regulator.
    Regulator,
    /// The chip that speaks USB.
    UsbChip,
    /// One of the tiny resistors and capacitors, counting from 0.
    Tiny(usize),
    /// A hole for a screw, counting from 0.
    Screw(usize),
    /// The six programming pins.
    Programming,
    /// The reset button.
    Reset,
    /// The LED on pin 13.
    BoardLed,
    /// The LED that shows there is power.
    PowerLed,
    /// An LED that blinks as data goes to the computer, or comes from it.
    SerialLed {
        /// To the computer.
        sends: bool,
    },
    /// The fuse of the USB socket.
    Fuse,
    /// The diode after the power jack.
    Diode,
    /// What picks between USB and the power jack.
    PowerSwitch,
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
    /// Which lamps each part of the project has, in the order of its branches.
    pub lamp_of: Vec<Vec<usize>>,
    /// What turns, and around where.
    pub(crate) spinners: Vec<Vec3>,
    /// Which of them each part of the project has, if any.
    pub spin_of: Vec<Option<usize>>,
    /// The cables of what stands on the desk.
    pub(crate) cables: Vec<Body>,
    /// The space of each part of the project.
    pub bodies: Vec<Body>,
    /// The space of everything on the board.
    fixed: Vec<(Thing, Body)>,
    /// The way current takes through each branch of each part.
    through: Vec<Vec<Vec<Vec3>>>,
    /// The path of each wire.
    wires: Vec<Vec<Vec3>>,
    /// How many of them are in the mesh.
    drawn: usize,
    /// How many buttons there are; they count from 0 in the project's order.
    pub buttons: usize,
}

/// What is no larger than this, in millimeters, is hard to point at.
const SMALL: f32 = 5.0;

/// Where screws go through the board, in mils.
pub(crate) const SCREWS: [(f32, f32); 4] = [
    (550.0, 100.0),
    (600.0, 2_000.0),
    (2_600.0, 1_400.0),
    (2_600.0, 300.0),
];

/// The board's LED is a lamp of every scene.
pub(crate) const BOARD_LED: usize = 0;

pub(crate) const LEAD: u32 = 0xc9_cb_cd;
pub(crate) const BLACK: u32 = 0x1d_1e_20;

/// A part by itself: one being carried, or shown in a list.
#[derive(Debug)]
pub struct Ghost {
    pub(crate) mesh: Mesh,
    /// The space it takes.
    pub body: Body,
}

impl Ghost {
    /// A part as it would be with its legs there. What cannot stay there is
    /// red.
    pub fn new(kind: Kind, legs: &[Terminal], fits: bool) -> Self {
        let mut scene = Scene::bare();
        scene.part(kind, legs);
        let mut mesh = scene.mesh;
        for vertex in &mut mesh.vertices {
            // It is no lamp and no button of the scene, and never fades.
            vertex.extra[1] = -1.0;
            vertex.extra[2] = -1.0;
            vertex.item = 1_000.0;
            if !fits {
                vertex.color = [0.75, 0.035, 0.03, 0.5];
                vertex.extra[0] = 0.0;
            }
        }
        Self {
            mesh,
            body: scene.bodies[0],
        }
    }

    /// Whether it would be inside one of these. Legs and skirts may touch.
    pub fn is_inside<'a>(&self, others: impl IntoIterator<Item = &'a Body>) -> bool {
        let own = self.body;
        others.into_iter().any(|other| {
            let deep = own.max.min(other.max) - own.min.max(other.min);
            deep.x > 2.0 && deep.z > 2.0
        })
    }
}

impl Scene {
    fn bare() -> Self {
        Self {
            mesh: Mesh::default(),
            lamps: Vec::new(),
            lamp_of: Vec::new(),
            spinners: Vec::new(),
            spin_of: Vec::new(),
            cables: Vec::new(),
            bodies: Vec::new(),
            fixed: fixed(),
            through: Vec::new(),
            wires: Vec::new(),
            drawn: 0,
            buttons: 0,
        }
    }

    /// Lays out a project.
    pub fn new(project: &Project) -> Self {
        let mut scene = Self::bare();
        scene.board();
        scene.mesh.item = 1;
        scene.breadboard();
        for part in &project.parts {
            scene.mesh.item += 1;
            scene.part(part.kind, &part.legs);
        }
        let mut ground = Ground::new();
        for (thing, body) in &scene.fixed {
            match thing {
                Thing::Breadboard => {}
                Thing::Board => ground.cover(body, 0.6, 2.8),
                Thing::Pin(_) | Thing::OtherPin(_) => ground.cover(body, 0.0, 16.0),
                _ => ground.cover(body, 0.6, 9.0),
            }
        }
        for body in &scene.bodies {
            ground.cover(body, 0.9, 30.0);
        }
        for cable in &scene.cables {
            ground.cover(cable, 0.4, 12.0);
        }
        let ends = project.wires.iter();
        let ends: Vec<_> = ends.map(|w| (terminal(w.from), terminal(w.to))).collect();
        scene.wires = route(&mut ground, &ends);
        let paths = Paths::new(project);
        for (wire, ends) in project.wires.iter().zip(ends) {
            scene.mesh.item += 1;
            let color = wire.color.strip_prefix('#').unwrap_or(&wire.color);
            let color = u32::from_str_radix(color, 16).unwrap_or(0x88_88_88) & 0xff_ff_ff;
            // Power has the colors everyone knows; signals keep their own.
            let color = match paths.pin(wire.from) {
                Some(Terminal::Ground) => 0x2b_2d_31,
                Some(Terminal::Five) => 0xd8_3a_34,
                _ => color,
            };
            scene.wire(ends, color);
        }
        scene
    }

    /// What a person means when they point along a ray: what it meets, or
    /// something too small to hit that is right beside it. `slack` is how far
    /// beside, in millimeters for each millimeter away.
    pub fn point(&self, ray: &Ray, slack: f32) -> Option<Thing> {
        let (thing, _) = self.pick(ray)?;
        if thing != Thing::Board {
            return Some(thing);
        }
        let small = self.fixed.iter().filter_map(|(thing, body)| {
            let size = body.max - body.min;
            if size.max_element() > SMALL {
                return None;
            }
            let middle = (body.min + body.max) / 2.0;
            let along = (middle - ray.origin).dot(ray.direction);
            let nearest = ray.origin + ray.direction * along;
            let aside = nearest.distance(nearest.clamp(body.min, body.max));
            (aside < slack * along).then_some((*thing, aside))
        });
        let nearest = small.min_by(|a, b| a.1.total_cmp(&b.1));
        Some(nearest.map_or(thing, |(thing, _)| thing))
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
        let screw = (thing == Thing::Board)
            .then(|| {
                let near = |(x, y): &(f32, f32)| board(*x, *y).distance(point) < SCREW;
                SCREWS.iter().position(near)
            })
            .flatten();
        let found = hole.map(Thing::Hole).or(screw.map(Thing::Screw));
        Some((found.unwrap_or(thing), point))
    }

    /// The space something takes. `None` for a wire, which has a path instead.
    pub fn body(&self, thing: Thing) -> Option<Body> {
        match thing {
            Thing::Part(n) => self.bodies.get(n).copied(),
            Thing::Wire(_) => None,
            Thing::Screw(n) => {
                let (x, y) = *SCREWS.get(n)?;
                let half = Vec3::new(SCREW, 0.0, SCREW);
                Some(Body {
                    min: board(x, y) - half - Vec3::Y * 1.6,
                    max: board(x, y) + half,
                })
            }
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

    /// The way current takes through a part, along one of its branches.
    pub fn part_path(&self, part: usize, branch: usize) -> Option<&[Vec3]> {
        self.through.get(part)?.get(branch).map(Vec::as_slice)
    }

    /// The top of the hole or the pin a terminal is.
    pub fn place(terminal: Terminal) -> Vec3 {
        crate::place::terminal(terminal)
    }

    /// Every pin of the board, and the top of each.
    pub fn board_pins(&self) -> impl Iterator<Item = (Thing, Vec3)> {
        self.fixed.iter().filter_map(|(thing, body)| {
            let pin = matches!(thing, Thing::Pin(_) | Thing::OtherPin(_));
            let middle = (body.min + body.max) / 2.0;
            pin.then(|| (*thing, middle.with_y(body.max.y)))
        })
    }

    /// Whether something stands on the desk in front of the breadboard.
    pub fn reaches_front(&self) -> bool {
        !self.cables.is_empty()
    }

    /// The hole of the breadboard nearest to a point of its top, if it is close.
    pub fn hole(point: Vec3) -> Option<Terminal> {
        hole_at(point)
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

    fn breadboard(&mut self) {
        let (w, d) = BREADBOARD_SIZE;
        let plastic = Paint::new(0xec_e9_e2, 0.55);
        let top = BREADBOARD + Vec3::new(w, BREADBOARD_TOP - 0.02, d);
        self.mesh.block(BREADBOARD, top, 0.35, &plastic);
        // The print starts where the bevel ends. Each point takes what the
        // sheet has for that very point: holes are where wires go in.
        let (left, right, back, front) = (0.35, w - 0.35, 0.35, d - 0.35);
        let flat = [(left, back), (left, front), (right, front), (right, back)].map(Vec2::from);
        let corners = flat.map(|p| BREADBOARD + Vec3::new(p.x, BREADBOARD_TOP, p.y));
        let uvs = flat.map(|p| BREADBOARD_SHEET.uv(p));
        self.mesh
            .face_with(&corners, &uvs, &Paint::new(0xff_ff_ff, 0.55));
    }

    fn part(&mut self, kind: Kind, legs: &[Terminal]) {
        let at: Vec<Vec3> = legs.iter().map(|leg| terminal(*leg)).collect();
        let [a, b] = [at[0], at[at.len() - 1]];
        let (lamps, spinners) = (self.lamps.len(), self.spinners.len());
        let body = match kind {
            Kind::Resistor { ohms } => self.resistor(a, b, ohms),
            Kind::Led { color } => self.led(a, b, color),
            Kind::Button => self.button(a, b),
            Kind::Diode => self.diode(a, b),
            Kind::Switch { closed } => self.switch(a, b, closed),
            Kind::LightSensor { .. } => self.light_sensor(a, b),
            Kind::Buzzer => self.buzzer(a, b),
            Kind::Potentiometer { .. } => self.potentiometer(&at),
            Kind::Capacitor { .. } => self.ceramic(&at),
            Kind::Electrolytic { farads } => self.electrolytic(&at, farads),
            Kind::Transistor => self.transistor(&at),
            Kind::TemperatureSensor { .. } => self.thermistor(&at),
            Kind::DistanceSensor { .. } => self.ranger(&at),
            Kind::MotionSensor { .. } => self.motion(&at),
            Kind::RgbLed => self.rgb(&at),
            Kind::SevenSegment => self.digit(&at),
            Kind::Servo => self.servo(&at),
            Kind::Motor => self.motor(&at),
            Kind::Relay => self.relay(&at),
        };
        let height = match kind {
            Kind::Led { .. } | Kind::RgbLed => 7.5,
            Kind::LightSensor { .. } | Kind::Capacitor { .. } | Kind::DistanceSensor { .. } => 4.0,
            Kind::TemperatureSensor { .. } | Kind::Transistor => 5.5,
            Kind::Potentiometer { .. } | Kind::Electrolytic { .. } => 2.0,
            _ => 1.6,
        };
        let is_away = matches!(kind, Kind::Servo | Kind::Motor | Kind::MotionSensor { .. });
        let inside = ((body.min + body.max) / 2.0).with_y(body.max.y * 0.5);
        let way = |&(from, to): &(usize, usize)| {
            let (from, to) = (at[from], at[to]);
            let up = |end: Vec3, height: f32| end + Vec3::Y * height;
            if is_away {
                let edge = |end: Vec3| Vec3::new(end.x, 13.0, inside.z - 14.0);
                return vec![
                    from,
                    up(from, 12.0),
                    edge(from),
                    inside,
                    edge(to),
                    up(to, 12.0),
                    to,
                ];
            }
            vec![from, up(from, height), up(to, height), to]
        };
        self.through.push(kind.branches().iter().map(way).collect());
        self.lamp_of.push((lamps..self.lamps.len()).collect());
        self.spin_of
            .push((spinners < self.spinners.len()).then_some(spinners));
        self.bodies.push(body);
    }

    /// The two bent leads of a part that lies down, up to its body.
    fn leads(&mut self, a: Vec3, b: Vec3, height: f32, half: f32) {
        let along = (b - a).normalize_or(Vec3::X);
        let center = ((a + b) / 2.0).with_y(height);
        let lead = Paint::metal(LEAD, 0.35);
        for (end, way) in [(a, 1.0), (b, -1.0)] {
            let path = [
                end - Vec3::Y * 2.0,
                end + Vec3::Y * 0.7,
                end + Vec3::Y * 1.2 + along * way * 0.12,
                end.with_y(height) + along * way * 0.5,
                center - along * way * half,
            ];
            self.mesh.tube(&path, 0.27, 10, &lead);
        }
    }

    fn diode(&mut self, a: Vec3, b: Vec3) -> Body {
        let along = (b - a).normalize_or(Vec3::X);
        let center = (a + b) / 2.0 + Vec3::Y * 1.5;
        self.leads(a, b, center.y, 1.9);
        let glass = Paint::new(0xc2_57_2a, 0.18);
        let shape = [
            (0.0, 0.3),
            (0.1, 0.85),
            (0.35, 1.0),
            (3.75, 1.0),
            (4.0, 0.85),
            (4.1, 0.3),
        ];
        let base = center - along * 2.05;
        self.mesh.lathe(base, along, &shape, 24, &glass);
        // The band is on the side current comes out of.
        let band = [(2.75, 0.9), (2.75, 1.03), (3.5, 1.03), (3.5, 0.9)];
        let black = Paint::new(BLACK, 0.4);
        self.mesh.lathe(base, along, &band, 24, &black);
        let reach = along.abs() * 2.2 + Vec3::splat(1.1);
        Body {
            min: center - reach,
            max: center + reach,
        }
    }

    fn switch(&mut self, a: Vec3, b: Vec3, closed: bool) -> Body {
        let center = (a + b) / 2.0;
        let along = (b - a).normalize_or(Vec3::X);
        let turn = Quat::from_rotation_arc(Vec3::X, along);
        self.pins(&[a, b], 1.2);
        let steel = Paint::metal(0xcf_d2_d5, 0.28);
        let half = Vec3::new(4.3, 1.7, 1.9);
        self.mesh
            .block_at(center + Vec3::Y * 2.7, half, 0.3, turn, &steel);
        let slot = Vec3::new(2.6, 0.03, 0.95);
        let dark = Paint::new(0x0c_0c_0d, 0.9);
        self.mesh
            .block_at(center + Vec3::Y * 4.4, slot, 0.0, turn, &dark);
        let side = if closed { 1.25 } else { -1.25 };
        let lever = center + along * side + Vec3::Y * 5.6;
        let black = Paint::new(0x24_25_28, 0.45);
        self.mesh
            .block_at(lever, Vec3::new(1.1, 1.3, 0.85), 0.2, turn, &black);
        // A dot on the side where it is on.
        let green = Paint::new(0x35_c7_59, 0.4);
        let dot = [(0.0, 0.42), (0.03, 0.0)];
        self.mesh.lathe(
            center + along * 3.5 + Vec3::Y * 4.4,
            Vec3::Y,
            &dot,
            16,
            &green,
        );
        let reach = along.abs() * 2.4 + Vec3::new(1.9, 0.0, 1.9);
        Body {
            min: center - reach,
            max: center + reach + Vec3::Y * 6.9,
        }
    }

    fn light_sensor(&mut self, a: Vec3, b: Vec3) -> Body {
        let center = (a + b) / 2.0;
        self.pins(&[a, b], 3.6);
        let clay = Paint::new(0xd8_b9_85, 0.5);
        self.mesh
            .post(center + Vec3::Y * 3.5, 2.6, 1.9, 0.25, &clay);
        let top = center + Vec3::Y * 5.42;
        let film = [(0.0, 2.25), (0.02, 0.0)];
        let orange = Paint::new(0xc4_52_1e, 0.3);
        self.mesh.lathe(top, Vec3::Y, &film, 28, &orange);
        // The track that feels the light, back and forth.
        let cream = Paint::new(0xef_e3_c4, 0.45);
        for line in -3..=3_i8 {
            let z = f32::from(line) * 0.55;
            let half = (1.9_f32 * 1.9 - z * z).max(0.1).sqrt() * 0.86;
            let at = top + Vec3::new(0.0, 0.03, z);
            self.mesh
                .block_at(at, Vec3::new(half, 0.03, 0.11), 0.0, Quat::IDENTITY, &cream);
        }
        Body {
            min: center - Vec3::new(2.6, 0.0, 2.6),
            max: center + Vec3::new(2.6, 5.6, 2.6),
        }
    }

    fn buzzer(&mut self, a: Vec3, b: Vec3) -> Body {
        let center = (a + b) / 2.0;
        self.pins(&[a, b], 1.0);
        let black = Paint::new(0x1f_20_23, 0.42);
        let shape = [
            (0.0, 0.0),
            (0.0, 5.0),
            (0.4, 5.2),
            (7.0, 5.2),
            (7.5, 4.8),
            (7.5, 1.35),
            (6.4, 1.2),
            (6.4, 0.0),
        ];
        let base = center + Vec3::Y * 0.6;
        self.mesh.lathe(base, Vec3::Y, &shape, 40, &black);
        let ring = [(7.52, 4.2), (7.54, 4.2), (7.54, 3.95), (7.52, 3.95)];
        let gray = Paint::new(0x5b_5d_62, 0.5);
        self.mesh.lathe(base, Vec3::Y, &ring, 40, &gray);
        // Plus, over the leg it goes in by.
        let along = (b - a).normalize_or(Vec3::X);
        let mark = base - along * 3.0 + Vec3::Y * 7.52;
        let white = Paint::new(0xe8_e8_ea, 0.5);
        for half in [Vec3::new(0.6, 0.02, 0.13), Vec3::new(0.13, 0.02, 0.6)] {
            self.mesh.block_at(mark, half, 0.0, Quat::IDENTITY, &white);
        }
        Body {
            min: center - Vec3::new(5.2, 0.0, 5.2),
            max: center + Vec3::new(5.2, 8.1, 5.2),
        }
    }

    fn resistor(&mut self, a: Vec3, b: Vec3, ohms: f64) -> Body {
        let along = (b - a).normalize_or(Vec3::X);
        let center = (a + b) / 2.0 + Vec3::Y * 1.5;
        self.leads(a, b, center.y, 2.9);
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
                LedColor::White => 0xd4_da_e2,
            },
            0.16,
        );
        paint.lamp = Some(self.lamps.len());
        self.dome(base, &paint);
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

    /// Draws the next wire, whose path is known.
    fn wire(&mut self, (from, to): (Vec3, Vec3), color: u32) {
        let pin = Paint::metal(LEAD, 0.35);
        for end in [from, to] {
            let path = [end - Vec3::Y * 2.0, end + Vec3::Y * (BARE + 0.1)];
            self.mesh.tube(&path, 0.32, 10, &pin);
        }
        let path = &self.wires[self.drawn];
        self.mesh.tube(path, RADIUS, 14, &Paint::new(color, 0.42));
        // The cut of the insulation, at both ends.
        for (end, next) in [(0, 1), (path.len() - 1, path.len() - 2)] {
            let out = (path[end] - path[next]).normalize_or(-Vec3::Y);
            let cut = [(0.0, RADIUS), (0.01, 0.0)];
            self.mesh
                .lathe(path[end], out, &cut, 14, &Paint::new(color, 0.6));
        }
        self.drawn += 1;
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
        (Thing::Usb, 69.0, 1_500.0, 8.0, 11.0, 6.1),
        (Thing::PowerJack, 193.0, 300.0, 6.7, 10.8, 4.5),
        (Thing::Chip, 1_830.0, 730.0, 18.0, 7.7, 4.6),
        (Thing::Crystal, 850.0, 1_230.0, 5.0, 3.4, 2.1),
        (
            Thing::Capacitor { input: true },
            690.0,
            600.0,
            3.2,
            5.9,
            3.2,
        ),
        (
            Thing::Capacitor { input: false },
            690.0,
            340.0,
            3.2,
            5.9,
            3.2,
        ),
        (Thing::Regulator, 970.0, 440.0, 3.2, 1.7, 1.8),
        (Thing::UsbChip, 840.0, 1_600.0, 3.0, 1.0, 3.0),
        (
            Thing::SerialLed { sends: true },
            1_100.0,
            1_540.0,
            1.0,
            0.9,
            0.5,
        ),
        (
            Thing::SerialLed { sends: false },
            1_100.0,
            1_470.0,
            1.0,
            0.9,
            0.5,
        ),
        (Thing::Fuse, 485.0, 1_290.0, 2.3, 1.1, 1.7),
        (Thing::Diode, 455.0, 800.0, 2.7, 2.2, 1.4),
        (Thing::PowerSwitch, 980.0, 650.0, 2.5, 1.6, 3.1),
        (Thing::Programming, 2_550.0, 1_100.0, 2.6, 8.4, 3.9),
        (Thing::Reset, 230.0, 1_950.0, 3.0, 4.4, 3.0),
        (Thing::BoardLed, 1_100.0, 1_660.0, 1.0, 0.9, 0.5),
        (Thing::PowerLed, 2_480.0, 1_640.0, 1.0, 0.9, 0.5),
    ] {
        all.push((thing, around(board(x, y), Vec3::new(w, h, d))));
    }
    for (n, (x, y, _)) in TINY.into_iter().enumerate() {
        all.push((
            Thing::Tiny(n),
            around(board(x, y), Vec3::new(0.85, 0.75, 0.45)),
        ));
    }
    let pin = Vec3::new(1.27, HEADER_TOP - BOARD_TOP, 1.27);
    for (x, y, name) in [
        (740.0, 2_000.0, "SCL"),
        (840.0, 2_000.0, "SDA"),
        (940.0, 2_000.0, "AREF"),
        (1_040.0, 2_000.0, "GND 3"),
        (1_100.0, 100.0, "NC"),
        (1_200.0, 100.0, "IOREF"),
        (1_300.0, 100.0, "RST"),
        (1_400.0, 100.0, "3V3"),
        (1_700.0, 100.0, "GND 2"),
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
pub(crate) fn light(color: LedColor) -> Vec3 {
    match color {
        LedColor::Red => Vec3::new(1.0, 0.05, 0.03),
        LedColor::Yellow => Vec3::new(1.0, 0.52, 0.05),
        LedColor::Green => Vec3::new(0.12, 1.0, 0.16),
        LedColor::Blue => Vec3::new(0.10, 0.26, 1.0),
        LedColor::White => Vec3::new(0.50, 0.56, 0.62),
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
    fn the_holes_are_printed_where_wires_go_in() {
        let mut scene =
            Scene::new(&Project::read(include_str!("../../../examples/blink/blink.json")).unwrap());
        scene.mesh = Mesh::default();
        scene.breadboard();
        let printed = scene.mesh.vertices.iter();
        let printed: Vec<_> = printed.filter(|v| v.uv != crate::mesh::WHITE).collect();
        assert_eq!(printed.len(), 4);
        for vertex in printed {
            let at = Vec3::from(vertex.position) - BREADBOARD;
            let uv = BREADBOARD_SHEET.uv(Vec2::new(at.x, at.z));
            assert!((uv[0] - vertex.uv[0]).abs() < 1e-5);
            assert!((uv[1] - vertex.uv[1]).abs() < 1e-5);
        }
    }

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

    #[test]
    fn every_tiny_thing_can_be_pointed_at() {
        let scene =
            Scene::new(&Project::read(include_str!("../../../examples/blink/blink.json")).unwrap());
        for (thing, body) in fixed() {
            let middle = (body.min + body.max) / 2.0;
            let small = (body.max - body.min).max_element() < SMALL;
            if !small || matches!(thing, Thing::Board) {
                continue;
            }
            let eye = middle + Vec3::new(-40.0, 190.0, 120.0);
            let toward = |at: Vec3| Ray {
                origin: eye,
                direction: (at - eye).normalize(),
            };
            let on = scene.point(&toward(middle.with_y(body.max.y)), 0.0);
            assert_eq!(on, Some(thing));
        }
        // Beside a resistor, over the bare board: it is what was meant.
        let body = scene.body(Thing::Tiny(6)).unwrap();
        let beside = Vec3::new(body.min.x - 0.7, BOARD_TOP, body.max.z);
        let ray = Ray {
            origin: beside + Vec3::Y * 200.0,
            direction: -Vec3::Y,
        };
        assert_eq!(scene.point(&ray, 0.0), Some(Thing::Board));
        assert_eq!(scene.point(&ray, 0.006), Some(Thing::Tiny(6)));
    }
}

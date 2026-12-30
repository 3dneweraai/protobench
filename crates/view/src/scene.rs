//! From a project to things on a desk.

use glam::{Quat, Vec2, Vec3};
use protobench_project::{Kind, LedColor, Part, Paths, Project, Terminal, Wire};

use crate::{
    Ray,
    board::SCREW,
    decal::{BREADBOARD_SHEET, TINY},
    desk::{self, Standing},
    mesh::{Mesh, Paint},
    place::{
        BOARD, BOARD_TOP, BREADBOARD, BREADBOARD_SIZE, BREADBOARD_TOP, HEADER_TOP, board,
        board_pins, hole_at, terminal,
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
    /// The end of a loose leg.
    Leg {
        /// Of which part of the project, by index.
        part: usize,
        /// Which of its legs.
        leg: usize,
    },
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
        // One that goes straight down goes to no side: a side it is right
        // over would be nothing divided by nothing.
        let still = ray.direction.abs().cmplt(Vec3::splat(1e-9));
        let direction = Vec3::select(still, Vec3::splat(1e-9), ray.direction);
        let near = (self.min - ray.origin) / direction;
        let far = (self.max - ray.origin) / direction;
        let enter = near.min(far).max_element();
        let leave = near.max(far).min_element();
        (enter <= leave && leave > 0.0).then_some(enter)
    }

    /// The same space, turned around a point of the desk by so many quarters.
    fn turned(self, around: Vec3, turn: u8) -> Self {
        let [a, b] = [self.min, self.max].map(|at| around + desk::quarter(at - around, turn));
        Self {
            min: a.min(b),
            max: a.max(b),
        }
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
    /// Where each key of each keypad is, sixteen to a keypad.
    pub(crate) key_bodies: Vec<Body>,
    /// The first key of each part of the project that is a keypad.
    pub keys_of: Vec<Option<usize>>,
    /// How many displays there are.
    pub(crate) screens: usize,
    /// Which of them each part of the project is, if it is one.
    pub screen_of: Vec<Option<usize>>,
    /// How many displays of dots that shine there are.
    pub(crate) panels: usize,
    /// Which of them each part of the project is, if it is one.
    pub panel_of: Vec<Option<usize>>,
    /// The cables of what stands on the desk.
    pub(crate) cables: Vec<Body>,
    /// The way of each thread of the last cable.
    pub(crate) threads: Vec<Vec<Vec3>>,
    /// The room taken on the desk, by what is already there.
    pub(crate) desk: Vec<Body>,
    /// Where each part stands on the desk, if it does.
    stands: Vec<Standing>,
    /// The part being drawn has its legs on the desk.
    pub(crate) is_loose: bool,
    /// How many quarters the part being drawn is turned by at the end of its
    /// cable.
    pub(crate) facing: u8,
    /// The room it takes there, when it is turned, for its cable to go around.
    pub(crate) own: Option<Body>,
    /// How much of the mesh there was when that cable was done.
    pub(crate) after_cable: usize,
    /// The ends of all loose legs: whose, which, and where.
    tips: Vec<Tip>,
    has_breadboard: bool,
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

/// The color a wire is drawn in: power has the colors everyone knows, and
/// signals keep their own.
pub fn shown_color(wire: &Wire, paths: &Paths) -> u32 {
    let color = wire.color.strip_prefix('#').unwrap_or(&wire.color);
    let color = u32::from_str_radix(color, 16).unwrap_or(0x88_88_88) & 0xff_ff_ff;
    match paths.pin(wire.from) {
        // Not quite black, to be seen on a dark desk.
        Some(Terminal::Ground) => 0x4b_4e_56,
        Some(Terminal::Five) => 0xd8_3a_34,
        _ => color,
    }
}

/// How much of a scene there was at some point.
struct Drawn {
    vertices: usize,
    lamps: usize,
    spinners: usize,
    keys: usize,
}

/// The end of a loose leg.
#[derive(Debug, Clone, Copy)]
struct Tip {
    part: usize,
    leg: usize,
    end: Terminal,
    at: Vec3,
}

/// How far around the end of a leg a hand finds it.
const EYE: f32 = 2.0;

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
    /// Where it stands on the desk, if it does.
    stand: Option<Vec3>,
}

/// The room a part takes when it lies on the desk, legs and all, around where
/// it stands.
pub(crate) fn footprint(kind: Kind, turn: u8) -> Body {
    let mut scene = Scene::bare();
    let tips = scene.lying(kind, Vec3::ZERO, turn);
    let mut foot = scene.bodies[0];
    let eye = Vec3::new(1.5, 0.0, 1.5);
    for tip in tips {
        foot.min = foot.min.min(tip - eye);
        foot.max = foot.max.max(tip + eye);
    }
    foot
}

impl Ghost {
    /// A part as it would be with its legs there. What cannot stay there is
    /// red. `beside` is the room already taken on the desk.
    pub fn new(kind: Kind, legs: &[Terminal], fits: bool, beside: &[Body]) -> Self {
        Self::turned(kind, legs, 0, fits, beside)
    }

    /// The same, for what is on a cable, turned on the desk by so many
    /// quarters. What goes in the breadboard is turned by its legs alone.
    pub fn turned(kind: Kind, legs: &[Terminal], turn: u8, fits: bool, beside: &[Body]) -> Self {
        let mut scene = Scene::bare();
        scene.desk = beside.to_vec();
        let holes: Vec<Vec3> = legs.iter().map(|leg| terminal(*leg)).collect();
        let stand = kind
            .stands_apart()
            .then(|| desk::spot(kind, &holes, turn, beside));
        scene.facing = turn;
        scene.part(kind, &holes, stand);
        Self::of(scene, stand, fits)
    }

    /// A part lying on the desk, in the free place nearest to a point of it.
    pub fn loose(kind: Kind, near: Vec3, turn: u8, beside: &[Body]) -> Self {
        let foot = footprint(kind, turn);
        let stand = desk::free(&foot, near.with_y(0.0), beside);
        let mut scene = Scene::bare();
        scene.lying(kind, stand, turn);
        Self::of(scene, Some(stand), true)
    }

    /// Several parts as they would be with their legs where they say, or
    /// lying where they stand, and the wires among them, each with its ends
    /// and its color. All of it is drawn `by` that far from there: over
    /// nothing they could be plugged in.
    pub fn together(
        parts: &[Part],
        wires: &[([Terminal; 2], u32)],
        by: Vec3,
        fits: bool,
        has_breadboard: bool,
    ) -> Self {
        let mut scene = Scene::bare();
        scene.has_breadboard = has_breadboard;
        #[allow(clippy::cast_possible_truncation)]
        let left = |part: &Part| part.stand.map(|[x, z]| Vec3::new(x as f32, 0.0, z as f32));
        for (n, part) in parts.iter().enumerate() {
            scene.put(n, part, left(part));
        }
        if !wires.is_empty() {
            scene.run(wires);
        }
        let mut all = scene.bodies.clone().into_iter();
        let body = all.next().map(|first| {
            all.fold(first, |room, body| Body {
                min: room.min.min(body.min),
                max: room.max.max(body.max),
            })
        });
        let mut ghost = Self::of(scene, None, fits);
        for vertex in &mut ghost.mesh.vertices {
            vertex.position = (Vec3::from(vertex.position) + by).into();
        }
        ghost.body = body.map_or(ghost.body, |body| Body {
            min: body.min + by,
            max: body.max + by,
        });
        ghost
    }

    fn of(scene: Scene, stand: Option<Vec3>, fits: bool) -> Self {
        let mut mesh = scene.mesh;
        for vertex in &mut mesh.vertices {
            // It is no lamp and no button of the scene, and never fades.
            vertex.extra[1] = -1.0;
            vertex.extra[2] = -1.0;
            vertex.item = 1_000.0;
            vertex.uv = crate::lcd::blank(vertex.uv);
            if !fits {
                vertex.color = [0.75, 0.035, 0.03, 0.5];
                vertex.extra[0] = 0.0;
            }
        }
        let nothing = Body {
            min: Vec3::ZERO,
            max: Vec3::ZERO,
        };
        Self {
            mesh,
            body: scene.bodies.first().copied().unwrap_or(nothing),
            stand,
        }
    }

    /// Where it stands on the desk, for the project to remember.
    pub fn stand(&self) -> Option<[f64; 2]> {
        self.stand.map(|at| [f64::from(at.x), f64::from(at.z)])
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
            key_bodies: Vec::new(),
            keys_of: Vec::new(),
            screens: 0,
            screen_of: Vec::new(),
            panels: 0,
            panel_of: Vec::new(),
            cables: Vec::new(),
            threads: Vec::new(),
            desk: Vec::new(),
            stands: Vec::new(),
            is_loose: false,
            facing: 0,
            own: None,
            after_cable: 0,
            tips: Vec::new(),
            has_breadboard: true,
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
        scene.has_breadboard = project.breadboard;
        if project.breadboard {
            scene.breadboard();
        } else {
            scene.fixed.retain(|(thing, _)| *thing != Thing::Breadboard);
        }
        let stands = desk::arrange(&project.parts, &scene.base());
        let taken = |n: usize| stands[n].map(|(_, body)| body);
        for (n, part) in project.parts.iter().enumerate() {
            scene.mesh.item += 1;
            let others = (0..stands.len()).filter(|other| *other != n);
            scene.desk = others.filter_map(taken).collect();
            scene.put(n, part, stands[n].map(|(at, _)| at));
        }
        scene.stands = stands;
        let paths = Paths::new(project);
        let wires = project.wires.iter();
        let wires = wires.map(|wire| ([wire.from, wire.to], shown_color(wire, &paths)));
        scene.run(&wires.collect::<Vec<_>>());
        scene
    }

    /// Draws a part of a project where it is, or where it stands.
    fn put(&mut self, n: usize, part: &Part, stand: Option<Vec3>) {
        if !part.is_loose() {
            let holes: Vec<Vec3> = part.legs.iter().map(|leg| terminal(*leg)).collect();
            self.facing = part.turn;
            self.part(part.kind, &holes, stand);
            return;
        }
        let ends = self.lying(part.kind, stand.unwrap_or_default(), part.turn);
        let tips = part.legs.iter().zip(ends).enumerate();
        self.tips.extend(tips.map(|(leg, (end, at))| Tip {
            part: n,
            leg,
            end: *end,
            at,
        }));
    }

    /// Draws wires between these ends, each of its color, around what is
    /// there.
    fn run(&mut self, wires: &[([Terminal; 2], u32)]) {
        // What is there only matters to what goes around it.
        if wires.is_empty() {
            return;
        }
        let mut ground = Ground::new(self.has_breadboard);
        for (thing, body) in &self.fixed {
            match thing {
                Thing::Breadboard => {}
                Thing::Board => ground.cover(body, 0.6, 2.8),
                Thing::Pin(_) | Thing::OtherPin(_) => ground.cover(body, 0.0, 16.0),
                _ => ground.cover(body, 0.6, 9.0),
            }
        }
        for body in &self.bodies {
            ground.cover(body, 0.9, 30.0);
        }
        for cable in &self.cables {
            ground.cover(cable, 0.4, 12.0);
        }
        for tip in &self.tips {
            // Their bare metal, up to the part: a wire over it would look joined.
            let eye = Vec3::new(1.2, 0.6, 1.2);
            let part = self.bodies[tip.part];
            let root = tip.at.clamp(part.min, part.max).with_y(tip.at.y);
            let body = Body {
                min: tip.at.min(root) - eye,
                max: tip.at.max(root) + eye,
            };
            ground.cover(&body, 1.2, 30.0);
        }
        let end = |t: Terminal| match t {
            // It starts at the end of the leg, and not on a pin over a hole.
            Terminal::Loose(_) => self.place(t) - Vec3::Y * BARE,
            _ => terminal(t),
        };
        let ends: Vec<_> = wires.iter().map(|([a, b], _)| (end(*a), end(*b))).collect();
        self.wires = route(&mut ground, &ends);
        for (ends, color) in wires {
            self.mesh.item += 1;
            self.wire(*ends, *color);
        }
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
        let parts = parts.map(|(n, body)| (Thing::Part(n), *body));
        let fixed = self.fixed.iter().copied();
        let tips = self.tips.iter().map(|tip| (tip.thing(), tip.body()));
        let solid = parts
            .chain(fixed)
            .chain(tips)
            .filter_map(|(thing, body)| Some((thing, body.hit(ray)?)));
        // The end of a leg wins over a wire that passes by.
        let solid = solid.map(|(thing, along)| match thing {
            Thing::Leg { .. } => (thing, along - 3.0),
            _ => (thing, along),
        });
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
            Thing::Leg { .. } => {
                let tip = self.tips.iter().find(|tip| tip.thing() == thing);
                tip.map(Tip::body)
            }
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

    /// The top of the hole or the pin a terminal is, or the end of a loose leg.
    pub fn place(&self, end: Terminal) -> Vec3 {
        let tip = self.tips.iter().find(|tip| tip.end == end);
        tip.map_or_else(|| terminal(end), |tip| tip.at)
    }

    /// Every loose leg, and where its end is.
    pub fn loose_legs(&self) -> impl Iterator<Item = (Thing, Vec3)> {
        self.tips.iter().map(|tip| (tip.thing(), tip.at))
    }

    /// The loose leg nearest to a point of the desk, if it is close.
    pub fn leg_near(&self, point: Vec3) -> Option<Terminal> {
        let far = |tip: &Tip| (tip.at - point).with_y(0.0).length();
        let near = self.tips.iter().map(|tip| (tip.end, far(tip)));
        let near = near.filter(|(_, far)| *far < 2.0 * EYE);
        near.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(end, _)| end)
    }

    /// Whether there is a breadboard on the desk.
    pub fn has_breadboard(&self) -> bool {
        self.has_breadboard
    }

    /// What is always on the desk: the board, and the breadboard if any.
    fn base(&self) -> Vec<Body> {
        let mut all = vec![Body {
            // With its sockets, that stick out.
            min: Vec3::new(-7.0, 0.0, 0.0),
            max: Vec3::new(BOARD.0, 20.0, BOARD.1),
        }];
        let is_breadboard = |(thing, _): &&(Thing, Body)| *thing == Thing::Breadboard;
        all.extend(
            self.fixed
                .iter()
                .filter(is_breadboard)
                .map(|(_, body)| *body),
        );
        all
    }

    /// Every pin of the board, and the top of each.
    pub fn board_pins(&self) -> impl Iterator<Item = (Thing, Vec3)> {
        self.fixed.iter().filter_map(|(thing, body)| {
            let pin = matches!(thing, Thing::Pin(_) | Thing::OtherPin(_));
            let middle = (body.min + body.max) / 2.0;
            pin.then(|| (*thing, middle.with_y(body.max.y)))
        })
    }

    /// The room taken on the desk, without that of a part.
    pub fn standing(&self, except: Option<usize>) -> Vec<Body> {
        self.standing_without(except.as_slice())
    }

    /// The room taken on the desk, without that of these parts.
    pub fn standing_without(&self, except: &[usize]) -> Vec<Body> {
        let stands = self.stands.iter().enumerate();
        let others = stands.filter(|(n, _)| !except.contains(n));
        let others = others.filter_map(|(_, stand)| stand.map(|(_, body)| body));
        self.base().into_iter().chain(others).collect()
    }

    /// Where a part stands on the desk, for the project to remember. `None`
    /// for one that is in the breadboard or in the pins of the board.
    pub fn stand(&self, part: usize) -> Option<[f64; 2]> {
        let (at, _) = (*self.stands.get(part)?)?;
        Some([f64::from(at.x), f64::from(at.z)])
    }

    /// The room a part takes on the desk, if it stands there.
    pub fn foot(&self, part: usize) -> Option<Body> {
        self.stands.get(part)?.map(|(_, body)| body)
    }

    /// The room of all there is: the boards, every part where it is, every
    /// wire and cable.
    pub fn extent(&self) -> Body {
        let stands = self.stands.iter().flatten().map(|(_, body)| *body);
        let bodies = self.base().into_iter().chain(self.bodies.iter().copied());
        let bodies = bodies.chain(stands).chain(self.cables.iter().copied());
        let points = bodies.flat_map(|body| [body.min, body.max]);
        let wires = self.wires.iter().chain(&self.threads).flatten().copied();
        let all = points.chain(wires).filter(|point| point.is_finite());
        all.fold(None, |room: Option<Body>, point| {
            Some(room.map_or(
                Body {
                    min: point,
                    max: point,
                },
                |room| Body {
                    min: room.min.min(point),
                    max: room.max.max(point),
                },
            ))
        })
        .unwrap_or(Body {
            min: Vec3::ZERO,
            max: Vec3::new(BOARD.0, 20.0, BOARD.1),
        })
    }

    /// Whether something stands on the desk in front of the boards.
    pub fn reaches_front(&self) -> bool {
        let mut stands = self.stands.iter().flatten();
        stands.any(|(_, body)| body.max.z > BOARD.1 + 14.0)
    }

    /// The hole of the breadboard nearest to a point of its top, if it is close.
    pub fn hole(&self, point: Vec3) -> Option<Terminal> {
        hole_at(point).filter(|_| self.has_breadboard)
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

    /// A part that lies on the desk. Answers the ends of its legs.
    fn lying(&mut self, kind: Kind, stand: Vec3, turn: u8) -> Vec<Vec3> {
        let legs = desk::loose_legs(kind, stand, turn);
        let before = self.drawn_so_far();
        self.is_loose = true;
        self.facing = 0;
        self.part(kind, &legs, Some(stand));
        self.is_loose = false;
        let body = self.bodies[self.bodies.len() - 1];
        let mut ends = self.tips(kind, &legs, &body);
        if kind.stands_apart() && !turn.is_multiple_of(4) {
            // Its legs come with it: the whole of it turns.
            self.turn_since(&before, stand, turn);
            let last = self.bodies.len() - 1;
            self.bodies[last] = self.bodies[last].turned(stand, turn);
            if let Some(cable) = self.cables.last_mut() {
                *cable = cable.turned(stand, turn);
            }
            let around = |at: &mut Vec3| *at = stand + desk::quarter(*at - stand, turn);
            ends.iter_mut().for_each(around);
            let ways = self.through.last_mut().into_iter().flatten().flatten();
            ways.for_each(around);
        }
        // Current comes in by the end of one leg and leaves by another.
        let ways = self.through.last_mut().into_iter().flatten();
        for (way, (from, to)) in ways.zip(kind.branches()) {
            way.insert(0, ends[*from]);
            way.push(ends[*to]);
        }
        ends
    }

    /// How much there is of all that a part adds to.
    fn drawn_so_far(&self) -> Drawn {
        Drawn {
            vertices: self.mesh.vertices.len(),
            lamps: self.lamps.len(),
            spinners: self.spinners.len(),
            keys: self.key_bodies.len(),
        }
    }

    /// Turns what was drawn since then around a point of the desk.
    fn turn_since(&mut self, before: &Drawn, around: Vec3, turn: u8) {
        let turned = |at: Vec3| around + desk::quarter(at - around, turn);
        for vertex in &mut self.mesh.vertices[before.vertices..] {
            vertex.position = turned(vertex.position.into()).into();
            vertex.normal = desk::quarter(vertex.normal.into(), turn).into();
        }
        for lamp in &mut self.lamps[before.lamps..] {
            lamp.at = turned(lamp.at);
        }
        for pivot in &mut self.spinners[before.spinners..] {
            *pivot = turned(*pivot);
        }
        for key in &mut self.key_bodies[before.keys..] {
            *key = key.turned(around, turn);
        }
    }

    fn part(&mut self, kind: Kind, at: &[Vec3], stand: Option<Vec3>) {
        let stand = stand.unwrap_or_default();
        let facing = if kind.stands_apart() {
            self.facing % 4
        } else {
            0
        };
        self.facing = facing;
        self.own = desk::taken(kind, stand, facing).filter(|_| facing > 0);
        let mut before = self.drawn_so_far();
        let [a, b] = [at[0], at[at.len() - 1]];
        let (lamps, spinners) = (self.lamps.len(), self.spinners.len());
        let (screens, panels) = (self.screens, self.panels);
        let keys = self.key_bodies.len();
        let body = match kind {
            Kind::Resistor { ohms } => self.resistor(a, b, ohms),
            Kind::Led { color } => self.led(a, b, color),
            Kind::Button => self.button(a, b),
            Kind::Diode => self.diode(a, b),
            Kind::Switch { closed } => self.switch(a, b, closed),
            Kind::LightSensor { .. } => self.light_sensor(a, b),
            Kind::Buzzer => self.buzzer(a, b, false),
            Kind::PassiveBuzzer => self.buzzer(a, b, true),
            Kind::Potentiometer { .. } => self.potentiometer(at),
            Kind::Capacitor { .. } => self.ceramic(at),
            Kind::Electrolytic { farads } => self.electrolytic(at, farads),
            Kind::Transistor => self.transistor(at),
            Kind::TemperatureSensor { .. } => self.thermistor(at),
            Kind::DistanceSensor { .. } => self.ranger(at),
            Kind::MotionSensor { .. } => self.motion(at, stand),
            Kind::RgbLed => self.rgb(at),
            Kind::SevenSegment => self.digit(at),
            Kind::Servo => self.servo(at, stand),
            Kind::Motor => self.motor(at, stand),
            Kind::Relay => self.relay(at),
            Kind::Lcd => self.lcd(at, stand),
            Kind::Oled => self.oled(at, stand),
            Kind::Encoder { .. } => self.encoder(at, stand),
            Kind::Keypad => self.keypad(at, stand),
            Kind::Ws2812 => self.strip(at, stand),
            Kind::Dht11 { .. } => self.dht(at, false),
            Kind::Dht22 { .. } => self.dht(at, true),
            Kind::ShiftRegister => self.shift_register(at),
        };
        let body = if facing == 0 {
            body
        } else {
            // It is drawn as it is unturned, but for its cable, which already
            // goes to where it will be.
            before.vertices = self.after_cable;
            self.turn_since(&before, stand, facing);
            body.turned(stand, facing)
        };
        let height = match kind {
            Kind::Led { .. } | Kind::RgbLed => 7.5,
            Kind::LightSensor { .. }
            | Kind::Capacitor { .. }
            | Kind::DistanceSensor { .. }
            | Kind::Dht11 { .. }
            | Kind::Dht22 { .. } => 4.0,
            Kind::TemperatureSensor { .. } | Kind::Transistor => 5.5,
            Kind::Potentiometer { .. } | Kind::Electrolytic { .. } => 2.0,
            _ => 1.6,
        };
        let inside = match kind {
            // Not across the glass, where there is something to read: it turns
            // back at the pins.
            Kind::Lcd => stand + Vec3::new(0.0, 3.0, -17.0),
            Kind::Oled => stand + Vec3::new(0.0, 3.0, -12.0),
            Kind::Encoder { .. } => stand + Vec3::new(0.0, 3.0, -8.0),
            Kind::Keypad => stand + Vec3::new(0.0, 1.0, -30.0),
            Kind::Ws2812 => stand + Vec3::new(0.0, 2.0, -3.0),
            _ => ((body.min + body.max) / 2.0).with_y(body.max.y * 0.5),
        };
        let inside = match kind {
            Kind::Lcd | Kind::Oled | Kind::Encoder { .. } | Kind::Keypad | Kind::Ws2812 => {
                stand + desk::quarter(inside - stand, facing)
            }
            _ => inside,
        };
        let threads = std::mem::take(&mut self.threads);
        let way = |&(from, to): &(usize, usize)| {
            if let (Some(out), Some(back)) = (threads.get(from), threads.get(to)) {
                // Along its cable, through it, and back.
                let mut all = out.clone();
                all.push(inside);
                all.extend(back.iter().rev());
                return all;
            }
            let (from, to) = (at[from], at[to]);
            let up = |end: Vec3, height: f32| end + Vec3::Y * height;
            vec![from, up(from, height), up(to, height), to]
        };
        self.through.push(kind.branches().iter().map(way).collect());
        self.lamp_of.push((lamps..self.lamps.len()).collect());
        self.spin_of
            .push((spinners < self.spinners.len()).then_some(spinners));
        self.keys_of
            .push((keys < self.key_bodies.len()).then_some(keys));
        self.screen_of
            .push((screens < self.screens).then_some(screens));
        self.panel_of.push((panels < self.panels).then_some(panels));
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

    /// The one that beeps by itself is closed underneath, with a band around
    /// it; the passive one shows the green of its board.
    fn buzzer(&mut self, a: Vec3, b: Vec3, is_passive: bool) -> Body {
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
        if is_passive {
            // The edge of its board, around the foot.
            let board = [(0.0, 5.26), (1.0, 5.26), (1.0, 5.2)];
            let green = Paint::new(0x2f_7d_4a, 0.5);
            self.mesh.lathe(base, Vec3::Y, &board, 40, &green);
        } else {
            let ring = [(7.52, 4.2), (7.54, 4.2), (7.54, 3.95), (7.52, 3.95)];
            let gray = Paint::new(0x5b_5d_62, 0.5);
            self.mesh.lathe(base, Vec3::Y, &ring, 40, &gray);
        }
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
    fn wire(&mut self, ends: [Terminal; 2], color: u32) {
        let pin = Paint::metal(LEAD, 0.35);
        for end in ends {
            let at = self.place(end);
            if matches!(end, Terminal::Loose(_)) {
                // A clip that holds the end of the leg.
                let half = Vec3::new(1.45, 0.75, 1.45);
                let clip = Paint::new(color, 0.42);
                let at = at + Vec3::Y * 0.1;
                self.mesh.block_at(at, half, 0.35, Quat::IDENTITY, &clip);
                continue;
            }
            let end = at;
            let path = [end - Vec3::Y * 2.0, end + Vec3::Y * (BARE + 0.1)];
            self.mesh.tube(&path, 0.32, 10, &pin);
        }
        let path = &self.wires[self.drawn];
        self.drawn += 1;
        if path.len() < 2 {
            // Both ends are at one point.
            return;
        }
        self.mesh.tube(path, RADIUS, 14, &Paint::new(color, 0.42));
        // The cut of the insulation, at both ends.
        for (end, next) in [(0, 1), (path.len() - 1, path.len() - 2)] {
            let out = (path[end] - path[next]).normalize_or(-Vec3::Y);
            let cut = [(0.0, RADIUS), (0.01, 0.0)];
            self.mesh
                .lathe(path[end], out, &cut, 14, &Paint::new(color, 0.6));
        }
    }
}

impl Tip {
    fn thing(&self) -> Thing {
        Thing::Leg {
            part: self.part,
            leg: self.leg,
        }
    }

    fn body(&self) -> Body {
        Body {
            min: (self.at - Vec3::splat(EYE)).with_y(0.0),
            max: (self.at + Vec3::splat(EYE)).with_y(1.8),
        }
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
        (1_100.0, 100.0, "NC"),
        (1_200.0, 100.0, "IOREF"),
        (1_300.0, 100.0, "RST"),
        (1_400.0, 100.0, "3V3"),
        (1_800.0, 100.0, "VIN"),
    ] {
        all.push((Thing::OtherPin(name), around(board(x, y), pin)));
    }
    for name in board_pins() {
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
    fn what_is_on_a_cable_turns_whole_and_its_cable_goes_around_it() {
        let on_cable = |kind: Kind, turn: u8, is_loose: bool| {
            let mut project = Project::empty("Turned", "blink.hex");
            let count = kind.legs().len();
            let legs = if is_loose {
                project.loose(count)
            } else {
                (12..)
                    .take(count)
                    .map(|column| Terminal::Hole { row: 0, column })
                    .collect()
            };
            project.add_part(kind, legs);
            project.parts[0].turn = turn;
            project.parts[0].stand = Some([130.0, 110.0]);
            Scene::new(&project)
        };
        #[allow(clippy::cast_possible_truncation)]
        let stood = |scene: &Scene| {
            let [x, z] = scene.stand(0).unwrap();
            Vec3::new(x as f32, 0.0, z as f32)
        };
        for is_loose in [false, true] {
            for turn in 0..4_u8 {
                let was = on_cable(Kind::Keypad, 0, is_loose);
                let now = on_cable(Kind::Keypad, turn, is_loose);
                let (from, to) = (stood(&was), stood(&now));
                // Each key is where the turn takes it, under its picture.
                assert_eq!(was.key_bodies.len(), now.key_bodies.len());
                for (was, now) in was.key_bodies.iter().zip(&now.key_bodies) {
                    let turned = was.turned(from, turn);
                    assert!((turned.min - from).distance(now.min - to) < 0.01, "{turn}");
                    assert!((turned.max - from).distance(now.max - to) < 0.01, "{turn}");
                }
                let mut points = now.mesh.vertices.iter().map(|v| Vec3::from(v.position));
                assert!(points.all(Vec3::is_finite));
                let body = now.bodies[0];
                assert!(body.min.cmple(to + Vec3::Y * 2.0).all(), "{body:?}");
                assert!(body.max.cmpge(to).all(), "{body:?}");
            }
        }
        // The cable ends at the side its connector is on, and goes over nothing
        // of the face on its way there.
        for turn in 1..4_u8 {
            let scene = on_cable(Kind::Lcd, turn, false);
            let way = scene.part_path(0, 0).unwrap();
            let start = terminal(Terminal::Hole { row: 0, column: 13 });
            assert!(way[0].distance(start) < 10.0, "{:?}", way[0]);
            let body = scene.bodies[0];
            let over = |at: &&Vec3| {
                let [low, high] = [body.min + 3.0, body.max - 3.0];
                at.y > body.max.y && at.x > low.x && at.x < high.x && at.z > low.z && at.z < high.z
            };
            assert_eq!(way.iter().filter(over).count(), 0, "{turn}");
        }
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
        // Right over a side of it.
        assert_eq!(body.hit(&down(0.0)), Some(4.0));
    }

    #[test]
    fn from_above_a_point_of_the_picture_is_what_is_under_it() {
        let scene =
            Scene::new(&Project::read(include_str!("../../../examples/blink/blink.json")).unwrap());
        let whole = crate::Camera::whole(1.6).holding(&scene.extent(), 1.6);
        let camera = whole.from_above();
        let slack = crate::Camera::spread(11.0, 860.0);
        let on = |scene: &Scene, at: Vec3| {
            let seen = camera.project(at, 1.6).unwrap();
            scene.point(&camera.ray(seen, 1.6), slack)
        };
        let under = |at: Vec3| on(&scene, at);
        for part in 0..3 {
            let thing = Thing::Part(part);
            assert_eq!(under(scene.top(thing).unwrap()), Some(thing));
        }
        assert_eq!(
            under(scene.top(Thing::Wire(1)).unwrap()),
            Some(Thing::Wire(1))
        );
        // With nothing over them, all of the holes.
        let empty = Scene::new(&Project::empty("Empty", "blink.hex"));
        for name in ["g27", "a30", "j1", "T+3"] {
            let hole = Terminal::parse(name).unwrap();
            let found = on(&empty, terminal(hole));
            assert_eq!(found, Some(Thing::Hole(hole)), "{name}");
        }
        // What is tiny is still found by a finger that lands beside it.
        let body = scene.body(Thing::Tiny(6)).unwrap();
        let beside = Vec3::new(body.min.x - 0.7, BOARD_TOP, body.max.z);
        assert_eq!(under(beside), Some(Thing::Tiny(6)));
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

//! A part, or a board, drawn from what its `drawing.json` says.

use glam::{Quat, Vec2, Vec3};
use protobench_library::{
    Setting,
    drawing::{At, Color, Drawing, Glass, Light, Point, Rgb, Shape, Shine, Toward},
};
use protobench_project::{Board, Kind, LedColor};

use crate::{
    Body, Scene, decal, lcd,
    mesh::{Paint, WHITE},
    oled,
    place::{beside, terminal, top_of},
    scene::{LEAD, Lamp, bands, light},
    sheets,
};

/// Where shapes are said from, and which way they look.
#[derive(Clone, Copy)]
struct Pen {
    at: Vec3,
    /// To the right, which leans with what hangs from its leads.
    along: Vec3,
    front: Vec3,
    turn: Quat,
    /// What the shapes turn with, and what takes them down.
    spinner: Option<usize>,
    button: Option<usize>,
    /// Which of the places it is drawn at this is.
    place: usize,
}

impl Pen {
    /// One that looks the way the desk does.
    fn still(at: Vec3) -> Self {
        Self {
            at,
            along: Vec3::X,
            front: Vec3::Z,
            turn: Quat::IDENTITY,
            spinner: None,
            button: None,
            place: 0,
        }
    }

    fn to(&self, [right, up, front]: [f32; 3]) -> Vec3 {
        self.at + self.along * right + Vec3::Y * up + self.front * front
    }

    fn moved(self, at: Vec3) -> Self {
        Self { at, ..self }
    }

    /// At one of so many places, in each of those it is already drawn at.
    fn among(self, n: usize, many: usize) -> Self {
        Self {
            place: self.place * many + n,
            ..self
        }
    }
}

/// A part being drawn: what it is, and where its legs are.
struct Subject {
    /// The name of its folder, which its labels are found by.
    id: &'static str,
    /// What it is at, when it is a choice of a color.
    color: Option<LedColor>,
    drawing: &'static Drawing,
    settings: Vec<Setting>,
    /// The two that are only on a real table are among them.
    legs: Vec<Vec3>,
    /// The height its middle is at.
    level: f32,
    /// The first of its lights, of those of the scene.
    lights: usize,
}

#[allow(clippy::cast_possible_truncation)]
fn near(number: f64) -> f32 {
    number as f32
}

/// A color, as a surface is given it.
pub(crate) fn packed([red, green, blue]: Rgb) -> u32 {
    u32::from_be_bytes([0, red, green, blue])
}

impl Subject {
    /// The room it takes, drawn with this pen.
    fn room(&self, pen: &Pen) -> Body {
        let room = &self.drawing.body;
        let center = pen.to(self.point(&room.at));
        let [across, along] = room.half.each_ref().map(|half| self.number(half));
        let [low, high] = room.tall.each_ref().map(|tall| self.number(tall));
        let reach = if self.drawing.tilts {
            pen.along.abs() * (across - along) + Vec3::new(along, 0.0, along)
        } else {
            pen.along.abs() * across + pen.front.abs() * along
        };
        Body {
            min: center - reach + Vec3::Y * low,
            max: center + reach + Vec3::Y * high,
        }
    }

    fn number(&self, formula: &protobench_library::Formula) -> f32 {
        near(formula.with(&self.settings))
    }

    fn point(&self, at: &At) -> [f32; 3] {
        at.each_ref().map(|formula| self.number(formula))
    }

    /// The colors its paint has, where `lamps` is the first of those beside it.
    fn paint(&self, name: &str, pen: &Pen, lamps: usize) -> Paint {
        let Some(paint) = self.drawing.paints.get(name) else {
            return Paint::new(0, 0.5);
        };
        let color = match &paint.color {
            Color::Is(color) => packed(*color),
            Color::By { is, .. } => {
                let color = self.color.and_then(|color| is.get(color.word()));
                color.copied().map_or(0, packed)
            }
            Color::Band { band, of } => {
                let ohms = self.settings.iter().find(|(name, _)| name == of);
                let ohms = ohms.map_or(0.0, |(_, at)| *at);
                bands(ohms)[usize::from(*band).min(2)]
            }
        };
        let rough = near(paint.rough);
        let mut surface = if paint.metal {
            Paint::metal(color, rough)
        } else {
            Paint::new(color, rough)
        };
        if let Some([first, many]) = paint.lamps {
            surface.lamp = Some(lamps + usize::from(first));
            surface.lamps = many;
        }
        surface.light = paint.shine.map(|by| self.lights + by.light + pen.place);
        (surface.spinner, surface.button) = (pen.spinner, pen.button);
        surface
    }

    /// Its light, linear.
    fn light(&self, of: &Light) -> Vec3 {
        light(match of {
            Light::Is(Shine::Red) => LedColor::Red,
            Light::Is(Shine::Yellow) => LedColor::Yellow,
            Light::Is(Shine::Green) => LedColor::Green,
            Light::Is(Shine::Blue) => LedColor::Blue,
            Light::Is(Shine::White) => LedColor::White,
            Light::By { .. } => self.color.unwrap_or(LedColor::White),
        })
    }
}

/// How a part with these legs lies: where it is drawn from, and the legs it
/// has on a real table.
fn lies(drawing: &Drawing, legs: &[Vec3]) -> (Pen, Vec<Vec3>) {
    let mut legs = legs.to_vec();
    let ends = drawing.along.unwrap_or([1, legs.len()]);
    let [from, to] = ends.map(|leg| legs[leg - 1]);
    let middle = drawing.middle.unwrap_or(ends).map(|leg| legs[leg - 1]);
    let apart = to - from;
    let along = if drawing.corners && apart.x.abs() > 1.0 && apart.z.abs() > 1.0 {
        // The two that are named are across from each other: it is as straight
        // as with one column.
        legs.push(Vec3::new(to.x, from.y, from.z));
        legs.push(Vec3::new(from.x, to.y, to.z));
        Vec3::Z * apart.z.signum()
    } else if drawing.tilts {
        apart.normalize_or(Vec3::X)
    } else {
        apart.with_y(0.0).normalize_or(Vec3::X)
    };
    let turn = if drawing.tilts {
        Quat::from_rotation_arc(Vec3::X, along)
    } else {
        Quat::from_rotation_y((-along.z).atan2(along.x))
    };
    let pen = Pen {
        at: (middle[0] + middle[1]) / 2.0,
        along,
        front: Vec3::new(-along.z, 0.0, along.x),
        turn,
        spinner: None,
        button: None,
        place: 0,
    };
    (pen, legs)
}

/// A board that is drawn from its folder, and the pen it is drawn with: where
/// its pins are in the holes, or from the desk under the middle of one that is
/// beside the breadboard.
fn of_folder(board: Board) -> Option<(Subject, Pen)> {
    let package = board.package();
    let drawing = package.drawing.as_ref()?;
    let (pen, legs) = if board.is_on_breadboard() {
        let legs: Vec<Vec3> = board.stands_in().map(|(_, hole)| terminal(hole)).collect();
        lies(drawing, &legs)
    } else {
        let pins = package.pins.iter();
        let legs = pins.map(|pin| beside(board, pin.at).with_y(top_of(board)));
        let middle = beside(board, package.size.map(|side| side / 2));
        (Pen::still(middle.with_y(0.0)), legs.collect())
    };
    let subject = Subject {
        id: &package.id,
        color: None,
        drawing,
        settings: Vec::new(),
        legs,
        level: pen.at.y,
        lights: 0,
    };
    Some((subject, pen))
}

/// The room a board takes over the breadboard, when it stands on it.
pub fn standing(board: Board) -> Option<Body> {
    let on = Some(board).filter(|board| board.is_on_breadboard())?;
    of_folder(on).map(|(subject, pen)| subject.room(&pen))
}

/// A point of a board that is drawn from its folder, said as in its drawing.
pub(crate) fn on_drawn(board: Board, at: [f64; 3]) -> Option<Vec3> {
    of_folder(board).map(|(_, pen)| pen.to(at.map(near)))
}

impl Scene {
    /// Draws a part with its legs at these places, or standing there on the
    /// desk at the end of its cable. Answers the space it takes.
    pub(crate) fn drawn(&mut self, kind: Kind, legs: &[Vec3], stand: Vec3) -> Body {
        let drawing = &kind.package().drawing;
        let (pen, legs) = if let Some(cable) = &drawing.cable {
            let colors: Vec<u32> = cable.colors.iter().copied().map(packed).collect();
            self.cable(legs, &colors, stand, near(cable.reach));
            (Pen::still(stand), legs.to_vec())
        } else {
            lies(drawing, legs)
        };
        let subject = Subject {
            id: &kind.package().id,
            color: kind.color(),
            drawing,
            settings: kind.settings(),
            legs,
            level: pen.at.y,
            lights: self.lights,
        };
        self.shapes(&subject, &drawing.shapes, &pen);
        subject.room(&pen)
    }

    /// Draws a board from its folder.
    pub(crate) fn of_folder(&mut self, board: Board) {
        if let Some((subject, pen)) = of_folder(board) {
            self.shapes(&subject, &subject.drawing.shapes, &pen);
        }
    }

    fn shapes(&mut self, subject: &Subject, shapes: &[Shape], pen: &Pen) {
        let lamps = self.lamps.len();
        for shape in shapes {
            self.shape(subject, shape, pen, lamps);
        }
    }

    #[allow(clippy::too_many_lines)]
    fn shape(&mut self, subject: &Subject, shape: &Shape, pen: &Pen, lamps: usize) {
        let to = |at: &At| pen.to(subject.point(at));
        let painted = |name: &str| subject.paint(name, pen, lamps);
        match shape {
            Shape::Block {
                at,
                half,
                bevel,
                turned: [yaw, pitch],
                paint,
            } => {
                let half = Vec3::from(subject.point(half));
                let turn = pen.turn
                    * Quat::from_rotation_y(near(yaw.to_radians()))
                    * Quat::from_rotation_x(near(pitch.to_radians()));
                self.mesh
                    .block_at(to(at), half, near(*bevel), turn, &painted(paint));
            }
            Shape::Post {
                at,
                radius,
                height,
                bevel,
                paint,
            } => {
                let (radius, height) = (subject.number(radius), subject.number(height));
                self.mesh
                    .post(to(at), radius, height, near(*bevel), &painted(paint));
            }
            Shape::Lathe {
                at,
                toward,
                profile,
                sides,
                paint,
            } => {
                let axis = match toward {
                    Toward::Up => Vec3::Y,
                    Toward::Right => pen.along,
                    Toward::Front => pen.front,
                };
                let profile = profile.iter().map(|[along, radius]| {
                    // Never through its own line.
                    (subject.number(along), subject.number(radius).max(0.0))
                });
                let profile: Vec<_> = profile.collect();
                self.mesh
                    .lathe(to(at), axis, &profile, *sides, &painted(paint));
            }
            Shape::Prism {
                outline,
                tall,
                bevel,
                paint,
            } => {
                let outline = outline.iter().map(|[right, front]| {
                    let at = pen.to([near(*right), 0.0, near(*front)]);
                    Vec2::new(at.x, at.z)
                });
                let outline: Vec<Vec2> = outline.collect();
                let [low, high] = tall.map(|tall| pen.at.y + near(tall));
                self.mesh
                    .prism(&outline, low, high, near(*bevel), &painted(paint));
            }
            Shape::Tube {
                path,
                radius,
                sides,
                paint,
            } => {
                let path = path.iter().map(|point| match point {
                    Point::At(at) => to(at),
                    Point::Leg(from) => {
                        let leg = subject.legs[from.leg - 1];
                        let leg = if from.level {
                            leg.with_y(subject.level)
                        } else {
                            leg
                        };
                        pen.moved(leg).to(subject.point(&from.by))
                    }
                });
                let path: Vec<Vec3> = path.collect();
                self.mesh
                    .tube(&path, near(*radius), *sides, &painted(paint));
            }
            Shape::Pins(height) => {
                self.pins(&subject.legs, near(*height));
            }
            Shape::Label {
                at,
                size: [wide, tall],
                stands,
                print,
                inset,
                rough,
            } => {
                let corner = to(at);
                let right = pen.along * near(*wide);
                let down = if *stands { -Vec3::Y } else { pen.front } * near(*tall);
                let corners = [corner, corner + down, corner + down + right, corner + right];
                let inset = near(*inset);
                let label = subject.drawing.labels.get(print);
                let uvs =
                    decal::label(subject.id, print, inset).or_else(|| sheets::label(label?, inset));
                // With no room for its words, what they are on is there.
                let ground = label.map_or(0xff_ff_ff, |label| packed(label.ground));
                let (uvs, color) = uvs.map_or(([WHITE; 4], ground), |uvs| (uvs, 0xff_ff_ff));
                let mut ink = Paint::new(color, near(*rough));
                (ink.spinner, ink.button) = (pen.spinner, pen.button);
                self.mesh.face_with(&corners, &uvs, &ink);
            }
            Shape::Screen {
                at,
                half: [wide, deep],
                shows,
                paint,
            } => {
                let middle = pen.moved(to(at));
                let count = match shows {
                    Glass::Characters => &mut self.screens,
                    Glass::Dots => &mut self.panels,
                };
                let screen = *count;
                *count += 1;
                let corners = [(-1.0, -1.0), (-1.0, 1.0), (1.0, 1.0), (1.0, -1.0)];
                let uvs = corners.map(|(right, front): (f32, f32)| {
                    let (across, down) = (right * 0.5 + 0.5, front * 0.5 + 0.5);
                    match shows {
                        Glass::Characters => lcd::on_glass(screen, across, down),
                        Glass::Dots => oled::on_glass(screen, across, down),
                    }
                });
                let corners = corners.map(|(right, front)| {
                    middle.to([right * near(*wide), 0.0, front * near(*deep)])
                });
                self.mesh.face_with(&corners, &uvs, &painted(paint));
            }
            Shape::Lamp {
                at,
                light,
                of,
                times,
                reach,
            } => self.lamps.push(Lamp {
                at: to(at),
                color: light
                    .as_ref()
                    .map_or(Vec3::ONE, |light| subject.light(light))
                    * near(*times),
                reach: near(*reach),
                of: of.map(|[first, many]| [subject.lights + first + many * pen.place, many]),
            }),
            Shape::Turns { at, shapes, .. } => {
                let pivot = to(at);
                let spinner = Some(self.spinner(pivot));
                let pen = pen.moved(pivot);
                self.shapes(subject, shapes, &Pen { spinner, ..pen });
            }
            Shape::Pressed { at, key, shapes } => {
                let pen = pen.moved(to(at));
                if let Some([across, tall, along]) = key.map(|key| key.map(near)) {
                    let reach = pen.along.abs() * across + pen.front.abs() * along;
                    self.key_bodies.push(Body {
                        min: pen.at - reach,
                        max: pen.at + reach + Vec3::Y * tall,
                    });
                }
                let button = Some(self.buttons);
                self.buttons += 1;
                self.shapes(subject, shapes, &Pen { button, ..pen });
            }
            Shape::Each { at, shapes } => {
                for (n, place) in at.iter().enumerate() {
                    let pen = pen.moved(to(place)).among(n, at.len());
                    self.shapes(subject, shapes, &pen);
                }
            }
            Shape::Legs { of, shapes } => {
                // The third and the fourth are only there on some tables.
                for (n, leg) in of.iter().enumerate() {
                    if let Some(at) = subject.legs.get(leg - 1) {
                        let pen = pen.moved(*at).among(n, of.len());
                        self.shapes(subject, shapes, &pen);
                    }
                }
            }
            Shape::Still { at, shapes } => {
                let still = Pen {
                    spinner: pen.spinner,
                    button: pen.button,
                    place: pen.place,
                    ..Pen::still(to(at))
                };
                self.shapes(subject, shapes, &still);
            }
        }
    }

    /// Straight legs, up to a height over the holes.
    pub(crate) fn pins(&mut self, legs: &[Vec3], height: f32) {
        let lead = Paint::metal(LEAD, 0.35);
        for &leg in legs {
            let path = [leg - Vec3::Y * 2.0, leg + Vec3::Y * height];
            self.mesh.tube(&path, 0.27, 10, &lead);
        }
    }

    /// A thing that moves around the vertical at a point.
    fn spinner(&mut self, pivot: Vec3) -> usize {
        self.spinners.push(pivot);
        self.spinners.len() - 1
    }
}

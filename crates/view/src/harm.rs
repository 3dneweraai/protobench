//! What takes too much, seen: an LED that glares and goes dark, smoke, a
//! capacitor that swells, a pin and a wire that glow. Where nobody wants
//! smoke, a mark and a color in its place.
//!
//! On a bench where all is well there is nothing of it: no instance, no mesh
//! and no buffer.

use bytemuck::{Pod, Zeroable};
use glam::{Quat, Vec3};
use protobench_project::{Harm, Hurt, Suffers};
use wgpu::util::DeviceExt;

use crate::{
    Scene, Thing,
    mesh::{Mesh, Paint},
    place::terminal,
    render::{Solids, item},
};

/// What takes too much on the bench now, and how to show it.
#[derive(Debug, Clone, Copy, Default)]
pub struct Suffering<'a> {
    /// What is hot, by the parts and wires of the scene.
    pub harms: &'a [Harm],
    /// A mark and a color, and nothing that moves or shines: for a classroom,
    /// and for who asks for less motion.
    pub is_calm: bool,
    /// The time, for smoke to rise by.
    pub seconds: f32,
}

/// How many puffs a column of smoke is made of.
const PUFFS: u8 = 7;
/// How long one takes to rise and be gone, in seconds, and how far it goes, in
/// millimeters.
const RISES: f32 = 2.8;
const HIGH: f32 = 26.0;
/// No more than this many things are drawn over the bench.
const MOST: usize = 256;
/// Past this heat something smokes.
const SMOKES: f32 = 0.45;
/// Past this heat an LED has less and less light left, after it glared.
const FADES: f32 = 0.5;
/// How much brighter than its brightest an LED gets before that.
const GLARE: f32 = 1.4;
/// What a thing has for its color when it is only marked: past 1, which is all
/// charred.
const MARKED: f32 = 2.0;
/// How many steps a capacitor swells in.
const STEPS: f32 = 12.0;
/// How far its top goes up, in millimeters.
const SWELL: f32 = 1.5;

/// What is drawn on something that always faces the eye.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Shape {
    Smoke,
    Glow,
    Mark,
}

/// One of them, as the shader takes it.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub(crate) struct Puff {
    at: [f32; 3],
    /// Half of it, in millimeters.
    size: f32,
    /// Which shape, and how much of it there is.
    shape: f32,
    much: f32,
    /// What tells its curls from those of the next.
    seed: f32,
}

impl Puff {
    pub(crate) const LAYOUT: wgpu::VertexBufferLayout<'static> = wgpu::VertexBufferLayout {
        array_stride: size_of::<Self>() as u64,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &wgpu::vertex_attr_array![0 => Float32x4, 1 => Float32x3],
    };

    fn new(shape: Shape, at: Vec3, size: f32, much: f32, seed: f32) -> Self {
        let shape = match shape {
            Shape::Smoke => 0.0,
            Shape::Glow => 1.0,
            Shape::Mark => 2.0,
        };
        Self {
            at: at.into(),
            size,
            shape,
            much,
            seed,
        }
    }
}

/// How what is hot changes a picture of a scene.
#[derive(Debug, Default)]
pub(crate) struct Shown {
    /// The color of things, by their number in the mesh: up to 1 for how
    /// charred, below 0 for how much they glow, and [`MARKED`].
    pub(crate) colors: Vec<(usize, f32)>,
    /// How much of its light each of these lamps gives.
    pub(crate) lamps: Vec<(usize, f32)>,
    puffs: Vec<Puff>,
    /// The parts that swell, and by how many steps.
    swells: Vec<(usize, u8)>,
}

/// From 0 at one end to 1 at the other, and no further.
fn between(from: f32, to: f32, at: f32) -> f32 {
    ((at - from) / (to - from)).clamp(0.0, 1.0)
}

impl Shown {
    pub(crate) fn of(scene: &Scene, suffering: &Suffering<'_>) -> Self {
        let mut shown = Self::default();
        for harm in suffering.harms {
            shown.add(scene, harm, suffering);
        }
        shown.puffs.truncate(MOST);
        shown
    }

    fn add(&mut self, scene: &Scene, harm: &Harm, suffering: &Suffering<'_>) {
        // From 0 to 1: nothing of it is lost that an eye would see.
        #[allow(clippy::cast_possible_truncation)]
        let heat = harm.heat as f32;
        let calm = suffering.is_calm;
        // One that burned looks it when it is cold too, and smokes no more.
        let gone = if harm.is_burnt { 1.0 } else { heat };
        let (thing, top) = match harm.what {
            Suffers::Part(part) => {
                let Some(body) = scene.bodies.get(part) else {
                    return;
                };
                let middle = (body.min + body.max) / 2.0;
                (Thing::Part(part), middle.with_y(body.max.y))
            }
            Suffers::Wire(wire) => {
                let Some(path) = scene.wire_path(wire).filter(|path| !path.is_empty()) else {
                    return;
                };
                (Thing::Wire(wire), path[path.len() / 2])
            }
            Suffers::Pin(pin) => (Thing::Pin(pin), scene.place(pin)),
        };
        let number = item(thing, scene.bodies.len());
        if calm {
            // The board is not marked whole for one of its pins.
            if !matches!(harm.what, Suffers::Pin(_)) {
                self.colors.push((number, MARKED));
            }
            let over = top + Vec3::Y * 5.5;
            self.puffs.push(Puff::new(Shape::Mark, over, 3.6, 1.0, 0.0));
            return;
        }
        match (harm.hurt, harm.what) {
            (Hurt::Glows, Suffers::Wire(_)) => self.colors.push((number, -heat)),
            (Hurt::Glows, _) => {
                let glow = Puff::new(Shape::Glow, top + Vec3::Y * 0.4, 5.0, heat, 0.0);
                self.puffs.push(glow);
            }
            (Hurt::Swells, Suffers::Part(part)) => {
                // Between 1 and the number of steps.
                #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
                let step = (gone * STEPS).ceil().clamp(1.0, STEPS) as u8;
                self.swells.push((part, step));
            }
            (Hurt::Glares, Suffers::Part(part)) => {
                let glare = 1.0 + GLARE * between(0.0, 0.2, gone);
                let left = glare * (1.0 - between(FADES, 1.0, gone));
                let lamps = scene.lamp_of.get(part).into_iter().flatten();
                self.lamps.extend(lamps.map(|lamp| (*lamp, left)));
                self.colors.push((number, between(FADES, 1.0, gone)));
                self.smoke(top, number, heat, suffering.seconds);
            }
            _ => {
                self.colors.push((number, between(0.1, 0.9, gone)));
                self.smoke(top, number, heat, suffering.seconds);
            }
        }
    }

    /// A column of smoke from a point.
    fn smoke(&mut self, from: Vec3, number: usize, heat: f32, seconds: f32) {
        let much = between(SMOKES, 1.0, heat);
        if much <= 0.0 {
            return;
        }
        // No two that are close by smoke as one.
        let own = f32::from(u8::try_from(number % 200).unwrap_or(0)) * 0.37;
        for n in 0..PUFFS {
            let seed = own + f32::from(n) * 1.7;
            let age = (seconds / RISES + own + f32::from(n) / f32::from(PUFFS)).fract();
            // Straight up at first, and then wherever the air goes.
            let aside = age * age * 5.0;
            let at = from
                + Vec3::new(
                    (seed * 2.1 + age * 3.0).sin() * aside,
                    age * HIGH,
                    (seed * 1.3 + age * 2.4).cos() * aside * 0.6,
                );
            // It comes from nothing, and thins as it spreads.
            let dense = between(0.0, 0.12, age) * (1.0 - age).powf(1.4);
            let size = 1.6 + age * 6.4;
            self.puffs
                .push(Puff::new(Shape::Smoke, at, size, dense * much, seed));
        }
    }

    pub(crate) fn is_nothing(&self) -> bool {
        self.colors.is_empty()
            && self.lamps.is_empty()
            && self.puffs.is_empty()
            && self.swells.is_empty()
    }

    /// The tops of the capacitors that swell, over those that they have.
    fn tops(&self, scene: &Scene) -> Mesh {
        let mut mesh = Mesh::default();
        for (part, step) in &self.swells {
            let body = &scene.bodies[*part];
            mesh.item = item(Thing::Part(*part), scene.bodies.len());
            let radius = (body.max.x - body.min.x).min(body.max.z - body.min.z) / 2.0 - 0.3;
            let high = f32::from(*step) / STEPS * SWELL;
            let foot = ((body.min + body.max) / 2.0).with_y(body.max.y - 0.03);
            // From the rim to the middle, rounder toward it.
            let arc = |n: u8| {
                let along = f32::from(n) / 8.0;
                (high * (1.0 - (1.0 - along).powi(2)), radius * (1.0 - along))
            };
            let profile: Vec<(f32, f32)> = (0..=8).map(arc).collect();
            let steel = Paint::metal(0xcf_d2_d5, 0.34);
            mesh.lathe(foot, Vec3::Y, &profile, 32, &steel);
            // It opens along the cross that is cut in it for that.
            let cut = Paint::new(0x2a_24_20, 0.8);
            for turn in [0.4_f32, 0.4 + std::f32::consts::FRAC_PI_2] {
                let turn = Quat::from_rotation_y(turn);
                let ends = (2..=8).map(arc).map(|(up, out)| (up, -out));
                let back = (2..8).rev().map(arc);
                let across = ends.chain(back);
                let path: Vec<Vec3> = across
                    .map(|(up, out)| foot + turn * Vec3::new(out, up, 0.0))
                    .collect();
                let wide = 0.05 + 0.13 * f32::from(*step) / STEPS;
                mesh.tube(&path, wide, 6, &cut);
            }
        }
        mesh
    }
}

/// What of it is on the graphics card.
#[derive(Debug, Default)]
pub(crate) struct Drawn {
    pub(crate) shown: Shown,
    puffs: Option<wgpu::Buffer>,
    /// The tops that swell, and which they are.
    pub(crate) tops: Option<Solids>,
}

impl Drawn {
    /// Takes what is hot now. It costs nothing when nothing is.
    pub(crate) fn set(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        suffering: &Suffering<'_>,
    ) {
        if suffering.harms.is_empty() {
            if !self.shown.is_nothing() {
                *self = Self::default();
            }
            return;
        }
        let shown = Shown::of(scene, suffering);
        if shown.swells != self.shown.swells {
            let tops = (!shown.swells.is_empty()).then(|| shown.tops(scene));
            self.tops = tops.map(|mesh| Solids::new(device, &mesh));
        }
        self.shown = shown;
        let puffs: &[u8] = bytemuck::cast_slice(&self.shown.puffs);
        if puffs.is_empty() {
            return;
        }
        let size = puffs.len() as u64;
        match &self.puffs {
            Some(buffer) if buffer.size() >= size => queue.write_buffer(buffer, 0, puffs),
            _ => {
                self.puffs = Some(
                    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                        label: Some("puffs"),
                        contents: puffs,
                        usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                    }),
                );
            }
        }
    }

    /// Draws what faces the eye, after all that is solid.
    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>, pipeline: &wgpu::RenderPipeline) {
        let count = u32::try_from(self.shown.puffs.len()).unwrap_or(0);
        if let Some(puffs) = self.puffs.as_ref().filter(|_| count > 0) {
            pass.set_pipeline(pipeline);
            pass.set_vertex_buffer(0, puffs.slice(..));
            pass.draw(0..4, 0..count);
        }
    }
}

#[cfg(test)]
mod tests {
    use protobench_project::{Kind, LedColor, Project, Terminal};

    use super::*;

    /// The blink example, with that many LEDs more lying around.
    fn scene(more: usize) -> Scene {
        let text = include_str!("../../../examples/blink/blink.json");
        let mut project = Project::read(text).unwrap();
        for _ in 0..more {
            let mut part = project.parts[0].clone();
            part.kind = Kind::Led {
                color: LedColor::Red,
            };
            project.parts.push(part);
        }
        Scene::new(&project)
    }

    fn shown(scene: &Scene, harms: &[Harm], is_calm: bool) -> Shown {
        let suffering = Suffering {
            harms,
            is_calm,
            seconds: 3.0,
        };
        Shown::of(scene, &suffering)
    }

    fn harm(what: Suffers, hurt: Hurt, heat: f64) -> Harm {
        let is_burnt = false;
        Harm {
            what,
            hurt,
            heat,
            is_burnt,
        }
    }

    #[test]
    fn a_bench_where_all_is_well_draws_nothing_more_however_many_parts_it_has() {
        let scene = scene(20);
        assert!(scene.bodies.len() > 20);
        for is_calm in [false, true] {
            let shown = shown(&scene, &[], is_calm);
            assert!(shown.is_nothing());
            assert_eq!(shown.tops(&scene).indices.len(), 0);
        }
    }

    #[test]
    fn all_of_it_together_is_a_few_instances_of_one_draw() {
        let scene = scene(60);
        let parts = 0..scene.bodies.len();
        let hot = parts.map(|part| harm(Suffers::Part(part), Hurt::Glares, 1.0));
        let hot: Vec<Harm> = hot.collect();
        assert_eq!(shown(&scene, &hot[..1], false).puffs.len(), 7);
        assert_eq!(shown(&scene, &hot, false).puffs.len(), MOST);
        // And a mark each.
        assert_eq!(shown(&scene, &hot, true).puffs.len(), hot.len());
    }

    #[test]
    fn an_led_glares_before_it_goes_dark_and_smokes() {
        let scene = scene(0);
        let part = scene.lamp_of.iter().position(|all| !all.is_empty());
        let part = part.unwrap();
        let at = |heat| {
            let hot = [harm(Suffers::Part(part), Hurt::Glares, heat)];
            let shown = shown(&scene, &hot, false);
            (shown.lamps[0].1, shown.colors[0].1, shown.puffs.len())
        };
        let (light, dark, smoke) = at(0.3);
        assert!(light > 2.0 && dark <= 0.0 && smoke == 0);
        let (light, dark, smoke) = at(1.0);
        assert!(light <= 0.0 && dark > 0.8 && smoke == 7);
        // Burnt and cold, it is as dark, and there is no smoke.
        let cold = Harm {
            is_burnt: true,
            ..harm(Suffers::Part(part), Hurt::Glares, 0.0)
        };
        let cold = shown(&scene, &[cold], false);
        assert!(cold.lamps[0].1 <= 0.0 && cold.colors[0].1 > 0.8 && cold.puffs.is_empty());
        // Only marked, it shines as it did.
        let hot = [harm(Suffers::Part(part), Hurt::Glares, 1.0)];
        let calm = shown(&scene, &hot, true);
        assert_eq!(calm.lamps.len(), 0);
        assert_eq!(calm.colors, [(2 + part, MARKED)]);
    }

    #[test]
    fn a_capacitor_swells_step_by_step_and_a_wire_and_a_pin_glow() {
        let scene = scene(0);
        let swollen = |heat| {
            let hot = [harm(Suffers::Part(0), Hurt::Swells, heat)];
            let shown = shown(&scene, &hot, false);
            assert!(shown.puffs.is_empty() && shown.colors.is_empty());
            let tops = shown.tops(&scene).vertices;
            let tops = tops.iter().map(|vertex| vertex.position[1]);
            tops.fold(f32::MIN, f32::max) - scene.bodies[0].max.y
        };
        assert!(swollen(0.1) > 0.0 && swollen(1.0) > swollen(0.1) + 0.5);

        let hot = [
            harm(Suffers::Wire(1), Hurt::Glows, 0.5),
            harm(Suffers::Pin(Terminal::Digital(8)), Hurt::Glows, 1.0),
        ];
        let glowing = shown(&scene, &hot, false);
        assert_eq!(glowing.colors, [(2 + scene.bodies.len() + 1, -0.5)]);
        assert_eq!(glowing.puffs.len(), 1);
        // The board keeps its color when one of its pins is marked.
        let calm = shown(&scene, &hot, true);
        assert_eq!((calm.colors.len(), calm.puffs.len()), (1, 2));
    }

    #[test]
    fn what_is_no_longer_there_is_not_drawn() {
        let scene = scene(0);
        let gone = [
            harm(Suffers::Part(900), Hurt::Chars, 1.0),
            harm(Suffers::Wire(900), Hurt::Glows, 1.0),
        ];
        assert!(shown(&scene, &gone, false).is_nothing());
    }
}

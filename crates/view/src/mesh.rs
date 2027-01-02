//! Triangles, and the few shapes everything here is made of.

use bytemuck::{Pod, Zeroable};
use glam::{Mat3, Quat, Vec2, Vec3};

#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub(crate) struct Vertex {
    pub(crate) position: [f32; 3],
    pub(crate) normal: [f32; 3],
    /// Linear, and how rough the surface is.
    pub(crate) color: [f32; 4],
    /// Into the decals.
    pub(crate) uv: [f32; 2],
    /// How much like metal; which lamp makes it glow, or -1, or which light
    /// does, from -2 down; which button moves it, or -1.
    pub(crate) extra: [f32; 3],
    /// Which thing it is part of, for what is not looked at to fade.
    pub(crate) item: f32,
}

/// What a surface is like.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Paint {
    pub(crate) color: Vec3,
    pub(crate) rough: f32,
    pub(crate) metal: f32,
    pub(crate) lamp: Option<usize>,
    /// How many lamps in a row shine through it, from `lamp` on.
    pub(crate) lamps: u8,
    /// The light it shines by, of those the codes of the parts show.
    pub(crate) light: Option<usize>,
    /// The button that takes it down. What turns may also be pressed.
    pub(crate) button: Option<usize>,
    /// What turns it.
    pub(crate) spinner: Option<usize>,
}

impl Paint {
    /// Plastic, from an sRGB color.
    pub(crate) fn new(rgb: u32, rough: f32) -> Self {
        let [_, r, g, b] = rgb.to_be_bytes();
        Self {
            color: Vec3::from([r, g, b].map(linear)),
            rough,
            metal: 0.0,
            lamp: None,
            lamps: 1,
            light: None,
            button: None,
            spinner: None,
        }
    }

    pub(crate) fn metal(rgb: u32, rough: f32) -> Self {
        Self {
            metal: 1.0,
            ..Self::new(rgb, rough)
        }
    }
}

fn linear(channel: u8) -> f32 {
    let c = f32::from(channel) / 255.0;
    if c <= 0.040_45 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

/// What turns is numbered from here, after everything that is pressed.
const SPINNERS: usize = 100;

/// The corner of the decals that is plain white.
pub(crate) const WHITE: [f32; 2] = [0.999, 0.999];

#[derive(Debug, Default)]
pub(crate) struct Mesh {
    pub(crate) vertices: Vec<Vertex>,
    pub(crate) indices: Vec<u32>,
    /// The thing being drawn.
    pub(crate) item: usize,
}

impl Mesh {
    fn vertex(&mut self, position: Vec3, normal: Vec3, uv: [f32; 2], paint: &Paint) -> u32 {
        // A scene has thousands of vertices, not billions.
        let index = u32::try_from(self.vertices.len()).unwrap_or(u32::MAX);
        #[allow(clippy::cast_precision_loss)]
        let id = |id: Option<usize>| id.map_or(-1.0, |n| n as f32);
        self.vertices.push(Vertex {
            position: position.into(),
            normal: normal.into(),
            color: paint.color.extend(paint.rough).into(),
            uv,
            // The lamps after the first, in sixteenths; and what turns counts
            // from 100, after every button, with the button that takes it
            // down, if one does, counted from 1 in 128ths.
            extra: [
                paint.metal,
                match paint.light {
                    Some(light) => -id(Some(light + 2)),
                    None => id(paint.lamp) + f32::from(paint.lamps - 1) / 16.0,
                },
                match (paint.spinner, paint.button) {
                    (Some(spinner), button) => {
                        id(Some(spinner + SPINNERS)) + id(button.map(|n| n + 1)).max(0.0) / 128.0
                    }
                    (None, button) => id(button),
                },
            ],
            item: id(Some(self.item)),
        });
        index
    }

    /// A flat polygon, its corners counterclockwise from outside.
    pub(crate) fn face(&mut self, corners: &[Vec3], paint: &Paint) {
        let uvs = vec![WHITE; corners.len()];
        self.face_with(corners, &uvs, paint);
    }

    pub(crate) fn face_with(&mut self, corners: &[Vec3], uvs: &[[f32; 2]], paint: &Paint) {
        let normal = (corners[1] - corners[0])
            .cross(corners[2] - corners[0])
            .normalize_or_zero();
        let all: Vec<u32> = corners
            .iter()
            .zip(uvs)
            .map(|(&at, &uv)| self.vertex(at, normal, uv, paint))
            .collect();
        for pair in all[1..].windows(2) {
            self.indices.extend([all[0], pair[0], pair[1]]);
        }
    }

    /// A box from corner to corner, its edges cut by `bevel`.
    pub(crate) fn block(&mut self, min: Vec3, max: Vec3, bevel: f32, paint: &Paint) {
        let center = (min + max) / 2.0;
        self.block_at(center, (max - min) / 2.0, bevel, Quat::IDENTITY, paint);
    }

    pub(crate) fn block_at(
        &mut self,
        center: Vec3,
        half: Vec3,
        bevel: f32,
        turn: Quat,
        paint: &Paint,
    ) {
        let bevel = bevel.min(half.min_element() * 0.95);
        let axes = [Vec3::X, Vec3::Y, Vec3::Z];
        // The corner of a face: at the full size along `out`, inset elsewhere.
        let corner = |signs: Vec3, out: usize| {
            let inset = half - Vec3::splat(bevel) + axes[out] * bevel;
            center + turn * (signs * inset)
        };
        let mut push = |corners: &mut [Vec3], outward: Vec3| {
            let normal = (corners[1] - corners[0]).cross(corners[2] - corners[0]);
            if normal.dot(turn * outward) < 0.0 {
                corners.reverse();
            }
            self.face(corners, paint);
        };
        for out in 0..3 {
            let (u, v) = ((out + 1) % 3, (out + 2) % 3);
            for side in [-1.0, 1.0] {
                let sign = |a: f32, b: f32| axes[out] * side + axes[u] * a + axes[v] * b;
                let mut face = [
                    corner(sign(-1.0, -1.0), out),
                    corner(sign(1.0, -1.0), out),
                    corner(sign(1.0, 1.0), out),
                    corner(sign(-1.0, 1.0), out),
                ];
                push(&mut face, axes[out] * side);
                if bevel <= 0.0 {
                    continue;
                }
                // The edge this face shares with the next axis.
                for other in [-1.0, 1.0] {
                    let sign = |along: f32| axes[out] * side + axes[u] * other + axes[v] * along;
                    let mut edge = [
                        corner(sign(-1.0), out),
                        corner(sign(1.0), out),
                        corner(sign(1.0), u),
                        corner(sign(-1.0), u),
                    ];
                    push(&mut edge, axes[out] * side + axes[u] * other);
                }
            }
        }
        if bevel > 0.0 {
            for index in 0..8 {
                let side = |bit: u8| if index >> bit & 1 == 0 { -1.0 } else { 1.0 };
                let signs = Vec3::new(side(0), side(1), side(2));
                let mut cut = [corner(signs, 0), corner(signs, 1), corner(signs, 2)];
                push(&mut cut, signs);
            }
        }
    }

    /// A shape turned on a lathe around the line from `base` along `axis`:
    /// `profile` gives distances along it and radii. Smooth where the profile
    /// bends little.
    pub(crate) fn lathe(
        &mut self,
        base: Vec3,
        axis: Vec3,
        profile: &[(f32, f32)],
        sides: u16,
        paint: &Paint,
    ) {
        let turn = Mat3::from_quat(Quat::from_rotation_arc(Vec3::Y, axis));
        let slopes: Vec<Vec2> = profile
            .windows(2)
            .map(|pair| {
                let along = Vec2::new(pair[1].1 - pair[0].1, pair[1].0 - pair[0].0);
                Vec2::new(along.y, -along.x).normalize_or_zero()
            })
            .collect();
        for (index, pair) in profile.windows(2).enumerate() {
            let own = slopes[index];
            let blend = |other: Option<&Vec2>| match other {
                Some(other) if own.dot(*other) > 0.75 => (own + *other).normalize(),
                _ => own,
            };
            let normals = [
                blend(index.checked_sub(1).and_then(|i| slopes.get(i))),
                blend(slopes.get(index + 1)),
            ];
            let first = u32::try_from(self.vertices.len()).unwrap_or(u32::MAX);
            for side in 0..=sides {
                let angle = f32::from(side) / f32::from(sides) * std::f32::consts::TAU;
                let round = Vec3::new(angle.cos(), 0.0, -angle.sin());
                for (&(height, radius), normal) in pair.iter().zip(normals) {
                    let position = base + turn * (round * radius + Vec3::Y * height);
                    let normal = turn * (round * normal.x + Vec3::Y * normal.y);
                    self.vertex(position, normal, WHITE, paint);
                }
            }
            for side in 0..u32::from(sides) {
                let at = first + side * 2;
                self.indices
                    .extend([at, at + 2, at + 3, at, at + 3, at + 1]);
            }
        }
    }

    /// A closed cylinder standing on `base`, its top edge cut by `bevel`.
    pub(crate) fn post(&mut self, base: Vec3, radius: f32, height: f32, bevel: f32, paint: &Paint) {
        let profile = [
            (0.0, 0.0),
            (0.0, radius),
            (height - bevel, radius),
            (height, radius - bevel),
            (height, 0.0),
        ];
        self.lathe(base, Vec3::Y, &profile, 28, paint);
    }

    /// A solid standing on a convex outline, its top edge cut by `bevel`. The
    /// outline is seen from above, clockwise as x goes right and z comes near.
    pub(crate) fn prism(
        &mut self,
        outline: &[Vec2],
        low: f32,
        high: f32,
        bevel: f32,
        paint: &Paint,
    ) {
        let count = outline.len();
        #[allow(clippy::cast_precision_loss)]
        let center = outline.iter().sum::<Vec2>() / count as f32;
        let shrink = |p: Vec2| p - (p - center).normalize_or_zero() * bevel;
        let at = |p: Vec2, y: f32| Vec3::new(p.x, y, p.y);
        for n in 0..count {
            let (a, b) = (outline[n], outline[(n + 1) % count]);
            let ledge = high - bevel;
            self.face(&[at(b, low), at(a, low), at(a, ledge), at(b, ledge)], paint);
            if bevel > 0.0 {
                let (c, d) = (shrink(a), shrink(b));
                self.face(
                    &[at(b, ledge), at(a, ledge), at(c, high), at(d, high)],
                    paint,
                );
            }
        }
        let top: Vec<Vec3> = outline.iter().rev().map(|p| at(shrink(*p), high)).collect();
        self.face(&top, paint);
        let bottom: Vec<Vec3> = outline.iter().map(|p| at(*p, low)).collect();
        self.face(&bottom, paint);
    }

    /// A tube along a path. Along less than two points there is none.
    pub(crate) fn tube(&mut self, path: &[Vec3], radius: f32, sides: u16, paint: &Paint) {
        let [start, next, ..] = path else {
            return;
        };
        let mut side = (*next - *start)
            .normalize_or(Vec3::Y)
            .any_orthonormal_vector();
        let first = u32::try_from(self.vertices.len()).unwrap_or(u32::MAX);
        for (index, &point) in path.iter().enumerate() {
            let before = path[index.saturating_sub(1)];
            let after = path[(index + 1).min(path.len() - 1)];
            let along = (after - before).normalize_or(Vec3::Y);
            // Carried along the path, so the tube does not twist.
            side = (side - along * side.dot(along)).normalize_or(along.any_orthonormal_vector());
            let up = along.cross(side);
            for step in 0..=sides {
                let angle = f32::from(step) / f32::from(sides) * std::f32::consts::TAU;
                let normal = side * angle.cos() + up * angle.sin();
                self.vertex(point + normal * radius, normal, WHITE, paint);
            }
        }
        let ring = u32::from(sides) + 1;
        let rings = u32::try_from(path.len()).unwrap_or(u32::MAX) - 1;
        for index in 0..rings {
            for step in 0..u32::from(sides) {
                let at = first + index * ring + step;
                self.indices
                    .extend([at, at + 1, at + ring + 1, at, at + ring + 1, at + ring]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The volume inside, which is only right if every face looks outward.
    fn volume(mesh: &Mesh) -> f32 {
        let at = |i: u32| Vec3::from(mesh.vertices[i as usize].position);
        mesh.indices
            .as_chunks()
            .0
            .iter()
            .map(|&[a, b, c]| at(a).dot(at(b).cross(at(c))) / 6.0)
            .sum()
    }

    #[test]
    fn a_tube_that_goes_nowhere_is_nothing() {
        let paint = Paint::new(0xff_ff_ff, 0.5);
        for path in [&[][..], &[Vec3::ONE]] {
            let mut mesh = Mesh::default();
            mesh.tube(path, 1.0, 8, &paint);
            assert_eq!(mesh.indices, [0_u32; 0]);
        }
        // And one between two points that are the same breaks nothing.
        let mut mesh = Mesh::default();
        mesh.tube(&[Vec3::ONE; 2], 1.0, 8, &paint);
        assert!(mesh.vertices.iter().all(|v| v.position[0].is_finite()));
    }

    #[test]
    fn shapes_are_closed_and_face_outward() {
        let paint = Paint::new(0xff_ff_ff, 0.5);
        let mut mesh = Mesh::default();
        mesh.block(Vec3::ZERO, Vec3::new(2.0, 3.0, 4.0), 0.0, &paint);
        assert!((volume(&mesh) - 24.0).abs() < 1e-3);

        let mut mesh = Mesh::default();
        mesh.block(Vec3::ZERO, Vec3::new(2.0, 3.0, 4.0), 0.1, &paint);
        assert!((23.0..24.0).contains(&volume(&mesh)), "{}", volume(&mesh));

        let mut mesh = Mesh::default();
        let square = [(0.0, 0.0), (2.0, 0.0), (2.0, 4.0), (0.0, 4.0)].map(Vec2::from);
        mesh.prism(&square, 1.0, 4.0, 0.0, &paint);
        assert!((volume(&mesh) - 24.0).abs() < 1e-3, "{}", volume(&mesh));
        let mut mesh = Mesh::default();
        mesh.prism(&square, 1.0, 4.0, 0.1, &paint);
        assert!((23.0..24.0).contains(&volume(&mesh)), "{}", volume(&mesh));

        let mut mesh = Mesh::default();
        mesh.post(Vec3::ONE, 1.0, 2.0, 0.0, &paint);
        assert!((volume(&mesh) - std::f32::consts::TAU).abs() < 0.1);
    }
}

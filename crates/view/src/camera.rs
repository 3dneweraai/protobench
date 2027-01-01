use std::f32::consts::{FRAC_PI_2, TAU};

use glam::{Mat4, Vec2, Vec3};

/// Orbits around a point.
///
/// One that looks [straight down](Camera::is_from_above) has no perspective:
/// what is as wide on the bench is as wide in the picture, high or low, and
/// nothing hides what is beside it.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// What it looks at.
    pub target: Vec3,
    /// Around the vertical, in radians; 0 looks from the front.
    pub yaw: f32,
    /// Above the desk, in radians: a quarter of a turn looks straight down.
    pub pitch: f32,
    /// To the target, in millimeters.
    pub distance: f32,
}

/// A line from the eye through a point of the picture.
#[derive(Debug, Clone, Copy)]
pub struct Ray {
    /// The eye. With no perspective each point of the picture has its own, as
    /// far from what is looked at as the camera is.
    pub origin: Vec3,
    /// Of length 1.
    pub direction: Vec3,
}

const FIELD: f32 = 0.55;
/// Close enough to fill the window with a tiny part.
const CLOSEST: f32 = 16.0;
/// As far as a person backs away.
const FARTHEST: f32 = 600.0;
/// As steep as a person turns it with a drag. Past here, on the way to
/// straight down, the perspective goes.
const STEEPEST: f32 = 1.55;
/// From how high the light off things goes straight up, with no perspective.
const FAR_UP: f32 = 100_000.0;
/// More than the height of anything on the bench.
const HEADROOM: f32 = 500.0;

impl Camera {
    /// Takes in the whole bench, for a picture `aspect` times as wide as tall.
    pub fn whole(aspect: f32) -> Self {
        Self {
            target: Vec3::new(84.0, 2.0, 28.0),
            yaw: -0.32,
            pitch: 0.80,
            distance: 215.0 * (1.75 / aspect.max(0.2)).max(1.0),
        }
    }

    /// The same when the breadboard is all there is on the desk.
    pub fn on_breadboard(aspect: f32) -> Self {
        Self {
            target: Vec3::new(125.0, 4.0, 29.0),
            distance: 150.0 * (1.6 / aspect.max(0.2)).max(1.0),
            ..Self::whole(aspect)
        }
    }

    /// This view, moved back as far as it takes for all of `room` to show
    /// with some air around it: nothing changes when it already does.
    #[must_use]
    pub fn holding(self, room: &crate::Body, aspect: f32) -> Self {
        /// How much of the picture is left empty at each edge.
        const AIR: f32 = 0.03;
        let corners = (0..8u8).map(|n| {
            let pick = |bit: u8, low: f32, high: f32| if n & bit == 0 { low } else { high };
            Vec3::new(
                pick(1, room.min.x, room.max.x),
                pick(2, room.min.y, room.max.y),
                pick(4, room.min.z, room.max.z),
            )
        });
        let corners: Vec<Vec3> = corners.collect();
        let shows = |camera: &Self| {
            corners.iter().all(|corner| {
                camera.project(*corner, aspect).is_some_and(|at| {
                    (AIR..=1.0 - AIR).contains(&at.x) && (AIR..=1.0 - AIR).contains(&at.y)
                })
            })
        };
        if shows(&self) {
            return self;
        }
        // Around the middle of it, and back until it fits.
        let middle = (room.min + room.max) / 2.0;
        let mut camera = Self {
            target: Vec3::new(middle.x, self.target.y, middle.z),
            ..self
        };
        while !shows(&camera) && camera.distance < 1_500.0 {
            camera.distance *= 1.04;
        }
        camera
    }

    /// The same place from straight above, with the rows of the breadboard
    /// level in the picture.
    #[must_use]
    pub fn from_above(self) -> Self {
        Self {
            // The nearest full turn, not to spin on the way there.
            yaw: (self.yaw / TAU).round() * TAU,
            pitch: FRAC_PI_2,
            ..self
        }
    }

    /// Whether it looks straight down, with no perspective.
    pub fn is_from_above(&self) -> bool {
        self.pitch >= FRAC_PI_2 - 1e-4
    }

    /// Whether there is nothing to see of the way from here to another view.
    pub fn is_at(&self, other: &Self) -> bool {
        let apart = |a: f32, b: f32| (a - b).abs();
        apart(self.distance, other.distance) < 0.2
            && self.target.distance(other.target) < 0.1
            && apart(self.yaw, other.yaw) < 0.002
            && apart(self.pitch, other.pitch) < 0.002
    }

    /// Turns by a drag of so many points. One that looks straight down is as
    /// a drawing is, and stays so.
    pub fn orbit(&mut self, drag: Vec2) {
        if self.is_from_above() {
            return;
        }
        self.yaw -= drag.x * 0.006;
        self.pitch = (self.pitch + drag.y * 0.006).clamp(0.08, STEEPEST);
    }

    /// How many millimeters the picture shows above its middle, for each one
    /// between it and the eye.
    fn half() -> f32 {
        (FIELD / 2.0).tan()
    }

    /// The field it sees and how far its eye is. The last bit of the way to
    /// straight down backs off as the field narrows: what it looks at stays as
    /// large, and the perspective goes little by little.
    fn lens(&self) -> (f32, f32) {
        let gone = (self.pitch - STEEPEST) / (FRAC_PI_2 - STEEPEST);
        if gone <= 0.0 {
            return (FIELD, self.distance);
        }
        let field = FIELD * (1.0 - gone).max(0.02);
        (field, self.distance * Self::half() / (field / 2.0).tan())
    }

    /// To the right in the picture, and up in it.
    pub(crate) fn axes(&self) -> (Vec3, Vec3) {
        let (sin, cos) = self.yaw.sin_cos();
        let right = Vec3::new(cos, 0.0, -sin);
        (right, self.toward_eye().cross(right))
    }

    /// From the target to the eye, of length 1.
    fn toward_eye(&self) -> Vec3 {
        if self.is_from_above() {
            return Vec3::Y;
        }
        let (sin, cos) = self.yaw.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        Vec3::new(sin * flat, up, cos * flat)
    }

    /// Slides over the desk by a drag, in a view `height` points tall.
    pub fn pan(&mut self, drag: Vec2, height: f32) {
        let scale = 2.0 * self.distance * Self::half() / height.max(1.0);
        let (sin, cos) = self.yaw.sin_cos();
        let right = Vec3::new(cos, 0.0, -sin);
        let front = Vec3::new(sin, 0.0, cos);
        // Along the desk a point of the picture is longer, seen from low.
        let depth = scale / self.pitch.sin().max(0.35);
        self.target -= right * drag.x * scale + front * drag.y * depth;
        self.target.x = self.target.x.clamp(-60.0, 230.0);
        self.target.z = self.target.z.clamp(-70.0, 130.0);
    }

    /// How wide so many points of a view `height` points tall are, for each
    /// millimeter away.
    pub fn spread(points: f32, height: f32) -> f32 {
        2.0 * Self::half() * points / height.max(1.0)
    }

    /// The same view, close to something.
    #[must_use]
    pub fn close_to(self, body: &crate::Body) -> Self {
        let size = (body.max - body.min).length();
        Self {
            target: (body.min + body.max) / 2.0,
            pitch: self.pitch.max(0.6),
            distance: (size * 5.0).clamp(CLOSEST, 200.0),
            ..self
        }
    }

    /// Part of the way to another view: 0 is here and 1 is there.
    #[must_use]
    pub fn toward(self, other: Self, part: f32) -> Self {
        let mix = |a: f32, b: f32| a + (b - a) * part;
        Self {
            target: self.target.lerp(other.target, part),
            yaw: mix(self.yaw, other.yaw),
            pitch: mix(self.pitch, other.pitch),
            distance: mix(self.distance, other.distance),
        }
    }

    /// Comes closer by `factor` above 1, or backs away. What is farther than
    /// anybody backs away, for all of the bench to show in a narrow window,
    /// does not come closer by itself.
    pub fn zoom(&mut self, factor: f32) {
        let farthest = self.distance.max(FARTHEST);
        self.distance = (self.distance / factor).clamp(CLOSEST, farthest);
    }

    /// Where it is seen from. With no perspective, so far up that every point
    /// of the bench is seen from the same side.
    pub(crate) fn eye(&self) -> Vec3 {
        let away = if self.is_from_above() {
            FAR_UP
        } else {
            self.lens().1
        };
        self.target + self.toward_eye() * away
    }

    pub(crate) fn matrix(&self, aspect: f32) -> Mat4 {
        use glam::camera::rh::{proj::directx, view::look_at_mat4};
        let (_, up) = self.axes();
        if self.is_from_above() {
            let tall = self.distance * Self::half();
            let wide = tall * aspect;
            let from = self.target + Vec3::Y * HEADROOM;
            let view = look_at_mat4(from, self.target, up);
            return directx::orthographic(-wide, wide, -tall, tall, 0.0, 2.0 * HEADROOM) * view;
        }
        let (field, away) = self.lens();
        let view = look_at_mat4(self.eye(), self.target, up);
        // How much farther than it looks: nothing is there.
        let back = away - self.distance;
        let near = 3.0 + (back - HEADROOM).max(0.0);
        directx::perspective(field, aspect, near, back + 2_000.0) * view
    }

    /// The ray through a point of the picture, both coordinates from 0 at the
    /// top left to 1.
    pub fn ray(&self, at: Vec2, aspect: f32) -> Ray {
        let flat = Vec3::new(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.5);
        if self.is_from_above() {
            let (right, up) = self.axes();
            let tall = self.distance * Self::half();
            let aside = right * flat.x * tall * aspect + up * flat.y * tall;
            return Ray {
                origin: self.target + aside + Vec3::Y * self.distance,
                direction: Vec3::NEG_Y,
            };
        }
        let inverse = self.matrix(aspect).inverse();
        let origin = self.eye();
        Ray {
            origin,
            direction: (inverse.project_point3(flat) - origin).normalize(),
        }
    }

    /// Where a point falls in the picture, as [`Camera::ray`] takes it. `None`
    /// behind the eye.
    pub fn project(&self, point: Vec3, aspect: f32) -> Option<Vec2> {
        let clip = self.matrix(aspect) * point.extend(1.0);
        (clip.w > 0.0).then(|| {
            let flat = clip.truncate() / clip.w;
            Vec2::new(flat.x * 0.5 + 0.5, 0.5 - flat.y * 0.5)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_moves_back_until_all_of_it_shows() {
        let whole = Camera::whole(1.6);
        let board = crate::Body {
            min: Vec3::new(20.0, 0.0, 10.0),
            max: Vec3::new(140.0, 20.0, 50.0),
        };
        // What shows already is left as it is.
        assert_eq!(whole.holding(&board, 1.6), whole);
        // What does not is all in the picture after.
        let wide = crate::Body {
            min: Vec3::new(-40.0, 0.0, -20.0),
            max: Vec3::new(330.0, 30.0, 190.0),
        };
        assert!(whole.project(wide.max, 1.6).is_none_or(|at| at.x > 1.0));
        let camera = whole.holding(&wide, 1.6);
        assert!(camera.distance > whole.distance);
        for corner in [wide.min, wide.max, wide.min.with_x(330.0)] {
            let at = camera.project(corner, 1.6).unwrap();
            assert!((0.0..=1.0).contains(&at.x) && (0.0..=1.0).contains(&at.y));
        }
    }

    #[test]
    fn a_view_from_far_stays_there_until_it_is_brought_closer() {
        // All of the bench, on a phone.
        let whole = Camera::whole(390.0 / 760.0);
        assert!(whole.distance > FARTHEST);
        let mut camera = whole;
        camera.zoom(1.0);
        assert_eq!(camera, whole);
        camera.zoom(0.5);
        assert_eq!(camera, whole);
        camera.zoom(1.1);
        assert!((camera.distance - whole.distance / 1.1).abs() < 0.1);
        let mut camera = Camera::whole(1.75);
        camera.zoom(0.01);
        assert!((camera.distance - FARTHEST).abs() < 0.1);
    }

    #[test]
    fn from_above_nothing_leans() {
        let mut camera = Camera::whole(1.6);
        camera.yaw += TAU;
        let above = camera.from_above();
        assert!(above.is_from_above() && !camera.is_from_above());
        // It gets there without a spin.
        assert!((above.yaw - TAU).abs() < 1e-4);
        assert_eq!(
            (above.target, above.distance),
            (camera.target, camera.distance)
        );
        let at = |point: Vec3| above.project(point, 1.6).unwrap();
        let hole = Vec3::new(120.0, 0.0, 12.0);
        // High or low, it is at the same point.
        assert!(at(hole).distance(at(hole.with_y(40.0))) < 1e-4);
        // Rows are level, and columns upright.
        assert!((at(hole).y - at(hole + Vec3::X * 60.0).y).abs() < 1e-4);
        assert!((at(hole).x - at(hole + Vec3::Z * 30.0).x).abs() < 1e-4);
        // To the right is to the right, and what is near the person is below.
        assert!(at(hole + Vec3::X).x > at(hole).x);
        assert!(at(hole + Vec3::Z).y > at(hole).y);
        // A step is as long to the right as down, in a picture 1.6 times as
        // wide as tall, and as long at every edge of it.
        let right = (at(hole + Vec3::X * 10.0).x - at(hole).x) * 1.6;
        let down = at(hole + Vec3::Z * 10.0).y - at(hole).y;
        assert!((right - down).abs() < 1e-4, "{right} {down}");
        let far = Vec3::new(10.0, 25.0, 50.0);
        let there = at(far + Vec3::Z * 10.0).y - at(far).y;
        assert!((there - down).abs() < 1e-4);
        // Just what it looked at before is as large, in the middle.
        let target = camera.target;
        assert!(at(target).distance(Vec2::splat(0.5)) < 1e-4);
        let aside = camera
            .project(target + camera.axes().0 * 10.0, 1.6)
            .unwrap();
        assert!((aside.x - 0.5 - right / 1.6).abs() < 1e-3, "{aside}");
    }

    #[test]
    fn a_ray_from_above_goes_straight_down_through_what_it_projects_from() {
        let mut camera = Camera::whole(1.6).from_above();
        for distance in [40.0, 215.0, 600.0] {
            camera.distance = distance;
            for point in [Vec3::new(90.0, 9.0, 12.0), camera.target, Vec3::ZERO] {
                let ray = camera.ray(camera.project(point, 1.6).unwrap(), 1.6);
                assert_eq!(ray.direction, Vec3::NEG_Y);
                assert!((ray.origin - point).with_y(0.0).length() < 0.02, "{point}");
                // As far as what beside it a finger reaches is measured by.
                assert!((ray.origin.y - camera.target.y - distance).abs() < 0.01);
            }
        }
    }

    #[test]
    fn the_way_to_above_has_no_jump() {
        let start = Camera::whole(1.6);
        let above = start.from_above();
        let points = [Vec3::new(20.0, 5.0, 10.0), Vec3::new(140.0, 20.0, 50.0)];
        let seen = |camera: &Camera| points.map(|point| camera.project(point, 1.6).unwrap());
        // The last tenth of the way, where the perspective goes, step by step.
        let mut last = seen(&start.toward(above, 0.9));
        for step in 1..=400_u16 {
            let camera = start.toward(above, 0.9 + f32::from(step) / 4_000.0);
            let now = seen(&camera);
            for (a, b) in now.iter().zip(last) {
                assert!(a.distance(b) < 0.004, "step {step}: {a} {b}");
            }
            last = now;
        }
        for (a, b) in seen(&above).iter().zip(last) {
            assert!(a.distance(b) < 0.004, "{a} {b}");
        }
        assert!(!start.is_at(&above) && above.is_at(&above));
    }

    #[test]
    fn a_drag_does_not_turn_what_is_seen_from_above() {
        let above = Camera::whole(1.6).from_above();
        let mut camera = above;
        camera.orbit(Vec2::new(40.0, 30.0));
        assert_eq!(camera, above);
        // It slides as far as the pointer goes, and what a wheel does stays.
        let point = Vec3::new(90.0, 9.0, 12.0);
        let from = camera.project(point, 1.6).unwrap();
        camera.pan(Vec2::new(16.0, 10.0), 100.0);
        let to = camera.project(point, 1.6).unwrap();
        assert!(
            (to - from).distance(Vec2::new(0.1, 0.1)) < 1e-3,
            "{}",
            to - from
        );
        camera.zoom(1.5);
        assert!(camera.is_from_above());
        let body = crate::Body {
            min: Vec3::new(100.0, 8.0, 10.0),
            max: Vec3::new(110.0, 14.0, 14.0),
        };
        assert!(camera.close_to(&body).is_from_above());
        let far = crate::Body {
            min: Vec3::new(-40.0, 0.0, -20.0),
            max: Vec3::new(330.0, 30.0, 190.0),
        };
        let all = above.holding(&far, 1.6);
        assert!(all.is_from_above());
        let corner = all.project(far.max, 1.6).unwrap();
        assert!(corner.x < 1.0 && corner.y < 1.0, "{corner}");
    }

    #[test]
    fn a_ray_goes_through_what_it_projects_from() {
        let camera = Camera::whole(1.6);
        let point = Vec3::new(120.0, 9.0, 12.0);
        let ray = camera.ray(camera.project(point, 1.6).unwrap(), 1.6);
        let along = (point - ray.origin).normalize();
        assert!(along.dot(ray.direction) > 0.999_999);
    }
}

use glam::{Mat4, Vec2, Vec3};

/// Orbits around a point.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Camera {
    /// What it looks at.
    pub target: Vec3,
    /// Around the vertical, in radians; 0 looks from the front.
    pub yaw: f32,
    /// Above the desk, in radians.
    pub pitch: f32,
    /// To the target, in millimeters.
    pub distance: f32,
}

/// A line from the eye through a point of the picture.
#[derive(Debug, Clone, Copy)]
pub struct Ray {
    /// The eye.
    pub origin: Vec3,
    /// Of length 1.
    pub direction: Vec3,
}

const FIELD: f32 = 0.55;
/// Close enough to fill the window with a tiny part.
const CLOSEST: f32 = 16.0;
/// As far as a person backs away.
const FARTHEST: f32 = 600.0;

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

    /// Turns by a drag of so many points.
    pub fn orbit(&mut self, drag: Vec2) {
        self.yaw -= drag.x * 0.006;
        self.pitch = (self.pitch + drag.y * 0.006).clamp(0.08, 1.55);
    }

    /// Slides over the desk by a drag, in a view `height` points tall.
    pub fn pan(&mut self, drag: Vec2, height: f32) {
        let scale = 2.0 * self.distance * (FIELD / 2.0).tan() / height.max(1.0);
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
        2.0 * (FIELD / 2.0).tan() * points / height.max(1.0)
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

    pub(crate) fn eye(&self) -> Vec3 {
        let (sin, cos) = self.yaw.sin_cos();
        let (up, flat) = self.pitch.sin_cos();
        self.target + Vec3::new(sin * flat, up, cos * flat) * self.distance
    }

    pub(crate) fn matrix(&self, aspect: f32) -> Mat4 {
        let view = glam::camera::rh::view::look_at_mat4(self.eye(), self.target, Vec3::Y);
        glam::camera::rh::proj::directx::perspective(FIELD, aspect, 3.0, 2_000.0) * view
    }

    /// The ray through a point of the picture, both coordinates from 0 at the
    /// top left to 1.
    pub fn ray(&self, at: Vec2, aspect: f32) -> Ray {
        let inverse = self.matrix(aspect).inverse();
        let flat = Vec3::new(at.x * 2.0 - 1.0, 1.0 - at.y * 2.0, 0.5);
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
    fn a_ray_goes_through_what_it_projects_from() {
        let camera = Camera::whole(1.6);
        let point = Vec3::new(120.0, 9.0, 12.0);
        let ray = camera.ray(camera.project(point, 1.6).unwrap(), 1.6);
        let along = (point - ray.origin).normalize();
        assert!(along.dot(ray.direction) > 0.999_999);
    }
}

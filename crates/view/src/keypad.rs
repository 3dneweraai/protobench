//! Pointing at one of the keys of a part that has many.

use crate::{Ray, Scene};

impl Scene {
    /// The key of a keypad a ray meets, counted as they are printed. `None`
    /// between two keys, and for what is no keypad.
    pub fn key_at(&self, part: usize, ray: &Ray) -> Option<usize> {
        let first = (*self.keys_of.get(part)?)?;
        let next = self.keys_of[part + 1..].iter().flatten().next();
        let last = next.copied().unwrap_or(self.key_bodies.len());
        let keys = self.key_bodies.get(first..last)?;
        let met = keys.iter().enumerate();
        let met = met.filter_map(|(key, body)| Some((key, body.hit(ray)?)));
        met.min_by(|a, b| a.1.total_cmp(&b.1)).map(|(key, _)| key)
    }
}

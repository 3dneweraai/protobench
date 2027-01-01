//! What is printed on the parts of libraries that are not ours. Ours are known
//! before anything is drawn and are in the one picture of `decal`. Others come
//! as the program runs: each of their labels gets a place on a sheet the first
//! time it is drawn, and keeps it.

use std::{
    collections::HashMap,
    sync::{Mutex, MutexGuard, PoisonError},
};

use glam::Vec2;
use protobench_library::drawing::Label;

use crate::decal::{APART, Canvas, SCALE, Sheet, halves, near, printed};

/// The side of a sheet, in pixels.
pub(crate) const SIDE: u16 = 1024;
/// The most sheets there are: each takes 4 MB here, and a third more on the
/// graphics card.
const MOST: usize = 8;

/// Where a label is: the sheet, and its top left corner there.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Place {
    sheet: usize,
    at: Vec2,
}

#[derive(Default)]
struct Sheets {
    /// By where the label is in memory: two versions of a library have parts
    /// with the same name. A library that is known stays for good.
    places: HashMap<usize, Option<Place>>,
    /// Each sheet, and how many labels are on it.
    sheets: Vec<(Canvas, usize)>,
    /// Where the next one goes on the last, and the row after that.
    pen: Vec2,
    next: f32,
}

static SHEETS: Mutex<Option<Sheets>> = Mutex::new(None);

fn with<T>(does: impl FnOnce(&mut Sheets) -> T) -> T {
    let mut sheets: MutexGuard<'_, Option<Sheets>> =
        SHEETS.lock().unwrap_or_else(PoisonError::into_inner);
    does(sheets.get_or_insert_default())
}

impl Sheets {
    /// The place of a label, which is printed there when it is new. None when
    /// all the sheets are full.
    fn place(&mut self, label: &'static Label) -> Option<Place> {
        let key = std::ptr::from_ref(label).addr();
        if let Some(place) = self.places.get(&key) {
            return *place;
        }
        let place = self.room(label.size.map(near).into());
        if let Some(place) = place {
            let (canvas, count) = &mut self.sheets[place.sheet];
            canvas.turn_to(place.at);
            printed(canvas, label);
            *count += 1;
        }
        self.places.insert(key, place);
        place
    }

    /// Finds room for so much, in rows from the top.
    fn room(&mut self, size: Vec2) -> Option<Place> {
        // Whole half millimeters are whole pixels.
        let size = (size * 2.0).ceil() / 2.0;
        let edge = f32::from(SIDE) / SCALE - APART;
        if self.pen.x + size.x > edge {
            self.pen = Vec2::new(APART, self.next);
        }
        if self.sheets.is_empty() || self.pen.y + size.y > edge {
            if self.sheets.len() == MOST {
                return None;
            }
            self.sheets.push((Canvas::new(SIDE), 0));
            (self.pen, self.next) = (Vec2::splat(APART), APART);
        }
        let place = Place {
            sheet: self.sheets.len() - 1,
            at: self.pen,
        };
        self.pen.x += size.x + APART;
        self.next = self.next.max(self.pen.y + size.y + APART);
        Some(place)
    }
}

/// The corners of a label, so much inside its edges: top left, bottom left,
/// bottom right, top right. Across, the first sheet is from -2 to -1, the one
/// after from -3 to -2, and so on: what is in the other picture is from 0 on,
/// and nothing is between the two.
/// None when there is no room for it any more.
pub(crate) fn label(label: &'static Label, inset: f32) -> Option<[[f32; 2]; 4]> {
    let place = with(|sheets| sheets.place(label))?;
    #[allow(clippy::cast_precision_loss)]
    let before = (place.sheet + 2) as f32;
    let sheet = Sheet::at(place.at);
    let corners = sheet.corners(label, inset, SIDE);
    Some(corners.map(|[across, down]| [across - before, down]))
}

/// How many sheets there are.
pub(crate) fn count() -> usize {
    with(|sheets| sheets.sheets.len())
}

/// Shows every sheet with more on it than was `seen`, with its smaller
/// versions, and remembers that it was.
pub(crate) fn changed(seen: &mut Vec<usize>, mut show: impl FnMut(usize, &[Vec<u8>])) {
    with(|sheets| {
        seen.resize(sheets.sheets.len(), 0);
        for (n, ((canvas, count), seen)) in sheets.sheets.iter().zip(seen).enumerate() {
            if count != seen {
                show(n, &halves(canvas.pixels().to_vec(), SIDE));
                *seen = *count;
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn labels(many: usize, size: [f64; 2]) -> Vec<&'static Label> {
        let label = || Label {
            size,
            ground: [1, 2, 3],
            marks: Vec::new(),
        };
        (0..many).map(|_| &*Box::leak(Box::new(label()))).collect()
    }

    #[test]
    fn each_label_has_its_own_place_and_keeps_it() {
        let mut sheets = Sheets::default();
        let mut all = labels(40, [12.0, 3.2]);
        all.extend(labels(6, [40.0, 30.0]));
        let places: Vec<Place> = all.iter().map(|l| sheets.place(l).unwrap()).collect();
        for (n, (label, place)) in all.iter().zip(&places).enumerate() {
            let [low, high] = [place.at, place.at + Vec2::from(label.size.map(near))];
            let edge = f32::from(SIDE) / SCALE;
            assert!(low.min_element() >= APART && high.max_element() <= edge - APART);
            for (other, there) in all.iter().zip(&places).skip(n + 1) {
                let far = there.at + Vec2::from(other.size.map(near));
                let is_apart = place.sheet != there.sheet
                    || high.cmplt(there.at).any()
                    || far.cmplt(low).any();
                assert!(is_apart, "{place:?} {there:?}");
            }
            assert_eq!(sheets.place(label), Some(*place));
        }
        assert!(sheets.sheets.len() > 1);
        let printed: usize = sheets.sheets.iter().map(|(_, count)| count).sum();
        assert_eq!(printed, all.len());
    }

    #[test]
    fn past_the_last_sheet_there_is_no_room_and_no_more_memory_is_taken() {
        let mut sheets = Sheets::default();
        let all = labels(MOST + 3, [40.0, 40.0]);
        let places = all.iter().filter_map(|label| sheets.place(label));
        assert_eq!(places.count(), MOST);
        assert_eq!(sheets.sheets.len(), MOST);
    }
}

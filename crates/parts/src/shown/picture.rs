//! The glass of a display in colours, as it is at one moment.

/// What is on the glass, and the light behind it. It is a copy, made when it is
/// asked for: there may be 150 KB of it, which change a thousand times between
/// one look and the next.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Picture {
    across: usize,
    /// How bright the light behind it is, up to 256.
    light: u32,
    how: u32,
    /// The colour of each dot in the memory of the display, row after row from
    /// the top left: five bits of red, six of green and five of blue.
    dots: Vec<u16>,
}

/// It shows its memory; it shows the opposite of each colour; red and blue are
/// in each other's place; and there is only all or nothing of each of the three.
const SHOWS: u32 = 1;
const OPPOSITE: u32 = 2;
const SWAPPED: u32 = 4;
const COARSE: u32 = 8;

impl Picture {
    /// What comes before the dots of one in the memory of a part.
    const BEFORE: usize = 8;

    /// One so many dots across and down, in the dark.
    pub fn dark(across: usize, down: usize) -> Self {
        Self {
            across,
            light: 0,
            how: 0,
            dots: vec![0; across * down],
        }
    }

    /// How many bytes tell one of this size.
    pub(crate) fn size(across: usize, down: usize) -> usize {
        Self::BEFORE + across * down * 2
    }

    /// What these bytes tell: a `u32`, how bright the light is; another, the
    /// bits of how the dots are shown; and a `u16` for each dot.
    pub(crate) fn read(across: usize, down: usize, from: &[u8]) -> Option<Self> {
        let from = from.get(..Self::size(across, down))?;
        let (light, from) = from.split_first_chunk()?;
        let (how, from) = from.split_first_chunk()?;
        Some(Self {
            across,
            light: u32::from_le_bytes(*light).min(256),
            how: u32::from_le_bytes(*how),
            dots: from
                .as_chunks()
                .0
                .iter()
                .copied()
                .map(u16::from_le_bytes)
                .collect(),
        })
    }

    /// How many dots it has from side to side.
    pub fn across(&self) -> usize {
        self.across
    }

    /// How many it has from top to bottom.
    pub fn down(&self) -> usize {
        self.dots.len().checked_div(self.across).unwrap_or(0)
    }

    /// Whether there is light behind the glass.
    pub fn is_lit(&self) -> bool {
        self.light > 0
    }

    /// How bright the light is, from 0 to 1.
    pub fn brightness(&self) -> f32 {
        // At most 256: a float holds it whole.
        #[allow(clippy::cast_precision_loss)]
        let light = self.light as f32;
        light / 256.0
    }

    /// Whether the glass shows what the display was told. While it does not,
    /// all the light comes through: the white screen of one that no program
    /// woke.
    pub fn is_on(&self) -> bool {
        self.how & SHOWS != 0
    }

    /// Red, green and blue of a dot, as the light comes through it.
    pub fn dot(&self, x: usize, y: usize) -> [u8; 3] {
        let dot = self.dots.get(x + self.across * y).copied();
        dot.filter(|_| x < self.across)
            .map_or([0; 3], |dot| self.seen(dot))
    }

    /// Every dot, row after row from the top left.
    pub fn dots(&self) -> impl Iterator<Item = [u8; 3]> {
        self.dots.iter().map(|dot| self.seen(*dot))
    }

    fn seen(&self, dot: u16) -> [u8; 3] {
        if !self.is_on() {
            return [0xff; 3];
        }
        let dot = if self.how & OPPOSITE != 0 { !dot } else { dot };
        // The first bits again after the last, for all of them to be 255.
        let eight = |bits: u16, count: u32| {
            let all = bits << (8 - count);
            (all | all >> count).to_le_bytes()[0]
        };
        let mut color = [
            eight(dot >> 11, 5),
            eight(dot >> 5 & 63, 6),
            eight(dot & 31, 5),
        ];
        if self.how & COARSE != 0 {
            color = color.map(|part| if part < 0x80 { 0 } else { 0xff });
        }
        if self.how & SWAPPED != 0 {
            color.swap(0, 2);
        }
        color
    }

    /// The colour most of its dots have: what it was filled with, most of the
    /// time.
    pub fn ground(&self) -> [u8; 3] {
        self.seen(self.most())
    }

    fn most(&self) -> u16 {
        let mut counts = vec![0_u32; 1 << 16];
        for dot in &self.dots {
            counts[usize::from(*dot)] += 1;
        }
        let most = (0..=u16::MAX).zip(&counts).rev();
        most.max_by_key(|(_, count)| **count)
            .map_or(0, |(dot, _)| dot)
    }

    /// How many dots are of another colour than most, and the corner of them:
    /// the first column and row with one, and the last. `None` with none.
    pub fn drawn(&self) -> Option<(u32, [usize; 4])> {
        if !self.is_on() {
            return None;
        }
        let ground = self.most();
        let mut all: Option<(u32, [usize; 4])> = None;
        for (n, _) in self.dots.iter().enumerate().filter(|(_, d)| **d != ground) {
            let (x, y) = (n % self.across, n / self.across);
            let (count, [left, top, right, _]) = all.unwrap_or((0, [x, y, x, y]));
            all = Some((count + 1, [left.min(x), top, right.max(x), y]));
        }
        all
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn told(light: u32, how: u32, dots: &[u16]) -> Picture {
        let mut bytes = [light, how].map(u32::to_le_bytes).concat();
        bytes.extend(dots.iter().flat_map(|dot| dot.to_le_bytes()));
        Picture::read(2, dots.len() / 2, &bytes).unwrap()
    }

    #[test]
    fn a_dot_is_seen_by_how_the_display_shows_it() {
        let dots = [0xf800, 0x07e0, 0x001f, 0xffff, 0x8410, 0];
        let colors = |how: u32| told(256, how, &dots).dots().collect::<Vec<_>>();
        let (red, green, blue) = ([255, 0, 0], [0, 255, 0], [0, 0, 255]);
        let [white, black] = [[255; 3], [0; 3]];
        assert_eq!(
            colors(SHOWS),
            [red, green, blue, white, [132, 130, 132], black]
        );
        assert_eq!(colors(SHOWS | SWAPPED)[..3], [blue, green, red]);
        assert_eq!(colors(SHOWS | OPPOSITE)[3..4], [black]);
        let coarse = colors(SHOWS | COARSE);
        assert_eq!(coarse, [red, green, blue, white, white, black]);
        // Told to show nothing, it lets all the light through.
        assert_eq!(colors(0), [white; 6]);
        let glass = told(128, SHOWS, &dots);
        assert_eq!((glass.across(), glass.down()), (2, 3));
        assert_eq!((glass.dot(0, 1), glass.dot(2, 0)), (blue, black));
        assert!(glass.is_lit() && (glass.brightness() - 0.5).abs() < 1e-6);
        assert!(!Picture::dark(2, 3).is_lit());
    }

    #[test]
    fn what_is_drawn_is_what_is_not_of_the_colour_of_most() {
        let dots = [7, 7, 7, 9, 7, 7, 9, 7];
        assert_eq!(told(1, SHOWS, &dots).drawn(), Some((2, [0, 1, 1, 3])));
        assert_eq!(told(1, 0, &dots).drawn(), None);
        assert_eq!(told(1, SHOWS, &[7; 8]).drawn(), None);
    }

    #[test]
    fn with_bytes_missing_there_is_no_picture() {
        assert_eq!(Picture::read(2, 2, &[0; 15]), None);
        assert!(Picture::read(2, 2, &[0; 16]).is_some());
    }
}

//! The drawing as a picture that stays sharp at any size.

use std::fmt::Write as _;

use protobench_project::LedColor;

use crate::{Anchor, DOT, Fill, PEN, Point, Schematic, Shape, Stroke, Text, Tone};

/// How many points of the picture the side of a square of the grid is.
const SCALE: f64 = 10.0;
/// What is left empty around it.
const MARGIN: f64 = 2.0;
const INK: &str = "#1d1d1f";

impl Schematic {
    /// The drawing as an SVG, on a white page.
    pub fn svg(&self) -> String {
        let corner = Point::new(self.area.from.x - MARGIN, self.area.from.y - MARGIN);
        let [wide, high] = [self.area.width(), self.area.height()]
            .map(|size| number((size + 2.0 * MARGIN) * SCALE));
        let mut page = Page {
            corner,
            text: format!(
                "<svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 {wide} {high}\" \
                 width=\"{wide}\" height=\"{high}\" \
                 font-family=\"Inter, Helvetica, Arial, sans-serif\">\n\
                 <rect width=\"{wide}\" height=\"{high}\" fill=\"#ffffff\"/>\n"
            ),
        };
        for wire in &self.wires {
            page.line(&wire.points, false, "none", PEN);
        }
        for symbol in &self.symbols {
            page.draw(&symbol.strokes, &symbol.texts);
        }
        for flag in &self.flags {
            page.draw(&flag.strokes, &flag.texts);
        }
        for dot in &self.dots {
            page.circle(dot.at, DOT, INK, 0.0);
        }
        page.text.push_str("</svg>\n");
        page.text
    }
}

struct Page {
    corner: Point,
    text: String,
}

impl Page {
    fn at(&self, point: Point) -> (String, String) {
        (
            number((point.x - self.corner.x) * SCALE),
            number((point.y - self.corner.y) * SCALE),
        )
    }

    fn draw(&mut self, strokes: &[Stroke], texts: &[Text]) {
        for stroke in strokes {
            let fill = color(stroke.fill);
            match &stroke.shape {
                Shape::Line { points, closed } => self.line(points, *closed, fill, stroke.width),
                Shape::Circle { center, radius } => {
                    self.circle(*center, *radius, fill, stroke.width);
                }
            }
        }
        for text in texts {
            self.write(text);
        }
    }

    // Writing to a string never fails.
    fn line(&mut self, points: &[Point], closed: bool, fill: &str, wide: f64) {
        let mut path = String::new();
        for (n, point) in points.iter().enumerate() {
            let (x, y) = self.at(*point);
            let step = if n == 0 { 'M' } else { 'L' };
            let _ = write!(path, "{step}{x} {y}");
        }
        if closed {
            path.push('Z');
        }
        let wide = number(wide * SCALE);
        let _ = writeln!(
            self.text,
            "<path d=\"{path}\" fill=\"{fill}\" stroke=\"{INK}\" stroke-width=\"{wide}\" \
             stroke-linecap=\"round\" stroke-linejoin=\"round\"/>"
        );
    }

    fn circle(&mut self, center: Point, radius: f64, fill: &str, wide: f64) {
        let (x, y) = self.at(center);
        let [radius, wide] = [radius, wide].map(|size| number(size * SCALE));
        let _ = writeln!(
            self.text,
            "<circle cx=\"{x}\" cy=\"{y}\" r=\"{radius}\" fill=\"{fill}\" stroke=\"{INK}\" \
             stroke-width=\"{wide}\"/>"
        );
    }

    fn write(&mut self, text: &Text) {
        // Its letters stand on a line a little under its middle.
        let (x, y) = self.at(Point::new(text.at.x, text.at.y + text.size * 0.36));
        let anchor = match text.anchor {
            Anchor::Start => "start",
            Anchor::Middle => "middle",
            Anchor::End => "end",
        };
        let (weight, ink) = match text.tone {
            Tone::Strong => (600, INK),
            Tone::Plain => (400, INK),
            Tone::Faint => (400, "#5b5b62"),
        };
        let size = number(text.size * SCALE);
        let words = escaped(&text.text);
        let _ = writeln!(
            self.text,
            "<text x=\"{x}\" y=\"{y}\" font-size=\"{size}\" font-weight=\"{weight}\" \
             text-anchor=\"{anchor}\" fill=\"{ink}\">{words}</text>"
        );
    }
}

/// A number with two decimals at most.
fn number(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    if text == "-0" { "0" } else { text }.to_owned()
}

/// What a person wrote, with nothing in it that is a mark of the file.
fn escaped(text: &str) -> String {
    let mut out = String::new();
    for letter in text.chars() {
        match letter {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            letter if letter.is_control() => out.push(' '),
            letter => out.push(letter),
        }
    }
    out
}

fn color(fill: Fill) -> &'static str {
    match fill {
        Fill::Empty => "none",
        Fill::Page => "#ffffff",
        Fill::Body => "#f4f2ec",
        Fill::Board => "#e6f0f4",
        Fill::Name => "#fff6d8",
        Fill::Ink => INK,
        Fill::Light(color) => match color {
            LedColor::Red => "#e5484d",
            LedColor::Yellow => "#f0b429",
            LedColor::Green => "#3aa861",
            LedColor::Blue => "#3f7fd9",
            LedColor::White => "#ffffff",
        },
    }
}

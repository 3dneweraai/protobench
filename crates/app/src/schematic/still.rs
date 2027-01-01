//! The schematic as a file of the person's: an SVG, or a PNG with the letters
//! of the window. The PNG is painted here and not by the graphics card, so it
//! is the same on any computer and in a browser.

use eframe::egui::{
    self, Color32, ColorImage, Pos2, Rect, TextureId, Theme, Ui, Vec2,
    epaint::{ImageData, Mesh, Primitive, Vertex},
};
use protobench_schematic::Schematic;

use super::{AROUND, Easel, Sight, small};
use crate::{app::App, text::tr, theme};

/// How many pixels the side of a square of the grid has.
const FINE: f32 = 24.0;
/// The most pixels a side of the picture has.
const LARGEST: f32 = 6_000.0;

/// What a schematic is saved as.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kept {
    Svg,
    Png,
}

impl Kept {
    fn ending(self) -> &'static str {
        match self {
            Self::Svg => "svg",
            Self::Png => "png",
        }
    }

    fn write(self, drawing: &Schematic) -> Option<Vec<u8>> {
        match self {
            Self::Svg => Some(drawing.svg().into_bytes()),
            Self::Png => png(drawing),
        }
    }
}

/// The drawing as a PNG, on a white page.
fn png(drawing: &Schematic) -> Option<Vec<u8>> {
    let page = paint(drawing);
    let [wide, high] = page.size.map(u32::try_from);
    let mut file = Vec::new();
    let mut encoder = png::Encoder::new(&mut file, wide.ok()?, high.ok()?);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::High);
    let mut writer = encoder.write_header().ok()?;
    writer.write_image_data(&page.pixels).ok()?;
    writer.finish().ok()?;
    Some(file)
}

/// Paints the drawing by day, with nothing marked and nothing lit.
fn paint(drawing: &Schematic) -> Page {
    let around = 2.0 * AROUND;
    let area = drawing.area;
    let size = Vec2::new(small(area.width()) + around, small(area.height()) + around);
    let scale = FINE.min(LARGEST / size.max_elem().max(1.0));
    let size = (size * scale).ceil().max(Vec2::splat(1.0));
    let rect = Rect::from_min_size(Pos2::ZERO, size);

    let mut t = theme::tokens(false);
    t.surface = Color32::WHITE;
    let ctx = egui::Context::default();
    theme::apply(&ctx);
    ctx.set_theme(Theme::Light);
    let input = egui::RawInput {
        screen_rect: Some(rect),
        ..egui::RawInput::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        let easel = Easel {
            painter: &ui.painter().with_clip_rect(rect),
            page: rect,
            sight: Sight {
                scale,
                ..Sight::whole(area, rect)
            },
            t,
        };
        easel.draw(drawing, &|_| false, &|_| 0.0);
    });
    let mut letters = ColorImage::filled([1, 1], Color32::WHITE);
    for delta in output
        .textures_delta
        .set
        .get(&TextureId::default())
        .into_iter()
        .flatten()
    {
        let ImageData::Color(image) = &delta.image;
        if delta.pos.is_none() {
            letters = image.as_ref().clone();
        }
    }
    // No graphics card takes them.
    output.textures_delta.clear();
    let mut page = Page::new(size);
    for clipped in ctx.tessellate(output.shapes, 1.0) {
        if let Primitive::Mesh(mesh) = &clipped.primitive {
            page.mesh(mesh, &letters);
        }
    }
    page
}

/// Pixels, three bytes each, from the top left.
struct Page {
    size: [usize; 2],
    pixels: Vec<u8>,
}

// Everything here is a pixel of a picture: far from what a cast loses.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
impl Page {
    fn new(size: Vec2) -> Self {
        let size = [size.x as usize, size.y as usize];
        Self {
            size,
            pixels: vec![255; size[0] * size[1] * 3],
        }
    }

    fn mesh(&mut self, mesh: &Mesh, letters: &ColorImage) {
        let (corners, _) = mesh.indices.as_chunks::<3>();
        for corners in corners {
            let [Some(one), Some(two), Some(three)] =
                corners.map(|n| mesh.vertices.get(n as usize).copied())
            else {
                continue;
            };
            self.triangle([one, two, three], letters);
        }
    }

    /// Lays a triangle over what is there. A pixel on an edge two of them
    /// share is of one of them only.
    fn triangle(&mut self, [one, mut two, mut three]: [Vertex; 3], letters: &ColorImage) {
        let mut whole = turn(one.pos, two.pos, three.pos);
        if whole < 0.0 {
            (two, three, whole) = (three, two, -whole);
        }
        if whole == 0.0 {
            return;
        }
        let around = Rect::from_points(&[one.pos, two.pos, three.pos]);
        let [wide, high] = self.size;
        let within = |at: f32, most: usize| (at.max(0.0) as usize).min(most);
        for y in within(around.top(), high)..within(around.bottom().ceil(), high) {
            for x in within(around.left(), wide)..within(around.right().ceil(), wide) {
                let at = Pos2::new(x as f32 + 0.5, y as f32 + 0.5);
                let sides = [(two, three), (three, one), (one, two)].map(|(from, to)| {
                    let side = turn(from.pos, to.pos, at);
                    let way = to.pos - from.pos;
                    let is_mine = way.y > 0.0 || way.y == 0.0 && way.x < 0.0;
                    (side > 0.0 || side == 0.0 && is_mine).then_some(side / whole)
                });
                let [Some(of_one), Some(of_two), Some(of_three)] = sides else {
                    continue;
                };
                let share =
                    [(one, of_one), (two, of_two), (three, of_three)].map(|(v, of)| (v, of as f32));
                let uv = share.iter().fold(Vec2::ZERO, |sum, (vertex, of)| {
                    sum + vertex.uv.to_vec2() * *of
                });
                let letter = texel(letters, uv);
                let ink: [f32; 4] = std::array::from_fn(|n| {
                    let own =
                        |(vertex, of): &(Vertex, f32)| f32::from(vertex.color.to_array()[n]) * of;
                    share.iter().map(own).sum::<f32>() * letter[n]
                });
                self.lay(x, y, ink);
            }
        }
    }

    /// Lays a color, its light already less what shows through it.
    fn lay(&mut self, x: usize, y: usize, [red, green, blue, cover]: [f32; 4]) {
        let first = (y * self.size[0] + x) * 3;
        let under = self.pixels.iter_mut().skip(first);
        for (under, ink) in under.zip([red, green, blue]) {
            let left = f32::from(*under) * (1.0 - cover / 255.0);
            *under = (ink + left).round().clamp(0.0, 255.0) as u8;
        }
    }
}

/// Twice the area of a triangle, and on which side of the first line its last
/// point is.
fn turn(from: Pos2, to: Pos2, at: Pos2) -> f64 {
    let [from, to, at] = [from, to, at].map(|p| (f64::from(p.x), f64::from(p.y)));
    (to.0 - from.0) * (at.1 - from.1) - (to.1 - from.1) * (at.0 - from.0)
}

/// What a texture has at a place, from 0 to 1, between its four nearest
/// points.
#[allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss
)]
fn texel(image: &ColorImage, uv: Vec2) -> [f32; 4] {
    let [wide, high] = [image.width(), image.height()];
    let along = (uv.x * wide as f32 - 0.5).clamp(0.0, wide.saturating_sub(1) as f32);
    let down = (uv.y * high as f32 - 0.5).clamp(0.0, high.saturating_sub(1) as f32);
    let (x, y) = (along as usize, down as usize);
    let (part, below) = (along.fract(), down.fract());
    let mut out = [0.0; 4];
    for (x, y, share) in [
        (x, y, (1.0 - part) * (1.0 - below)),
        (x + 1, y, part * (1.0 - below)),
        (x, y + 1, (1.0 - part) * below),
        (x + 1, y + 1, part * below),
    ] {
        let at = y.min(high.saturating_sub(1)) * wide + x.min(wide.saturating_sub(1));
        let color = image.pixels().get(at).copied().unwrap_or_default();
        for (out, channel) in out.iter_mut().zip(color.to_array()) {
            *out += share * f32::from(channel) / 255.0;
        }
    }
    out
}

/// What the file is called, with no ending.
fn file_name(project: &str) -> String {
    let word = tr("schematic", "esquematico");
    format!("{}-{word}", protobench_publish::slug(project))
}

/// The folder what a person downloads goes in.
#[cfg(not(target_arch = "wasm32"))]
pub(super) fn downloads() -> Option<std::path::PathBuf> {
    let home = std::env::home_dir()?;
    let config = std::env::var_os("XDG_CONFIG_HOME").map(std::path::PathBuf::from);
    let config = config.unwrap_or_else(|| home.join(".config"));
    // On Linux it is called what the person's language calls it.
    let named = std::fs::read_to_string(config.join("user-dirs.dirs")).unwrap_or_default();
    let all = [named_downloads(&named, &home), Some(home.join("Downloads"))];
    let found = all.into_iter().flatten().find(|folder| folder.is_dir());
    Some(found.unwrap_or(home))
}

/// The folder of downloads, as `user-dirs.dirs` names it.
#[cfg(not(target_arch = "wasm32"))]
fn named_downloads(text: &str, home: &std::path::Path) -> Option<std::path::PathBuf> {
    let line = |line: &str| {
        let folder = line.trim().strip_prefix("XDG_DOWNLOAD_DIR=")?;
        let folder = folder.trim_matches('"');
        Some(match folder.strip_prefix("$HOME") {
            Some(inside) => home.join(inside.trim_start_matches('/')),
            None => folder.into(),
        })
    };
    text.lines().find_map(line)
}

/// Writes a file in a folder, over none that is there: the second is `-2`.
#[cfg(not(target_arch = "wasm32"))]
pub(crate) fn put_in(
    folder: &std::path::Path,
    name: &str,
    ending: &str,
    bytes: &[u8],
) -> std::io::Result<std::path::PathBuf> {
    use std::io::{ErrorKind, Write as _};
    for n in 1..1_000 {
        let name = match n {
            1 => format!("{name}.{ending}"),
            n => format!("{name}-{n}.{ending}"),
        };
        let path = folder.join(name);
        let new = std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(&path);
        match new {
            Ok(mut file) => {
                file.write_all(bytes)?;
                return Ok(path);
            }
            Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Err(ErrorKind::AlreadyExists.into())
}

/// Gives a file to the browser, which puts it where it puts what is
/// downloaded.
#[cfg(target_arch = "wasm32")]
pub(super) fn hand_over(name: &str, bytes: &[u8]) -> Option<()> {
    use eframe::wasm_bindgen::JsCast;
    let parts = web_sys::js_sys::Array::of1(&web_sys::js_sys::Uint8Array::from(bytes));
    let blob = web_sys::Blob::new_with_u8_array_sequence(&parts).ok()?;
    let address = web_sys::Url::create_object_url_with_blob(&blob).ok()?;
    let document = web_sys::window()?.document()?;
    let link = document.create_element("a").ok()?;
    let link = link.dyn_into::<web_sys::HtmlAnchorElement>().ok()?;
    link.set_href(&address);
    link.set_download(name);
    link.click();
    web_sys::Url::revoke_object_url(&address).ok()
}

impl App {
    /// What a schematic can be saved as, to pick from: a picture of it, or
    /// what makes a board.
    pub(super) fn schematic_files(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.set_width(250.0);
        ui.spacing_mut().item_spacing.y = 2.0;
        let svg = tr("Sharp at any size", "Nítido em qualquer tamanho");
        let png = tr("A picture, for a message", "Uma imagem, para uma mensagem");
        let board = tr(
            "To make a real board of it",
            "Para fazer uma placa de verdade",
        );
        for (kept, name, about) in [
            (Some(Kept::Svg), "SVG", svg),
            (Some(Kept::Png), "PNG", png),
            (None, "KiCad", board),
        ] {
            let size = Vec2::new(ui.available_width(), 44.0);
            let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
            if response.hovered() || response.has_focus() {
                ui.painter().rect_filled(rect, 9.0, t.raised);
            }
            let write = |down: f32, text: &str, font, ink| {
                let at = rect.min + Vec2::new(10.0, down);
                let side = egui::Align2::LEFT_TOP;
                ui.painter().text(at, side, text, font, ink);
            };
            write(6.0, name, theme::medium(13.0), t.ink);
            write(24.0, about, theme::regular(11.0), t.ink_dim);
            let label = match kept {
                Some(_) => format!("{} {name}", tr("Save as", "Salvar como")),
                None => tr("Export to KiCad", "Exportar para o KiCad").to_owned(),
            };
            response.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, &label));
            if response.clicked() {
                match kept {
                    Some(kept) => self.save_schematic(kept),
                    None => self.save_for_kicad(),
                }
                ui.close();
            }
        }
    }

    /// Saves the schematic among what the person downloads, and says where.
    pub(crate) fn save_schematic(&mut self, kept: Kept) {
        // It can be asked for with the drawing not in sight.
        self.draw_schematic();
        let drawing = self
            .states
            .get::<super::Diagram>()
            .made
            .as_ref()
            .map(|made| &made.drawing);
        let Some(bytes) = drawing.and_then(|drawing| kept.write(drawing)) else {
            return;
        };
        let name = file_name(&self.sim.opened.project.name);
        let folder = self.folder_to_keep_in();
        self.save_file(&name, kept.ending(), &bytes, folder.as_deref());
    }

    /// The folder that was chosen for what is saved, if it is not the one of
    /// what the person downloads.
    #[cfg_attr(
        target_arch = "wasm32",
        allow(clippy::unused_self, clippy::unnecessary_wraps)
    )]
    pub(crate) fn folder_to_keep_in(&self) -> Option<std::path::PathBuf> {
        #[cfg(not(target_arch = "wasm32"))]
        return self.states.get::<super::Diagram>().folder.clone();
        // A browser has the one it has.
        #[cfg(target_arch = "wasm32")]
        None
    }

    /// Saves a file among what the person downloads, or in that folder, and
    /// says where. Answers where it is, when it is in a folder.
    #[cfg_attr(target_arch = "wasm32", allow(unused_variables))]
    pub(crate) fn save_file(
        &mut self,
        name: &str,
        ending: &str,
        bytes: &[u8],
        folder: Option<&std::path::Path>,
    ) -> Option<std::path::PathBuf> {
        #[cfg(not(target_arch = "wasm32"))]
        {
            let folder = folder.map(std::path::Path::to_owned).or_else(downloads);
            let saved = folder.map(|folder| put_in(&folder, name, ending, bytes));
            let told = match &saved {
                Some(Ok(path)) => format!("{} {}", tr("Saved:", "Salvo:"), path.display()),
                Some(Err(error)) => format!("{} {error}", tr("Not saved:", "Não salvo:")),
                None => tr(
                    "There is no folder to save it in",
                    "Não há pasta onde salvar",
                )
                .into(),
            };
            self.tell(&told);
            saved.and_then(Result::ok)
        }
        #[cfg(target_arch = "wasm32")]
        {
            if hand_over(&format!("{name}.{ending}"), bytes).is_none() {
                self.tell(tr(
                    "The browser did not take the file",
                    "O navegador não aceitou o arquivo",
                ));
            }
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use protobench_project::Project;

    use super::*;

    fn dimmer() -> Schematic {
        let text = include_str!("../../../../examples/dimmer/dimmer.json");
        Schematic::of(&Project::read(text).unwrap()).unwrap()
    }

    #[test]
    fn a_png_has_every_wire_and_every_letter_on_a_white_page() {
        let drawing = dimmer();
        let page = paint(&drawing);
        let [wide, high] = page.size;
        let at = |x: f32, y: f32| {
            let scale = FINE;
            let from = drawing.area.from;
            let x = (x - small(from.x) + AROUND) * scale;
            let y = (y - small(from.y) + AROUND) * scale;
            #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
            let first = (y as usize * wide + x as usize) * 3;
            [first, first + 1, first + 2].map(|n| page.pixels[n])
        };
        assert_eq!(page.pixels.len(), wide * high * 3);
        assert_eq!(page.pixels[..3], [255; 3]);
        for wire in &drawing.wires {
            for [one, other] in wire.points.array_windows() {
                let (x, y) = (f64::midpoint(one.x, other.x), f64::midpoint(one.y, other.y));
                let [red, ..] = at(small(x), small(y));
                assert!(red < 80, "{red} at {x} {y}");
            }
        }
        // A name is there: some of where it is written is dark.
        let name = |text: &&protobench_schematic::Text| text.text == "S1";
        let mut texts = drawing.symbols.iter().flat_map(|symbol| &symbol.texts);
        let name = texts.find(name).unwrap();
        let step = |n: u8| (f32::from(n) - 20.0) * 0.05;
        let mut around = (0..=40).flat_map(|x| (0..=40).map(move |y| (step(x), step(y))));
        let (x, y) = (small(name.at.x), small(name.at.y));
        assert!(around.any(|(along, down)| at(x + along, y + down)[0] < 90));
    }

    #[test]
    fn a_png_opens_as_one_and_is_the_same_each_time() {
        let file = png(&dimmer()).unwrap();
        let mut reader = png::Decoder::new(std::io::Cursor::new(&file))
            .read_info()
            .unwrap();
        let mut pixels = vec![0; reader.output_buffer_size().unwrap()];
        reader.next_frame(&mut pixels).unwrap();
        assert_eq!(pixels, paint(&dimmer()).pixels);
        assert_eq!(png(&dimmer()), Some(file));
    }

    #[test]
    fn a_file_is_saved_over_none_that_is_there() {
        let folder = std::env::temp_dir().join(format!("protobench-still-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let first = put_in(&folder, "lamp-schematic", "svg", b"one").unwrap();
        let second = put_in(&folder, "lamp-schematic", "svg", b"two").unwrap();
        assert!(first.ends_with("lamp-schematic.svg"));
        assert!(second.ends_with("lamp-schematic-2.svg"));
        assert_eq!(std::fs::read(first).unwrap(), b"one");
        assert_eq!(std::fs::read(second).unwrap(), b"two");
        std::fs::remove_dir_all(&folder).unwrap();
        assert!(put_in(&folder, "lamp", "svg", b"one").is_err());
    }

    #[test]
    fn the_folder_of_downloads_is_the_one_the_system_names() {
        let home = Path::new("/home/ada");
        let text =
            "# A comment\nXDG_DESKTOP_DIR=\"$HOME/Mesa\"\nXDG_DOWNLOAD_DIR=\"$HOME/Baixados\"\n";
        assert_eq!(named_downloads(text, home), Some(home.join("Baixados")));
        let text = "XDG_DOWNLOAD_DIR=\"/data/down\"\n";
        assert_eq!(named_downloads(text, home), Some("/data/down".into()));
        assert_eq!(named_downloads("", home), None);
    }
}

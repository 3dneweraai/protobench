//! A text to read or to type in: monospace, with the numbers of its lines, a
//! search, and a few colors for what it is written in. A line is never
//! wrapped, and of a long text only the lines that show are drawn.

use std::{
    hash::{Hash, Hasher},
    ops::Range,
    sync::Arc,
};

use eframe::egui::{
    self, Align, Align2, Color32, FontId, Galley, Id, Key, Layout, Modifiers, Pos2, Rect, Sense,
    Stroke, StrokeKind, TextBuffer, TextEdit, TextFormat, Ui, Vec2, pos2, text::LayoutJob, vec2,
};

use crate::{
    text::tr,
    theme::{self, Tokens, icon},
};

/// The size of the letters.
const SIZE: f32 = 12.0;
/// A text that is only read and has more lines than this is drawn line by
/// line, the ones that show: nothing in it can be selected, and it costs the
/// same however long it is.
const LONG: usize = 400;
/// How many columns a tab takes.
const TAB: usize = 4;
/// How tall the search is, with the gap under it.
const SEARCH: f32 = 36.0;

/// What a text is written in, for its colors.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Language {
    /// A project file.
    Json,
    /// The source of a program: C, or what an Arduino sketch is written in.
    C,
    /// A program, in Intel HEX.
    Hex,
    /// A README.
    Markdown,
    /// A scenario.
    Yaml,
    /// Anything else.
    Plain,
}

impl Language {
    /// What a file is written in, by its name.
    pub(crate) fn of(name: &str) -> Self {
        let ending = name.rsplit_once('.').map(|(_, ending)| ending);
        match ending.map(str::to_ascii_lowercase).as_deref() {
            Some("json") => Self::Json,
            Some("c" | "h" | "cpp" | "hpp" | "ino") => Self::C,
            Some("hex") => Self::Hex,
            Some("md") => Self::Markdown,
            Some("yaml" | "yml") => Self::Yaml,
            _ => Self::Plain,
        }
    }
}

/// A text to show: one that is only read, or one that is typed in.
#[derive(Debug)]
pub(crate) enum Text<'a> {
    /// It cannot be changed here.
    Read(&'a str),
    /// What is typed changes it.
    Edit(&'a mut String),
}

impl Text<'_> {
    fn as_str(&self) -> &str {
        match self {
            Self::Read(text) => text,
            Self::Edit(text) => text,
        }
    }
}

/// What a piece of a line is, for its color.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ink {
    Plain,
    /// What only holds the rest together: brackets, commas.
    Dim,
    /// What is not for the machine: comments, checksums.
    Faint,
    /// A name that means something: a key, a keyword, an address.
    Key,
    /// Text between quotes.
    Quoted,
    Number,
}

fn color(ink: Ink, t: Tokens) -> Color32 {
    match ink {
        Ink::Plain => t.ink,
        Ink::Dim => t.ink_dim,
        Ink::Faint => t.ink_faint,
        Ink::Key => t.accent,
        Ink::Quoted => t.ok,
        Ink::Number => t.warn,
    }
}

/// Where a run of bytes that `keep` takes ends.
fn run(bytes: &[u8], from: usize, keep: impl Fn(u8) -> bool) -> usize {
    let more = bytes[from..].iter().position(|byte| !keep(*byte));
    more.map_or(bytes.len(), |more| from + more)
}

/// Where what is between quotes ends, after the quote that closes it.
fn quoted(bytes: &[u8], from: usize) -> usize {
    let quote = bytes[from];
    let mut at = from + 1;
    while at < bytes.len() && bytes[at] != quote {
        at += if bytes[at] == b'\\' { 2 } else { 1 };
    }
    (at + 1).min(bytes.len())
}

fn json(line: &str, put: &mut dyn FnMut(&str, Ink)) {
    let bytes = line.as_bytes();
    let is_mark = |byte: u8| b"{}[],:".contains(&byte);
    let is_other =
        |byte: u8| !(byte == b'"' || byte == b'-' || byte.is_ascii_alphanumeric() || is_mark(byte));
    let mut at = 0;
    while at < bytes.len() {
        let from = at;
        let ink = match bytes[at] {
            b'"' => {
                at = quoted(bytes, at);
                // A name is what a colon follows.
                if line[at..].trim_start().starts_with(':') {
                    Ink::Key
                } else {
                    Ink::Quoted
                }
            }
            b'-' | b'0'..=b'9' => {
                at = run(bytes, at + 1, |b| {
                    b.is_ascii_alphanumeric() || b"+-.".contains(&b)
                });
                Ink::Number
            }
            byte if byte.is_ascii_alphabetic() => {
                at = run(bytes, at, |b| b.is_ascii_alphanumeric());
                match &line[from..at] {
                    "true" | "false" | "null" => Ink::Number,
                    _ => Ink::Plain,
                }
            }
            byte if is_mark(byte) => {
                at += 1;
                Ink::Dim
            }
            _ => {
                at = run(bytes, at + 1, is_other);
                Ink::Plain
            }
        };
        put(&line[from..at], ink);
    }
}

/// Words that C and an Arduino sketch read as their own.
const WORDS: [&str; 56] = [
    "HIGH",
    "INPUT",
    "INPUT_PULLUP",
    "LOW",
    "NULL",
    "OUTPUT",
    "bool",
    "boolean",
    "break",
    "byte",
    "case",
    "char",
    "class",
    "const",
    "continue",
    "default",
    "do",
    "double",
    "else",
    "enum",
    "extern",
    "false",
    "float",
    "for",
    "goto",
    "if",
    "inline",
    "int",
    "int16_t",
    "int32_t",
    "int8_t",
    "long",
    "private",
    "public",
    "register",
    "return",
    "short",
    "signed",
    "size_t",
    "sizeof",
    "static",
    "struct",
    "switch",
    "true",
    "typedef",
    "uint16_t",
    "uint32_t",
    "uint8_t",
    "union",
    "unsigned",
    "void",
    "volatile",
    "while",
    "word",
    "String",
    "new",
];

/// A line of C. `inside` says whether it starts in a comment that an earlier
/// line opened; it answers whether it ends in one.
fn c(line: &str, mut inside: bool, put: &mut dyn FnMut(&str, Ink)) -> bool {
    let bytes = line.as_bytes();
    let is_name = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    // Whether nothing but blanks came before, and whether this line includes.
    let (mut first, mut includes) = (true, false);
    let mut at = 0;
    while at < bytes.len() {
        let rest = &line[at..];
        if inside {
            let Some(end) = rest.find("*/") else {
                put(rest, Ink::Faint);
                return true;
            };
            put(&rest[..end + 2], Ink::Faint);
            at += end + 2;
            inside = false;
            continue;
        }
        if rest.starts_with("//") {
            put(rest, Ink::Faint);
            return false;
        }
        if rest.starts_with("/*") {
            put("/*", Ink::Faint);
            at += 2;
            inside = true;
            continue;
        }
        let from = at;
        let ink = match bytes[at] {
            b'"' | b'\'' => {
                at = quoted(bytes, at);
                Ink::Quoted
            }
            b'<' if includes => {
                at = run(bytes, at, |b| b != b'>');
                at = (at + 1).min(bytes.len());
                Ink::Quoted
            }
            b'#' if first => {
                at = run(bytes, at + 1, |b| b == b' ' || b == b'\t');
                at = run(bytes, at, is_name);
                includes = line[from..at].ends_with("include");
                Ink::Key
            }
            b'0'..=b'9' => {
                at = run(bytes, at, |b| is_name(b) || b == b'.');
                Ink::Number
            }
            byte if is_name(byte) => {
                at = run(bytes, at, is_name);
                if WORDS.contains(&&line[from..at]) {
                    Ink::Key
                } else {
                    Ink::Plain
                }
            }
            b' ' | b'\t' => {
                at = run(bytes, at, |b| b == b' ' || b == b'\t');
                put(&line[from..at], Ink::Plain);
                continue;
            }
            _ => {
                at += rest.chars().next().map_or(1, char::len_utf8);
                Ink::Plain
            }
        };
        first = false;
        put(&line[from..at], ink);
    }
    inside
}

/// A record of Intel HEX: how long, where, what kind, the bytes, their sum.
fn hex(line: &str, put: &mut dyn FnMut(&str, Ink)) {
    let digits = line.strip_prefix(':').unwrap_or_default();
    if digits.len() < 10 || !digits.bytes().all(|byte| byte.is_ascii_hexdigit()) {
        put(line, Ink::Plain);
        return;
    }
    let end = line.len() - 2;
    put(&line[..3], Ink::Faint);
    put(&line[3..7], Ink::Key);
    put(&line[7..9], Ink::Number);
    put(&line[9..end], Ink::Plain);
    put(&line[end..], Ink::Faint);
}

fn markdown(line: &str, put: &mut dyn FnMut(&str, Ink)) {
    if line.starts_with('#') {
        put(line, Ink::Key);
        return;
    }
    for (n, piece) in line.split('`').enumerate() {
        if n > 0 {
            put("`", Ink::Dim);
        }
        // Every other piece is between two of them.
        put(piece, if n % 2 == 1 { Ink::Quoted } else { Ink::Plain });
    }
}

/// A line of a scenario: names before a colon, and what they are.
fn yaml(line: &str, put: &mut dyn FnMut(&str, Ink)) {
    let bytes = line.as_bytes();
    let is_blank = |at: usize| bytes.get(at).is_none_or(|byte| *byte == b' ');
    // Whether nothing but blanks and dashes came before.
    let mut first = true;
    let mut at = 0;
    while at < bytes.len() {
        let from = at;
        let ink = match bytes[at] {
            b'#' if at == 0 || is_blank(at - 1) => {
                at = bytes.len();
                Ink::Faint
            }
            b' ' => {
                at = run(bytes, at, |b| b == b' ');
                put(&line[from..at], Ink::Plain);
                continue;
            }
            b'-' if first && is_blank(at + 1) => {
                put("-", Ink::Dim);
                at += 1;
                continue;
            }
            b'"' | b'\'' => {
                at = quoted(bytes, at);
                Ink::Quoted
            }
            b'{' | b'}' | b'[' | b']' | b',' | b':' => {
                at += 1;
                Ink::Dim
            }
            byte => {
                // Up to what ends it: a colon with a blank after it, a mark, or
                // a comment.
                let ends = |n: usize| match bytes[n] {
                    b':' => is_blank(n + 1),
                    b'#' => is_blank(n - 1),
                    mark => b"{}[],".contains(&mark),
                };
                let end = (from + 1..bytes.len()).find(|n| ends(*n));
                at = end.unwrap_or(bytes.len());
                match bytes.get(at) {
                    Some(b':') => Ink::Key,
                    _ if byte.is_ascii_digit() => Ink::Number,
                    _ => Ink::Plain,
                }
            }
        };
        first = false;
        put(&line[from..at], ink);
    }
}

/// Gives the pieces of a line, each with what it is: together they are the
/// line. Answers whether it ends inside a comment that goes on.
fn pieces(line: &str, language: Language, inside: bool, put: &mut dyn FnMut(&str, Ink)) -> bool {
    match language {
        Language::Json => json(line, put),
        Language::C => return c(line, inside, put),
        Language::Hex => hex(line, put),
        Language::Markdown => markdown(line, put),
        Language::Yaml => yaml(line, put),
        Language::Plain => put(line, Ink::Plain),
    }
    false
}

/// Adds text of one color to what is to be laid out. What has the color of
/// what came before joins it.
fn append(job: &mut LayoutJob, text: &str, font: &FontId, color: Color32) {
    if text.is_empty() {
        return;
    }
    match job.sections.last_mut() {
        Some(last) if last.format.color == color => {
            job.text.push_str(text);
            last.byte_range.end = egui::text::ByteIndex(job.text.len());
        }
        _ => job.append(text, 0.0, TextFormat::simple(font.clone(), color)),
    }
}

/// A whole text in its colors.
pub(crate) fn painted(text: &str, language: Language, font: &FontId, t: Tokens) -> LayoutJob {
    let mut job = LayoutJob::default();
    let mut inside = false;
    for (n, line) in text.split('\n').enumerate() {
        if n > 0 {
            append(&mut job, "\n", font, t.ink);
        }
        let mut put = |piece: &str, ink| append(&mut job, piece, font, color(ink, t));
        inside = pieces(line, language, inside, &mut put);
    }
    job
}

/// How many columns a piece of a line takes.
fn columns(text: &str) -> usize {
    text.chars().map(|c| if c == '\t' { TAB } else { 1 }).sum()
}

fn stamp(text: &str) -> u64 {
    let mut hasher = std::collections::hash_map::DefaultHasher::new();
    text.hash(&mut hasher);
    hasher.finish()
}

/// What was worked out of a text, until the text is another.
#[derive(Debug, Default)]
struct Index {
    /// The text it is of, by its hash, and what that is written in.
    of: Option<(u64, Language)>,
    /// Where each line starts, in bytes.
    starts: Vec<usize>,
    /// Which lines start inside a comment.
    inside: Vec<bool>,
    /// How many columns the longest line has.
    widest: usize,
    /// What was looked for, in small letters; `None` when it was not yet.
    sought: Option<String>,
    /// Where each thing found starts, in bytes, in order.
    found: Vec<usize>,
}

impl Index {
    fn read(&mut self, text: &str, language: Language) {
        let of = Some((stamp(text), language));
        if self.of == of {
            return;
        }
        self.of = of;
        self.sought = None;
        self.starts.clear();
        self.inside.clear();
        self.widest = 0;
        let (mut at, mut inside) = (0, false);
        for line in text.split('\n') {
            self.starts.push(at);
            self.inside.push(inside);
            self.widest = self.widest.max(columns(line));
            if language == Language::C {
                inside = c(line, inside, &mut |_, _| {});
            }
            at += line.len() + 1;
        }
    }

    /// Finds every place the text has what is looked for, whatever the case
    /// of its letters. Answers whether that was looked for anew.
    fn find(&mut self, text: &str, query: &str) -> bool {
        let query = query.to_ascii_lowercase();
        if self.sought.as_ref() == Some(&query) {
            return false;
        }
        self.found.clear();
        if !query.is_empty() {
            // The same bytes in small letters: places in the one are places
            // in the other.
            let small = text.to_ascii_lowercase();
            self.found
                .extend(small.match_indices(&query).map(|(at, _)| at));
        }
        self.sought = Some(query);
        true
    }

    fn lines(&self) -> usize {
        self.starts.len()
    }

    /// A line, without what ends it.
    fn line<'a>(&self, text: &'a str, line: usize) -> &'a str {
        let from = self.starts[line];
        let to = self
            .starts
            .get(line + 1)
            .map_or(text.len(), |next| next - 1);
        text.get(from..to)
            .unwrap_or_default()
            .trim_end_matches('\r')
    }

    /// The line a place of the text is on.
    fn line_of(&self, at: usize) -> usize {
        self.starts
            .partition_point(|start| *start <= at)
            .saturating_sub(1)
    }

    /// What was found on these lines: which of them it is, its line, and the
    /// columns it takes.
    fn found_on(&self, text: &str, lines: &Range<usize>) -> Vec<(usize, usize, Range<usize>)> {
        let long = self.sought.as_ref().map_or(0, String::len);
        let from = self.starts.get(lines.start).copied().unwrap_or(text.len());
        let to = self.starts.get(lines.end).copied().unwrap_or(text.len());
        let first = self.found.partition_point(|at| *at < from);
        let found = self.found[first..].iter().take_while(|at| **at < to);
        let placed = found.enumerate().filter_map(|(n, at)| {
            let line = self.line_of(*at);
            let before = text.get(self.starts[line]..*at)?;
            let column = columns(before);
            let wide = columns(text.get(*at..*at + long)?);
            Some((first + n, line, column..column + wide))
        });
        placed.collect()
    }
}

/// What a view keeps from one frame to the next.
#[derive(Debug, Default)]
pub(crate) struct View {
    /// Whether the search shows.
    searching: bool,
    /// What is looked for.
    query: String,
    /// Which of what was found is pointed at.
    at: usize,
    /// A line to bring into sight, counted from 0, and the columns of it.
    go: Option<(usize, Range<usize>)>,
    /// Whether the search is to take what is typed next.
    focus: bool,
    index: Index,
    /// The text that is typed in, as it was last laid out in its colors.
    laid: Option<((u64, Language, bool), Arc<Galley>)>,
    /// The field the text is typed in, when it is one.
    edit: Option<Id>,
}

/// What a view showed, and what was done in it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Shown {
    /// The lines that were drawn, counted from 0.
    pub(crate) lines: Range<usize>,
    /// Whether the text was typed in.
    pub(crate) changed: bool,
}

/// Where the letters go.
#[derive(Clone, Copy)]
struct Grid {
    /// Where the text starts.
    origin: Pos2,
    /// How tall a line is, and how wide a letter.
    row: f32,
    cell: f32,
}

impl Grid {
    // A text has far fewer lines and columns than a float holds exactly.
    #[allow(clippy::cast_precision_loss)]
    fn place(self, line: usize, columns: &Range<usize>) -> Rect {
        let min = vec2(columns.start as f32 * self.cell, line as f32 * self.row);
        let size = vec2(columns.len() as f32 * self.cell, self.row);
        Rect::from_min_size(self.origin + min, size)
    }

    /// The lines that show in a part of the text, of so many there are.
    // What shows starts at zero or after it, and ends within the text.
    #[allow(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss
    )]
    fn lines(self, shows: Rect, all: usize) -> Range<usize> {
        let first = (shows.top() / self.row).floor().max(0.0) as usize;
        let last = (shows.bottom() / self.row).ceil().max(0.0) as usize;
        first.min(all)..last.min(all)
    }
}

impl View {
    /// Shows the search, or puts it away.
    pub(crate) fn look_for(&mut self) {
        self.searching = !self.searching;
        self.focus = self.searching;
    }

    /// Whether the search shows.
    pub(crate) fn is_searching(&self) -> bool {
        self.searching
    }

    /// Brings a line into sight, counted from 0.
    pub(crate) fn go_to(&mut self, line: usize) {
        self.go = Some((line, 0..1));
    }

    /// The field the text is typed in, when it is one: where its cursor is
    /// kept.
    pub(crate) fn field(&self) -> Option<Id> {
        self.edit
    }

    /// Points at the next thing found, or at the one before.
    fn step(&mut self, text: &str, back: bool) {
        let all = self.index.found.len();
        if all == 0 {
            return;
        }
        self.at = if back {
            (self.at + all - 1) % all
        } else {
            (self.at + 1) % all
        };
        self.point(text);
    }

    /// Brings what is pointed at into sight.
    fn point(&mut self, text: &str) {
        let Some(at) = self.index.found.get(self.at).copied() else {
            return;
        };
        let line = self.index.line_of(at);
        let on = self.index.found_on(text, &(line..line + 1));
        let columns = on.into_iter().find(|(n, ..)| *n == self.at);
        self.go = Some((line, columns.map_or(0..1, |(_, _, columns)| columns)));
    }

    /// The field to look for something in, how much was found, and going
    /// from one to the next.
    fn search(&mut self, ui: &mut Ui, text: &str) {
        let t = theme::of(ui);
        ui.horizontal(|ui| {
            ui.set_height(30.0);
            ui.spacing_mut().item_spacing.x = 4.0;
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                let name = tr("Close the search", "Fechar a busca");
                if theme::icon_button(ui, icon::CLOSE, name, false).clicked() {
                    self.searching = false;
                }
                if arrow(ui, tr("Next found", "Próximo achado"), false).clicked() {
                    self.step(text, false);
                }
                if arrow(ui, tr("Found before", "Achado anterior"), true).clicked() {
                    self.step(text, true);
                }
                let all = self.index.found.len();
                let count = match (self.query.is_empty(), all) {
                    (true, _) => String::new(),
                    (false, 0) => tr("none", "nada").to_owned(),
                    (false, all) => format!("{}/{all}", self.at.min(all - 1) + 1),
                };
                let ink = if all == 0 { t.warn } else { t.ink_dim };
                ui.label(theme::figure(count, 11.5, ink));
                let wide = ui.available_width();
                let (place, _) = ui.allocate_exact_size(vec2(wide, 30.0), Sense::hover());
                ui.painter().rect_filled(place, 8.0, t.inset);
                let sign = place.left_center() + vec2(16.0, 0.0);
                let center = Align2::CENTER_CENTER;
                ui.painter()
                    .text(sign, center, icon::SEARCH, theme::icons(15.0), t.ink_faint);
                let hint = tr("Search in this file", "Buscar neste arquivo");
                let field = TextEdit::singleline(&mut self.query)
                    .hint_text(egui::RichText::new(hint).color(t.ink_faint))
                    .font(FontId::monospace(SIZE))
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO);
                let mut inside = place.shrink2(vec2(0.0, 7.0));
                inside.min.x += 28.0;
                inside.max.x -= 8.0;
                let edit = ui.put(inside, field);
                edit.widget_info(|| egui::WidgetInfo::labeled(egui::Role::TextInput, true, hint));
                if edit.has_focus() {
                    let ring = Stroke::new(2.0, t.accent);
                    ui.painter()
                        .rect_stroke(place, 8.0, ring, StrokeKind::Inside);
                }
                if std::mem::take(&mut self.focus) {
                    edit.request_focus();
                }
                // Escape and Enter leave the field before they are asked here.
                let (entered, back, left) = ui.input(|i| {
                    let entered = i.key_pressed(Key::Enter);
                    (entered, i.modifiers.shift, i.key_pressed(Key::Escape))
                });
                if edit.lost_focus() && entered {
                    self.step(text, back);
                    edit.request_focus();
                } else if edit.lost_focus() && left {
                    self.searching = false;
                }
            });
        });
        ui.add_space(SEARCH - 30.0 - ui.spacing().item_spacing.y);
    }
}

/// A button that points up or down.
fn arrow(ui: &mut Ui, name: &str, up: bool) -> egui::Response {
    theme::drawn_button(ui, name, false, |painter, middle, ink| {
        let tip = if up { -3.0 } else { 3.0 };
        let stroke = Stroke::new(1.6, ink);
        for side in [-5.0, 5.0] {
            let from = middle + vec2(side, -tip);
            painter.line_segment([from, middle + vec2(0.0, tip)], stroke);
        }
    })
}

/// How many digits the number of the last line has.
fn digits(lines: usize) -> usize {
    lines.max(1).to_string().len()
}

/// Shows a text in `size`: what it holds in the colors of what it is written
/// in, the numbers of its lines beside it, and a search over it when that is
/// asked for with Ctrl+F or [`View::look_for`]. A text that is typed in is
/// changed by what is typed. `flaw` is a line to mark as wrong, counted
/// from 0.
pub(crate) fn text_view(
    ui: &mut Ui,
    view: &mut View,
    mut text: Text<'_>,
    language: Language,
    size: Vec2,
    flaw: Option<usize>,
) -> Shown {
    let t = theme::of(ui);
    let font = FontId::monospace(SIZE);
    let (row, cell) =
        ui.fonts_mut(|fonts| (fonts.row_height(&font), fonts.glyph_width(&font, '0')));
    if ui.input_mut(|i| i.consume_key(Modifiers::COMMAND, Key::F)) {
        view.searching = true;
        view.focus = true;
    }
    view.index.read(text.as_str(), language);
    let mut tall = size.y;
    if view.searching {
        let asked = view.query.clone();
        view.search(ui, text.as_str());
        tall -= SEARCH;
        // What is typed is looked for as it is typed, from the top.
        let query = view.query.clone();
        if view.index.find(text.as_str(), &query) || asked != query {
            view.at = 0;
            view.point(text.as_str());
        }
    } else {
        view.index.find(text.as_str(), "");
    }

    let all = view.index.lines();
    // Lines are counted in the thousands at most.
    #[allow(clippy::cast_precision_loss)]
    let numbers = digits(all).max(2) as f32 * cell + 20.0;
    let is_typed = matches!(text, Text::Edit(_));
    let is_long = !is_typed && all > LONG;
    let screen = egui::Frame::new()
        .fill(t.inset)
        .corner_radius(8.0)
        .inner_margin(egui::Margin::symmetric(0, 6));
    let tall = (tall - 12.0).max(row);
    let shown = screen.show(ui, |ui| {
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            let (gutter, _) = ui.allocate_exact_size(vec2(numbers, tall), Sense::hover());
            let scroll = egui::ScrollArea::both()
                .id_salt("text")
                .auto_shrink(false)
                .max_height(tall)
                .max_width((size.x - numbers).max(cell));
            let scrolled = scroll.show_viewport(ui, |ui, shows| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;
                if is_long {
                    long(ui, view, text.as_str(), language, shows, (row, cell))
                } else {
                    short(ui, view, &mut text, language, shows, (row, cell), flaw)
                }
            });
            // The numbers stay where they are when the text goes sideways.
            let top = scrolled.inner_rect.top() - scrolled.state.clamped_offset().y;
            let painter = ui.painter().with_clip_rect(gutter);
            let shown = scrolled.inner;
            for line in shown.lines.clone() {
                // A line is one of a few thousand.
                #[allow(clippy::cast_precision_loss)]
                let at = pos2(gutter.right() - 10.0, top + line as f32 * row);
                let ink = if flaw == Some(line) {
                    t.danger
                } else {
                    t.ink_faint
                };
                let number = (line + 1).to_string();
                painter.text(at, Align2::RIGHT_TOP, number, font.clone(), ink);
            }
            shown
        })
        .inner
    });
    shown.inner
}

/// Marks what was found on the lines that show, and brings into sight what
/// was asked to be.
fn marks(ui: &Ui, view: &mut View, text: &str, grid: Grid, lines: &Range<usize>) {
    let t = theme::of(ui);
    for (n, line, columns) in view.index.found_on(text, lines) {
        let place = grid.place(line, &columns);
        if n == view.at {
            ui.painter().rect_filled(place, 2.0, t.accent_soft);
            let edge = Stroke::new(1.0, t.accent);
            ui.painter()
                .rect_stroke(place, 2.0, edge, StrokeKind::Inside);
        } else {
            ui.painter().rect_filled(place, 2.0, t.accent_soft);
        }
    }
    if let Some((line, columns)) = view.go.take() {
        let place = grid.place(line, &columns);
        ui.scroll_to_rect(
            place.expand2(vec2(4.0 * grid.cell, 0.0)),
            Some(Align::Center),
        );
    }
}

/// A long text that is only read: the lines that show are drawn, each by
/// itself, and the rest is only room.
fn long(
    ui: &mut Ui,
    view: &mut View,
    text: &str,
    language: Language,
    shows: Rect,
    (row, cell): (f32, f32),
) -> Shown {
    let t = theme::of(ui);
    let font = FontId::monospace(SIZE);
    let all = view.index.lines();
    view.edit = None;
    // A line is one of a few thousand, of a few hundred columns.
    #[allow(clippy::cast_precision_loss)]
    let room = vec2((view.index.widest + 2) as f32 * cell, all as f32 * row);
    let (whole, _) = ui.allocate_exact_size(room.max(shows.size()), Sense::hover());
    let grid = Grid {
        origin: whole.min,
        row,
        cell,
    };
    let lines = grid.lines(shows, all);
    marks(ui, view, text, grid, &lines);
    for line in lines.clone() {
        let said = view.index.line(text, line);
        let mut job = LayoutJob::default();
        let mut put = |piece: &str, ink| append(&mut job, piece, &font, color(ink, t));
        pieces(said, language, view.index.inside[line], &mut put);
        let place = grid.place(line, &(0..view.index.widest.max(1)));
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        ui.painter().galley(place.min, galley, t.ink);
        // What it says, for who reads the window without seeing it.
        let heard = ui.interact(place, ui.scope_id().with(line), Sense::hover());
        heard.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, said));
    }
    Shown {
        lines,
        changed: false,
    }
}

/// A text that is typed in, or one short enough to be laid out whole: what
/// is in it can be selected and copied.
fn short(
    ui: &mut Ui,
    view: &mut View,
    text: &mut Text<'_>,
    language: Language,
    shows: Rect,
    (row, cell): (f32, f32),
    flaw: Option<usize>,
) -> Shown {
    let t = theme::of(ui);
    let font = FontId::monospace(SIZE);
    let laid = &mut view.laid;
    let mut layouter = |ui: &Ui, buffer: &dyn TextBuffer, _: f32| {
        let text = buffer.as_str();
        let of = (stamp(text), language, t.dark);
        if let Some((known, galley)) = laid
            && *known == of
        {
            return galley.clone();
        }
        let job = painted(text, language, &font, t);
        let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
        *laid = Some((of, galley.clone()));
        galley
    };
    let may_type = matches!(text, Text::Edit(_));
    let mut read: &str = match text {
        Text::Edit(_) => "",
        Text::Read(text) => text,
    };
    let buffer: &mut dyn TextBuffer = match text {
        Text::Edit(text) => &mut **text,
        Text::Read(_) => &mut read,
    };
    let field = TextEdit::multiline(buffer)
        .id_salt("typed")
        .font(font.clone())
        .frame(egui::Frame::NONE)
        .margin(egui::Margin::ZERO)
        .desired_width(f32::INFINITY)
        .min_size(shows.size())
        .lock_focus(true)
        // What it is called, for who reads the window without seeing it.
        .hint_text(tr("Text of the file", "Texto do arquivo"))
        .layouter(&mut layouter);
    let typed = field.show(ui);
    view.edit = Some(typed.response.id);
    // A field that is only read says it changed when a key is pressed in
    // it, with nothing changed.
    let changed = may_type && typed.response.changed();
    let grid = Grid {
        origin: typed.galley_pos,
        row,
        cell,
    };
    let said = text.as_str();
    if changed {
        // What is marked is of the text as it is now.
        view.index.read(said, language);
        let query = view.query.clone();
        let sought = if view.searching { query.as_str() } else { "" };
        view.index.find(said, sought);
    }
    let lines = grid.lines(shows, view.index.lines());
    if let Some(line) = flaw.filter(|line| lines.contains(line)) {
        let mut band = grid.place(line, &(0..1));
        band.set_left(ui.clip_rect().left());
        band.set_right(ui.clip_rect().right());
        ui.painter()
            .rect_filled(band, 0.0, t.danger.gamma_multiply(0.16));
    }
    marks(ui, view, said, grid, &lines);
    Shown { lines, changed }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;

    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;

    /// A line as its pieces, and whether it ends inside a comment.
    fn cut(line: &str, language: Language, inside: bool) -> (Vec<(String, Ink)>, bool) {
        let mut all = Vec::new();
        let mut put = |piece: &str, ink| all.push((piece.to_owned(), ink));
        let inside = pieces(line, language, inside, &mut put);
        (all, inside)
    }

    fn inks(line: &str, language: Language) -> Vec<(String, Ink)> {
        let (all, _) = cut(line, language, false);
        let said = |(piece, _): &(String, Ink)| !piece.trim().is_empty();
        all.into_iter().filter(said).collect()
    }

    fn piece(text: &str, ink: Ink) -> (String, Ink) {
        (text.to_owned(), ink)
    }

    #[test]
    fn a_file_is_colored_by_what_its_name_ends_in() {
        assert_eq!(Language::of("project.json"), Language::Json);
        assert_eq!(Language::of("blink.c"), Language::C);
        assert_eq!(Language::of("Blink.INO"), Language::C);
        assert_eq!(Language::of("blink.hex"), Language::Hex);
        assert_eq!(Language::of("README.md"), Language::Markdown);
        assert_eq!(Language::of("LICENSE"), Language::Plain);
    }

    #[test]
    fn a_scenario_has_its_names_its_values_and_its_comments_told_apart() {
        assert_eq!(Language::of("tests/blink.yaml"), Language::Yaml);
        assert_eq!(
            inks(
                "  - expect: { pin 2: high, D1: \"a\" } # it's on",
                Language::Yaml
            ),
            [
                piece("-", Ink::Dim),
                piece("expect", Ink::Key),
                piece(":", Ink::Dim),
                piece("{", Ink::Dim),
                piece("pin 2", Ink::Key),
                piece(":", Ink::Dim),
                piece("high", Ink::Plain),
                piece(",", Ink::Dim),
                piece("D1", Ink::Key),
                piece(":", Ink::Dim),
                piece("\"a\"", Ink::Quoted),
                piece("}", Ink::Dim),
                piece("# it's on", Ink::Faint),
            ]
        );
        assert_eq!(
            inks("    within: 50 ms", Language::Yaml),
            [
                piece("within", Ink::Key),
                piece(":", Ink::Dim),
                piece("50 ms", Ink::Number),
            ]
        );
        // Whatever is half typed, nothing of it is lost.
        for line in ["-", "'", "a:", ":b", "é: ção#", "\"\\é", "- - #", "a: b:c"] {
            let (all, _) = cut(line, Language::Yaml, false);
            let whole: String = all.into_iter().map(|(piece, _)| piece).collect();
            assert_eq!(whole, line);
        }
    }

    #[test]
    fn a_project_file_has_its_names_its_texts_and_its_numbers_told_apart() {
        let line = r#"  { "id": "R1", "ohms": 220.5, "closed": true },"#;
        assert_eq!(
            inks(line, Language::Json),
            [
                piece("{", Ink::Dim),
                piece("\"id\"", Ink::Key),
                piece(":", Ink::Dim),
                piece("\"R1\"", Ink::Quoted),
                piece(",", Ink::Dim),
                piece("\"ohms\"", Ink::Key),
                piece(":", Ink::Dim),
                piece("220.5", Ink::Number),
                piece(",", Ink::Dim),
                piece("\"closed\"", Ink::Key),
                piece(":", Ink::Dim),
                piece("true", Ink::Number),
                piece("}", Ink::Dim),
                piece(",", Ink::Dim),
            ]
        );
        // A quote inside a text does not end it, and one never closed goes to
        // the end of the line.
        let line = r#""name": "A \"lamp\"", "x": "open"#;
        let texts: Vec<_> = inks(line, Language::Json)
            .into_iter()
            .filter(|(_, ink)| *ink == Ink::Quoted)
            .collect();
        assert_eq!(
            texts,
            [
                piece(r#""A \"lamp\"""#, Ink::Quoted),
                piece("\"open", Ink::Quoted)
            ]
        );
    }

    #[test]
    fn a_source_has_its_comments_and_its_words_told_apart() {
        assert_eq!(
            inks("#include <avr/io.h> // the pins", Language::C),
            [
                piece("#include", Ink::Key),
                piece("<avr/io.h>", Ink::Quoted),
                piece("// the pins", Ink::Faint),
            ]
        );
        assert_eq!(
            inks("uint8_t on = 0x1f; if (on) say(\"a // b\");", Language::C)
                .into_iter()
                .filter(|(_, ink)| *ink != Ink::Plain)
                .collect::<Vec<_>>(),
            [
                piece("uint8_t", Ink::Key),
                piece("0x1f", Ink::Number),
                piece("if", Ink::Key),
                piece("\"a // b\"", Ink::Quoted),
            ]
        );
        // A comment goes over lines, until it is closed.
        let (all, inside) = cut("int a; /* one", Language::C, false);
        assert!(inside);
        assert_eq!(all.last(), Some(&piece(" one", Ink::Faint)));
        let (all, inside) = cut("two */ int b;", Language::C, true);
        assert!(!inside);
        assert_eq!(all[0], piece("two */", Ink::Faint));
        assert!(all.contains(&piece("int", Ink::Key)));
        let (all, inside) = cut("still in it", Language::C, true);
        assert_eq!(
            (all, inside),
            (vec![piece("still in it", Ink::Faint)], true)
        );
    }

    #[test]
    fn a_record_of_a_program_shows_where_it_goes_and_what_it_is() {
        assert_eq!(
            inks(":100000000C9434000C943E00", Language::Hex),
            [
                piece(":10", Ink::Faint),
                piece("0000", Ink::Key),
                piece("00", Ink::Number),
                piece("0C9434000C943E", Ink::Plain),
                piece("00", Ink::Faint),
            ]
        );
        assert_eq!(
            inks("not a record", Language::Hex),
            [piece("not a record", Ink::Plain)]
        );
    }

    #[test]
    fn the_pieces_of_a_line_are_the_line_whatever_it_holds() {
        let lines = [
            "",
            "  \"name\": \"Luz de São João\\",
            "\"\\é\" : -1e-3, [null] ção {",
            "#  include \"a.h\" /* é */ x = 'ç'; // fim",
            "/*/ */ ação(1.5f, '\\'', \"\\\"\") < 3 > 2",
            ":10000000FFé",
            ":00000001FF",
            "# Título `código` e | tabela | `aberto",
            "\ttab\tção\r",
        ];
        let languages = [
            Language::Json,
            Language::C,
            Language::Hex,
            Language::Markdown,
            Language::Plain,
        ];
        for line in lines {
            for language in languages {
                for inside in [false, true] {
                    let (all, _) = cut(line, language, inside);
                    let whole: String = all.iter().map(|(piece, _)| piece.as_str()).collect();
                    assert_eq!(whole, line, "{language:?}");
                }
            }
        }
    }

    #[test]
    fn what_is_looked_for_is_found_whatever_its_case_and_by_its_line() {
        let text = "int LED = 13;\n\tled = 0; // the Led\nnothing here\nled";
        let mut index = Index::default();
        index.read(text, Language::C);
        assert_eq!(index.lines(), 4);
        assert_eq!(index.line(text, 1), "\tled = 0; // the Led");
        assert!(index.find(text, "LeD"));
        // Asked again, nothing is looked for again.
        assert!(!index.find(text, "led"));
        assert_eq!(index.found.len(), 4);
        // A tab is as wide as it is drawn.
        assert_eq!(
            index.found_on(text, &(0..4)),
            [(0, 0, 4..7), (1, 1, 4..7), (2, 1, 20..23), (3, 3, 0..3)]
        );
        assert_eq!(index.found_on(text, &(1..3)).len(), 2);
        assert_eq!(index.found_on(text, &(2..3)), []);
        // Another text is read anew, and what was found in the old one is
        // not kept.
        index.read("led\n", Language::C);
        assert_eq!((index.lines(), index.sought.as_ref()), (2, None));
        assert!(index.find("led\n", "led"));
        assert_eq!(index.found, [0]);
    }

    /// A program of so many lines, as text.
    fn program(lines: usize) -> String {
        let record = |line: usize| {
            format!(
                ":10{:04X}000C9434000C943E000C943E000C943E00{line:02X}\n",
                line * 16,
                line = line % 256
            )
        };
        (0..lines).map(record).collect()
    }

    #[test]
    fn a_long_text_draws_only_the_lines_that_show() {
        let text = program(5_000);
        let seen = RefCell::new(None);
        let view = RefCell::new(View::default());
        let size = vec2(420.0, 300.0);
        let mut harness = Harness::builder()
            .with_size(vec2(460.0, 340.0))
            .build_ui(|ui| {
                let mut view = view.borrow_mut();
                let read = Text::Read(&text);
                let shown = text_view(ui, &mut view, read, Language::Hex, size, None);
                *seen.borrow_mut() = Some(shown);
            });
        harness.run();
        let shown = seen.borrow().clone().unwrap();
        // The top of it, and no more lines than fit in what shows.
        assert_eq!(shown.lines.start, 0);
        assert!((10..=30).contains(&shown.lines.len()), "{:?}", shown.lines);
        let drawn = harness
            .query_all_by_label_contains("0C9434000C943E")
            .count();
        assert_eq!(drawn, shown.lines.len());
        assert!(harness.query_by_label_contains(":10000000").is_some());
        assert!(harness.query_by_label_contains(":10271000").is_none());

        // Asked for, a line far down comes into sight, and still only what
        // shows is drawn.
        view.borrow_mut().go_to(2_500);
        harness.run_steps(8);
        let shown = seen.borrow().clone().unwrap();
        assert!(shown.lines.contains(&2_500), "{:?}", shown.lines);
        assert!((10..=30).contains(&shown.lines.len()), "{:?}", shown.lines);
        let drawn = harness
            .query_all_by_label_contains("0C9434000C943E")
            .count();
        assert_eq!(drawn, shown.lines.len());
        assert!(harness.query_by_label_contains(":109C4000").is_some());
        assert!(harness.query_by_label_contains(":10000000").is_none());
    }

    #[test]
    fn a_short_text_is_laid_out_once_and_can_be_typed_in() {
        let text = RefCell::new("{\n  \"ohms\": 220\n}".to_owned());
        let seen = RefCell::new(None);
        let view = RefCell::new(View::default());
        let size = vec2(420.0, 300.0);
        let mut harness = Harness::builder()
            .with_size(vec2(460.0, 340.0))
            .build_ui(|ui| {
                let mut view = view.borrow_mut();
                let mut text = text.borrow_mut();
                let typed = Text::Edit(&mut text);
                let shown = text_view(ui, &mut view, typed, Language::Json, size, Some(1));
                *seen.borrow_mut() = Some(shown);
            });
        harness.run();
        let first = view
            .borrow()
            .laid
            .as_ref()
            .map(|(_, galley)| galley.clone());
        harness.run_steps(3);
        let again = view
            .borrow()
            .laid
            .as_ref()
            .map(|(_, galley)| galley.clone());
        assert!(Arc::ptr_eq(&first.unwrap(), again.as_ref().unwrap()));
        assert_eq!(seen.borrow().clone().unwrap().lines, 0..3);

        let field = egui::accesskit::Role::MultilineTextInput;
        harness.get_by_role(field).focus();
        harness.run_steps(2);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.run_steps(1);
        harness.get_by_role(field).type_text("[1]");
        harness.run_steps(2);
        assert_eq!(*text.borrow(), "[1]");
        let after = view
            .borrow()
            .laid
            .as_ref()
            .map(|(_, galley)| galley.clone());
        assert!(!Arc::ptr_eq(&again.unwrap(), &after.unwrap()));
    }

    #[test]
    fn a_text_that_is_only_read_never_says_it_changed() {
        let changed = RefCell::new(false);
        let view = RefCell::new(View::default());
        let size = vec2(420.0, 300.0);
        let mut harness = Harness::builder()
            .with_size(vec2(460.0, 340.0))
            .build_ui(|ui| {
                let mut view = view.borrow_mut();
                let read = Text::Read("{\n  \"ohms\": 220\n}");
                let shown = text_view(ui, &mut view, read, Language::Json, size, None);
                *changed.borrow_mut() |= shown.changed;
            });
        harness.run();
        let field = egui::accesskit::Role::MultilineTextInput;
        harness.get_by_role(field).focus();
        harness.run_steps(2);
        harness.get_by_role(field).type_text("[1]");
        harness.run_steps(3);
        assert_eq!(
            harness.get_by_role(field).value().unwrap(),
            "{\n  \"ohms\": 220\n}"
        );
        assert!(!*changed.borrow());
    }
}

//! The code panel: what the program on the bench was made from, to read, to
//! change and to build again. On a computer it is compiled as `protobench mcp`
//! compiles for an assistant, and a page in a browser compiles by itself. A
//! page also takes a program built elsewhere as a `.hex` file, and one that
//! was put somewhere without its compiler has only that.

use std::{collections::BTreeSet, ops::Range};

use eframe::egui::{
    self, Align, Color32, FontId, Layout, Rect, Sense, TextFormat, Ui, Vec2, pos2, text::LayoutJob,
    vec2,
};
use eframe::egui::{Key, Modifiers};
use protobench_engine_avr::parse_hex;
use protobench_project::{Board, Chip, Project};

use crate::{
    Opened,
    app::App,
    debug::Why,
    feature::{Action, Feature, Heard, Section, Sign},
    firmware, keys, store,
    text::tr,
    theme::{self, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("code").actions(ACTIONS);

const ACTIONS: &[Action] = &[
    Action::new(
        "build",
        Section::Panels,
        ["Build the program", "Compilar o programa"],
        "compile code upload make codigo gerar gravar firmware sketch",
        Sign::Word("</>"),
        |app, ctx| {
            // What the compiler says shows under the code.
            app.files.chosen = None;
            if !app.files.open {
                app.toggle_files();
            }
            app.build(ctx);
        },
    )
    .key(Modifiers::COMMAND, Key::Enter)
    .unless(|app| {
        if !app.code.can_build() {
            return Some(tr(
                "This page came without its compiler",
                "Esta página veio sem o seu compilador",
            ));
        }
        let is_at_it = || tr("It is being built", "Já está compilando");
        (app.code.built == Built::Building).then(is_at_it)
    })
    .at(160)
    .untold()
    .heard(Heard::Itself),
    #[cfg(target_arch = "wasm32")]
    Action::new(
        "load",
        Section::Panels,
        ["Load a .hex", "Carregar um .hex"],
        "program firmware file open bin programa arquivo abrir gravar",
        Sign::Word(".hex"),
        |app, ctx| app.pick(ctx),
    )
    .at(161),
];

/// What the program a new project starts with is called.
pub(crate) const START: &str = "program.hex";
/// That program: it does nothing.
pub(crate) const START_HEX: &str = include_str!("../assets/start.hex");
/// And those of a project on a board with an ESP32-C3.
pub(crate) const START_C3: &str = "start-c3.hex";
pub(crate) const START_C3_HEX: &str = include_str!("../assets/start-c3.hex");

/// What the program a new project on a board starts with is called.
pub(crate) fn start_on(board: Board) -> &'static str {
    match board.chip() {
        Chip::Avr(_) => START,
        Chip::Esp32c3 => START_C3,
    }
}

/// What that program was made from, which says where to begin.
pub(crate) fn start() -> &'static str {
    tr(
        include_str!("../assets/start.c"),
        include_str!("../assets/start.pt.c"),
    )
}

/// The same of the one for an ESP32-C3, which is a sketch.
pub(crate) fn start_c3() -> &'static str {
    tr(
        include_str!("../assets/start-c3.ino"),
        include_str!("../assets/start-c3.pt.ino"),
    )
}

/// What the source of a program is called, by the name of the program. This
/// is the one place that says so, for a source nobody named yet.
pub(crate) fn source_name(firmware: &str) -> String {
    let stem = firmware.strip_suffix(".hex").unwrap_or(firmware);
    format!("{stem}.c")
}

/// How many texts that were being written are kept for programs that left
/// the bench.
const DRAFTS: usize = 8;
/// How tall the room under the text is, with something to read in it.
const SAID: f32 = 104.0;
const BAR: f32 = 28.0;
/// How wide the room of the dots before the numbers is.
const DOT: f32 = 14.0;

/// What compiles a source.
#[cfg(not(target_arch = "wasm32"))]
type Compiler = fn(Board, &str) -> Answer;

/// What a compiler answers: a HEX and what was warned, or why there is none.
type Answer = Result<(String, String), String>;

/// A source that is being compiled, for which board, and where the answer
/// comes.
type Job = (Board, String, std::sync::mpsc::Receiver<Answer>);

/// The way back from the program on the bench to the lines of its source.
#[derive(Debug, Default)]
pub(crate) enum Way {
    /// Nobody needed it yet.
    #[default]
    Unasked,
    /// The source is being compiled again, only for it.
    Asked(std::sync::mpsc::Receiver<Answer>),
    /// The source makes another program here than the one on the bench.
    Differs,
    /// There is none.
    None,
}

/// Files that were given to the page, as they are read: the name of each and
/// what it holds.
#[cfg(target_arch = "wasm32")]
type Given = std::rc::Rc<std::cell::RefCell<Vec<(String, Result<Vec<u8>, String>)>>>;

/// Something the compiler said of a line.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Note {
    /// Which line, counted from 1.
    pub(crate) line: usize,
    /// Whether it stops the build.
    pub(crate) is_error: bool,
    pub(crate) text: String,
}

/// How the last build went.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Built {
    /// Nothing was built since this text came.
    Not,
    /// The compiler is at it.
    Building,
    /// It did not become a program: what was said of it.
    Failed(String),
    /// It is on the bench: how many bytes it takes, and what the compiler
    /// warned.
    Done {
        /// Of the flash of the chip.
        bytes: usize,
        said: String,
    },
}

/// The code of the program on the bench, as it is written among the files.
pub(crate) struct Code {
    /// What the file of the source is called.
    pub(crate) name: String,
    /// The text, as it is being written.
    pub(crate) text: String,
    /// The text as it came, or as it was last built.
    clean: String,
    /// Whether the program on the bench is known to be made from it.
    pub(crate) known: bool,
    /// The program the text is of: the one that was on the bench when it
    /// came. `None` asks for it again.
    of: Option<Vec<u16>>,
    pub(crate) built: Built,
    /// What the compiler said of which lines.
    pub(crate) notes: Vec<Note>,
    /// Texts that were being written when their program left the bench.
    drafts: Vec<(Vec<u16>, String)>,
    /// A line to bring into view.
    jump: Option<usize>,
    /// The lines the program is to stop before, counted from 1, in the text
    /// as it is being written.
    pub(crate) marks: BTreeSet<u32>,
    way: Way,
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) compiler: Compiler,
    /// The one of the page, when it came with one.
    #[cfg(target_arch = "wasm32")]
    compiler: Option<firmware::Page>,
    job: Option<Job>,
    /// What goes on the bench with the program that is being compiled, when
    /// that is for a board with another chip.
    pub(crate) turn: Option<Turn>,
    #[cfg(target_arch = "wasm32")]
    given: Given,
}

/// A circuit on its way to a board with another chip, where the program it has
/// means nothing.
#[derive(Debug)]
pub(crate) struct Turn {
    pub(crate) from: Project,
    pub(crate) to: Project,
}

impl std::fmt::Debug for Code {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Code")
            .field("name", &self.name)
            .field("built", &self.built)
            .finish_non_exhaustive()
    }
}

impl Default for Code {
    fn default() -> Self {
        Self {
            name: String::new(),
            text: String::new(),
            clean: String::new(),
            known: false,
            of: None,
            built: Built::Not,
            notes: Vec::new(),
            drafts: Vec::new(),
            jump: None,
            marks: BTreeSet::new(),
            way: Way::Unasked,
            #[cfg(not(target_arch = "wasm32"))]
            compiler: firmware::compile_for_the_window,
            #[cfg(target_arch = "wasm32")]
            compiler: firmware::Page::here(),
            job: None,
            turn: None,
            #[cfg(target_arch = "wasm32")]
            given: Given::default(),
        }
    }
}

impl Code {
    /// Whether the text is not what the program on the bench was made from.
    pub(crate) fn is_edited(&self) -> bool {
        self.text != self.clean
    }

    /// Whether there is what to build with. On a computer that is found out by
    /// building, and said then.
    #[cfg(not(target_arch = "wasm32"))]
    #[expect(clippy::unused_self, reason = "a page has to look")]
    pub(crate) fn can_build(&self) -> bool {
        true
    }

    #[cfg(target_arch = "wasm32")]
    pub(crate) fn can_build(&self) -> bool {
        self.compiler.is_some()
    }

    /// The text and what was said of it, for a test of the page.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn told(&self) -> (String, String) {
        let said = match &self.built {
            Built::Not | Built::Building => String::new(),
            Built::Failed(said) | Built::Done { said, .. } => said.clone(),
        };
        (self.text.clone(), said)
    }

    /// How much of the compiler came, of how much, while a page waits for it.
    #[cfg(target_arch = "wasm32")]
    fn coming(&self) -> Option<(f64, f64)> {
        self.compiler.as_ref()?.coming()
    }

    /// Brings a line into view, counted from 1.
    pub(crate) fn bring(&mut self, line: u32) {
        self.jump = usize::try_from(line).ok();
    }

    /// Whether the lines of the program are being found.
    pub(crate) fn is_finding_lines(&self) -> bool {
        matches!(self.way, Way::Asked(_))
    }

    /// Why the program does not go by the lines of its source.
    pub(crate) fn why_no_lines(&self) -> &'static str {
        if !self.known {
            return tr(
                "What this program was made from is not known: it goes by instructions.",
                "Não se sabe de que código este programa foi feito: ele anda por instruções.",
            );
        }
        match self.way {
            Way::Unasked if !self.can_build() => tr(
                "This page came without a compiler to tell the lines of the source: it goes by \
                 instructions.",
                "Esta página veio sem um compilador para dizer as linhas do código: ele anda por \
                 instruções.",
            ),
            Way::Unasked if cfg!(target_arch = "wasm32") => tr(
                "Mark a line in the code, or build it, for the program to go by its lines.",
                "Marque uma linha no código, ou compile, para o programa andar pelas linhas dele.",
            ),
            Way::Unasked | Way::Asked(_) => tr(
                "Finding which line each instruction came from…",
                "Descobrindo de que linha veio cada instrução…",
            ),
            Way::Differs => tr(
                "Your compiler makes another program of this source. Build it to go by its \
                 lines.",
                "O seu compilador faz outro programa deste código. Compile para andar pelas \
                 linhas dele.",
            ),
            Way::None => tr(
                "The lines of the source could not be told: it goes by instructions.",
                "Não deu para saber as linhas do código: ele anda por instruções.",
            ),
        }
    }

    /// The text changed by hand: the marks go with their lines.
    pub(crate) fn moved(&mut self, before: &str) {
        let same = |a: &str, b: &str| a == b;
        let (old, new): (Vec<_>, Vec<_>) = (
            before.split('\n').collect(),
            self.text.split('\n').collect(),
        );
        if old.len() == new.len() || self.marks.is_empty() {
            return;
        }
        let shorter = old.len().min(new.len());
        let first = old.iter().zip(&new).take_while(|(a, b)| same(a, b)).count();
        let last = old.iter().rev().zip(new.iter().rev());
        let last = last.take(shorter - first.min(shorter));
        let last = last.take_while(|(a, b)| same(a, b)).count();
        // What is before the change stays, what is after it moves, and what
        // was in lines that are gone goes with them.
        let marks = self.marks.iter().filter_map(|mark| {
            let line = usize::try_from(*mark).ok()?;
            if line <= first {
                Some(*mark)
            } else if line > old.len() - last {
                u32::try_from(line + new.len() - old.len()).ok()
            } else {
                u32::try_from(line.min(new.len() - last))
                    .ok()
                    .filter(|line| usize::try_from(*line).is_ok_and(|line| line > first))
            }
        });
        self.marks = marks.collect();
    }

    /// Whether the text is of this program.
    fn is_of(&self, program: &[u16]) -> bool {
        self.of.as_deref() == Some(program)
    }

    /// Asks again what the program on the bench was made from: it may be
    /// known now, or be another text.
    pub(crate) fn ask_again(&mut self) {
        // What is being compiled is of the text that is there.
        if self.job.is_some() {
            return;
        }
        self.of = None;
    }

    /// An assistant put another program on the bench. What a person is
    /// writing, or has with the compiler, stays: built, it is the last one.
    /// Answers whether there was such.
    #[cfg(not(target_arch = "wasm32"))]
    pub(crate) fn stay(
        &mut self,
        before: &[u16],
        now: &[u16],
        source: Option<(String, String)>,
    ) -> bool {
        if !self.is_of(before) || !self.is_edited() && self.job.is_none() {
            return false;
        }
        self.known = source.is_some();
        if let Some(source) = source {
            (self.name, self.clean) = source;
        }
        self.of = Some(now.to_vec());
        true
    }

    /// Another program is on the bench: its source takes the place of the
    /// text, when that is known, and a text to begin with when it is not.
    /// What was being written is kept for when its program comes back.
    fn show(&mut self, program: &[u16], source: Option<(String, String)>, name: String) {
        let written = self.is_edited().then(|| std::mem::take(&mut self.text));
        let written = match (written, self.of.take()) {
            (Some(text), Some(of)) if of != program => {
                self.drafts.retain(|(kept, _)| *kept != of);
                self.drafts.push((of, text));
                if self.drafts.len() > DRAFTS {
                    self.drafts.remove(0);
                }
                None
            }
            // A text being written for this very program stays.
            (written, _) => written,
        };
        let draft = self.drafts.iter().position(|(of, _)| of == program);
        let draft = draft.map(|n| self.drafts.remove(n).1);
        self.known = source.is_some();
        (self.name, self.clean) = source.unwrap_or_else(|| (name, start().to_owned()));
        self.text = written.or(draft).unwrap_or_else(|| self.clean.clone());
        self.of = Some(program.to_vec());
        self.built = Built::Not;
        self.notes.clear();
        self.jump = None;
        self.marks.clear();
        self.way = Way::Unasked;
        // What was being compiled was for the program that left.
        (self.job, self.turn) = (None, None);
    }

    /// It did not become a program.
    fn fail(&mut self, said: String) {
        self.notes = notes(&said);
        self.jump = self.notes.iter().find(|n| n.is_error).map(|n| n.line);
        self.built = Built::Failed(said);
    }

    /// The text that was compiled is on the bench, as this program.
    fn done(&mut self, program: &[u16], source: (String, String), said: String) {
        (self.name, self.clean) = source;
        self.known = true;
        self.of = Some(program.to_vec());
        self.way = Way::Unasked;
        self.notes = notes(&said);
        self.built = Built::Done {
            bytes: program.len() * 2,
            said,
        };
    }

    /// Gives a text to the compiler, on a thread of its own: a container takes
    /// a second or two to start. `wake` is called when it is done.
    #[cfg(not(target_arch = "wasm32"))]
    fn ask(
        &self,
        board: Board,
        text: String,
        wake: impl FnOnce() + Send + 'static,
    ) -> std::sync::mpsc::Receiver<Answer> {
        let (answer, job) = std::sync::mpsc::channel();
        let compiler = self.compiler;
        std::thread::spawn(move || {
            let _ = answer.send(compiler(board, &text));
            wake();
        });
        job
    }

    /// Gives a text to the compiler of the page, which is a worker of its own.
    #[cfg(target_arch = "wasm32")]
    fn ask(
        &self,
        board: Board,
        text: String,
        wake: impl Fn() + 'static,
    ) -> std::sync::mpsc::Receiver<Answer> {
        let (answer, job) = std::sync::mpsc::channel();
        if let Some(compiler) = &self.compiler {
            compiler.compile(board, text, answer, wake);
        }
        job
    }

    /// Compiles what is written for this board, unless something is being
    /// compiled.
    fn start(
        &mut self,
        board: Board,
        #[cfg(not(target_arch = "wasm32"))] wake: impl FnOnce() + Send + 'static,
        #[cfg(target_arch = "wasm32")] wake: impl Fn() + 'static,
    ) {
        if self.job.is_some() || !self.can_build() {
            return;
        }
        let text = self.text.clone();
        self.job = Some((board, text.clone(), self.ask(board, text, wake)));
        self.built = Built::Building;
        self.notes.clear();
    }

    /// The next program is for this circuit on another board. What was being
    /// compiled was for the one it leaves.
    pub(crate) fn turn_to(&mut self, turn: Turn) {
        self.turn = Some(turn);
        self.job = None;
    }

    /// The text that was compiled and what came of it, once it is done.
    fn take(&mut self) -> Option<(String, Answer)> {
        use std::sync::mpsc::TryRecvError;
        let (.., job) = self.job.as_ref()?;
        let answer = match job.try_recv() {
            Ok(answer) => answer,
            Err(TryRecvError::Empty) => return None,
            Err(TryRecvError::Disconnected) => Err("the compiler stopped".to_owned()),
        };
        let (_, text, _) = self.job.take()?;
        Some((text, answer))
    }
}

/// A HEX file as a program that fits the board.
fn program(board: Board, hex: &str) -> Result<Vec<u16>, String> {
    fits(board, parse_hex(hex).map_err(|e| e.to_string())?)
}

/// Whether a program is one for this board, and it if it is.
fn fits(board: Board, program: Vec<u16>) -> Result<Vec<u16>, String> {
    let bytes = program.len() * 2;
    if program.is_empty() {
        return Err(tr("there is no program in it", "não há programa nele").to_owned());
    }
    let most = board.largest();
    if bytes > most {
        let takes = tr("the program takes", "o programa ocupa");
        let [name, nome] = board.called();
        let has = format!("{} {}", tr("bytes, and the", "bytes, e o"), tr(name, nome));
        return Err(format!("{takes} {bytes} {has} {} {most}", tr("has", "tem")));
    }
    if !board.chip().starts(&program) {
        let why = tr(
            "it is not the whole flash of an {chip}. Of the files the Arduino IDE exports, the \
             one whose name ends with .merged.bin is",
            "não é a flash inteira de um {chip}. Dos arquivos que a IDE do Arduino exporta, é o \
             que termina com .merged.bin",
        );
        return Err(why.replace("{chip}", board.chip().called()));
    }
    Ok(program)
}

/// What a compiler said of lines of the source: `main.c:12:5: error: ...`.
/// Where it only adds to what it said before, nothing is taken.
pub(crate) fn notes(said: &str) -> Vec<Note> {
    let note = |line: &str| {
        let (file, rest) = line.split_once(':')?;
        if file.is_empty() || file.contains(char::is_whitespace) {
            return None;
        }
        let (at, rest) = rest.split_once(':')?;
        let at: usize = at.parse().ok()?;
        // The column, when there is one.
        let rest = match rest.split_once(':') {
            Some((column, rest)) if column.trim().parse::<usize>().is_ok() => rest,
            _ => rest,
        };
        let (kind, text) = rest.split_once(':')?;
        let is_error = match kind.trim() {
            "error" | "fatal error" => true,
            "warning" => false,
            _ => return None,
        };
        Some(Note {
            line: at,
            is_error,
            text: text.trim().to_owned(),
        })
    };
    said.lines().filter_map(note).collect()
}

/// What a stretch of C is, for the color it is written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Ink {
    Plain,
    Comment,
    /// A word of the language, or of the preprocessor.
    Word,
    /// Text between quotes.
    Quoted,
    Number,
}

const WORDS: [&str; 42] = [
    "bool", "break", "case", "char", "const", "continue", "default", "do", "double", "else",
    "enum", "extern", "false", "float", "for", "goto", "if", "inline", "int", "int16_t", "int32_t",
    "int8_t", "long", "register", "return", "short", "signed", "sizeof", "static", "struct",
    "switch", "true", "typedef", "uint16_t", "uint32_t", "uint8_t", "union", "unsigned", "void",
    "volatile", "while", "size_t",
];

/// Cuts C into stretches of one color each, from its start to its end. It
/// knows comments, quotes, numbers and the words of the language, and no
/// more than that.
fn colors(code: &str) -> Vec<(Range<usize>, Ink)> {
    let bytes = code.as_bytes();
    let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
    let find = |from: usize, what: &[u8]| {
        let rest = bytes.get(from..).unwrap_or_default();
        let found = rest.windows(what.len()).position(|w| w == what);
        found.map_or(bytes.len(), |n| from + n)
    };
    let mut cut = Vec::new();
    let (mut plain, mut at) = (0, 0);
    while at < bytes.len() {
        let b = bytes[at];
        let rest = &bytes[at..];
        let before = at.checked_sub(1).map(|n| bytes[n]);
        let (end, ink) = if rest.starts_with(b"//") {
            (find(at, b"\n"), Ink::Comment)
        } else if rest.starts_with(b"/*") {
            ((find(at + 2, b"*/") + 2).min(bytes.len()), Ink::Comment)
        } else if b == b'"' || b == b'\'' {
            // To the quote that closes it, or the end of the line.
            let mut end = at + 1;
            while end < bytes.len() && bytes[end] != b && bytes[end] != b'\n' {
                end += if bytes[end] == b'\\' { 2 } else { 1 };
            }
            let closed = bytes.get(end) == Some(&b);
            ((end + usize::from(closed)).min(bytes.len()), Ink::Quoted)
        } else if b == b'#' {
            let word = rest[1..].iter().take_while(|b| is_word(**b)).count();
            (at + 1 + word, Ink::Word)
        } else if b.is_ascii_digit() && !before.is_some_and(is_word) {
            let number = rest.iter().take_while(|b| is_word(**b) || **b == b'.');
            (at + number.count(), Ink::Number)
        } else if is_word(b) && !before.is_some_and(is_word) {
            let end = at + rest.iter().take_while(|b| is_word(**b)).count();
            let is_known = WORDS.contains(&&code[at..end]);
            (end, if is_known { Ink::Word } else { Ink::Plain })
        } else {
            (at + 1, Ink::Plain)
        };
        if ink != Ink::Plain {
            if plain < at {
                cut.push((plain..at, Ink::Plain));
            }
            cut.push((at..end, ink));
            plain = end;
        }
        at = end;
    }
    if plain < bytes.len() {
        cut.push((plain..bytes.len(), Ink::Plain));
    }
    cut
}

/// The text laid out in its colors, on lines as long as they are.
fn laid(ui: &Ui, code: &str, font: &FontId) -> std::sync::Arc<egui::Galley> {
    let t = theme::of(ui);
    let mut job = LayoutJob::default();
    job.wrap.max_width = f32::INFINITY;
    for (stretch, ink) in colors(code) {
        let color = match ink {
            Ink::Plain => t.ink,
            Ink::Comment => t.ink_faint,
            Ink::Word => t.accent,
            Ink::Quoted => t.ok,
            Ink::Number => t.warn,
        };
        let format = TextFormat::simple(font.clone(), color);
        job.append(&code[stretch], 0.0, format);
    }
    ui.painter().layout_job(job)
}

impl App {
    /// Keeps the program of the bench for the next visit, in a browser.
    pub(crate) fn keep_program(&self) {
        let opened = &self.sim.opened;
        let source = self.github.source_of(&opened.project, &opened.program);
        store::save_program(&opened.project, &opened.program, source.as_ref());
    }

    /// What goes on with the code between two pictures: another program came
    /// to the bench, the compiler is done, a file was dropped on the window.
    pub(crate) fn code_frame(&mut self, ctx: &egui::Context) {
        let opened = &self.sim.opened;
        if !self.code.is_of(&opened.program) {
            let source = self.github.source_of(&opened.project, &opened.program);
            let name = source_name(&opened.project.firmware);
            self.code.show(&opened.program, source, name);
            self.keep();
        }
        let board = self.board_to_build();
        if self.code.job.as_ref().is_some_and(|job| job.0 != board) {
            // The board was changed meanwhile: what was asked is of no use.
            self.code.job = None;
            self.build(ctx);
        }
        if let Some((text, answer)) = self.code.take() {
            self.built(text, answer);
            #[cfg(target_arch = "wasm32")]
            crate::tried::a_build_ended();
        }
        self.find_lines(ctx);
        self.mark_lines();
        self.given(ctx);
        #[cfg(target_arch = "wasm32")]
        self.show_a_test();
    }

    /// Finds the way back from the program to the lines of its source, once a
    /// person wants to go by them: it is known of what was built here, and of
    /// anything else the source is compiled again to know.
    fn find_lines(&mut self, ctx: &egui::Context) {
        use std::sync::mpsc::TryRecvError;
        if self.sim.debug.map.is_some() || !self.code.known || !crate::inspect::is_open(self) {
            return;
        }
        let was_asked = match &self.code.way {
            Way::Unasked => false,
            Way::Asked(done) => match done.try_recv() {
                Err(TryRecvError::Empty) => return,
                Ok(_) | Err(TryRecvError::Disconnected) => true,
            },
            Way::Differs | Way::None => return,
        };
        // A page would fetch its compiler for it, some megabytes: for that, a
        // line has to be marked.
        let looks = !cfg!(target_arch = "wasm32") && self.is_in_column(&crate::inspect::COLUMN);
        let is_wanted = self.code.can_build() && (looks || !self.code.marks.is_empty());
        if !was_asked && !is_wanted {
            return;
        }
        let board = self.sim.opened.project.board;
        match firmware::way_back(board, &self.code.clean) {
            Some((program, map)) if program == self.sim.opened.program => {
                self.sim.debug.map = Some(map);
                self.code.way = Way::Unasked;
            }
            Some(_) => self.code.way = Way::Differs,
            None if was_asked => self.code.way = Way::None,
            None => {
                let ctx = ctx.clone();
                let text = self.code.clean.clone();
                // What it is for is remembered where it is compiled.
                let done = self.code.ask(board, text, move || ctx.request_repaint());
                self.code.way = Way::Asked(done);
            }
        }
    }

    /// Tells the program to stop at the lines that are marked. Those of a
    /// text that was not built yet wait for it.
    fn mark_lines(&mut self) {
        if self.code.is_edited() || self.sim.debug.lines == self.code.marks {
            return;
        }
        if let Some(map) = &self.sim.debug.map {
            // A line with nothing in the program gives the next that has.
            let lines = self.code.marks.iter();
            let lines = lines.filter_map(|line| Some(map.stops_of(*line)?.0));
            self.code.marks = lines.collect();
        }
        self.sim.debug.lines.clone_from(&self.code.marks);
        self.sim.arm();
    }

    /// Compiles what is written, unless it is being compiled already.
    pub(crate) fn build(&mut self, ctx: &egui::Context) {
        let ctx = ctx.clone();
        let board = self.board_to_build();
        self.code.start(board, move || ctx.request_repaint());
    }

    /// The board a program is compiled for: the one on the bench, or the one
    /// the circuit is going to.
    fn board_to_build(&self) -> Board {
        let turn = self.code.turn.as_ref();
        turn.map_or(self.sim.opened.project.board, |turn| turn.to.board)
    }

    /// The compiler is done with a text. A program goes on the bench in the
    /// place of the one that is there, and can be taken back like any change.
    fn built(&mut self, text: String, answer: Answer) {
        let board = self.board_to_build();
        let turn = self.code.turn.take();
        let made = answer.and_then(|(hex, said)| Ok((program(board, &hex)?, said)));
        let (program, said) = match made {
            Ok(made) => made,
            Err(said) => {
                if turn.is_some() {
                    self.stays_for_its_program(board);
                }
                return self.code.fail(said);
            }
        };
        if let Some(turn) = &turn
            && turn.from != self.sim.opened.project
        {
            self.code.built = Built::Not;
            return self.changed_on_the_way();
        }
        let is_turn = turn.is_some();
        #[cfg_attr(
            target_arch = "wasm32",
            expect(unused_mut, reason = "it follows no file")
        )]
        let mut project = turn.map_or_else(|| self.sim.opened.project.clone(), |turn| turn.to);
        #[cfg_attr(
            target_arch = "wasm32",
            expect(unused_mut, reason = "it follows no file")
        )]
        let mut name = self.code.name.clone();
        // Beside a file it is called as the file is, the way an assistant
        // names it, and so is what it was made from.
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(beside) = self
            .file
            .as_ref()
            .and_then(crate::follow::File::program_name)
        {
            name = source_name(&beside);
            project.firmware = beside;
        }
        // A sketch is kept as one, and plain C as C, as an assistant's is.
        let ending = firmware::Written::of(&text).ending();
        let name = std::path::Path::new(&name).with_extension(ending);
        let source = (name.to_string_lossy().into_owned(), text);
        self.github.came_with(&program, Some(source.clone()));
        self.exchange(Opened {
            project,
            program: program.clone(),
        });
        if self.sim.opened.program != program {
            // The bench did not take it, and said why.
            let why = self.said.as_ref().map(|(why, _)| why.clone());
            return self.code.fail(why.unwrap_or_default());
        }
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(file) = &mut self.file {
            file.built();
        }
        if is_turn {
            self.is_on_its_board(&source.1);
        }
        self.code.done(&program, source, said);
        self.keep();
    }

    /// Takes a program that was built elsewhere, as the text of a `.hex`
    /// file. It becomes the program of the project, and can be taken back.
    pub(crate) fn load_hex(&mut self, name: &str, hex: &str) {
        self.load(name, program(self.sim.opened.project.board, hex));
    }

    /// The same of a file with the bytes of a flash as they are, which is what
    /// there is of a chip with its flash beside it.
    fn load_image(&mut self, name: &str, image: &[u8]) {
        let program = protobench_project::program_of_image(image);
        self.load(name, fits(self.sim.opened.project.board, program));
    }

    fn load(&mut self, name: &str, program: Result<Vec<u16>, String>) {
        #[cfg(not(target_arch = "wasm32"))]
        if self
            .file
            .as_ref()
            .is_some_and(|file| file.program_name().is_some())
        {
            // Its program is the file beside it, made from what is written.
            self.tell(tr(
                "This window follows a file: build its program in the code panel.",
                "Esta janela acompanha um arquivo: compile o programa dele no painel de código.",
            ));
            return;
        }
        let program = match program {
            Ok(program) => program,
            Err(error) => return self.tell(&format!("{name}: {error}.")),
        };
        let bytes = program.len() * 2;
        let project = self.sim.opened.project.clone();
        self.exchange(Opened {
            project,
            program: program.clone(),
        });
        if self.sim.opened.program == program {
            let is_now = tr(
                "is the program of this project now:",
                "agora é o programa deste projeto:",
            );
            self.tell(&format!("{name} {is_now} {bytes} bytes."));
        }
    }

    /// A file that was given to the window: a program is loaded, and of
    /// anything else it is said what can be given.
    fn give(&mut self, name: &str, bytes: Result<Vec<u8>, String>) {
        let ends = |ending| {
            let kind = std::path::Path::new(name).extension();
            kind.is_some_and(|kind| kind.eq_ignore_ascii_case(ending))
        };
        match bytes {
            Ok(bytes) if ends("hex") => self.load_hex(name, &String::from_utf8_lossy(&bytes)),
            Ok(bytes) if ends("bin") && self.takes_images() => self.load_image(name, &bytes),
            Ok(bytes) if ends("json") => self.open_run(name, &String::from_utf8_lossy(&bytes)),
            Ok(_) if self.takes_images() => self.tell(tr(
                "Drop here the .merged.bin the Arduino IDE exports, a .hex of the whole flash, or \
                 the .json of a run that was saved.",
                "Solte aqui o .merged.bin que a IDE do Arduino exporta, um .hex da flash inteira, \
                 ou o .json de uma execução que foi salva.",
            )),
            Ok(_) => self.tell(tr(
                "Drop a .hex file here, a program that was already built, or the .json of a run \
                 that was saved.",
                "Solte aqui um arquivo .hex, um programa já compilado, ou o .json de uma \
                 execução que foi salva.",
            )),
            Err(error) => self.tell(&format!("{name}: {error}")),
        }
    }

    /// Whether the program of the board on the bench is the bytes of a flash.
    fn takes_images(&self) -> bool {
        self.sim.opened.project.board.chip().avr().is_none()
    }

    /// Takes the files that were dropped on the window.
    #[cfg(not(target_arch = "wasm32"))]
    fn given(&mut self, ctx: &egui::Context) {
        for file in ctx.input(|input| input.raw.dropped_files.clone()) {
            let name = file.path().file_name().unwrap_or_default();
            self.give(&name.to_string_lossy(), file.bytes());
        }
    }

    /// Takes the files that were dropped on the page or picked in it: a
    /// browser reads them when it can, and they are taken once it did.
    #[cfg(target_arch = "wasm32")]
    fn given(&mut self, ctx: &egui::Context) {
        for file in ctx.input(|input| input.raw.dropped_files.clone()) {
            let (given, ctx) = (self.code.given.clone(), ctx.clone());
            wasm_bindgen_futures::spawn_local(async move {
                let name = file.path().to_string_lossy().into_owned();
                let bytes = file.bytes_async().await;
                given.borrow_mut().push((name, bytes));
                ctx.request_repaint();
            });
        }
        let given = std::mem::take(&mut *self.code.given.borrow_mut());
        for (name, bytes) in given {
            self.give(&name, bytes);
        }
    }

    /// Asks the browser for a `.hex` file of the person's.
    #[cfg(target_arch = "wasm32")]
    pub(crate) fn pick(&self, ctx: &egui::Context) {
        use eframe::wasm_bindgen::{JsCast, closure::Closure};
        let document = web_sys::window().and_then(|window| window.document());
        let input = document.and_then(|document| document.create_element("input").ok());
        let Some(input) =
            input.and_then(|input| input.dyn_into::<web_sys::HtmlInputElement>().ok())
        else {
            return;
        };
        input.set_type("file");
        input.set_accept(".hex,.bin,.json");
        let (given, ctx, chosen) = (self.code.given.clone(), ctx.clone(), input.clone());
        let read = Closure::once_into_js(move || {
            let Some(file) = chosen.files().and_then(|files| files.get(0)) else {
                return;
            };
            wasm_bindgen_futures::spawn_local(async move {
                let text = wasm_bindgen_futures::JsFuture::from(file.text()).await;
                let text = text.map(|text| text.as_string().unwrap_or_default().into_bytes());
                let text = text.map_err(|error| format!("{error:?}"));
                given.borrow_mut().push((file.name(), text));
                ctx.request_repaint();
            });
        });
        input.set_onchange(Some(read.unchecked_ref()));
        input.click();
    }

    /// The source of the program on the bench and building it again, in a
    /// room of this size of any `Ui`: the name of the file, the button that
    /// builds (and, in a browser, the one that loads a `.hex`), the text with its lines
    /// numbered, and what the compiler said. It keeps nothing in the `Ui`:
    /// what is written is in `App::code`, which `App::code_frame` keeps up
    /// with the bench between two pictures.
    pub(crate) fn code_editor(&mut self, ui: &mut Ui, size: Vec2) {
        let t = theme::of(ui);
        // Ctrl+Enter builds, wherever the keys go: before the text takes it.
        if keys::is_pressed(self, ui.ctx(), "build") {
            self.build(ui.ctx());
        }
        ui.allocate_ui_with_layout(
            vec2(size.x, BAR),
            Layout::right_to_left(Align::Center),
            |ui| {
                ui.spacing_mut().item_spacing.x = 4.0;
                self.code_actions(ui);
                // What is left is for the name of the file.
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    self.code_name(ui, t);
                });
            },
        );
        // The steps come when there is something to step through: a line it
        // stops at, or the program standing still.
        let steps = !self.code.marks.is_empty()
            || !self.sim.running
            || self.is_in_column(&crate::inspect::COLUMN);
        let steps = if steps { self.code_steps(ui, t) } else { 0.0 };
        ui.add_space(4.0);
        // The text takes what the bar over it and the room under it leave.
        let said = self.code_said_height();
        let gaps = 2.0 * ui.spacing().item_spacing.y + 4.0 + 6.0 + steps;
        let tall = (size.y - BAR - gaps - 16.0 - said).max(60.0);
        if self.code.known || self.code.can_build() {
            let screen = egui::Frame::new()
                .fill(t.inset)
                .corner_radius(8.0)
                .inner_margin(8.0);
            screen.show(ui, |ui| {
                egui::ScrollArea::both()
                    .max_height(tall)
                    .auto_shrink([false, false])
                    .show(ui, |ui| self.code_text(ui, t));
            });
        } else {
            ui.add_space(8.0);
            let none = tr(
                "What this program was made from is not here.",
                "O código de que este programa foi feito não está aqui.",
            );
            ui.label(egui::RichText::new(none).color(t.ink_dim));
        }
        ui.add_space(6.0);
        egui::ScrollArea::vertical()
            .id_salt("said")
            .max_height(said)
            .min_scrolled_height(said)
            .auto_shrink([false, false])
            .show(ui, |ui| self.code_said(ui, t));
    }

    /// The bar of the steps over the text, with where the program is. Answers
    /// how tall it is, with what is between it and the rest.
    fn code_steps(&mut self, ui: &mut Ui, t: Tokens) -> f32 {
        let tall = crate::inspect::STEPS;
        ui.allocate_ui_with_layout(
            vec2(ui.available_width(), tall),
            Layout::left_to_right(Align::Center),
            |ui| {
                self.steps(ui);
                ui.add_space(6.0);
                let (words, ink) = match self.line_now() {
                    Some(line) if self.sim.debug.why == Some(Why::Breakpoint) => {
                        let at = tr("Stopped at the mark of line", "Parado na marca da linha");
                        (format!("{at} {line}"), t.danger)
                    }
                    Some(line) => {
                        let at = tr("Stopped at line", "Parado na linha");
                        (format!("{at} {line}"), t.ink_dim)
                    }
                    None if self.code.is_edited() && !self.code.marks.is_empty() => {
                        let build = tr(
                            "Build to stop at the marks",
                            "Compile para parar nas marcas",
                        );
                        (build.to_owned(), t.warn)
                    }
                    None if self.code.is_finding_lines() => (
                        tr("Finding the lines…", "Procurando as linhas…").to_owned(),
                        t.ink_dim,
                    ),
                    None if self.sim.running && self.sim.error.is_none() => {
                        (tr("Running", "Rodando").to_owned(), t.ink_faint)
                    }
                    None => (tr("Stopped", "Parado").to_owned(), t.ink_dim),
                };
                let words = egui::RichText::new(words).small().color(ink);
                ui.add(egui::Label::new(words).truncate());
            },
        );
        tall + ui.spacing().item_spacing.y
    }

    /// What the file is called, and whether it was changed since it was built.
    fn code_name(&self, ui: &mut Ui, t: Tokens) {
        if !self.code.known && !self.code.can_build() {
            return;
        }
        let name = theme::figure(self.code.name.clone(), 11.5, t.ink_dim);
        ui.add(egui::Label::new(name).truncate());
        if self.code.is_edited() {
            let edited = tr("changed", "alterado");
            ui.label(
                egui::RichText::new(format!("· {edited}"))
                    .color(t.warn)
                    .small(),
            )
            .on_hover_text(tr(
                "The bench still runs what was built last.",
                "A bancada ainda roda o que foi compilado por último.",
            ));
        }
    }

    /// Building, and in a browser loading a program that was built elsewhere.
    fn code_actions(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        if self.code.can_build() {
            let is_building = self.code.built == Built::Building;
            ui.add_enabled_ui(!is_building, |ui| {
                let name = tr("Build", "Compilar");
                let build = theme::button(ui, icon::PLAY, name, t.ink).on_hover_text(tr(
                    "Compiles it and puts it on the bench (Ctrl+Enter)",
                    "Compila e põe na bancada (Ctrl+Enter)",
                ));
                if build.clicked() {
                    self.build(ui.ctx());
                }
            });
        }
        #[cfg(target_arch = "wasm32")]
        {
            let name = if self.takes_images() {
                tr("Load a .bin", "Carregar um .bin")
            } else {
                tr("Load a .hex", "Carregar um .hex")
            };
            let load = theme::button(ui, icon::PLUS, name, t.ink).on_hover_text(tr(
                "A program that was already built becomes the one of this project",
                "Um programa já compilado vira o programa deste projeto",
            ));
            if load.clicked() {
                self.pick(ui.ctx());
            }
        }
    }

    /// How tall the room under the text is.
    fn code_said_height(&self) -> f32 {
        let is_brief = match &self.code.built {
            Built::Not | Built::Building => true,
            Built::Failed(_) => false,
            Built::Done { said, .. } => said.is_empty(),
        };
        // One line says how to build. It takes two to say that the source
        // is not here, or that the page has no compiler.
        let is_one_line = self.code.known && self.code.can_build();
        match (is_brief, is_one_line) {
            (true, true) => 22.0,
            (true, false) => 40.0,
            (false, _) => SAID,
        }
    }

    /// The text, with the number of each line before it.
    fn code_text(&mut self, ui: &mut Ui, t: Tokens) {
        let font = FontId::monospace(12.0);
        let lines = self.code.text.split('\n').count();
        let digit = ui.fonts_mut(|fonts| fonts.glyph_width(&font, '0'));
        // Counted in the hundreds at most: a program for this chip is short.
        #[allow(clippy::cast_precision_loss)]
        let margin = lines.to_string().len().max(2) as f32 * digit + 10.0;
        // Room for the dot of a line the program stops before.
        let margin = margin + DOT;
        let mut layouter =
            |ui: &Ui, text: &dyn egui::TextBuffer, _: f32| laid(ui, text.as_str(), &font);
        let at = self.line_now().and_then(|line| usize::try_from(line).ok());
        let is_pointed = self.sim.debug.why == Some(Why::Breakpoint);
        let mut toggled = None;
        ui.horizontal_top(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let (numbers, _) = ui.allocate_exact_size(vec2(margin, 1.0), Sense::hover());
            // Behind the text, for it to be read over it.
            let behind = ui.painter().add(egui::Shape::Noop);
            let id = egui::Id::unique("code-text");
            let mut edit = |text: &mut dyn egui::TextBuffer, ui: &mut Ui| {
                egui::TextEdit::multiline(text)
                    .id(id)
                    .frame(egui::Frame::NONE)
                    .margin(egui::Margin::ZERO)
                    .desired_width(f32::INFINITY)
                    .desired_rows(1)
                    .lock_focus(true)
                    .layouter(&mut layouter)
                    .show(ui)
            };
            let shown = if self.code.can_build() {
                let before = (!self.code.marks.is_empty()).then(|| self.code.text.clone());
                let shown = edit(&mut self.code.text, ui);
                if let Some(before) = before.filter(|_| shown.response.response.changed()) {
                    self.code.moved(&before);
                }
                shown
            } else {
                // It can be read, and copied, and there is nothing to build it with.
                edit(&mut self.code.text.as_str(), ui)
            };
            let jump = self.code.jump.take();
            let (mut line, mut starts) = (1, true);
            for row in &shown.galley.rows {
                let top = shown.galley_pos.y + row.pos.y;
                let place = Rect::from_min_size(
                    pos2(numbers.left(), top),
                    vec2(margin - 10.0, row.row.size.y),
                );
                if starts {
                    let mark = u32::try_from(line).unwrap_or(0);
                    if at == Some(line) {
                        let mut band = place;
                        band.max.x = ui.clip_rect().right().max(shown.response.rect.right());
                        let ink = if is_pointed { t.danger } else { t.accent };
                        let band = egui::Shape::rect_filled(band, 2.0, ink.gamma_multiply(0.22));
                        ui.painter().set(behind, band);
                    }
                    if self.dot(ui, t, place, mark, at == Some(line)) {
                        toggled = Some(mark);
                    }
                    let note = self.code.notes.iter().find(|note| note.line == line);
                    let ink = match note {
                        Some(note) if note.is_error => t.danger,
                        Some(_) => t.warn,
                        None => t.ink_faint,
                    };
                    if note.is_some() {
                        let mut band = place;
                        band.max.x = ui.clip_rect().right().max(shown.response.rect.right());
                        ui.painter()
                            .rect_filled(band, 2.0, ink.gamma_multiply(0.16));
                    }
                    ui.painter().text(
                        place.right_top(),
                        egui::Align2::RIGHT_TOP,
                        line,
                        font.clone(),
                        ink,
                    );
                    if jump == Some(line) {
                        ui.scroll_to_rect(place, Some(Align::Center));
                    }
                }
                starts = row.ends_with_newline;
                line += usize::from(starts);
            }
        });
        if let Some(line) = toggled {
            self.toggle(line);
        }
    }

    /// The margin of a line: the dot of one the program stops before, and
    /// the arrow of the one it is at. Answers whether it was clicked.
    fn dot(&self, ui: &Ui, t: Tokens, place: Rect, line: u32, is_at: bool) -> bool {
        if !crate::inspect::is_open(self) {
            return false;
        }
        let is_on = self.code.marks.contains(&line);
        let id = ui.scope_id().with(("stop", line));
        let response = ui.interact(place.expand2(vec2(4.0, 0.0)), id, Sense::click());
        let middle = pos2(place.left() + DOT / 2.0 - 1.0, place.center().y);
        // One the compiler left out of the program is not a place to stop,
        // and one of a text that was not built waits for it.
        let ink = if self.code.is_edited() {
            t.danger.gamma_multiply(0.5)
        } else {
            t.danger
        };
        if is_on {
            ui.painter().circle_filled(middle, 4.5, ink);
        } else if response.hovered() {
            ui.painter()
                .circle_filled(middle, 4.0, t.danger.gamma_multiply(0.35));
        }
        if is_at {
            // Over the dot too: it is both.
            let at = |x: f32, y: f32| middle + vec2(x, y);
            let points = vec![at(-3.0, -4.0), at(4.5, 0.0), at(-3.0, 4.0)];
            let fill = if is_on { Color32::WHITE } else { t.accent };
            let small = if is_on { 0.6 } else { 1.0 };
            let points = points.into_iter().map(|p| middle + (p - middle) * small);
            let arrow = egui::Shape::convex_polygon(points.collect(), fill, egui::Stroke::NONE);
            ui.painter().add(arrow);
        }
        let name = format!("{} {line}", tr("Stop at line", "Parar na linha"));
        response.widget_info(|| {
            egui::WidgetInfo::selected(egui::Role::Button, true, is_on, name.clone())
        });
        response
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text(name)
            .clicked()
    }

    /// Marks a line for the program to stop before it, or no longer.
    pub(crate) fn toggle(&mut self, line: u32) {
        if !crate::inspect::is_open(self) {
            return;
        }
        let map = self
            .sim
            .debug
            .map
            .as_ref()
            .filter(|_| !self.code.is_edited());
        let line = match map.map(|map| map.stops_of(line)) {
            Some(Some((line, _))) => line,
            // Nothing from there on is in the program.
            Some(None) => return,
            None => line,
        };
        if !self.code.marks.remove(&line) {
            self.code.marks.insert(line);
        }
        if !self.code.can_build() && self.sim.debug.map.is_none() {
            // It would never stop there.
            self.code.marks.clear();
            self.tell(self.code.why_no_lines());
        }
    }

    /// What there is to say of the text: how the build went, or how to get
    /// one.
    fn code_said(&mut self, ui: &mut Ui, t: Tokens) {
        let small = |text: &str, ink: Color32| egui::RichText::new(text).small().color(ink);
        if !self.code.known && self.code.can_build() && self.code.built == Built::Not {
            let none = tr(
                "What this program was made from is not here. Build puts what is written \
                 above in its place.",
                "O código de que este programa foi feito não está aqui. Compilar põe no lugar \
                 dele o que está escrito acima.",
            );
            ui.add(egui::Label::new(small(none, t.ink_dim)).wrap());
        }
        match self.code.built.clone() {
            Built::Not if !self.code.can_build() => {
                let how = tr(
                    "This page came without its compiler. Build with Protobench on a computer, \
                     or with an assistant, and load the .hex here.",
                    "Esta página veio sem o seu compilador. Compile com o Protobench num \
                     computador, ou com um assistente, e carregue o .hex aqui.",
                );
                ui.add(egui::Label::new(small(how, t.ink_dim)).wrap());
            }
            Built::Not => {
                if self.code.known {
                    let how = tr(
                        "Change it and press Build, or Ctrl+Enter.",
                        "Mude e aperte Compilar, ou Ctrl+Enter.",
                    );
                    ui.label(small(how, t.ink_faint));
                }
            }
            Built::Building => {
                ui.horizontal(|ui| {
                    ui.add(egui::Spinner::new().size(12.0));
                    ui.label(small(&self.code_at_it(), t.ink_dim));
                });
                ui.ctx().request_repaint();
            }
            Built::Failed(said) => {
                self.code_notes(ui, t);
                let all = theme::figure(said, 11.0, t.ink_dim);
                ui.add(egui::Label::new(all).wrap().selectable(true));
            }
            Built::Done { bytes, said } => {
                let on = tr("On the bench:", "Na bancada:");
                let of = tr("bytes of", "bytes de");
                let most = self.sim.opened.project.board.largest();
                let text = format!("{on} {bytes} {of} {most}.");
                ui.label(small(&text, t.ok));
                self.code_notes(ui, t);
                if !said.is_empty() {
                    let all = theme::figure(said, 11.0, t.ink_dim);
                    ui.add(egui::Label::new(all).wrap().selectable(true));
                }
            }
        }
    }

    /// What the compiler is at. The first time in a page it has to come, and it
    /// is said how much is left of that.
    #[cfg_attr(
        not(target_arch = "wasm32"),
        expect(clippy::unused_self, reason = "only a page has it to fetch")
    )]
    fn code_at_it(&self) -> String {
        #[cfg(target_arch = "wasm32")]
        if let Some((got, all)) = self.code.coming() {
            let getting = tr(
                "Getting the compiler, only this once:",
                "Buscando o compilador, só desta vez:",
            );
            let of = tr("of", "de");
            return format!("{getting} {:.1} {of} {:.1} MB", got / 1e6, all / 1e6);
        }
        tr("Compiling…", "Compilando…").to_owned()
    }

    /// What the compiler said of which lines: a click goes to the line.
    fn code_notes(&mut self, ui: &mut Ui, t: Tokens) {
        let mut jump = None;
        for note in &self.code.notes {
            let ink = if note.is_error { t.danger } else { t.warn };
            let line = tr("line", "linha");
            let text = format!("{line} {}: {}", note.line, note.text);
            let text = egui::RichText::new(text).small().color(ink);
            let shown = ui.add(egui::Label::new(text).wrap().sense(Sense::click()));
            if shown
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                jump = Some(note.line);
            }
        }
        if jump.is_some() {
            self.code.jump = jump;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::{path::PathBuf, sync::Arc, time::Duration};

    use egui_kittest::{Harness, kittest::Queryable};

    use super::*;
    use crate::app::tests::{picture, window};

    const BLINK: &str = include_str!("../../../examples/blink/blink.c");
    const SIZE: Vec2 = vec2(1360.0, 860.0);

    #[test]
    fn the_source_of_a_program_is_named_after_it() {
        assert_eq!(source_name("blink.hex"), "blink.c");
        assert_eq!(source_name("program.hex"), "program.c");
        assert_eq!(source_name("odd"), "odd.c");
    }

    #[test]
    fn what_the_compiler_says_of_a_line_is_found() {
        let said = "the firmware does not compile:\nmain.c: In function 'main':\n\
                    main.c:12:25: error: 'nothing' undeclared (first use in this function)\n\
                    main.c:12:25: note: each undeclared identifier is reported only once\n\
                    main.c:3:1: warning: unused variable 'x' [-Wunused-variable]\n\
                    sketch.ino:7: fatal error: avr/nothing.h: No such file or directory\n\
                    collect2: error: ld returned 1 exit status";
        let found = notes(said);
        let brief: Vec<_> = found.iter().map(|n| (n.line, n.is_error)).collect();
        assert_eq!(brief, [(12, true), (3, false), (7, true)]);
        assert_eq!(
            found[0].text,
            "'nothing' undeclared (first use in this function)"
        );
        assert_eq!(found[2].text, "avr/nothing.h: No such file or directory");
        // With no compiler there is no line to name.
        assert_eq!(notes("there is no avr-gcc on this computer"), []);
    }

    #[test]
    fn c_is_cut_into_what_it_is() {
        let code = "// é um LED\n#include <avr/io.h>\nint main(void) { PORTB = 0x20; /* on */ \
                    char c = 'a'; return x1 + 12; }\nconst char *s = \"a \\\" b\"; // end";
        let cut = colors(code);
        // Nothing is left out, and nothing is said twice.
        let mut at = 0;
        for (stretch, _) in &cut {
            assert_eq!(stretch.start, at);
            at = stretch.end;
        }
        assert_eq!(at, code.len());
        let of = |ink: Ink| -> Vec<&str> {
            let cut = cut.iter().filter(|(_, is)| *is == ink);
            cut.map(|(stretch, _)| &code[stretch.clone()]).collect()
        };
        assert_eq!(of(Ink::Comment), ["// é um LED", "/* on */", "// end"]);
        assert_eq!(
            of(Ink::Word),
            ["#include", "int", "void", "char", "return", "const", "char"]
        );
        assert_eq!(of(Ink::Number), ["0x20", "12"]);
        assert_eq!(of(Ink::Quoted), ["'a'", "\"a \\\" b\""]);
        // What is not closed ends with the text, and does not go past it.
        for open in ["/* never", "\"never", "'\\", "#", "x /*/"] {
            let cut = colors(open);
            assert_eq!(cut.last().unwrap().0.end, open.len(), "{open}");
        }
        assert_eq!(colors(""), []);
    }

    #[test]
    fn a_hex_file_is_a_program_that_fits_the_chip() {
        let uno = Board::default();
        assert_eq!(program(uno, crate::IDLE).unwrap(), [0xCFFF]);
        assert!(program(uno, "this is not hex").is_err());
        assert!(program(uno, ":00000001FF\n").is_err());
        let big = protobench_publish::write_hex(&vec![0; uno.flash() / 2 + 1]);
        assert!(program(uno, &big).unwrap_err().contains("32256"));
        let whole = protobench_publish::write_hex(&vec![0; uno.flash() / 2]);
        assert!(program(uno, &whole).is_ok());
        // It is more than a Nano has room for beside its bootloader.
        let nano = Board::named("nano").unwrap();
        assert!(program(nano, &whole).unwrap_err().contains("30720"));
    }

    #[test]
    fn a_new_project_starts_with_a_program_that_does_nothing() {
        let program = Opened::program_called(START).unwrap();
        let (name, text) = Opened::source_called(START).unwrap();
        assert_eq!(name, "program.c");
        assert!(text.contains("int main(void)"));
        // It is not the blink, and it runs: nothing lights up.
        assert_ne!(Opened::program_called("blink.hex").unwrap(), program);
        let project = protobench_project::Project::empty("Untitled", START);
        let mut sim = crate::sim::Sim::new(Opened { project, program }).unwrap();
        sim.run_for(protobench_contracts::Span::from_ms(1_200));
        assert_eq!(sim.error, None);
        assert!(sim.lamps.iter().all(|lamp| *lamp < 0.01));
    }

    #[test]
    fn so_does_one_on_each_board() {
        for board in Board::all() {
            let start = start_on(board);
            let program = Opened::program_called(start).unwrap();
            let (name, text) = Opened::source_called(start).unwrap();
            let is_sketch = name.ends_with(".ino");
            assert_eq!(text.contains("void loop()"), is_sketch, "{name}");
            let project = protobench_project::Project::empty("Untitled", start).on(board);
            let mut sim = crate::sim::Sim::new(Opened { project, program }).unwrap();
            sim.run_for(protobench_contracts::Span::from_ms(1_200));
            assert_eq!(sim.error, None, "{}", board.id());
            assert!(sim.lamps.iter().all(|lamp| *lamp < 0.01));
        }
    }

    fn source(text: &str) -> (String, String) {
        ("blink.c".to_owned(), text.to_owned())
    }

    #[test]
    fn the_text_follows_the_program_on_the_bench() {
        let mut code = Code::default();
        let (first, second) = (vec![1, 2, 3], vec![4, 5]);
        code.show(&first, Some(source(BLINK)), "blink.c".to_owned());
        assert!(code.known && !code.is_edited());
        assert_eq!((code.name.as_str(), code.text.as_str()), ("blink.c", BLINK));
        assert_eq!(code.built, Built::Not);

        // A person writes, and another program comes: one with no source.
        code.text.push_str("// mine\n");
        assert!(code.is_edited());
        code.show(&second, None, "other.c".to_owned());
        assert!(!code.known && !code.is_edited());
        assert_eq!(
            (code.name.as_str(), code.text.as_str()),
            ("other.c", start())
        );
        // The first comes back, by undo: what was being written is there.
        code.show(&first, Some(source(BLINK)), "blink.c".to_owned());
        assert!(code.known && code.is_edited());
        assert!(code.text.ends_with("// mine\n"));
        // Asked again for the same program, the text being written stays.
        code.ask_again();
        code.show(
            &first,
            Some(source("int main(void) {}")),
            "blink.c".to_owned(),
        );
        assert!(code.text.ends_with("// mine\n") && code.is_edited());
        assert_eq!(code.clean, "int main(void) {}");
    }

    /// A compiler that makes a program of two words out of any text, and
    /// finds an error where the text says there is one.
    fn pretend(_: Board, code: &str) -> Answer {
        if code.contains("nothing") {
            return Err(
                "the firmware does not compile:\nmain.c:2:12: error: 'nothing' \
                        undeclared (first use in this function)"
                    .to_owned(),
            );
        }
        let words = [0xCFFF, u16::try_from(code.len()).unwrap_or(0)];
        let warned = if code.contains("unused") {
            "main.c:1:5: warning: unused variable 'unused' [-Wunused-variable]"
        } else {
            ""
        };
        Ok((protobench_publish::write_hex(&words), warned.to_owned()))
    }

    /// Waits for the compiler, as the window does frame after frame.
    fn wait(code: &mut Code) -> (String, Answer) {
        for _ in 0..2_000 {
            if let Some(answer) = code.take() {
                return answer;
            }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        panic!("the compiler never answered");
    }

    #[test]
    fn a_text_is_built_and_what_fails_names_its_lines() {
        let mut code = Code {
            compiler: pretend,
            ..Code::default()
        };
        let before = vec![1, 2, 3];
        code.show(&before, Some(source(BLINK)), "blink.c".to_owned());

        // What does not compile stays where it is, with its lines named.
        code.text = "int main(void) {\n    return nothing;\n}\n".to_owned();
        code.start(Board::default(), || {});
        assert_eq!(code.built, Built::Building);
        // A second press while it compiles asks for nothing more.
        code.start(Board::default(), || panic!("it was already compiling"));
        let (text, answer) = wait(&mut code);
        assert_eq!(text, code.text);
        code.fail(answer.unwrap_err());
        assert!(matches!(&code.built, Built::Failed(said) if said.contains("does not compile")));
        assert_eq!(code.notes.len(), 1);
        assert_eq!((code.notes[0].line, code.notes[0].is_error), (2, true));
        assert_eq!(code.jump, Some(2));
        assert!(code.is_edited() && code.is_of(&before));

        // What compiles is the text of the program it became, warnings and all.
        code.text = "int unused;\nint main(void) {}\n".to_owned();
        code.start(Board::default(), || {});
        assert_eq!((code.notes.len(), &code.built), (0, &Built::Building));
        let (text, answer) = wait(&mut code);
        let (hex, said) = answer.unwrap();
        let made = program(Board::default(), &hex).unwrap();
        code.done(&made, ("blink.c".to_owned(), text), said);
        assert!(!code.is_edited() && code.known && code.is_of(&made));
        assert!(matches!(&code.built, Built::Done { bytes: 4, said } if said.contains("unused")));
        assert_eq!((code.notes[0].line, code.notes[0].is_error), (1, false));

        // Undo brings the program of before, and its text with it.
        code.show(&before, Some(source(BLINK)), "blink.c".to_owned());
        assert_eq!((code.text.as_str(), &code.built), (BLINK, &Built::Not));
        assert_eq!(code.notes, []);
        // And a build that another program overtook is not waited for.
        code.start(Board::default(), || {});
        code.show(
            &made,
            Some(source("int main(void) {}")),
            "blink.c".to_owned(),
        );
        assert_eq!(code.take(), None);
        assert_eq!(code.built, Built::Not);
    }

    /// Shows the code: the files open on it.
    fn open(harness: &mut Harness<'static, App>) {
        harness
            .get_by_label(tr("Files (F)", "Arquivos (F)"))
            .click();
        harness.run_steps(6);
        assert!(harness.state().files.open);
    }

    /// Lets the window go on until the compiler is done.
    fn compiled(harness: &mut Harness<'static, App>) {
        for _ in 0..6_000 {
            harness.run_steps(1);
            if harness.state().code.built != Built::Building {
                harness.run_steps(2);
                return;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
        panic!("the compiler never answered");
    }

    /// Puts a text in the place of all that is written, as a person would
    /// who selects everything and types.
    fn write(harness: &mut Harness<'static, App>, text: &str) {
        let field = harness.get_by_role(egui::accesskit::Role::MultilineTextInput);
        field.focus();
        harness.run_steps(2);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::A);
        harness.run_steps(2);
        let field = harness.get_by_role(egui::accesskit::Role::MultilineTextInput);
        field.type_text(text);
        harness.run_steps(3);
        assert_eq!(harness.state().code.text, text);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_code_of_the_program_shows_by_day_by_night_and_on_a_phone() {
        for (size, theme, name) in [
            (SIZE, egui::Theme::Dark, "code-night.png"),
            (SIZE, egui::Theme::Light, "code-day.png"),
            (vec2(390.0, 760.0), egui::Theme::Dark, "code-phone.png"),
            (vec2(390.0, 760.0), egui::Theme::Light, "code-phone-day.png"),
            (vec2(980.0, 640.0), egui::Theme::Dark, "code-small.png"),
        ] {
            let mut harness = window(size, theme);
            harness.run_steps(4);
            assert!(!harness.state().files.open);
            open(&mut harness);
            harness.run_steps(30);
            picture(&mut harness, name);
            let code = &harness.state().code;
            assert!(code.known && !code.is_edited(), "{name}");
            assert_eq!((code.name.as_str(), code.text.as_str()), ("blink.c", BLINK));
            // All of it is in the window, with its name and what builds it.
            let screen = Rect::from_min_size(egui::Pos2::ZERO, size);
            let build = harness.get_by_label(tr("Build", "Compilar")).rect();
            assert!(screen.contains_rect(build), "{name}: {build:?}");
            let named: Vec<_> = harness.query_all_by_label("blink.c").collect();
            assert!(!named.is_empty(), "{name}");
            for node in named {
                assert!(
                    screen.contains_rect(node.rect()),
                    "{name}: {:?}",
                    node.rect()
                );
            }
            let field = harness.get_by_role(egui::accesskit::Role::MultilineTextInput);
            // A long line goes on past the edge, and scrolls.
            assert!(
                screen.intersects(field.rect()),
                "{name}: {:?}",
                field.rect()
            );
            // And it goes away as it came.
            harness
                .get_by_label(tr("Files (F)", "Arquivos (F)"))
                .click();
            harness.run_steps(3);
            assert!(!harness.state().files.open);
            let field = harness.query_by_role(egui::accesskit::Role::MultilineTextInput);
            assert!(field.is_none(), "{name}");
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_new_project_does_nothing_and_shows_where_to_start() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        harness
            .get_by_label(tr("New project", "Projeto novo"))
            .click();
        harness.run_steps(4);
        open(&mut harness);
        // More than a blink of the program it used to pass for.
        harness.run_steps(80);
        picture(&mut harness, "code-new.png");
        let app = harness.state();
        assert_eq!(app.sim.opened.project.firmware, START);
        assert_eq!(app.sim.opened.project.parts, []);
        let program = Opened::program_called(START).unwrap();
        assert_eq!(app.sim.opened.program, program);
        assert_eq!(app.sim.error, None);
        assert!(app.sim.seconds() > 1.0);
        assert!(app.sim.lamps.iter().all(|lamp| *lamp < 0.01));
        assert!(app.code.known && !app.code.is_edited());
        assert_eq!(
            (app.code.name.as_str(), app.code.text.as_str()),
            ("program.c", start())
        );
        // Undo brings back the blink, with its own program and its code.
        harness.get_by_label(tr("Undo", "Desfazer")).click();
        harness.run_steps(4);
        let app = harness.state();
        assert_eq!(app.sim.opened.project.firmware, "blink.hex");
        assert_eq!(
            app.sim.opened.program,
            Opened::program_called("blink.hex").unwrap()
        );
        assert_eq!(app.code.text, BLINK);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_built_in_the_panel_goes_on_the_bench_and_comes_back_with_undo() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        harness.state_mut().code.compiler = pretend;
        let blink = harness.state().sim.opened.clone();
        open(&mut harness);

        // What does not compile changes nothing on the bench, and says where.
        let wrong = "int main(void) {\n    return nothing;\n}\n";
        write(&mut harness, wrong);
        assert!(harness.state().code.is_edited());
        assert!(
            harness
                .query_by_label_contains(tr("changed", "alterado"))
                .is_some()
        );
        harness.get_by_label(tr("Build", "Compilar")).click();
        compiled(&mut harness);
        harness.run_steps(3);
        picture(&mut harness, "code-error.png");
        let app = harness.state();
        assert!(
            matches!(app.code.built, Built::Failed(_)),
            "{:?}",
            app.code.built
        );
        assert_eq!(app.code.notes.len(), 1);
        assert_eq!((app.sim.opened.clone(), app.past.len()), (blink.clone(), 0));
        let line = format!("{} 2: 'nothing'", tr("line", "linha"));
        assert!(harness.query_by_label_contains(&line).is_some());

        // What compiles goes on the bench: Ctrl+Enter builds, like the button.
        let right = "int unused;\nint main(void) {\n    for (;;) {}\n}\n";
        write(&mut harness, right);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
        compiled(&mut harness);
        harness.run_steps(3);
        picture(&mut harness, "code-built.png");
        let app = harness.state();
        let built = vec![0xCFFF, u16::try_from(right.len()).unwrap()];
        assert_eq!(app.code.text, right, "the key built, and wrote nothing");
        assert!(
            matches!(app.code.built, Built::Done { bytes: 4, .. }),
            "{:?}",
            app.code.built
        );
        assert!(!app.code.is_edited() && app.code.known);
        assert_eq!(app.sim.opened.program, built);
        assert_eq!(app.sim.opened.project, blink.project);
        assert_eq!(app.past, std::slice::from_ref(&blink));
        assert_eq!(app.sim.error, None);
        let source = app.github.source_of(&blink.project, &built);
        assert_eq!(source, Some(("blink.c".to_owned(), right.to_owned())));
        let on = format!("{} 4 ", tr("On the bench:", "Na bancada:"));
        assert!(harness.query_by_label_contains(&on).is_some());

        // Undo takes it back like any change, and redo brings it again: the
        // text follows the program.
        harness.get_by_label(tr("Undo", "Desfazer")).click();
        harness.run_steps(4);
        let app = harness.state();
        assert_eq!(
            (app.sim.opened.clone(), app.code.text.as_str()),
            (blink.clone(), BLINK)
        );
        assert_eq!(app.code.built, Built::Not);
        harness.get_by_label(tr("Redo", "Refazer")).click();
        harness.run_steps(4);
        let app = harness.state();
        assert_eq!(
            (&app.sim.opened.program, app.code.text.as_str()),
            (&built, right)
        );
        assert_eq!(app.past, [blink]);
    }

    /// A file as it is dropped on the window.
    #[derive(Debug)]
    struct Dropped(PathBuf, Vec<u8>);

    impl egui::DroppedFile for Dropped {
        fn path(&self) -> &std::path::Path {
            &self.0
        }

        fn bytes(&self) -> Result<Vec<u8>, String> {
            Ok(self.1.clone())
        }
    }

    fn drop_file(harness: &mut Harness<'static, App>, name: &str, text: &str) -> String {
        let file = Dropped(PathBuf::from("/somewhere").join(name), text.into());
        harness.input_mut().dropped_files.push(Arc::new(file));
        harness.run_steps(1);
        harness.input_mut().dropped_files.clear();
        harness.run_steps(3);
        harness.state().said.clone().unwrap_or_default().0
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_hex_file_dropped_on_the_window_is_the_program_of_the_project() {
        let mut harness = window(SIZE, egui::Theme::Light);
        harness.run_steps(4);
        open(&mut harness);
        let blink = harness.state().sim.opened.clone();
        let hex = include_str!("../../../examples/crossing/crossing.hex");
        let crossing = Opened::program_called("crossing.hex").unwrap();

        let said = drop_file(&mut harness, "crossing.hex", hex);
        assert!(
            said.contains("crossing.hex") && said.contains("bytes"),
            "{said}"
        );
        let app = harness.state();
        assert_eq!(app.sim.opened.program, crossing);
        assert_eq!(app.sim.opened.project, blink.project);
        assert_eq!(app.sim.error, None);
        // What it was made from did not come with it.
        assert!(!app.code.known);
        picture(&mut harness, "code-loaded.png");
        // It is taken back like any change.
        harness.state_mut().undo();
        harness.run_steps(3);
        assert_eq!(harness.state().sim.opened, blink);
        assert!(harness.state().code.known);

        // What is not a program changes nothing, and it is said why.
        let said = drop_file(&mut harness, "notes.txt", "Remember the resistor.");
        assert!(said.contains(".hex"), "{said}");
        let said = drop_file(&mut harness, "broken.HEX", ":10000000");
        assert!(said.starts_with("broken.HEX: "), "{said}");
        let big = protobench_publish::write_hex(&vec![0; Board::default().flash() / 2 + 1]);
        let said = drop_file(&mut harness, "big.hex", &big);
        assert!(said.contains("32256"), "{said}");
        assert_eq!(harness.state().sim.opened, blink);
        assert_eq!(harness.state().past, []);
    }

    /// A folder of its own with the blink example in it, as files.
    fn folder(name: &str) -> PathBuf {
        let folder =
            std::env::temp_dir().join(format!("protobench-code-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        let [.., blink] = &crate::EXAMPLES;
        std::fs::write(folder.join("lamp.json"), blink.project).unwrap();
        std::fs::write(folder.join("blink.hex"), blink.hex).unwrap();
        folder.join("lamp.json")
    }

    /// A window that follows a file.
    fn following(path: &std::path::Path) -> Harness<'static, App> {
        let file = path.to_owned();
        Harness::builder()
            .with_size(SIZE)
            .with_theme(egui::Theme::Dark)
            .with_step_dt(1.0 / 60.0)
            .with_max_steps(2)
            .wgpu()
            .build_eframe(move |cc| {
                let mut app = App::new(cc, Opened::from_file(&file).unwrap()).unwrap();
                app.follow(file);
                app
            })
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_is_built_for_a_file_is_written_beside_it() {
        let path = folder("beside");
        let beside = |name: &str| std::fs::read_to_string(path.with_file_name(name)).ok();
        let mut harness = following(&path);
        harness.run_steps(4);
        harness.state_mut().code.compiler = pretend;
        let before = harness.state().sim.opened.clone();
        open(&mut harness);
        // The blink came with no source beside it: the one it is known by
        // shows, as it comes with Protobench.
        assert_eq!(harness.state().code.text, BLINK);

        let text = "int main(void) {\n    for (;;) {}\n}\n";
        write(&mut harness, text);
        harness.get_by_label(tr("Build", "Compilar")).click();
        compiled(&mut harness);
        assert_eq!(
            beside("lamp.c"),
            None,
            "not while the bench may still change"
        );
        harness.run_steps(90);
        let built = vec![0xCFFF, u16::try_from(text.len()).unwrap()];
        let app = harness.state();
        assert_eq!(app.sim.opened.program, built);
        assert_eq!(app.sim.opened.project.firmware, "lamp.hex");
        assert_eq!(app.code.name, "lamp.c");
        // An assistant finds the program and what it was made from there.
        let on_file = Opened::from_file(&path).unwrap();
        assert_eq!(on_file, app.sim.opened);
        assert_eq!(beside("lamp.c").as_deref(), Some(text));
        let [.., blink] = &crate::EXAMPLES;
        assert_eq!(beside("blink.hex").as_deref(), Some(blink.hex));
        // What the window wrote is not read as a file written again.
        assert_eq!(app.past, std::slice::from_ref(&before));

        // An assistant builds it again: the panel shows what it wrote.
        let theirs = "int main(void) {\n    for (;;);\n}\n";
        std::fs::write(path.with_file_name("lamp.c"), theirs).unwrap();
        let words = [0xCFFF, 0x0003];
        let hex = protobench_publish::write_hex(&words);
        std::fs::write(path.with_file_name("lamp.hex"), hex).unwrap();
        harness.run_steps(90);
        let app = harness.state();
        assert_eq!(app.sim.opened.program, words);
        assert_eq!(
            (app.code.name.as_str(), app.code.text.as_str()),
            ("lamp.c", theirs)
        );
        assert_eq!(app.past.len(), 2);

        // Undo, twice, brings back the program the file came with, and the
        // file follows.
        harness.state_mut().undo();
        harness.state_mut().undo();
        harness.run_steps(90);
        assert_eq!(harness.state().sim.opened, before);
        assert_eq!(Opened::from_file(&path).unwrap(), before);
        std::fs::remove_dir_all(path.parent().unwrap()).unwrap();
    }

    /// How many times the LED of the blink comes on while the window goes on
    /// for two seconds.
    fn blinks(harness: &mut Harness<'static, App>) -> usize {
        let (mut count, mut was_on) = (0, false);
        for _ in 0..120 {
            harness.run_steps(1);
            let is_on = harness.state().sim.lamps[1] > 0.3;
            count += usize::from(is_on && !was_on);
            was_on = is_on;
        }
        count
    }

    #[test]
    #[ignore = "needs a GPU, and avr-gcc or the container of tools/avr-tools"]
    fn the_period_of_the_blink_is_changed_in_the_panel_and_the_led_follows() {
        let mut harness = window(SIZE, egui::Theme::Dark);
        harness.run_steps(4);
        open(&mut harness);
        // Twice a second, as it comes.
        let before = blinks(&mut harness);
        assert!((3..=5).contains(&before), "{before}");

        // A mistake first: the compiler itself says where.
        let wrong = BLINK.replace("ms < 250", "ms < half");
        write(&mut harness, &wrong);
        harness.get_by_label(tr("Build", "Compilar")).click();
        compiled(&mut harness);
        picture(&mut harness, "code-compiler-error.png");
        let app = harness.state();
        assert!(
            matches!(app.code.built, Built::Failed(_)),
            "{:?}",
            app.code.built
        );
        let line = 1 + BLINK.lines().position(|l| l.contains("ms < 250")).unwrap();
        assert!(
            app.code.notes.iter().any(|n| n.is_error && n.line == line),
            "{:?}",
            app.code
        );
        assert_eq!(app.past, []);

        // Five times a second.
        let faster = BLINK
            .replace("ms == 499", "ms == 199")
            .replace("ms < 250", "ms < 100");
        assert_ne!(faster, BLINK);
        write(&mut harness, &faster);
        harness.key_press_modifiers(Modifiers::COMMAND, Key::Enter);
        compiled(&mut harness);
        let app = harness.state();
        assert!(
            matches!(app.code.built, Built::Done { .. }),
            "{:?}",
            app.code.built
        );
        assert_eq!(app.past.len(), 1);
        let after = blinks(&mut harness);
        picture(&mut harness, "code-faster.png");
        assert!((8..=11).contains(&after), "{after}");

        // And undo makes it slow again.
        harness.state_mut().undo();
        harness.run_steps(3);
        assert_eq!(harness.state().code.text, BLINK);
        let again = blinks(&mut harness);
        assert!((3..=5).contains(&again), "{again}");
    }

    /// With the compiler there is, what starts a new project is what its
    /// source compiles to, in each language it is written in.
    #[test]
    #[ignore = "needs avr-gcc, or the container of tools/avr-tools"]
    fn the_program_a_new_project_starts_with_is_what_its_source_makes() {
        let start = Opened::program_called(START).unwrap();
        for text in [
            include_str!("../assets/start.c"),
            include_str!("../assets/start.pt.c"),
        ] {
            let (hex, said) = crate::firmware::compile(Board::default(), text).unwrap();
            assert_eq!(
                (program(Board::default(), &hex).unwrap(), said.as_str()),
                (start.clone(), "")
            );
        }
    }
}

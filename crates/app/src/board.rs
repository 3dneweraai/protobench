//! The real board: which one is plugged into this computer, and sending the
//! program of the bench to it.

use std::{
    sync::{
        Arc, Mutex,
        mpsc::{Receiver, Sender, TryRecvError, channel},
    },
    time::Duration,
};

use eframe::egui::{
    self, Align, Color32, Key, Layout, Modifiers, OpenUrl, Pos2, Rect, Response, RichText, Sense,
    Shape, Stroke, StrokeKind, Ui, Vec2, pos2, vec2,
};
use protobench_flash::{Failure, Image, Problem, Progress, Sent, Transport, Way};
use protobench_project::{Board as OfProject, Severity};

use crate::{
    app::{App, NARROW},
    bars::{Bar, OnBar},
    column::Column,
    feature::{Action, Feature, Section, Sign, on_desk},
    files::{copy, one_line},
    monitor::Heard,
    selftest::errand::{Errand, Word},
    text::{board_name, tr},
    theme::{self, Glass, Tokens, icon},
};

/// What it adds to the window.
pub(crate) const FEATURE: Feature = Feature::new("board")
    .actions(ACTIONS)
    .tools(on_desk!(crate::mcp::real::TOOLS))
    .places(&[("board", "the real board")])
    .shows(&[("the real board", |app| app.is_in_column(&COLUMN))])
    .column(&COLUMN)
    .each_frame(App::board_frame)
    .bar(&[OnBar::new("board", Bar::Run, 50)
        .after_a_line()
        .leaves(30)
        .lit(|app| app.shows_board() || app.states.get::<Board>().is_busy())
        .mark(|app, t| {
            // It is done, and nobody has seen what came of it.
            let board = app.states.get::<Board>();
            let went = matches!(board.outcome, Some(Ok(_)));
            board.is_news.then_some(if went { t.ok } else { t.danger })
        })]);

/// The panel of the board, where the inspector is.
pub(crate) const COLUMN: Column = Column::new("board", App::board_panel).only(has_a_way);

const ACTIONS: &[Action] = &[Action::new(
    "board",
    Section::Panels,
    ["Real board", "Placa de verdade"],
    "arduino uno usb upload flash send port enviar gravar porta clone ch340",
    Sign::Drawn(trident),
    |app, _| {
        if app.comes_forward(App::shows_board) {
            app.toggle_board();
        }
    },
)
.key(Modifiers::NONE, Key::U)
.on(|app| app.shows_board() && !app.is_behind())
.only(has_a_way)
.at(100)];

/// How a program gets to a board a project can be on. Each with a chip of an
/// Arduino has one, as a test sees, and the others have none yet.
pub(crate) fn way_to(board: OfProject) -> Option<Way> {
    Way::to(board.id())
}

/// Whether the program on the bench can be sent from here to a board like the
/// one it is on.
pub(crate) fn has_a_way(app: &App) -> bool {
    way_to(app.sim.opened.project.board).is_some()
}

/// The rates to listen at, in bits a second.
pub(crate) const RATES: [u32; 14] = [
    300, 1_200, 2_400, 4_800, 9_600, 19_200, 38_400, 57_600, 74_880, 115_200, 230_400, 250_000,
    500_000, 1_000_000,
];
/// How to get the app.
const INSTALL: &str = "https://github.com/3dneweraai/protobench#install-it";
/// Seconds between two looks at what is plugged in, while the panel shows.
const LOOKS: f64 = 1.0;
/// How many bytes of what a board says wait to be read, at most: a window that
/// is put away reads none, and the board does not stop for it.
const UNREAD: usize = 1 << 16;

/// What is on a port, going by how it tells itself on USB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum What {
    /// An Uno made by Arduino.
    Uno,
    /// A Mega 2560 made by Arduino.
    Mega,
    /// Another board, which no program can be sent to from here.
    Other(&'static str),
    /// A chip that only turns USB into a serial port. Most clones have one,
    /// and so do many other things.
    Bridge(&'static str),
    /// Something else, by the name it gives itself.
    Unknown(Option<String>),
}

impl What {
    /// By the numbers of its maker and of itself, and the name it gives
    /// itself.
    pub(crate) fn of(vendor: u16, product: u16, name: Option<&str>) -> Self {
        match (vendor, product) {
            (0x2341 | 0x2a03, 0x0043 | 0x0001 | 0x0243 | 0x006a) => Self::Uno,
            (0x2341 | 0x2a03, 0x0010 | 0x0042 | 0x0242 | 0x0210) => Self::Mega,
            (0x2341 | 0x2a03, 0x0036 | 0x8036) => Self::Other("Arduino Leonardo"),
            (0x2341 | 0x2a03, 0x0037 | 0x8037) => Self::Other("Arduino Micro"),
            (0x2341, 0x0058) => Self::Other("Arduino Nano Every"),
            (0x2341, 0x0069 | 0x0369) => Self::Other("Arduino Uno R4 Minima"),
            (0x2341, 0x1002) => Self::Other("Arduino Uno R4 WiFi"),
            (0x1a86, 0x5523 | 0x7522 | 0x7523) => Self::Bridge("CH340"),
            (0x1a86, 0x55d3 | 0x55d4) => Self::Bridge("CH9102"),
            (0x0403, 0x6001 | 0x6015) => Self::Bridge("FTDI"),
            (0x067b, 0x2303 | 0x23a3) => Self::Bridge("PL2303"),
            (0x10c4, 0xea60) => Self::Bridge("CP2102"),
            _ => {
                let name = name.map(str::trim).filter(|name| !name.is_empty());
                Self::Unknown(name.map(str::to_owned))
            }
        }
    }

    /// The board it is, when it tells for sure.
    fn board(&self) -> Option<OfProject> {
        OfProject::named(match self {
            Self::Uno => "uno",
            Self::Mega => "mega",
            _ => return None,
        })
    }

    /// Whether it is the board of a project for sure.
    fn is_of(&self, board: OfProject) -> bool {
        self.board() == Some(board)
    }

    /// Whether what is made for the board of a project is for another chip than
    /// the one this has for sure.
    pub(crate) fn has_another_chip(&self, board: OfProject) -> bool {
        self.board().is_some_and(|own| own.chip() != board.chip())
    }

    /// Why nothing can be sent to it from a project on a board.
    fn refusal(&self, board: OfProject) -> Option<String> {
        let is = tr("This is an", "Este é um");
        if let Self::Other(name) = self {
            let only = tr(
                "programs can only be sent to an Uno, a Nano or a Mega from here, for now.",
                "por enquanto, daqui só dá para enviar programas a um Uno, um Nano ou um Mega.",
            );
            return Some(format!("{is} {name}: {only}"));
        }
        self.has_another_chip(board).then(|| {
            let why = tr(
                "and the project is on an {board}, so its program is for another chip. To send \
                 one, change the board of the project.",
                "e o projeto está em um {board}: o programa dele é para outro chip. Para enviar, \
                 troque a placa do projeto.",
            );
            let why = why.replace("{board}", board_name(board));
            format!("{is} {}, {why}", self.name())
        })
    }

    /// The most likely to be the board of the project first. A Nano has no name
    /// of its own on USB: it comes as the chip of its cable.
    fn rank(&self, board: OfProject) -> u8 {
        match self {
            _ if self.is_of(board) => 0,
            Self::Bridge("CH340") => 1,
            Self::Bridge(_) => 2,
            Self::Uno | Self::Mega | Self::Unknown(_) => 3,
            Self::Other(_) => 4,
        }
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Self::Uno => "Arduino Uno".to_owned(),
            Self::Mega => "Arduino Mega 2560".to_owned(),
            Self::Other(name) => (*name).to_owned(),
            Self::Bridge(chip) => tr("{chip} board", "Placa com {chip}").replace("{chip}", chip),
            Self::Unknown(Some(name)) => name.clone(),
            Self::Unknown(None) => tr("Something on USB", "Algo no USB").to_owned(),
        }
    }

    /// What more there is to say of it, if there is.
    fn aside(&self) -> Option<&'static str> {
        match self {
            Self::Bridge("CH340") => {
                Some(tr("Nanos and most clones", "Nanos e a maioria dos clones"))
            }
            Self::Bridge(_) => Some(tr("some Nanos and clones", "alguns Nanos e clones")),
            Self::Other(_) => Some(tr("not supported yet", "ainda não dá")),
            Self::Uno | Self::Mega | Self::Unknown(_) => None,
        }
    }
}

/// A port with something on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Port {
    /// What the system calls it: `/dev/ttyACM0`, `COM3`. A browser does not
    /// tell, and they are numbered here.
    pub(crate) name: String,
    pub(crate) what: What,
}

/// What to say to who plugged a board in and does not see it.
// Each system has its own of these, and a browser another.
#[allow(dead_code)]
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Hint {
    #[default]
    None,
    /// The chip of most clones needs a driver, which is at this address.
    Driver(&'static str),
    /// There is a clone, and what reads braille displays on Linux took it.
    Braille,
    /// This browser has no way to a serial port.
    NoWay,
}

/// What a look at the ports found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) ports: Vec<Port>,
    pub(crate) hint: Hint,
    /// Whether these are only those the person let this page use, so that
    /// another has to be asked for.
    pub(crate) asks: bool,
}

/// Why nothing was sent, or not all of it.
// Each system has its own of these, and a browser another.
#[allow(dead_code)]
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Trouble {
    /// The person may not use the port. On Linux, only who is in this group.
    NotAllowed(Option<String>),
    /// Another program has it.
    Busy,
    /// It is not there any more.
    Gone,
    /// It did not open: what the system said.
    Unopened(String),
    /// The browser did not open it, and does not say why. `is_linux` is
    /// whether it may be for the lack of a group.
    Refused {
        is_linux: bool,
    },
    Failed(Failure),
}

/// The ports of a computer, those a browser lets a page use, or those of a
/// test. Nothing here waits: what comes of it is posted.
pub(crate) trait Ports: std::fmt::Debug {
    /// Sees what is plugged in now. It opens no port.
    fn look(&self, found: Post<Found>);

    /// Has the browser ask the person which port this page may use. It is
    /// posted by its name, or nothing is if none was picked. Only a click
    /// may do this.
    fn ask(&self, picked: Post<String>);

    /// Sends a program to the board on a port.
    fn send(&self, port: &str, image: Image, news: Post<News>);

    /// Does something with the board on a port that goes from one end to the
    /// other by itself.
    fn visit(&self, port: &str, errand: Errand, word: Post<Word>);

    /// Opens a port at so many bits a second, and keeps it until `typed` is
    /// let go of: what comes on it goes to the ear, and what is typed to it.
    fn listen(&self, port: &str, baud: u32, typed: Receiver<Vec<u8>>, ear: Ear);
}

/// Where what a board says goes.
#[derive(Debug)]
pub(crate) struct Ear {
    bytes: Arc<Mutex<Vec<u8>>>,
    voice: Post<Voice>,
}

/// What there is to say of a port that is listened to, besides what comes.
#[derive(Debug)]
pub(crate) enum Voice {
    /// It is open, and the board starts over.
    On,
    /// It is closed: for being let go of, or for something that went wrong.
    Over(Result<(), Trouble>),
}

impl Ear {
    fn take(&self, bytes: &[u8]) {
        if bytes.is_empty() {
            return;
        }
        if let Ok(mut kept) = self.bytes.lock() {
            kept.extend_from_slice(bytes);
            let over = kept.len().saturating_sub(UNREAD);
            kept.drain(..over);
        }
        self.voice.ctx.request_repaint();
    }

    pub(crate) fn close(&self, over: Result<(), Trouble>) {
        self.voice.say(Voice::Over(over));
    }
}

/// Resets the board, so that its program is heard from its first word, and then
/// passes on what each side says until `typed` is let go of.
pub(crate) async fn converse(
    port: &mut impl Transport,
    typed: &Receiver<Vec<u8>>,
    ear: &Ear,
) -> Result<(), Trouble> {
    let over = pass_on(port, typed, ear).await;
    over.map_err(unplugged)
}

/// The board went away while it was talked to.
pub(crate) fn unplugged(_: protobench_flash::Lost) -> Trouble {
    Trouble::Failed(Failure {
        problem: Problem::Unplugged,
        is_halfway: false,
    })
}

/// Resets the board. What it said until then is let go of.
pub(crate) async fn start_over(port: &mut impl Transport) -> Result<(), protobench_flash::Lost> {
    // The capacitor before the reset pin has to empty first.
    port.lines(false).await?;
    port.pause(Duration::from_millis(250)).await;
    let mut before = [0; 4096];
    let end = port.clock() + Duration::from_millis(50);
    while port.clock() < end && port.read(&mut before, Duration::from_millis(1)).await? > 0 {}
    port.lines(true).await
}

async fn pass_on(
    port: &mut impl Transport,
    typed: &Receiver<Vec<u8>>,
    ear: &Ear,
) -> Result<(), protobench_flash::Lost> {
    let mut bytes = [0; 4096];
    start_over(port).await?;
    ear.voice.say(Voice::On);
    loop {
        match typed.try_recv() {
            Ok(line) => port.write(&line).await?,
            Err(TryRecvError::Empty) => {}
            Err(TryRecvError::Disconnected) => return Ok(()),
        }
        let count = port.read(&mut bytes, Duration::from_millis(20)).await?;
        ear.take(&bytes[..count]);
    }
}

/// Where to post something for the window, which wakes to read it.
#[derive(Debug)]
pub(crate) struct Post<T> {
    to: Sender<T>,
    ctx: egui::Context,
}

impl<T> Post<T> {
    fn new(ctx: &egui::Context) -> (Self, Receiver<T>) {
        let (to, from) = channel();
        let ctx = ctx.clone();
        (Self { to, ctx }, from)
    }

    pub(crate) fn say(&self, what: T) {
        // Whoever asked may have gone.
        let _ = self.to.send(what);
        self.ctx.request_repaint();
    }
}

/// What comes from a program on its way.
#[derive(Debug)]
pub(crate) enum News {
    At(Progress),
    Done(Result<Sent, Trouble>),
}

/// A program on its way.
#[derive(Debug)]
struct Sending {
    news: Receiver<News>,
    at: Progress,
}

/// What goes to a board once its port is free.
#[derive(Debug)]
enum Waiting {
    Program(Image, Post<News>),
    Visit(Errand, Post<Word>),
}

/// A port that is listened to.
#[derive(Debug)]
struct Line {
    port: String,
    baud: u32,
    /// Letting go of it closes the port.
    typed: Option<Sender<Vec<u8>>>,
    bytes: Arc<Mutex<Vec<u8>>>,
    voice: Receiver<Voice>,
    is_on: bool,
}

/// The real board, as the window sees it.
#[derive(Debug)]
pub(crate) struct Board {
    pub(crate) ports: Box<dyn Ports>,
    /// The board the project is on.
    of: OfProject,
    /// What the last look found, once there was one.
    found: Option<Found>,
    looking: Option<Receiver<Found>>,
    /// The browser is asking which port to use.
    asking: Option<Receiver<String>>,
    /// When it looks again.
    next: f64,
    /// The port the person picked, while it is there.
    picked: Option<String>,
    sending: Option<Sending>,
    /// What goes to a port once it is not listened to any more.
    waiting: Option<(String, Waiting)>,
    /// Whether the board is being visited: nothing else is done with it.
    visits: bool,
    line: Option<Line>,
    /// What went wrong with listening to a port at a rate. It is not tried
    /// again by itself while the port is there.
    deaf: Option<(String, u32, Trouble)>,
    /// What the board said.
    pub(crate) heard: Heard,
    /// What came of the last program that was sent.
    outcome: Option<Result<Sent, Trouble>>,
    /// Whether that is still to be seen.
    is_news: bool,
    /// Whether the panel shows: a part that is selected comes over it.
    shown: bool,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            #[cfg(not(target_arch = "wasm32"))]
            ports: Box::new(crate::ports::Real),
            #[cfg(target_arch = "wasm32")]
            ports: Box::new(crate::webports::Page::default()),
            of: OfProject::default(),
            found: None,
            looking: None,
            asking: None,
            next: 0.0,
            picked: None,
            sending: None,
            waiting: None,
            visits: false,
            line: None,
            deaf: None,
            heard: Heard::default(),
            outcome: None,
            is_news: false,
            shown: false,
        }
    }
}

impl Board {
    /// The port a program would go to: the one that was picked, or the one
    /// most likely to be the board of the project.
    fn port(&self) -> Option<&Port> {
        let ports = &self.found.as_ref()?.ports;
        let picked = |port: &&Port| Some(&port.name) == self.picked.as_ref();
        ports.iter().find(picked).or(ports.first())
    }

    /// The port to listen to, which resets what is on it: the one that was
    /// picked, the board of the project when it tells itself, or the only one there is.
    /// `None` when it would be a guess.
    fn sure(&self) -> Option<&Port> {
        let ports = &self.found.as_ref()?.ports;
        let picked = ports.iter().find(|p| Some(&p.name) == self.picked.as_ref());
        let own = || ports.iter().find(|port| port.what.is_of(self.of));
        let only = || match &ports[..] {
            [only] if self.picked.is_none() => Some(only),
            _ => None,
        };
        picked.or_else(own).or_else(only)
    }

    /// Listens to the board at this rate, or to none, and keeps the port to
    /// one use at a time: a program goes once nobody listens.
    pub(crate) fn attend(&mut self, ctx: &egui::Context, baud: Option<u32>) {
        let mut ended = None;
        if let Some(line) = &mut self.line {
            while ended.is_none() {
                match line.voice.try_recv() {
                    Ok(Voice::On) => line.is_on = true,
                    Ok(Voice::Over(over)) => ended = Some(over),
                    Err(TryRecvError::Empty) => break,
                    Err(TryRecvError::Disconnected) => ended = Some(Ok(())),
                }
            }
            // After that, for its last words.
            if let Ok(mut bytes) = line.bytes.lock() {
                self.heard.hear(&std::mem::take(&mut *bytes));
            }
        }
        if let Some(over) = ended
            && let Some(line) = self.line.take()
            && let Err(trouble) = over
        {
            self.deaf = Some((line.port, line.baud, trouble));
        }
        // One that was unplugged is tried again when it comes back.
        let is_there = |name: &str| {
            let mut ports = self.found.iter().flat_map(|found| &found.ports);
            ports.any(|port| port.name == name)
        };
        if self.deaf.as_ref().is_some_and(|(port, ..)| !is_there(port)) {
            self.deaf = None;
        }
        let wanted = baud.filter(|_| !self.is_busy());
        let wanted = wanted.and_then(|baud| Some((self.sure()?.name.clone(), baud)));
        if let Some(line) = &mut self.line {
            let is_it =
                wanted.is_some_and(|(port, baud)| (port, baud) == (line.port.clone(), line.baud));
            if !is_it {
                line.typed = None;
            }
            return;
        }
        if let Some((port, waiting)) = self.waiting.take() {
            match waiting {
                Waiting::Program(image, post) => self.ports.send(&port, image, post),
                Waiting::Visit(errand, post) => self.ports.visit(&port, errand, post),
            }
        } else if let Some((port, baud)) = wanted
            && self
                .deaf
                .as_ref()
                .is_none_or(|(at, rate, _)| (at, rate) != (&port, &baud))
        {
            let (post, voice) = Post::new(ctx);
            let (typed, lines) = channel();
            let bytes = Arc::default();
            let ear = Ear {
                bytes: Arc::clone(&bytes),
                voice: post,
            };
            self.ports.listen(&port, baud, lines, ear);
            self.picked = Some(port.clone());
            self.deaf = None;
            self.line = Some(Line {
                port,
                baud,
                typed: Some(typed),
                bytes,
                voice,
                is_on: false,
            });
        }
    }

    /// Whether what is typed gets to the board.
    pub(crate) fn listens(&self) -> bool {
        self.line
            .as_ref()
            .is_some_and(|line| line.is_on && line.typed.is_some())
    }

    /// Sends a line to the board.
    pub(crate) fn type_line(&mut self, line: &str) {
        let typed = self.line.as_ref().and_then(|open| open.typed.as_ref());
        if typed.is_some_and(|typed| typed.send(format!("{line}\n").into_bytes()).is_ok()) {
            self.heard.typed(line);
        }
    }

    /// Picks a port. What came of the last sending was about another.
    fn pick(&mut self, name: String) {
        if self.port().is_none_or(|port| port.name != name) {
            self.outcome = None;
        }
        self.picked = Some(name);
    }

    /// Keeps up with what is plugged in.
    fn look(&mut self, ctx: &egui::Context, now: f64, listens: bool) {
        if let Some(looking) = &self.looking {
            match looking.try_recv() {
                Ok(mut found) => {
                    found
                        .ports
                        .sort_by_key(|port| (port.what.rank(self.of), port.name.clone()));
                    self.found = Some(found);
                    self.looking = None;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.looking = None,
            }
        }
        if let Some(asking) = &self.asking {
            match asking.try_recv() {
                Ok(name) => {
                    self.asking = None;
                    self.pick(name);
                    self.next = 0.0;
                }
                Err(TryRecvError::Empty) => {}
                Err(TryRecvError::Disconnected) => self.asking = None,
            }
        }
        // While a program goes, its port may come and go.
        if !(self.shown || listens) || self.is_busy() {
            return;
        }
        if now >= self.next {
            self.next = now + LOOKS;
            let (found, looking) = Post::new(ctx);
            self.looking = Some(looking);
            self.ports.look(found);
        }
        ctx.request_repaint_after(Duration::from_secs_f64(LOOKS));
    }

    /// Sends a program to a port.
    fn send(&mut self, ctx: &egui::Context, port: &str, program: &[u16]) {
        if self.is_busy() {
            return;
        }
        let Some(way) = way_to(self.of) else {
            return;
        };
        self.outcome = None;
        let image = match Image::from_words(way, program) {
            Ok(image) => image,
            Err(problem) => {
                self.outcome = Some(Err(Trouble::Failed(Failure {
                    problem,
                    is_halfway: false,
                })));
                return;
            }
        };
        let (post, news) = Post::new(ctx);
        self.sending = Some(Sending {
            news,
            at: Progress::Calling(1),
        });
        self.waiting = Some((port.to_owned(), Waiting::Program(image, post)));
        self.deaf = None;
        ctx.request_repaint();
    }

    /// Whether something is being done with the board, which has one port.
    pub(crate) fn is_busy(&self) -> bool {
        self.sending.is_some() || self.visits
    }

    /// Visits the board on a port, and answers where what comes of it is
    /// posted. Whoever asks says with [`Board::is_back`] that it is over.
    pub(crate) fn visit(
        &mut self,
        ctx: &egui::Context,
        port: &str,
        errand: Errand,
    ) -> Receiver<Word> {
        let (post, words) = Post::new(ctx);
        self.waiting = Some((port.to_owned(), Waiting::Visit(errand, post)));
        self.visits = true;
        self.outcome = None;
        self.deaf = None;
        ctx.request_repaint();
        words
    }

    /// The visit is over, and the port is free.
    pub(crate) fn is_back(&mut self) {
        self.visits = false;
        // The board may have come back by another name.
        self.next = 0.0;
    }

    /// Takes in what there is to say of the program on its way. Answers
    /// whether it is done just now.
    fn hear(&mut self) -> bool {
        let Some(sending) = &mut self.sending else {
            return false;
        };
        let done = loop {
            match sending.news.try_recv() {
                Ok(News::At(progress)) => sending.at = progress,
                Ok(News::Done(done)) => break done,
                Err(TryRecvError::Empty) => return false,
                Err(TryRecvError::Disconnected) => {
                    // It never does by itself.
                    break Err(Trouble::Failed(Failure {
                        problem: Problem::Stopped,
                        is_halfway: true,
                    }));
                }
            }
        };
        self.sending = None;
        self.outcome = Some(done);
        self.is_news = !self.shown;
        // The board may have come back by another name.
        self.next = 0.0;
        true
    }
}

/// How much of the way is behind, from 0 to 1, and how to say it.
pub(crate) fn told(at: Progress) -> (f32, String) {
    // No program takes more than 32 KB.
    #[allow(clippy::cast_precision_loss)]
    let part = |done: usize, of: usize| done as f32 / of.max(1) as f32;
    let words = |doing: &str, done: usize, of: usize| {
        let among = tr("of", "de");
        format!("{doing} {done} {among} {of} bytes")
    };
    match at {
        Progress::Calling(1) => (
            0.03,
            tr("Calling the board…", "Chamando a placa…").to_owned(),
        ),
        Progress::Calling(_) => (
            0.03,
            tr("Calling the board again…", "Chamando a placa de novo…").to_owned(),
        ),
        // Writing takes longer than reading.
        Progress::Writing(done, of) => (
            0.05 + 0.55 * part(done, of),
            words(tr("Writing", "Gravando"), done, of),
        ),
        Progress::Checking(done, of) => (
            0.60 + 0.40 * part(done, of),
            words(tr("Checking", "Conferindo"), done, of),
        ),
    }
}

/// What went wrong and what to do about it, for who is at the window.
struct Said {
    title: String,
    cure: String,
    /// A command that is part of the cure.
    command: Option<String>,
}

fn say(trouble: &Trouble) -> Said {
    let mut command = None;
    let (title, cure) = match trouble {
        Trouble::NotAllowed(Some(group)) => {
            command = Some(format!("sudo usermod -aG {group} $USER"));
            (
                tr(
                    "You may not use this port yet",
                    "Você ainda não pode usar esta porta",
                ),
                tr(
                    "Linux only lets a group of users talk to a board. Run this once in a \
                     terminal, then log out and back in.",
                    "O Linux só deixa um grupo de usuários falar com a placa. Rode isto uma vez \
                     num terminal, saia da sua conta e entre de novo.",
                )
                .to_owned(),
            )
        }
        Trouble::NotAllowed(None) => (
            tr(
                "You may not use this port",
                "Você não tem acesso a esta porta",
            ),
            tr(
                "The system does not let this account open it.",
                "O sistema não deixa esta conta abrir a porta.",
            )
            .to_owned(),
        ),
        Trouble::Busy => (
            tr(
                "Another program is using this port",
                "Outro programa está usando esta porta",
            ),
            tr(
                "Close the Arduino IDE, or its serial monitor, and send again. If you just \
                 plugged the board in, wait ten seconds first.",
                "Feche a IDE do Arduino, ou o monitor serial dela, e envie de novo. Se você \
                 acabou de plugar a placa, espere dez segundos antes.",
            )
            .to_owned(),
        ),
        Trouble::Gone => (
            tr("The board is gone", "A placa sumiu"),
            tr(
                "Its port is not there any more. Plug the cable in again.",
                "A porta dela não está mais lá. Plugue o cabo de novo.",
            )
            .to_owned(),
        ),
        Trouble::Unopened(said) => (
            tr("The port did not open", "A porta não abriu"),
            format!(
                "{} {said}.",
                tr("The system said:", "O sistema disse:"),
                said = said.trim_end_matches('.')
            ),
        ),
        Trouble::Refused { is_linux } => {
            let title = tr(
                "The browser could not open the port",
                "O navegador não conseguiu abrir a porta",
            );
            let busy = tr(
                "Another program may be using it: close the Arduino IDE, or its serial monitor, \
                 and send again.",
                "Outro programa pode estar usando: feche a IDE do Arduino, ou o monitor serial \
                 dela, e envie de novo.",
            );
            let group = tr(
                "If none is, Linux may not let you use it yet: run this once in a terminal, then \
                 log out and back in.",
                "Se não houver nenhum, talvez o Linux ainda não deixe você usar a porta: rode \
                 isto uma vez num terminal, saia da sua conta e entre de novo.",
            );
            if *is_linux {
                command = Some("sudo usermod -aG dialout $USER".to_owned());
                (title, format!("{busy} {group}"))
            } else {
                (title, busy.to_owned())
            }
        }
        Trouble::Failed(failure) => {
            let (title, mut cure) = say_problem(failure.problem);
            if failure.is_halfway {
                cure.push(' ');
                cure.push_str(tr(
                    "The board has only a part of the program. That does it no harm: it works \
                     again once all of it is sent.",
                    "A placa ficou só com uma parte do programa. Isso não estraga nada: ela \
                     volta a funcionar quando o programa inteiro for enviado.",
                ));
            }
            (title, cure)
        }
    };
    Said {
        title: title.to_owned(),
        cure,
        command,
    }
}

/// The same, of what went wrong with the port already open.
fn say_problem(problem: Problem) -> (&'static str, String) {
    let (title, cure) = match problem {
        Problem::Empty => (
            tr("There is no program", "Não há programa"),
            tr(
                "Write one in the files of the project, and build it.",
                "Escreva um nos arquivos do projeto, e compile.",
            ),
        ),
        Problem::TooLarge { bytes, way } => {
            let title = tr("The program does not fit", "O programa não cabe");
            let cure = format!(
                "{} {bytes} bytes, {} {} {} {}.",
                tr("It takes", "Ele ocupa"),
                tr("and the", "e o"),
                way.board,
                tr("has room for", "tem lugar para"),
                way.largest,
            );
            return (title, cure);
        }
        Problem::Unreadable { .. } => (
            tr("The program cannot be read", "Não dá para ler o programa"),
            tr("Build it again.", "Compile de novo."),
        ),
        Problem::NoAnswer => (
            tr("The board did not answer", "A placa não respondeu"),
            tr(
                "See that this is its port, that the cable carries data and not only power, and \
                 that nothing is wired to pins 0 and 1.",
                "Veja se esta é a porta dela, se o cabo passa dados e não só energia, e se não \
                 há nada ligado nos pinos 0 e 1.",
            ),
        ),
        Problem::Stranger => (
            tr(
                "What answered is not an Arduino",
                "Quem respondeu não é um Arduino",
            ),
            tr(
                "See that this is the port of the board, that it is the one of the project, and \
                 that nothing is wired to pins 0 and 1.",
                "Veja se esta é a porta da placa, se ela é a do projeto, e se não há nada ligado \
                 nos pinos 0 e 1.",
            ),
        ),
        Problem::OtherChip { chip, way } => {
            let title = tr(
                "This is not the board of the project",
                "Esta não é a placa do projeto",
            );
            let has = match chip.name() {
                Some(name) => format!("{} {name}", tr("Its chip is an", "O chip dela é um")),
                None => tr(
                    "Its chip is one not known here",
                    "O chip dela não é conhecido aqui",
                )
                .to_owned(),
            };
            let board = chip.board().map(|board| {
                let of = tr("the one of an", "o do");
                format!(", {of} {board}")
            });
            let cure = format!(
                "{has}{}. {} {}{}",
                board.unwrap_or_default(),
                tr(
                    "The program was made for the",
                    "O programa foi feito para o"
                ),
                way.chip,
                tr(
                    ", and the board was left as it was.",
                    ", e a placa ficou como estava."
                ),
            );
            return (title, cure);
        }
        Problem::Stopped => (
            tr("The board stopped answering", "A placa parou de responder"),
            tr(
                "See that the cable is firm, and send again.",
                "Veja se o cabo está firme, e envie de novo.",
            ),
        ),
        Problem::Garbled => (
            tr(
                "The answers got mixed up",
                "As respostas chegaram embaralhadas",
            ),
            tr(
                "Take off what is wired to pins 0 and 1, try another cable, and send again.",
                "Tire o que estiver ligado nos pinos 0 e 1, tente outro cabo, e envie de novo.",
            ),
        ),
        Problem::Differs { at } => {
            let title = tr(
                "The board has something else",
                "A placa ficou com outra coisa",
            );
            let cure = format!(
                "{} {at:#06x}. {}",
                tr(
                    "What was read back is not what was sent, from the address",
                    "O que foi lido de volta não é o que foi enviado, a partir do endereço",
                ),
                tr(
                    "Send again. If it stops at the same place, the chip is worn out there.",
                    "Envie de novo. Se parar no mesmo lugar, o chip está gasto ali.",
                ),
            );
            return (title, cure);
        }
        Problem::Unplugged => (
            tr("The board was unplugged", "A placa foi desplugada"),
            tr("Plug it in and send again.", "Plugue e envie de novo."),
        ),
    };
    (title, cure.to_owned())
}

/// The sign of USB around a point: a stem with an arrow, and a branch to each
/// side.
pub(crate) fn trident(painter: &egui::Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let line = Stroke::new(1.5, ink);
    painter.line_segment([at(0.0, 6.0), at(0.0, -5.0)], line);
    let head = vec![at(0.0, -8.5), at(2.6, -4.6), at(-2.6, -4.6)];
    painter.add(Shape::convex_polygon(head, ink, Stroke::NONE));
    painter.circle_filled(at(0.0, 6.4), 2.2, ink);
    let left = vec![at(0.0, 4.0), at(-4.6, 1.0), at(-4.6, -1.4)];
    painter.add(Shape::line(left, line));
    painter.circle_filled(at(-4.6, -2.0), 1.7, ink);
    let right = vec![at(0.0, 1.8), at(4.6, -1.2), at(4.6, -3.4)];
    painter.add(Shape::line(right, line));
    let end = Rect::from_center_size(at(4.6, -4.2), vec2(3.2, 3.2));
    painter.rect_filled(end, 0.0, ink);
}

/// A tick around a point.
pub(crate) fn tick(painter: &egui::Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let line = vec![at(-4.5, 0.3), at(-1.4, 3.4), at(4.6, -3.4)];
    painter.add(Shape::line(line, Stroke::new(2.0, ink)));
}

/// How much of the way is behind, as a bar and in words.
pub(crate) fn way(ui: &mut Ui, t: Tokens, part: f32, words: String) {
    let size = vec2(ui.available_width(), 6.0);
    let (track, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(track, 3.0, t.inset);
    let done = vec2((track.width() * part).max(6.0), track.height());
    ui.painter()
        .rect_filled(Rect::from_min_size(track.min, done), 3.0, t.accent);
    ui.add_space(4.0);
    ui.label(theme::figure(words, 11.5, t.ink_dim));
}

/// A line of what came of it: a sign, and words that wrap beside it.
pub(crate) fn verdict(
    ui: &mut Ui,
    words: &str,
    ink: Color32,
    draw: impl FnOnce(&egui::Painter, Pos2),
) {
    ui.horizontal_top(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        let (sign, _) = ui.allocate_exact_size(vec2(14.0, 17.0), Sense::hover());
        draw(ui.painter(), sign.center());
        let words = RichText::new(words).font(theme::medium(13.0)).color(ink);
        ui.add(egui::Label::new(words).wrap());
    });
}

/// A port to pick, in a list of them.
fn port_row(ui: &mut Ui, port: &Port, is_picked: bool) -> Response {
    let t = theme::of(ui);
    let size = vec2(ui.available_width(), 44.0);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click());
    let enabled = ui.is_enabled();
    let fill = match (is_picked, response.hovered() && enabled) {
        (true, _) => t.accent_soft,
        (false, true) => t.raised,
        (false, false) => Color32::TRANSPARENT,
    };
    ui.painter().rect_filled(rect, 9.0, fill);
    if response.has_focus() {
        let ring = Stroke::new(2.0, t.accent);
        ui.painter()
            .rect_stroke(rect, 9.0, ring, StrokeKind::Inside);
    }
    let round = rect.left_center() + vec2(17.0, 0.0);
    let ink = if is_picked { t.accent } else { t.ink_faint };
    ui.painter()
        .circle_stroke(round, 6.0, Stroke::new(1.5, ink));
    if is_picked {
        ui.painter().circle_filled(round, 3.0, ink);
    }
    let (left, wide) = (rect.left() + 33.0, rect.width() - 43.0);
    let name = port.what.name();
    let text = one_line(ui, &name, theme::medium(13.0), t.ink, wide);
    ui.painter()
        .galley(pos2(left, rect.top() + 6.0), text, t.ink);
    let under = match port.what.aside() {
        Some(aside) => format!("{} · {aside}", port.name),
        None => port.name.clone(),
    };
    let text = one_line(ui, &under, theme::regular(11.0), t.ink_dim, wide);
    ui.painter()
        .galley(pos2(left, rect.top() + 24.0), text, t.ink_dim);
    let said = format!("{name}, {}", port.name);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::Role::RadioButton, enabled, is_picked, &said)
    });
    response
}

impl App {
    /// Takes in what the board had to say since the last frame, and looks at
    /// what is plugged in while its panel shows.
    pub(crate) fn board_frame(&mut self, ctx: &egui::Context) {
        let of = self.sim.opened.project.board;
        let board = self.states.get_mut::<Board>();
        if board.of != of {
            // What is likely to be it is another.
            (board.of, board.next) = (of, 0.0);
        }
        let shows = self.shows_board() || self.is_checking();
        if shows && !self.states.get::<Board>().shown {
            // What was plugged in before is of before.
            self.states.get_mut::<Board>().next = 0.0;
        }
        self.states.get_mut::<Board>().shown = shows;
        self.states.get_mut::<Board>().is_news &= !shows;
        if self.states.get_mut::<Board>().hear() && self.states.get::<Board>().is_news {
            // Nobody is looking at the panel.
            let words = match &self.states.get::<Board>().outcome {
                Some(Ok(sent)) => format!("{} {}.", arrived(), bytes(sent.bytes)),
                Some(Err(trouble)) => format!("{}.", say(trouble).title),
                None => return,
            };
            self.tell(&words);
        }
        let listens = self.talk.open && self.talk.real;
        self.states.get_mut::<Board>().look(ctx, self.now, listens);
        let baud = listens.then(|| self.board_rate());
        self.states.get_mut::<Board>().attend(ctx, baud);
    }

    /// Whether the panel of the real board is what shows in its place:
    /// something of the bench that is asked about comes over it, until that is
    /// closed.
    pub(crate) fn shows_board(&self) -> bool {
        self.shows_in_column(&COLUMN)
    }

    /// Shows the panel of the real board, or puts it away.
    pub(crate) fn toggle_board(&mut self) {
        self.toggle_column(&COLUMN);
    }

    /// The panel of the real board, where the inspector is.
    pub(crate) fn board_panel(&mut self, ui: &mut Ui, glass: Glass, size: Vec2) {
        let t = theme::of(ui);
        ui.set_max_height(size.y);
        glass.panel(ui, 16, 14, |ui| {
            ui.set_width(size.x - 28.0);
            ui.horizontal(|ui| {
                ui.set_height(28.0);
                let name = tr("Real board", "Placa de verdade");
                let name = RichText::new(name).font(theme::bold(14.0));
                ui.label(name.color(t.ink));
                ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                    if theme::icon_button(ui, icon::CLOSE, tr("Close", "Fechar"), false).clicked() {
                        self.clear_column();
                    }
                });
            });
            egui::ScrollArea::vertical()
                .id_salt("board")
                .max_height((size.y - 28.0 - 34.0).max(60.0))
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    self.board_ports(ui, t);
                });
        });
    }

    /// What is plugged in, to pick the one that is meant, and how to get there
    /// when nothing is. Answers the one that is picked.
    pub(crate) fn board_pick(&mut self, ui: &mut Ui, t: Tokens) -> Option<Port> {
        let Some(found) = self.states.get::<Board>().found.clone() else {
            let looking = tr("Looking for a board…", "Procurando uma placa…");
            ui.label(RichText::new(looking).color(t.ink_dim));
            return None;
        };
        let picked = self.states.get::<Board>().port().cloned();
        let Some(picked) = picked else {
            if found.hint == Hint::NoWay {
                no_way(ui, t);
                return None;
            }
            no_board(ui, t, &found);
            if found.asks {
                ui.add_space(6.0);
                let name = tr("Choose the board…", "Escolher a placa…");
                let wide = ui.available_width();
                if theme::main_button_as_wide(ui, icon::SEARCH, name, wide).clicked() {
                    self.board_ask(ui.ctx());
                }
            }
            return None;
        };
        ui.add_enabled_ui(!self.states.get::<Board>().is_busy(), |ui| {
            for port in &found.ports {
                if port_row(ui, port, *port == picked).clicked() {
                    self.states.get_mut::<Board>().pick(port.name.clone());
                }
            }
            if found.asks {
                let name = tr("Another one…", "Outra…");
                if theme::button(ui, icon::PLUS, name, t.ink_dim).clicked() {
                    self.board_ask(ui.ctx());
                }
            }
        });
        Some(picked)
    }

    /// What is plugged in, the button that sends, and what came of it.
    fn board_ports(&mut self, ui: &mut Ui, t: Tokens) {
        let Some(picked) = self.board_pick(ui, t) else {
            if self.states.get::<Board>().found.is_none() {
                // It is not known yet that there is none.
                return;
            }
            self.board_none_yet(ui, t);
            // Of a board that is not there, only what went wrong matters.
            if matches!(self.states.get::<Board>().outcome, Some(Err(_))) {
                self.board_outcome(ui, t);
            }
            self.selftest_shown(ui, t, None);
            return;
        };
        theme::rule(ui);
        let opened = &self.sim.opened;
        let size = opened.program.len() * 2;
        ui.horizontal(|ui| {
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.label(theme::figure(bytes(size), 11.5, t.ink_dim));
                ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
                    let name = theme::figure(&opened.project.firmware, 12.0, t.ink);
                    ui.add(egui::Label::new(name).truncate());
                });
            });
        });
        if self.code.known && self.code.is_edited() {
            let note = tr(
                "The code changed since it was built. What goes is the last one that was built.",
                "O código mudou depois de compilado. O que vai é o último que foi compilado.",
            );
            ui.label(RichText::new(note).font(theme::regular(11.5)).color(t.warn));
        }
        ui.add_space(4.0);
        if let Some(sending) = &self.states.get::<Board>().sending {
            let (part, words) = told(sending.at);
            way(ui, t, part, words);
            return;
        }
        let refusal = picked.what.refusal(self.sim.opened.project.board);
        let is_refused = refusal.is_some();
        if let Some(words) = refusal {
            ui.label(RichText::new(words).color(t.ink_dim));
        } else {
            self.board_harm(ui, t);
            let again = matches!(self.states.get::<Board>().outcome, Some(Err(_)));
            let name = if again {
                tr("Send again", "Enviar de novo")
            } else {
                tr("Send to the board", "Enviar para a placa")
            };
            let wide = ui.available_width();
            let is_free = !self.states.get::<Board>().is_busy();
            let send = |ui: &mut Ui| theme::main_button_as_wide(ui, icon::SHARE, name, wide);
            if ui.add_enabled_ui(is_free, send).inner.clicked() {
                let program = &self.sim.opened.program;
                self.states
                    .get_mut::<Board>()
                    .send(ui.ctx(), &picked.name, program);
            }
        }
        self.board_outcome(ui, t);
        if !is_refused {
            self.selftest_section(ui, t, &picked.name);
        }
    }

    /// Whoever has no board yet is told what one is for here, and is taken to
    /// what this project takes.
    fn board_none_yet(&mut self, ui: &mut Ui, t: Tokens) {
        theme::rule(ui);
        let title = tr("Nothing built yet?", "Ainda não montou?");
        ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.ink));
        let words = tr(
            "A real board runs this very program, tells you what is wired wrong, and is compared \
             with this one. The list has the board, the parts, and where each wire goes.",
            "Uma placa de verdade roda este mesmo programa, diz o que está mal ligado e é \
             comparada com esta. A lista tem a placa, os componentes e onde vai cada fio.",
        );
        ui.label(RichText::new(words).color(t.ink_dim));
        ui.add_space(2.0);
        let name = tr("What it takes", "O que é preciso");
        let sign = crate::shopping::cart;
        if theme::button_as_tall(ui, theme::FINGER, name, t.ink, sign).clicked() {
            self.open_in_column(&crate::shopping::COLUMN);
        }
        self.assembly_button(ui);
    }

    /// Before a program goes to a real board: that what is on the bench would
    /// break something on a real table, if it would.
    fn board_harm(&mut self, ui: &mut Ui, t: Tokens) {
        let mut findings = self.sim.findings().iter();
        if !findings.any(|finding| finding.severity == Severity::Breaks) {
            return;
        }
        let words = tr(
            "Built like this, something would break",
            "Montado assim, algo estragaria",
        );
        verdict(ui, words, t.ink, |painter, at| {
            let center = egui::Align2::CENTER_CENTER;
            painter.text(at, center, icon::WARNING, theme::icons(16.0), t.danger);
        });
        let words = tr(
            "Put it right on the bench before you plug in the real one.",
            "Arrume na bancada antes de plugar a de verdade.",
        );
        ui.label(RichText::new(words).color(t.ink_dim));
        let name = tr("See what is wrong", "Ver o que está errado");
        let see = theme::button_as_tall(ui, theme::FINGER, name, t.ink, |painter, at, ink| {
            let center = egui::Align2::CENTER_CENTER;
            painter.text(at, center, icon::NEXT, theme::icons(15.0), ink);
        });
        if see.clicked() {
            self.open_in_column(&crate::problems::COLUMN);
        }
        ui.add_space(4.0);
    }

    /// The rate to listen at: the one that was picked, or the one the program
    /// on the bench speaks at.
    pub(crate) fn board_rate(&self) -> u32 {
        let framing = self.sim.built.serial.framing();
        let spoken = (framing.sends || framing.listens).then(|| usual(framing.baud()));
        self.talk.rate.or(spoken).unwrap_or(9_600)
    }

    /// Opens the serial monitor on the real board.
    fn board_monitor(&mut self) {
        (self.talk.open, self.talk.real) = (true, true);
        if self.scope.open {
            self.toggle_scope();
        }
        if self.whole_rect.width() < NARROW {
            // They share the bottom of a narrow window.
            self.listed = false;
            self.clear_column();
            self.stop_choosing();
        }
    }

    /// In the serial monitor, why the real board is not heard, and what to do
    /// about it. Nothing, when it is.
    pub(crate) fn board_silence(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.spacing_mut().item_spacing.y = 4.0;
        let say_so = |ui: &mut Ui, words: &str| {
            ui.label(RichText::new(words).color(t.ink_dim));
        };
        if self.states.get::<Board>().is_busy() {
            let words = tr(
                "A program is on its way to the board. It is heard again after that.",
                "Um programa está indo para a placa. Ela volta a ser ouvida depois disso.",
            );
            return say_so(ui, words);
        }
        if let Some(line) = &self.states.get::<Board>().line {
            if !line.is_on {
                say_so(ui, tr("Opening the port…", "Abrindo a porta…"));
            } else if self.states.get::<Board>().heard.lines().next().is_none() {
                say_so(ui, tr("Nothing came yet.", "Ainda não chegou nada."));
            }
            return;
        }
        if let Some((_, _, trouble)) = &self.states.get::<Board>().deaf {
            trouble_said(ui, t, trouble);
            ui.add_space(2.0);
            let again = tr("Try again", "Tentar de novo");
            if theme::button(ui, icon::RESTART, again, t.ink).clicked() {
                self.states.get_mut::<Board>().deaf = None;
            }
            return;
        }
        let Some(found) = self.states.get::<Board>().found.clone() else {
            return say_so(ui, tr("Looking for a board…", "Procurando uma placa…"));
        };
        if found.hint == Hint::NoWay {
            return no_way(ui, t);
        }
        if self.states.get::<Board>().sure().is_some() {
            return;
        }
        if !found.ports.is_empty() {
            say_so(ui, tr("Which one is the board?", "Qual é a placa?"));
            for port in &found.ports {
                if port_row(ui, port, false).clicked() {
                    self.states.get_mut::<Board>().pick(port.name.clone());
                }
            }
        }
        if found.asks {
            let name = tr("Choose the board…", "Escolher a placa…");
            if theme::button(ui, icon::SEARCH, name, t.ink).clicked() {
                self.board_ask(ui.ctx());
            }
        } else if found.ports.is_empty() {
            let words = tr(
                "No board is plugged in. It is heard as soon as one is.",
                "Nenhuma placa plugada. Ela é ouvida assim que uma for.",
            );
            say_so(ui, words);
        }
    }

    /// Has the browser ask which port to use.
    fn board_ask(&mut self, ctx: &egui::Context) {
        let (picked, asking) = Post::new(ctx);
        self.states.get_mut::<Board>().asking = Some(asking);
        self.states.get::<Board>().ports.ask(picked);
    }

    /// What came of the last program that was sent, if one was.
    fn board_outcome(&mut self, ui: &mut Ui, t: Tokens) {
        let Some(outcome) = &self.states.get::<Board>().outcome else {
            return;
        };
        ui.add_space(6.0);
        match outcome {
            Ok(sent) => {
                let words = format!("{} {}", arrived(), bytes(sent.bytes));
                verdict(ui, &words, t.ink, |painter, at| tick(painter, at, t.ok));
                let (chip, (major, minor)) = (sent.board.chip, sent.board.bootloader);
                let runs = tr("The board is running it.", "A placa já está rodando.");
                let words = format!("{runs} {chip} · bootloader {major}.{minor}");
                ui.label(
                    RichText::new(words)
                        .font(theme::regular(11.5))
                        .color(t.ink_dim),
                );
                if !(self.talk.open && self.talk.real) {
                    ui.add_space(2.0);
                    let name = tr("Hear what it says", "Ouvir o que ela diz");
                    if theme::button(ui, icon::SERIAL, name, t.ink).clicked() {
                        self.board_monitor();
                    }
                }
            }
            Err(trouble) => trouble_said(ui, t, trouble),
        }
    }
}

/// The rate a program most likely asked for, of what its chip makes.
pub(crate) fn usual(baud: f64) -> u32 {
    let far = |usual: f64| (usual / baud).ln().abs();
    let near = RATES.into_iter().min_by(|a, b| {
        let (a, b) = (far(f64::from(*a)), far(f64::from(*b)));
        a.total_cmp(&b)
    });
    near.unwrap_or(9_600)
}

/// What went wrong, in a few words.
pub(crate) fn title(trouble: &Trouble) -> String {
    say(trouble).title
}

/// What went wrong, with its cure.
pub(crate) fn trouble_said(ui: &mut Ui, t: Tokens, trouble: &Trouble) {
    let said = say(trouble);
    verdict(ui, &said.title, t.ink, |painter, at| {
        let center = egui::Align2::CENTER_CENTER;
        painter.text(at, center, icon::WARNING, theme::icons(16.0), t.danger);
    });
    ui.label(RichText::new(said.cure).color(t.ink_dim));
    if let Some(command) = said.command {
        command_line(ui, t, &command);
    }
}

/// This browser cannot, and what can.
fn no_way(ui: &mut Ui, t: Tokens) {
    let title = tr(
        "This browser cannot reach a board",
        "Este navegador não alcança uma placa",
    );
    ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.ink));
    let words = tr(
        "Chrome and Edge can, on a computer. So can the Protobench app, which also builds what \
         you write.",
        "O Chrome e o Edge alcançam, num computador. O aplicativo do Protobench também, e ele \
         ainda compila o que você escreve.",
    );
    ui.label(RichText::new(words).color(t.ink_dim));
    ui.add_space(6.0);
    let get = tr("Get the app", "Baixar o aplicativo");
    if theme::button(ui, icon::SHARE, get, t.ink)
        .on_hover_text(INSTALL)
        .clicked()
    {
        ui.ctx().open_url(OpenUrl::new_tab(INSTALL));
    }
}

/// Nothing is plugged in, or nothing that shows.
fn no_board(ui: &mut Ui, t: Tokens, found: &Found) {
    if found.asks {
        let title = tr("Which one is the board?", "Qual é a placa?");
        ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.ink));
        let words = tr(
            "Plug the board into this computer with its USB cable, and pick it in the list the \
             browser shows. This page only sees what you pick.",
            "Plugue a placa neste computador com o cabo USB, e escolha ela na lista que o \
             navegador mostra. Esta página só vê o que você escolher.",
        );
        ui.label(RichText::new(words).color(t.ink_dim));
        ui.add_space(4.0);
        let words = tr(
            "Not in the list? Some cables only carry power, and on Windows and macOS a clone \
             may need the driver of its CH340 chip.",
            "Não está na lista? Alguns cabos só passam energia, e no Windows e no macOS um \
             clone pode precisar do driver do chip CH340.",
        );
        ui.label(RichText::new(words).color(t.ink_dim));
        return;
    }
    let title = tr("No board found", "Nenhuma placa encontrada");
    ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.ink));
    let plug = tr(
        "Plug the board into this computer with its USB cable. It shows up here by itself.",
        "Plugue a placa neste computador com o cabo USB. Ela aparece aqui sozinha.",
    );
    ui.label(RichText::new(plug).color(t.ink_dim));
    ui.add_space(4.0);
    match found.hint {
        Hint::Braille => {
            let words = tr(
                "One is plugged in, and Linux took it for a braille display. If you do not use \
                 one, run this in a terminal and plug the board in again.",
                "Há uma plugada, e o Linux achou que era um monitor braille. Se você não usa um, \
                 rode isto num terminal e plugue a placa de novo.",
            );
            ui.label(RichText::new(words).color(t.ink_dim));
            command_line(ui, t, "sudo apt remove brltty");
        }
        Hint::None | Hint::NoWay | Hint::Driver(_) => {
            let words = tr(
                "Nothing yet? Some cables only carry power: try another one.",
                "Ainda nada? Alguns cabos só passam energia: tente outro.",
            );
            ui.label(RichText::new(words).color(t.ink_dim));
        }
    }
    if let Hint::Driver(page) = found.hint {
        let words = tr(
            "A clone may need the driver of its CH340 chip.",
            "Um clone pode precisar do driver do chip CH340.",
        );
        ui.label(RichText::new(words).color(t.ink_dim));
        let get = tr("Get the driver", "Baixar o driver");
        if theme::button(ui, icon::SHARE, get, t.ink)
            .on_hover_text(page)
            .clicked()
        {
            ui.ctx().open_url(OpenUrl::new_tab(page));
        }
    }
}

/// A command to run in a terminal, and a button to copy it.
fn command_line(ui: &mut Ui, t: Tokens, command: &str) {
    ui.add_space(2.0);
    let size = vec2(ui.available_width(), 34.0);
    let (rect, _) = ui.allocate_exact_size(size, Sense::hover());
    ui.painter().rect_filled(rect, 8.0, t.inset);
    let inside = rect.shrink2(vec2(10.0, 2.0));
    let inside = egui::UiBuilder::new()
        .max_rect(inside)
        .layout(Layout::right_to_left(Align::Center));
    ui.scope_builder(inside, |ui| {
        ui.spacing_mut().item_spacing.x = 4.0;
        let name = tr("Copy the command", "Copiar o comando");
        if copy(ui, name).clicked() {
            ui.ctx().copy_text(command.to_owned());
        }
        ui.with_layout(Layout::left_to_right(Align::Center), |ui| {
            let words = theme::figure(command, 11.5, t.ink);
            ui.add(egui::Label::new(words).truncate().selectable(true));
        });
    });
}

fn arrived() -> &'static str {
    tr("Sent and checked:", "Enviado e conferido:")
}

fn bytes(count: usize) -> String {
    format!("{count} bytes")
}

#[cfg(test)]
mod tests {
    use eframe::egui::{Key, Role, Theme};
    use egui_kittest::{Harness, kittest::Queryable};
    use protobench_flash::{
        Chip,
        fake::{Fake, Trouble as Wrong},
    };

    use super::*;
    use crate::app::tests::{picture, window};

    /// Ports with nothing real on them. The board is the pretend one of
    /// `protobench-flash`, whose time is counted: what is sent to it is there
    /// at once.
    #[derive(Debug, Default)]
    struct Bench {
        found: Mutex<Found>,
        board: Mutex<Option<Fake>>,
        /// What there is instead of a board.
        trouble: Mutex<Option<Trouble>>,
        /// Holds the sending when it gets there, until told to go on.
        held: Mutex<Option<(Progress, Receiver<()>)>>,
        /// The ports that were opened.
        opened: Mutex<Vec<String>>,
        /// The port the person picks when the browser asks.
        lets: Mutex<Option<Port>>,
        /// The rate a port is listened to at, while one is.
        rate: Mutex<Option<u32>>,
    }

    impl Ports for Arc<Bench> {
        fn look(&self, found: Post<Found>) {
            found.say(self.found.lock().unwrap().clone());
        }

        fn ask(&self, picked: Post<String>) {
            // Who cancels picks nothing.
            if let Some(port) = self.lets.lock().unwrap().take() {
                let mut found = self.found.lock().unwrap();
                picked.say(port.name.clone());
                found.ports.push(port);
            }
        }

        fn send(&self, port: &str, image: Image, news: Post<News>) {
            let (bench, port) = (Self::clone(self), port.to_owned());
            std::thread::spawn(move || {
                let sent = bench.send_to(&port, &image, |at| news.say(News::At(at)));
                news.say(News::Done(sent));
            });
        }

        /// Visits are tried with a board of their own.
        fn visit(&self, _: &str, _: Errand, word: Post<Word>) {
            word.say(Word::Over(Err(Trouble::Gone)));
        }

        /// A board that greets, and says back what it is told.
        fn listen(&self, port: &str, baud: u32, typed: Receiver<Vec<u8>>, ear: Ear) {
            if let Some(trouble) = self.trouble.lock().unwrap().clone() {
                return ear.close(Err(trouble));
            }
            self.opened.lock().unwrap().push(port.to_owned());
            let bench = Self::clone(self);
            assert_eq!(bench.rate.lock().unwrap().replace(baud), None);
            std::thread::spawn(move || {
                ear.voice.say(Voice::On);
                ear.take(b"light:512 warm:23\nlight:640 warm:24\n");
                for line in &typed {
                    ear.take(&[b"You said ", &line[..]].concat());
                }
                *bench.rate.lock().unwrap() = None;
                ear.close(Ok(()));
            });
        }
    }

    impl Bench {
        fn send_to(
            &self,
            port: &str,
            image: &Image,
            tell: impl Fn(Progress),
        ) -> Result<Sent, Trouble> {
            // As the system would have it.
            if self.rate.lock().unwrap().is_some() {
                return Err(Trouble::Busy);
            }
            self.opened.lock().unwrap().push(port.to_owned());
            if let Some(trouble) = self.trouble.lock().unwrap().clone() {
                return Err(trouble);
            }
            let mut board = self.board.lock().unwrap();
            let board = board.get_or_insert_with(Fake::new);
            let held = self.held.lock().unwrap().take();
            let sent = pollster::block_on(protobench_flash::send(board, image, |progress| {
                tell(progress);
                if let Some((at, go)) = &held
                    && *at == progress
                {
                    let _ = go.recv();
                }
            }));
            sent.map_err(Trouble::Failed)
        }
    }

    fn port(name: &str, vendor: u16, product: u16) -> Port {
        Port {
            name: name.to_owned(),
            what: What::of(vendor, product, Some("A 3D printer")),
        }
    }

    /// A window with these ports, and what is behind them.
    fn bench(size: Vec2, theme: Theme, ports: Vec<Port>) -> (Harness<'static, App>, Arc<Bench>) {
        let mut harness = window(size, theme);
        let bench = Arc::new(Bench::default());
        bench.found.lock().unwrap().ports = ports;
        harness.state_mut().states.get_mut::<Board>().ports = Box::new(Arc::clone(&bench));
        harness.run_steps(6);
        (harness, bench)
    }

    /// Runs frames until something is so: what is waited for comes from a
    /// thread.
    fn until(harness: &mut Harness<'static, App>, is_so: impl Fn(&App) -> bool) {
        for _ in 0..2_000 {
            if is_so(harness.state()) {
                harness.run_steps(2);
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            harness.run_steps(1);
        }
        panic!("it never came to be");
    }

    fn open(harness: &mut Harness<'static, App>) {
        let name = tr("Real board (U)", "Placa de verdade (U)");
        crate::bars::tests::press(harness, name);
        until(harness, |app| app.states.get::<Board>().found.is_some());
    }

    fn send(harness: &mut Harness<'static, App>) {
        let name = tr("Send to the board", "Enviar para a placa");
        harness.get_by_label(name).click();
        harness.run_steps(2);
    }

    fn shows(harness: &Harness<'static, App>, words: &str) -> bool {
        harness.query_all_by_label_contains(words).next().is_some()
    }

    /// Every word of the panel is inside the window.
    fn fits(harness: &Harness<'static, App>, size: Vec2, words: &str) {
        let place = harness.get_by_label_contains(words).rect();
        let window = Rect::from_min_size(Pos2::ZERO, size).shrink(8.0);
        assert!(window.contains_rect(place), "{words}: {place:?}");
    }

    #[test]
    fn a_board_is_told_by_how_it_names_itself_on_usb() {
        assert_eq!(What::of(0x2341, 0x0043, None), What::Uno);
        assert_eq!(What::of(0x2a03, 0x0043, None), What::Uno);
        assert_eq!(What::of(0x2341, 0x006a, None), What::Uno);
        assert_eq!(What::of(0x1a86, 0x7523, None), What::Bridge("CH340"));
        assert_eq!(What::of(0x0403, 0x6001, None), What::Bridge("FTDI"));
        assert_eq!(What::of(0x2341, 0x0042, None), What::Mega);
        let leonardo = What::Other("Arduino Leonardo");
        assert_eq!(What::of(0x2341, 0x8036, None), leonardo);
        let named = What::of(1, 2, Some(" A 3D printer "));
        assert_eq!(named.name(), "A 3D printer");
        assert_eq!(What::of(1, 2, Some(" ")), What::Unknown(None));
    }

    #[test]
    fn every_arduino_of_a_project_has_a_way_to_a_real_one() {
        for board in OfProject::all() {
            // Nothing is sent from here to a board with another chip yet.
            if !matches!(board.chip(), protobench_project::Chip::Avr(_)) {
                assert_eq!(way_to(board), None, "{}", board.id());
                continue;
            }
            let way = way_to(board).unwrap_or_else(|| panic!("{}", board.id()));
            assert_eq!(way.board, board.called()[0]);
            // No more is compiled for it than goes to it.
            assert_eq!(way.largest, board.flash(), "{}", board.id());
        }
    }

    #[test]
    fn the_port_a_program_goes_to_is_the_likeliest_for_the_board_of_the_project() {
        let nano = OfProject::named("nano").unwrap();
        let [uno, bridge, other] = [(0x2341, 0x43), (0x1a86, 0x7523), (0x2341, 0x8036)]
            .map(|(vendor, product)| What::of(vendor, product, None));
        let ranks = |board| [&uno, &bridge, &other].map(|what| what.rank(board));
        let [uno_first, then, last] = ranks(OfProject::default());
        assert!(uno_first < then && then < last);
        let [uno_then, first, last] = ranks(nano);
        assert!(first < uno_then && uno_then < last);
        // What is made for an Uno goes to no Mega, nor the other way round.
        let mega = OfProject::named("mega").unwrap();
        for (what, of, is_refused) in [
            (&What::Mega, OfProject::default(), true),
            (&What::Mega, nano, true),
            (&What::Mega, mega, false),
            (&What::Uno, mega, true),
            (&What::Uno, nano, false),
            (&bridge, mega, false),
            (&other, OfProject::default(), true),
        ] {
            assert_eq!(what.refusal(of).is_some(), is_refused, "{what:?} {of:?}");
        }
        // A Mega tells itself, and is the one only for a project on one.
        let ports = [What::of(0x2341, 0x42, None), uno.clone(), bridge.clone()];
        let first = |board| ports.iter().min_by_key(|what| what.rank(board)).unwrap();
        assert_eq!(first(OfProject::named("mega").unwrap()), &What::Mega);
        assert_eq!(first(OfProject::default()), &What::Uno);
    }

    #[test]
    fn a_board_is_reset_and_heard_until_nobody_listens() {
        let ctx = egui::Context::default();
        let (voice, news) = Post::new(&ctx);
        let bytes = Arc::default();
        let ear = Ear {
            bytes: Arc::clone(&bytes),
            voice,
        };
        let (typed, lines) = channel();
        let there = std::thread::spawn(move || {
            let mut board = Fake::new().with(Wrong::Chatty);
            let over = pollster::block_on(converse(&mut board, &lines, &ear));
            (over, board.resets())
        });
        assert!(matches!(news.recv(), Ok(Voice::On)));
        while bytes.lock().unwrap().len() < UNREAD {
            std::thread::yield_now();
        }
        drop(typed);
        assert_eq!(there.join().unwrap(), (Ok(()), 1));
        // It never stops talking, and what waits to be read does not grow.
        let bytes = bytes.lock().unwrap();
        assert_eq!(bytes.len(), UNREAD);
        assert!(bytes.windows(6).any(|said| said == b"hello\n"));
    }

    #[test]
    fn a_board_unplugged_while_it_is_heard_says_so() {
        let ctx = egui::Context::default();
        let (voice, _news) = Post::new(&ctx);
        let ear = Ear {
            bytes: Arc::default(),
            voice,
        };
        let (typed, lines) = channel();
        typed.send(b"on\n".to_vec()).unwrap();
        let mut board = Fake::new().with(Wrong::Unplugged(2));
        let over = pollster::block_on(converse(&mut board, &lines, &ear));
        let failure = Failure {
            problem: Problem::Unplugged,
            is_halfway: false,
        };
        assert_eq!(over, Err(Trouble::Failed(failure)));
    }

    #[test]
    fn the_rate_is_the_usual_one_nearest_to_what_the_chip_makes() {
        assert_eq!(usual(9_615.4), 9_600);
        assert_eq!(usual(117_647.0), 115_200);
        assert_eq!(usual(1_000_000.0), 1_000_000);
        assert_eq!(usual(0.0), 300);
    }

    #[test]
    fn the_way_only_goes_forward() {
        let steps = [
            Progress::Calling(1),
            Progress::Writing(0, 924),
            Progress::Writing(512, 924),
            Progress::Writing(924, 924),
            Progress::Checking(0, 924),
            Progress::Checking(924, 924),
        ];
        let parts: Vec<_> = steps.map(|step| told(step).0).to_vec();
        assert!(parts.is_sorted(), "{parts:?}");
        assert!((parts[5] - 1.0).abs() < 1e-6);
        assert!(told(steps[2]).1.contains("512"));
    }

    #[test]
    fn each_trouble_says_what_to_do_about_it() {
        let failed = |problem, is_halfway| {
            Trouble::Failed(Failure {
                problem,
                is_halfway,
            })
        };
        let troubles = [
            Trouble::NotAllowed(Some("dialout".to_owned())),
            Trouble::NotAllowed(None),
            Trouble::Busy,
            Trouble::Gone,
            Trouble::Unopened("no such thing.".to_owned()),
            failed(Problem::Empty, false),
            failed(
                Problem::TooLarge {
                    bytes: 40_000,
                    way: Way::NANO,
                },
                false,
            ),
            failed(Problem::Unreadable { line: 3 }, false),
            failed(Problem::NoAnswer, false),
            failed(Problem::Stranger, false),
            failed(
                Problem::OtherChip {
                    chip: Chip::MEGA,
                    way: Way::UNO,
                },
                false,
            ),
            failed(Problem::Stopped, true),
            failed(Problem::Garbled, true),
            failed(Problem::Differs { at: 0x120 }, true),
            failed(Problem::Unplugged, true),
            Trouble::Refused { is_linux: true },
            Trouble::Refused { is_linux: false },
        ];
        for trouble in &troubles {
            let said = say(trouble);
            assert!(!said.title.ends_with('.'), "{}", said.title);
            assert!(said.cure.ends_with('.') && !said.cure.contains(".."));
        }
        let command = say(&troubles[0]).command;
        assert_eq!(command.as_deref(), Some("sudo usermod -aG dialout $USER"));
        assert_eq!(say(&troubles[15]).command, command);
        assert_eq!(say(&troubles[16]).command, None);
        assert!(say(&troubles[10]).cure.contains("Arduino Mega 2560"));
        assert!(say(&troubles[13]).cure.contains("0x0120"));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_program_of_the_bench_goes_to_the_board_that_is_picked() {
        for (theme, name) in [(Theme::Dark, "night"), (Theme::Light, "day")] {
            let size = vec2(1360.0, 860.0);
            let ports = vec![
                port("/dev/ttyUSB3", 1, 2),
                port("/dev/ttyUSB0", 0x1a86, 0x7523),
                port("/dev/ttyACM0", 0x2341, 0x0043),
            ];
            let (mut harness, bench) = bench(size, theme, ports);
            open(&mut harness);
            // The most likely comes first, and is what is picked.
            let first = harness
                .state()
                .states
                .get::<Board>()
                .port()
                .unwrap()
                .name
                .clone();
            assert_eq!(first, "/dev/ttyACM0");
            picture(&mut harness, &format!("board-{name}.png"));
            harness.get_by_label_contains("/dev/ttyUSB0").click();
            harness.run_steps(2);

            let (go, held) = channel();
            let whole = harness.state().sim.opened.program.len() * 2;
            let half = Progress::Writing(128, whole);
            *bench.held.lock().unwrap() = Some((half, held));
            send(&mut harness);
            until(&mut harness, |app| {
                let sending = app.states.get::<Board>().sending.as_ref();
                sending.is_some_and(|sending| sending.at == half)
            });
            picture(&mut harness, &format!("board-sending-{name}.png"));
            go.send(()).unwrap();
            until(&mut harness, |app| {
                app.states.get::<Board>().sending.is_none()
            });

            let program = harness.state().sim.opened.program.clone();
            let bytes: Vec<u8> = program.iter().flat_map(|word| word.to_le_bytes()).collect();
            let board = bench.board.lock().unwrap();
            let flash = board.as_ref().unwrap().flash();
            assert_eq!(flash[..bytes.len()], bytes);
            assert_eq!(*bench.opened.lock().unwrap(), ["/dev/ttyUSB0"]);
            assert!(shows(&harness, &format!("{} bytes", bytes.len())));
            assert!(shows(&harness, arrived()));
            picture(&mut harness, &format!("board-sent-{name}.png"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn what_goes_wrong_is_said_with_its_cure_and_fits_any_window() {
        let not_allowed = Trouble::NotAllowed(Some("dialout".to_owned()));
        let halfway = Trouble::Failed(Failure {
            problem: Problem::Stopped,
            is_halfway: true,
        });
        for (size, theme, trouble, name) in [
            (
                vec2(1000.0, 760.0),
                Theme::Dark,
                not_allowed,
                "allowed-1000",
            ),
            (
                vec2(1360.0, 860.0),
                Theme::Light,
                Trouble::Busy,
                "busy-1360",
            ),
            (vec2(390.0, 760.0), Theme::Light, halfway, "halfway-phone"),
        ] {
            let ports = vec![port("COM3", 0x2341, 0x0043)];
            let (mut harness, bench) = bench(size, theme, ports);
            *bench.trouble.lock().unwrap() = Some(trouble.clone());
            open(&mut harness);
            send(&mut harness);
            until(&mut harness, |app| {
                app.states.get::<Board>().outcome.is_some()
            });
            let said = say(&trouble);
            fits(&harness, size, &said.title);
            fits(&harness, size, &said.cure);
            picture(&mut harness, &format!("board-{name}.png"));
            // Once it is put right, the same button sends.
            *bench.trouble.lock().unwrap() = None;
            let again = tr("Send again", "Enviar de novo");
            harness.get_by_label(again).click();
            harness.run_steps(2);
            until(&mut harness, |app| {
                matches!(app.states.get::<Board>().outcome, Some(Ok(_)))
            });
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn with_nothing_plugged_in_it_says_so_until_a_board_comes() {
        for (size, theme, hint, name) in [
            (vec2(1360.0, 860.0), Theme::Dark, Hint::Braille, "braille"),
            (
                vec2(1000.0, 760.0),
                Theme::Light,
                Hint::Driver("https://example.com"),
                "driver",
            ),
            (vec2(390.0, 760.0), Theme::Dark, Hint::None, "none-phone"),
        ] {
            let (mut harness, bench) = bench(size, theme, Vec::new());
            bench.found.lock().unwrap().hint = hint;
            open(&mut harness);
            fits(&harness, size, tr("No board found", "Nenhuma placa"));
            picture(&mut harness, &format!("board-{name}.png"));
            // Who has none is taken to what the project takes, and back.
            let takes = tr("What it takes", "O que é preciso");
            harness.get_by_label(takes).scroll_to_me();
            harness.run_steps(4);
            fits(&harness, size, takes);
            picture(&mut harness, &format!("board-{name}-below.png"));
            harness.get_by_label(takes).click();
            harness.run_steps(4);
            assert!(harness.state().shows_shopping());
            harness.state_mut().toggle_board();
            harness.run_steps(4);
            // It shows by itself, with the panel open.
            bench.found.lock().unwrap().ports = vec![port("COM3", 0x2341, 0x0043)];
            until(&mut harness, |app| {
                app.states.get::<Board>().port().is_some()
            });
            assert!(shows(&harness, "Arduino Uno"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_circuit_that_would_break_something_is_told_before_it_is_sent() {
        for (size, theme, name) in [
            (vec2(1360.0, 860.0), Theme::Light, "day"),
            (vec2(390.0, 760.0), Theme::Dark, "night-phone"),
        ] {
            let uno = vec![port("COM3", 0x2341, 0x0043)];
            let (mut harness, _bench) = bench(size, theme, uno);
            open(&mut harness);
            let would = tr("something would break", "algo estragaria");
            assert!(!shows(&harness, would));
            harness.state_mut().change(|project| {
                let at = |name: &str| protobench_project::Terminal::parse(name).unwrap();
                project.add_wire(at("5V"), at("GND2"));
            });
            harness.run_steps(6);
            fits(&harness, size, would);
            let see = tr("See what is wrong", "Ver o que está errado");
            fits(&harness, size, see);
            picture(&mut harness, &format!("board-harm-{name}.png"));
            // It can still be sent: the table is the person's.
            assert!(shows(
                &harness,
                tr("Send to the board", "Enviar para a placa")
            ));
            harness.get_by_label(see).click();
            harness.run_steps(4);
            assert!(harness.state().shows_problems());
        }
    }

    /// In a browser, whose window is as large as in `scripts/web-test.mjs`.
    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_browser_is_told_which_port_to_use_before_anything_is_sent() {
        let size = vec2(1280.0, 800.0);
        let (mut harness, bench) = bench(size, Theme::Dark, Vec::new());
        bench.found.lock().unwrap().asks = true;
        open(&mut harness);
        picture(&mut harness, "board-ask.png");
        let choose = tr("Choose the board…", "Escolher a placa…");
        // Where that test clicks.
        let mut places = Vec::new();
        let mut is_at = |harness: &Harness<'static, App>, name: &str, x: f32, y: f32| {
            let place = harness.get_by_role_and_label(Role::Button, name).rect();
            places.push((pos2(x, y), place));
        };
        is_at(&harness, choose, 1124.0, 296.0);
        // Nothing picked: it can be asked again.
        harness.get_by_label(choose).click();
        harness.run_steps(3);
        assert!(harness.state().states.get::<Board>().asking.is_none());
        *bench.lets.lock().unwrap() = Some(port("USB 1", 0x2341, 0x0043));
        harness.get_by_label(choose).click();
        until(&mut harness, |app| {
            app.states.get::<Board>().port().is_some()
        });
        let name = tr("Send to the board", "Enviar para a placa");
        is_at(&harness, name, 1124.0, 253.0);
        let test = tr("Test the wiring", "Testar a montagem");
        is_at(&harness, test, 1040.0, 366.0);
        let is_there = |(at, place): &(Pos2, Rect)| place.contains(*at);
        assert!(places.iter().all(is_there), "{places:?}");
        // Another one, and that is what is picked, for all that an Uno is
        // there.
        *bench.lets.lock().unwrap() = Some(port("USB 2", 0x1a86, 0x7523));
        harness.get_by_label(tr("Another one…", "Outra…")).click();
        until(&mut harness, |app| {
            app.states
                .get::<Board>()
                .port()
                .is_some_and(|port| port.name == "USB 2")
        });
        picture(&mut harness, "board-asked.png");
        send(&mut harness);
        until(&mut harness, |app| {
            app.states.get::<Board>().outcome.is_some()
        });
        assert_eq!(*bench.opened.lock().unwrap(), ["USB 2"]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_browser_that_cannot_says_what_can() {
        let size = vec2(390.0, 760.0);
        let (mut harness, bench) = bench(size, Theme::Light, Vec::new());
        bench.found.lock().unwrap().hint = Hint::NoWay;
        open(&mut harness);
        fits(&harness, size, tr("Chrome and Edge", "O Chrome e o Edge"));
        fits(&harness, size, tr("Get the app", "Baixar o aplicativo"));
        let choose = tr("Choose the board…", "Escolher a placa…");
        assert!(harness.query_by_label(choose).is_none());
        picture(&mut harness, "board-no-way-phone.png");
        assert!(shows(&harness, tr("What it takes", "O que é preciso")));
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn its_panel_shares_the_place_of_the_inspector() {
        use protobench_view::Thing;
        for (size, name) in [
            (vec2(1360.0, 860.0), "1360"),
            (vec2(1000.0, 700.0), "1000"),
            (vec2(600.0, 760.0), "600"),
            (vec2(390.0, 760.0), "phone"),
        ] {
            let ports = vec![port("COM3", 0x2341, 0x0043)];
            let (mut harness, _bench) = bench(size, Theme::Dark, ports);
            let title = tr("Real board", "Placa de verdade");
            harness.state_mut().look_inside();
            harness.run_steps(2);
            harness.key_press(Key::U);
            harness.run_steps(2);
            until(&mut harness, |app| {
                app.states.get::<Board>().found.is_some()
            });
            fits(&harness, size, "Arduino Uno");
            assert!(!harness.state().is_in_column(&crate::inspect::COLUMN));
            // What is selected comes over it, and gives the place back.
            harness.state_mut().asked = Some(Thing::Part(0));
            harness.run_steps(3);
            assert!(harness.query_by_label(title).is_none());
            harness.key_press(Key::Escape);
            harness.run_steps(3);
            assert!(harness.query_by_label(title).is_some());
            picture(&mut harness, &format!("board-place-{name}.png"));
            harness.state_mut().look_inside();
            harness.run_steps(3);
            assert!(harness.query_by_label(title).is_none());
            open(&mut harness);
            // One at a time with the list of what is wrong.
            harness.key_press(Key::P);
            harness.run_steps(3);
            assert!(harness.state().shows_problems());
            assert!(harness.query_by_label(title).is_none());
            harness.key_press(Key::U);
            harness.run_steps(3);
            assert!(!harness.state().shows_problems());
            assert!(harness.query_by_label(title).is_some());
            harness.key_press(Key::Escape);
            harness.run_steps(3);
            assert!(harness.query_by_label(title).is_none());
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn another_board_is_named_and_nothing_can_be_sent_to_it() {
        // One nothing can be sent to, and one the program of an Uno is not for.
        for (product, called, name) in [
            (0x8036, "Arduino Leonardo", "other"),
            (0x0042, "Arduino Mega 2560", "another-chip"),
        ] {
            let ports = vec![port("/dev/ttyACM0", 0x2341, product)];
            let (mut harness, _bench) = bench(vec2(1360.0, 860.0), Theme::Dark, ports);
            open(&mut harness);
            assert!(shows(&harness, called));
            let send = tr("Send to the board", "Enviar para a placa");
            assert!(harness.query_by_label(send).is_none(), "{called}");
            picture(&mut harness, &format!("board-{name}.png"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn it_goes_on_with_the_panel_closed_and_then_says_what_came_of_it() {
        let ports = vec![port("/dev/ttyACM0", 0x2341, 0x0043)];
        let (mut harness, bench) = bench(vec2(1360.0, 860.0), Theme::Dark, ports);
        *bench.board.lock().unwrap() = Some(Fake::new().with(Wrong::Silent));
        let (go, held) = channel();
        *bench.held.lock().unwrap() = Some((Progress::Calling(1), held));
        open(&mut harness);
        send(&mut harness);
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        assert!(!harness.state().is_in_column(&COLUMN));
        drop(go);
        until(&mut harness, |app| {
            app.states.get::<Board>().outcome.is_some()
        });
        let title = tr("The board did not answer", "A placa não respondeu");
        assert!(harness.state().said.as_ref().unwrap().0.contains(title));
        assert!(harness.state().states.get::<Board>().is_news);
        picture(&mut harness, "board-news.png");
        // Seen, it is news no more.
        open(&mut harness);
        assert!(shows(&harness, title));
        assert!(!harness.state().states.get::<Board>().is_news);
    }

    fn monitor(harness: &mut Harness<'static, App>) {
        let name = tr("Serial monitor", "Monitor serial");
        harness.get_by_role_and_label(Role::Button, name).click();
        harness.run_steps(3);
        let real = tr("Real board", "Real");
        harness.get_by_label(real).click();
        harness.run_steps(3);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn the_serial_monitor_hears_the_real_board_and_types_to_it() {
        for (size, theme, name) in [
            (vec2(1360.0, 860.0), Theme::Dark, "night-1360"),
            (vec2(1000.0, 760.0), Theme::Light, "day-1000"),
            (vec2(390.0, 760.0), Theme::Light, "phone"),
        ] {
            let ports = vec![port("COM3", 0x2341, 0x0043)];
            let (mut harness, bench) = bench(size, theme, ports);
            harness.state_mut().sim.heard.hear(b"from the bench\n");
            monitor(&mut harness);
            until(&mut harness, |app| {
                app.states.get::<Board>().heard.lines().count() == 2
            });
            // Each keeps what is its own.
            assert!(shows(&harness, "light:512 warm:23"));
            assert!(!shows(&harness, "from the bench"));
            // The blink says nothing, and so gives no rate to go by.
            assert_eq!(*bench.rate.lock().unwrap(), Some(9_600));
            harness.state_mut().listed = false;
            harness.run_steps(2);
            harness.get_by_role(Role::TextInput).click();
            harness.run_steps(2);
            harness.get_by_role(Role::TextInput).type_text("on");
            harness.run_steps(2);
            harness.key_press(Key::Enter);
            harness.run_steps(2);
            until(&mut harness, |app| {
                app.states.get::<Board>().heard.said().contains("said on")
            });
            picture(&mut harness, &format!("voice-{name}.png"));
            harness.get_by_label(tr("Plot", "Gráfico")).click();
            harness.run_steps(3);
            picture(&mut harness, &format!("voice-plot-{name}.png"));
            harness.get_by_label(tr("Text", "Texto")).click();
            harness.run_steps(2);

            // Another rate opens it again.
            harness.get_by_label("9600 baud").click();
            harness.run_steps(3);
            picture(&mut harness, &format!("voice-rates-{name}.png"));
            harness.get_by_label("19200 baud").click();
            harness.run_steps(2);
            until(&mut harness, |app| {
                app.states
                    .get::<Board>()
                    .line
                    .as_ref()
                    .is_some_and(|line| line.baud == 19_200 && line.is_on)
            });
            assert_eq!(*bench.rate.lock().unwrap(), Some(19_200));

            // The bench is heard where it was, and the port is let go of.
            let simulated = tr("Simulated", "Simulada");
            harness.get_by_label(simulated).click();
            harness.run_steps(2);
            until(&mut harness, |app| app.states.get::<Board>().line.is_none());
            assert!(shows(&harness, "from the bench"));
            assert_eq!(*bench.rate.lock().unwrap(), None);
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_program_takes_the_port_over_and_the_board_is_heard_again() {
        let ports = vec![port("COM3", 0x2341, 0x0043)];
        let (mut harness, bench) = bench(vec2(1360.0, 860.0), Theme::Dark, ports);
        open(&mut harness);
        send(&mut harness);
        until(&mut harness, |app| {
            app.states.get::<Board>().outcome.is_some()
        });
        let hear = tr("Hear what it says", "Ouvir o que ela diz");
        harness.get_by_label(hear).click();
        harness.run_steps(2);
        until(&mut harness, |app| app.states.get::<Board>().listens());
        harness.key_press(Key::Escape);
        harness.run_steps(3);
        open(&mut harness);
        send(&mut harness);
        until(&mut harness, |app| {
            app.states.get::<Board>().outcome.is_some()
        });
        assert!(matches!(
            harness.state().states.get::<Board>().outcome,
            Some(Ok(_))
        ));
        until(&mut harness, |app| app.states.get::<Board>().listens());
        assert_eq!(bench.opened.lock().unwrap().len(), 4);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn no_port_is_opened_on_a_guess_and_one_that_fails_says_why() {
        let (first, second) = (
            port("/dev/ttyUSB0", 0x1a86, 0x7523),
            port("/dev/ttyUSB1", 0x1a86, 0x7523),
        );
        let (mut harness, bench) = bench(vec2(1000.0, 760.0), Theme::Dark, vec![first, second]);
        *bench.trouble.lock().unwrap() = Some(Trouble::NotAllowed(Some("dialout".to_owned())));
        monitor(&mut harness);
        until(&mut harness, |app| {
            app.states.get::<Board>().found.is_some()
        });
        assert!(harness.state().states.get::<Board>().line.is_none());
        picture(&mut harness, "voice-which.png");
        harness.get_by_label_contains("/dev/ttyUSB1").click();
        until(&mut harness, |app| app.states.get::<Board>().deaf.is_some());
        assert!(shows(&harness, "sudo usermod -aG dialout $USER"));
        picture(&mut harness, "voice-not-allowed.png");
        assert_eq!(bench.opened.lock().unwrap().len(), 0);
        *bench.trouble.lock().unwrap() = None;
        harness
            .get_by_label(tr("Try again", "Tentar de novo"))
            .click();
        until(&mut harness, |app| app.states.get::<Board>().listens());
        assert_eq!(*bench.opened.lock().unwrap(), ["/dev/ttyUSB1"]);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_program_is_sent_with_the_keyboard_alone() {
        let ports = vec![
            port("/dev/ttyACM0", 0x2341, 0x0043),
            port("/dev/ttyUSB0", 0x1a86, 0x7523),
        ];
        let (mut harness, bench) = bench(vec2(1360.0, 860.0), Theme::Dark, ports);
        let name = tr("Real board (U)", "Placa de verdade (U)");
        harness.get_by_label(name).focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        until(&mut harness, |app| {
            app.states.get::<Board>().found.is_some()
        });
        harness.get_by_label_contains("/dev/ttyUSB0").focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        assert_eq!(
            harness.state().states.get::<Board>().picked.as_deref(),
            Some("/dev/ttyUSB0")
        );
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        until(&mut harness, |app| {
            app.states.get::<Board>().outcome.is_some()
        });
        assert_eq!(*bench.opened.lock().unwrap(), ["/dev/ttyUSB0"]);
    }
}

//! The real board: which one is plugged into this computer, and sending the
//! program of the bench to it.

use std::sync::{
    Arc,
    mpsc::{Receiver, TryRecvError, channel},
};

use eframe::egui::{
    self, Align, Color32, Layout, OpenUrl, Pos2, Rect, Response, RichText, Sense, Shape, Stroke,
    StrokeKind, Ui, pos2, vec2,
};
use protobench_flash::{Failure, Image, LARGEST, Problem, Progress, Sent};

use crate::{
    app::App,
    files::{copy, one_line},
    text::tr,
    theme::{self, Glass, Tokens, icon},
};

/// How wide the panel is, inside.
const WIDE: f32 = 292.0;
/// Seconds between two looks at what is plugged in, while the panel shows.
const LOOKS: f64 = 1.0;

/// What is on a port, going by how it tells itself on USB.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum What {
    /// An Uno made by Arduino.
    Uno,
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
            (0x2341 | 0x2a03, 0x0043 | 0x0001 | 0x0243) => Self::Uno,
            (0x2341 | 0x2a03, 0x0010 | 0x0042 | 0x0242) => Self::Other("Arduino Mega 2560"),
            (0x2341 | 0x2a03, 0x0036 | 0x8036) => Self::Other("Arduino Leonardo"),
            (0x2341 | 0x2a03, 0x0037 | 0x8037) => Self::Other("Arduino Micro"),
            (0x2341, 0x0058) => Self::Other("Arduino Nano Every"),
            (0x2341, 0x0069 | 0x0369) => Self::Other("Arduino Uno R4 Minima"),
            (0x2341, 0x1002) => Self::Other("Arduino Uno R4 WiFi"),
            (0x1a86, 0x5523 | 0x7522 | 0x7523) => Self::Bridge("CH340"),
            (0x1a86, 0x55d3 | 0x55d4) => Self::Bridge("CH9102"),
            (0x0403, 0x6001 | 0x6015) => Self::Bridge("FTDI"),
            (0x10c4, 0xea60) => Self::Bridge("CP2102"),
            _ => {
                let name = name.map(str::trim).filter(|name| !name.is_empty());
                Self::Unknown(name.map(str::to_owned))
            }
        }
    }

    /// The most likely to be an Uno first.
    fn rank(&self) -> u8 {
        match self {
            Self::Uno => 0,
            Self::Bridge("CH340") => 1,
            Self::Bridge(_) => 2,
            Self::Unknown(_) => 3,
            Self::Other(_) => 4,
        }
    }

    pub(crate) fn name(&self) -> String {
        match self {
            Self::Uno => "Arduino Uno".to_owned(),
            Self::Other(name) => (*name).to_owned(),
            Self::Bridge(chip) => tr("{chip} board", "Placa com {chip}").replace("{chip}", chip),
            Self::Unknown(Some(name)) => name.clone(),
            Self::Unknown(None) => tr("Something on USB", "Algo no USB").to_owned(),
        }
    }

    /// What more there is to say of it, if there is.
    fn aside(&self) -> Option<&'static str> {
        match self {
            Self::Bridge("CH340") => Some(tr("most Uno clones", "clones do Uno")),
            Self::Bridge(_) => Some(tr("some clones", "alguns clones")),
            Self::Other(_) => Some(tr("not supported yet", "ainda não dá")),
            Self::Uno | Self::Unknown(_) => None,
        }
    }
}

/// A port with something on it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Port {
    /// What the system calls it: `/dev/ttyACM0`, `COM3`.
    pub(crate) name: String,
    pub(crate) what: What,
}

/// What to say to who plugged a board in and does not see it.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(crate) enum Hint {
    #[default]
    None,
    /// The chip of most clones needs a driver, which is at this address.
    Driver(&'static str),
    /// There is a clone, and what reads braille displays on Linux took it.
    Braille,
}

/// What a look at the ports found.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Found {
    pub(crate) ports: Vec<Port>,
    pub(crate) hint: Hint,
}

/// Why nothing was sent, or not all of it.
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
    Failed(Failure),
}

/// The ports of a computer, or those of a test.
pub(crate) trait Ports: std::fmt::Debug + Send + Sync {
    /// What is plugged in now. It opens no port.
    fn list(&self) -> Found;

    /// Sends a program to the board on a port, and waits for it to be done.
    fn send(
        &self,
        port: &str,
        image: &Image,
        tell: &mut dyn FnMut(Progress),
    ) -> Result<Sent, Trouble>;
}

/// What comes from the thread that sends.
#[derive(Debug)]
enum News {
    At(Progress),
    Done(Result<Sent, Trouble>),
}

/// A program on its way.
#[derive(Debug)]
struct Sending {
    news: Receiver<News>,
    at: Progress,
}

/// The real board, as the window sees it.
#[derive(Debug)]
pub(crate) struct Board {
    pub(crate) ports: Arc<dyn Ports>,
    /// What the last look found, once there was one.
    found: Option<Found>,
    looking: Option<Receiver<Found>>,
    /// When it looks again.
    next: f64,
    /// The port the person picked, while it is there.
    picked: Option<String>,
    sending: Option<Sending>,
    /// What came of the last program that was sent.
    outcome: Option<Result<Sent, Trouble>>,
    /// Whether that is still to be seen.
    is_news: bool,
    /// Whether the panel shows.
    pub(crate) open: bool,
}

impl Default for Board {
    fn default() -> Self {
        Self {
            ports: Arc::new(crate::ports::Real),
            found: None,
            looking: None,
            next: 0.0,
            picked: None,
            sending: None,
            outcome: None,
            is_news: false,
            open: false,
        }
    }
}

impl Board {
    /// The port a program would go to: the one that was picked, or the one
    /// most likely to be an Uno.
    fn port(&self) -> Option<&Port> {
        let ports = &self.found.as_ref()?.ports;
        let picked = |port: &&Port| Some(&port.name) == self.picked.as_ref();
        ports.iter().find(picked).or(ports.first())
    }

    /// Looks at what is plugged in, on a thread of its own: some systems take
    /// their time.
    fn look(&mut self, ctx: &egui::Context, now: f64) {
        if let Some(looking) = &self.looking {
            match looking.try_recv() {
                Ok(mut found) => {
                    found
                        .ports
                        .sort_by(|a, b| (a.what.rank(), &a.name).cmp(&(b.what.rank(), &b.name)));
                    self.found = Some(found);
                    self.looking = None;
                }
                Err(TryRecvError::Empty) => return,
                Err(TryRecvError::Disconnected) => self.looking = None,
            }
        }
        // While a program goes, its port may come and go.
        if !self.open || self.sending.is_some() {
            return;
        }
        if now >= self.next {
            self.next = now + LOOKS;
            let (found, looking) = channel();
            self.looking = Some(looking);
            let (ports, ctx) = (Arc::clone(&self.ports), ctx.clone());
            std::thread::spawn(move || {
                let _ = found.send(ports.list());
                ctx.request_repaint();
            });
        }
        ctx.request_repaint_after(std::time::Duration::from_secs_f64(LOOKS));
    }

    /// Sends a program to a port, on a thread of its own.
    fn send(&mut self, ctx: &egui::Context, port: &str, program: &[u16]) {
        if self.sending.is_some() {
            return;
        }
        self.outcome = None;
        let image = match Image::from_words(program) {
            Ok(image) => image,
            Err(problem) => {
                self.outcome = Some(Err(Trouble::Failed(Failure {
                    problem,
                    is_halfway: false,
                })));
                return;
            }
        };
        let (told, news) = channel();
        self.sending = Some(Sending {
            news,
            at: Progress::Calling(1),
        });
        let (ports, port, ctx) = (Arc::clone(&self.ports), port.to_owned(), ctx.clone());
        std::thread::spawn(move || {
            let done = ports.send(&port, &image, &mut |progress| {
                let _ = told.send(News::At(progress));
                ctx.request_repaint();
            });
            let _ = told.send(News::Done(done));
            ctx.request_repaint();
        });
    }

    /// Takes in what the thread that sends had to say. Answers whether it is
    /// done just now.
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
        self.is_news = !self.open;
        // The board may have come back by another name.
        self.next = 0.0;
        true
    }
}

/// How much of the way is behind, from 0 to 1, and how to say it.
fn told(at: Progress) -> (f32, String) {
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
        Problem::TooLarge { bytes } => {
            let title = tr("The program does not fit", "O programa não cabe");
            let cure = format!(
                "{} {bytes} bytes, {} {LARGEST}.",
                tr("It takes", "Ele ocupa"),
                tr("and an Uno has room for", "e no Uno cabem"),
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
            tr("What answered is not an Uno", "Quem respondeu não é um Uno"),
            tr(
                "See that this is the port of the board, that it is an Uno, and that nothing is \
                 wired to pins 0 and 1.",
                "Veja se esta é a porta da placa, se ela é um Uno, e se não há nada ligado nos \
                 pinos 0 e 1.",
            ),
        ),
        Problem::OtherChip(chip) => {
            let title = tr("This is not an Uno", "Esta placa não é um Uno");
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
            let cure = tr(
                "The program was made for the ATmega328P of an Uno, and the board was left as \
                 it was.",
                "O programa foi feito para o ATmega328P do Uno, e a placa ficou como estava.",
            );
            let cure = format!("{has}{}. {cure}", board.unwrap_or_default());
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
fn trident(painter: &egui::Painter, middle: Pos2, ink: Color32) {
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
fn tick(painter: &egui::Painter, middle: Pos2, ink: Color32) {
    let at = |x: f32, y: f32| middle + vec2(x, y);
    let line = vec![at(-4.5, 0.3), at(-1.4, 3.4), at(4.6, -3.4)];
    painter.add(Shape::line(line, Stroke::new(2.0, ink)));
}

/// A line of what came of it: a sign, and words that wrap beside it.
fn verdict(ui: &mut Ui, words: &str, ink: Color32, draw: impl FnOnce(&egui::Painter, Pos2)) {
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
        if self.board.hear() && self.board.is_news {
            // Nobody is looking at the panel.
            let words = match &self.board.outcome {
                Some(Ok(sent)) => format!("{} {}.", arrived(), bytes(sent.bytes)),
                Some(Err(trouble)) => format!("{}.", say(trouble).title),
                None => return,
            };
            self.tell(&words);
        }
        self.board.look(ctx, self.now);
    }

    /// The button of the real board, and the panel it opens.
    pub(crate) fn board_button(&mut self, ui: &mut Ui, glass: Glass) {
        let name = tr("Real board (USB)", "Placa de verdade (USB)");
        let button = theme::drawn_button(ui, name, self.board.sending.is_some(), trident);
        if self.board.is_news {
            // It is done, and nobody has seen what came of it.
            let t = theme::of(ui);
            let went = matches!(self.board.outcome, Some(Ok(_)));
            let ink = if went { t.ok } else { t.danger };
            let at = button.rect.right_top() + vec2(-6.0, 7.0);
            ui.painter().circle_filled(at, 3.0, ink);
        }
        let shown = egui::Popup::menu(&button)
            .gap(14.0)
            .frame(egui::Frame::NONE)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show(|ui| glass.panel(ui, 14, 12, |ui| self.board_panel(ui)));
        let is_open = shown.is_some();
        if is_open && !self.board.open {
            self.board.next = 0.0;
        }
        self.board.open = is_open;
        self.board.is_news &= !is_open;
    }

    /// What is plugged in, the button that sends, and what came of it.
    fn board_panel(&mut self, ui: &mut Ui) {
        let t = theme::of(ui);
        ui.set_width(WIDE);
        ui.spacing_mut().item_spacing.y = 4.0;
        ui.label(theme::section(t, tr("REAL BOARD", "PLACA DE VERDADE")));
        ui.add_space(2.0);
        let Some(found) = self.board.found.clone() else {
            let looking = tr("Looking for a board…", "Procurando uma placa…");
            ui.label(RichText::new(looking).color(t.ink_dim));
            return;
        };
        let picked = self.board.port().cloned();
        let Some(picked) = picked else {
            no_board(ui, t, found.hint);
            // Of a board that is not there, only what went wrong matters.
            if matches!(self.board.outcome, Some(Err(_))) {
                self.board_outcome(ui, t);
            }
            return;
        };
        ui.add_enabled_ui(self.board.sending.is_none(), |ui| {
            egui::ScrollArea::vertical()
                .max_height(4.0 * 48.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for port in &found.ports {
                        let is_picked = *port == picked;
                        if port_row(ui, port, is_picked).clicked() {
                            self.board.picked = Some(port.name.clone());
                            if !is_picked {
                                // That was about the other one.
                                self.board.outcome = None;
                            }
                        }
                    }
                });
        });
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
        if let Some(sending) = &self.board.sending {
            let (part, words) = told(sending.at);
            let size = vec2(ui.available_width(), 6.0);
            let (track, _) = ui.allocate_exact_size(size, Sense::hover());
            ui.painter().rect_filled(track, 3.0, t.inset);
            let done = vec2((track.width() * part).max(6.0), track.height());
            ui.painter()
                .rect_filled(Rect::from_min_size(track.min, done), 3.0, t.accent);
            ui.add_space(4.0);
            ui.label(theme::figure(words, 11.5, t.ink_dim));
            return;
        }
        if let What::Other(name) = picked.what {
            let only = tr(
                "programs can only be sent to an Uno from here, for now.",
                "por enquanto, daqui só dá para enviar programas a um Uno.",
            );
            let is = tr("This is an", "Este é um");
            let words = format!("{is} {name}: {only}");
            ui.label(RichText::new(words).color(t.ink_dim));
        } else {
            let again = matches!(self.board.outcome, Some(Err(_)));
            let name = if again {
                tr("Send again", "Enviar de novo")
            } else {
                tr("Send to the board", "Enviar para a placa")
            };
            let wide = ui.available_width();
            if theme::main_button_as_wide(ui, icon::SHARE, name, wide).clicked() {
                let program = &self.sim.opened.program;
                self.board.send(ui.ctx(), &picked.name, program);
            }
        }
        self.board_outcome(ui, t);
    }

    /// What came of the last program that was sent, if one was.
    fn board_outcome(&self, ui: &mut Ui, t: Tokens) {
        let Some(outcome) = &self.board.outcome else {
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
            }
            Err(trouble) => {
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
        }
    }
}

/// Nothing is plugged in, or nothing that shows.
fn no_board(ui: &mut Ui, t: Tokens, hint: Hint) {
    let title = tr("No board found", "Nenhuma placa encontrada");
    ui.label(RichText::new(title).font(theme::medium(13.0)).color(t.ink));
    let plug = tr(
        "Plug the Uno into this computer with its USB cable. It shows up here by itself.",
        "Plugue o Uno neste computador com o cabo USB. Ele aparece aqui sozinho.",
    );
    ui.label(RichText::new(plug).color(t.ink_dim));
    ui.add_space(4.0);
    match hint {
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
        Hint::None | Hint::Driver(_) => {
            let words = tr(
                "Nothing yet? Some cables only carry power: try another one.",
                "Ainda nada? Alguns cabos só passam energia: tente outro.",
            );
            ui.label(RichText::new(words).color(t.ink_dim));
        }
    }
    if let Hint::Driver(page) = hint {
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
    use std::sync::Mutex;

    use eframe::egui::{Key, Role, Theme, Vec2};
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
    }

    impl Ports for Bench {
        fn list(&self) -> Found {
            self.found.lock().unwrap().clone()
        }

        fn send(
            &self,
            port: &str,
            image: &Image,
            tell: &mut dyn FnMut(Progress),
        ) -> Result<Sent, Trouble> {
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
        harness.state_mut().board.ports = Arc::clone(&bench) as Arc<dyn Ports>;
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
        let name = tr("Real board (USB)", "Placa de verdade (USB)");
        harness.get_by_role_and_label(Role::Button, name).click();
        harness.run_steps(2);
        until(harness, |app| app.board.found.is_some());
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
        assert_eq!(What::of(0x1a86, 0x7523, None), What::Bridge("CH340"));
        assert_eq!(What::of(0x0403, 0x6001, None), What::Bridge("FTDI"));
        assert_eq!(
            What::of(0x2341, 0x0042, None),
            What::Other("Arduino Mega 2560")
        );
        let named = What::of(1, 2, Some(" A 3D printer "));
        assert_eq!(named.name(), "A 3D printer");
        assert_eq!(What::of(1, 2, Some(" ")), What::Unknown(None));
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
            failed(Problem::TooLarge { bytes: 40_000 }, false),
            failed(Problem::Unreadable { line: 3 }, false),
            failed(Problem::NoAnswer, false),
            failed(Problem::Stranger, false),
            failed(Problem::OtherChip(Chip([0x1e, 0x98, 0x01])), false),
            failed(Problem::Stopped, true),
            failed(Problem::Garbled, true),
            failed(Problem::Differs { at: 0x120 }, true),
            failed(Problem::Unplugged, true),
        ];
        for trouble in &troubles {
            let said = say(trouble);
            assert!(!said.title.ends_with('.'), "{}", said.title);
            assert!(said.cure.ends_with('.') && !said.cure.contains(".."));
        }
        let command = say(&troubles[0]).command;
        assert_eq!(command.as_deref(), Some("sudo usermod -aG dialout $USER"));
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
            let first = harness.state().board.port().unwrap().name.clone();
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
                let sending = app.board.sending.as_ref();
                sending.is_some_and(|sending| sending.at == half)
            });
            picture(&mut harness, &format!("board-sending-{name}.png"));
            go.send(()).unwrap();
            until(&mut harness, |app| app.board.sending.is_none());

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
            until(&mut harness, |app| app.board.outcome.is_some());
            let said = say(&trouble);
            fits(&harness, size, &said.title);
            fits(&harness, size, &said.cure);
            picture(&mut harness, &format!("board-{name}.png"));
            // Once it is put right, the same button sends.
            *bench.trouble.lock().unwrap() = None;
            let again = tr("Send again", "Enviar de novo");
            harness.get_by_label(again).click();
            harness.run_steps(2);
            until(&mut harness, |app| matches!(app.board.outcome, Some(Ok(_))));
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
            // It shows by itself, with the panel open.
            bench.found.lock().unwrap().ports = vec![port("COM3", 0x2341, 0x0043)];
            until(&mut harness, |app| app.board.port().is_some());
            assert!(shows(&harness, "Arduino Uno"));
        }
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn another_board_is_named_and_nothing_can_be_sent_to_it() {
        let ports = vec![port("/dev/ttyACM0", 0x2341, 0x0042)];
        let (mut harness, _bench) = bench(vec2(1360.0, 860.0), Theme::Dark, ports);
        open(&mut harness);
        assert!(shows(&harness, "Arduino Mega 2560"));
        let name = tr("Send to the board", "Enviar para a placa");
        assert!(harness.query_by_label(name).is_none());
        picture(&mut harness, "board-other.png");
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
        assert!(!harness.state().board.open);
        drop(go);
        until(&mut harness, |app| app.board.outcome.is_some());
        let title = tr("The board did not answer", "A placa não respondeu");
        assert!(harness.state().said.as_ref().unwrap().0.contains(title));
        assert!(harness.state().board.is_news);
        picture(&mut harness, "board-news.png");
        // Seen, it is news no more.
        open(&mut harness);
        assert!(shows(&harness, title));
        assert!(!harness.state().board.is_news);
    }

    #[test]
    #[ignore = "needs a GPU, or lavapipe"]
    fn a_program_is_sent_with_the_keyboard_alone() {
        let ports = vec![
            port("/dev/ttyACM0", 0x2341, 0x0043),
            port("/dev/ttyUSB0", 0x1a86, 0x7523),
        ];
        let (mut harness, bench) = bench(vec2(1360.0, 860.0), Theme::Dark, ports);
        let name = tr("Real board (USB)", "Placa de verdade (USB)");
        harness.get_by_label(name).focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        until(&mut harness, |app| app.board.found.is_some());
        harness.get_by_label_contains("/dev/ttyUSB0").focus();
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        assert_eq!(
            harness.state().board.picked.as_deref(),
            Some("/dev/ttyUSB0")
        );
        harness.key_press(Key::Tab);
        harness.run_steps(2);
        harness.key_press(Key::Enter);
        harness.run_steps(2);
        until(&mut harness, |app| app.board.outcome.is_some());
        assert_eq!(*bench.opened.lock().unwrap(), ["/dev/ttyUSB0"]);
    }
}
